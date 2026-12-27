//! Bounded, cancellable subprocess transport for inference-only CLI adapters.
use std::sync::{
    atomic::{AtomicU8, Ordering},
    Arc,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
const GENERIC_FAILURE: &str =
    "Provider CLI failed; check installation, authentication and required isolation flags";

pub async fn run(command: tokio::process::Command, prompt: String) -> Result<Vec<u8>, String> {
    run_with_timeout(command, prompt, std::time::Duration::from_secs(120)).await
}

/// Capture stdout and stderr for `--help` probes (Go CLIs write usage to stderr).
/// Never echo stderr on non-zero exit.
pub async fn run_help(mut command: tokio::process::Command) -> Result<Vec<u8>, String> {
    let mut child = command
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|_| "Cannot start provider CLI".to_string())?;
    let mut output = child.stdout.take().ok_or("Provider stdout unavailable")?;
    let mut errors = child.stderr.take().ok_or("Provider stderr unavailable")?;
    tokio::time::timeout(std::time::Duration::from_secs(15), async move {
        let (stdout, stderr, status) = tokio::try_join!(
            read_bounded(&mut output, 2 * 1024 * 1024),
            read_bounded(&mut errors, 2 * 1024 * 1024),
            child.wait()
        )
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::InvalidData {
                "Provider CLI response exceeds size limit".to_string()
            } else {
                "Provider CLI transport failed".to_string()
            }
        })?;
        if !status.success() {
            return Err(GENERIC_FAILURE.to_string());
        }
        let mut combined = Vec::with_capacity(stdout.len() + stderr.len() + 1);
        combined.extend_from_slice(&stdout);
        combined.push(b'\n');
        combined.extend_from_slice(&stderr);
        Ok(combined)
    })
    .await
    .map_err(|_| "Provider CLI timed out".to_string())?
}

async fn run_with_timeout(
    mut command: tokio::process::Command,
    prompt: String,
    timeout: std::time::Duration,
) -> Result<Vec<u8>, String> {
    let diagnostic = Arc::new(AtomicU8::new(0));
    let timeout_diagnostic = diagnostic.clone();
    let mut child = command
        .kill_on_drop(true)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|_| "Cannot start provider CLI".to_string())?;
    let mut input = child.stdin.take().ok_or("Provider stdin unavailable")?;
    let mut output = child.stdout.take().ok_or("Provider stdout unavailable")?;
    let mut errors = child.stderr.take().ok_or("Provider stderr unavailable")?;
    tokio::time::timeout(timeout, async move {
        // Own stdin in this future: completion closes the pipe, delivering EOF.
        let send = async move {
            input.write_all(prompt.as_bytes()).await?;
            input.shutdown().await
        };
        let read = read_bounded(&mut output, 2 * 1024 * 1024);
        let drain = drain_diagnostics(&mut errors, diagnostic.clone());
        let (_, bytes, _, status) =
            tokio::try_join!(send, read, drain, child.wait()).map_err(|error| {
                if error.kind() == std::io::ErrorKind::InvalidData {
                    "Provider CLI response exceeds size limit".to_string()
                } else {
                    "Provider CLI transport failed".to_string()
                }
            })?;
        if !status.success() {
            let failure = failure_message(&bytes);
            return Err(if failure == GENERIC_FAILURE {
                diagnostic_message(diagnostic.load(Ordering::Relaxed)).unwrap_or(failure)
            } else {
                failure
            });
        }
        Ok(bytes)
    })
    .await
    .map_err(|_| {
        diagnostic_message(timeout_diagnostic.load(Ordering::Relaxed))
            .unwrap_or_else(|| "Provider CLI timed out".to_string())
    })?
}

/// Stream bounded JSONL stdout while retaining the final payload for validation.
pub async fn run_stream<F>(
    mut command: tokio::process::Command,
    prompt: String,
    mut on_event: F,
) -> Result<Vec<u8>, String>
where
    F: FnMut(&serde_json::Value) + Send,
{
    use tokio::io::{AsyncBufReadExt, BufReader};
    let diagnostic = Arc::new(AtomicU8::new(0));
    let timeout_diagnostic = diagnostic.clone();
    let mut child = command
        .kill_on_drop(true)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|_| "Cannot start provider CLI")?;
    let mut input = child.stdin.take().ok_or("Provider stdin unavailable")?;
    let mut output = BufReader::new(child.stdout.take().ok_or("Provider stdout unavailable")?);
    let mut errors = child.stderr.take().ok_or("Provider stderr unavailable")?;
    tokio::time::timeout(std::time::Duration::from_secs(120), async move {
        let send = async move {
            input.write_all(prompt.as_bytes()).await?;
            input.shutdown().await
        };
        let read = async {
            let mut bytes = Vec::new();
            loop {
                let mut line = Vec::new();
                let count = (&mut output)
                    .take(2 * 1024 * 1024)
                    .read_until(b'\n', &mut line)
                    .await?;
                if count == 0 {
                    break;
                }
                if bytes.len().saturating_add(count) > 2 * 1024 * 1024 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "size limit",
                    ));
                }
                if let Ok(value) = serde_json::from_slice(&line) {
                    on_event(&value);
                }
                bytes.extend_from_slice(&line);
            }
            Ok::<_, std::io::Error>(bytes)
        };
        let (_, bytes, _, status) = tokio::try_join!(
            send,
            read,
            drain_diagnostics(&mut errors, diagnostic.clone()),
            child.wait()
        )
        .map_err(|_| "Provider streaming transport failed or exceeded size limit")?;
        if !status.success() {
            return Err(diagnostic_message(diagnostic.load(Ordering::Relaxed))
                .unwrap_or_else(|| failure_message(&bytes)));
        }
        Ok(bytes)
    })
    .await
    .map_err(|_| {
        diagnostic_message(timeout_diagnostic.load(Ordering::Relaxed))
            .unwrap_or_else(|| "Provider CLI timed out".into())
    })?
}

fn failure_message(stdout: &[u8]) -> String {
    // Inspect structured error categories, never return provider-controlled text:
    // it may contain credentials, terminal context, or private file paths.
    if let Ok(value) = serde_json::from_slice::<serde_json::Value>(stdout) {
        return provider_failure(&value, GENERIC_FAILURE);
    }
    GENERIC_FAILURE.into()
}

/// Call only for a failed provider envelope, never for ordinary assistant text.
pub(crate) fn provider_failure(value: &serde_json::Value, fallback: &str) -> String {
    let code = value.pointer("/error/code").and_then(|code| {
        code.as_u64()
            .or_else(|| code.as_str().and_then(|text| text.parse().ok()))
    });
    let known = match code {
        Some(401 | 403) => {
            Some("Provider authentication or access denied; check the CLI account and permissions")
        }
        Some(429) => Some("Provider rate limit or quota exceeded"),
        Some(502..=504) => Some("Provider service unavailable or overloaded; retry later"),
        _ => None,
    };
    if let Some(message) = known {
        return message.into();
    }
    let error = value
        .get("result")
        .and_then(|v| v.as_str())
        .or_else(|| value.pointer("/error/message").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_ascii_lowercase();
    if error.contains("oauth session expired")
        || error.contains("failed to authenticate")
        || error.contains("not logged in")
        || error.contains("authentication required")
    {
        return "Provider CLI authentication expired or missing; sign in using the CLI and retry"
            .into();
    }
    diagnostic_message(classify_diagnostic(&error)).unwrap_or_else(|| fallback.into())
}

fn diagnostic_message(kind: u8) -> Option<String> {
    match kind {
        1 => Some("Provider service unavailable or overloaded; retry later".into()),
        2 => Some("Provider rate limit or quota exceeded".into()),
        3 => Some("Provider authentication expired or missing; sign in using the CLI".into()),
        4 => Some("Provider connection failed or timed out".into()),
        _ => None,
    }
}
fn classify_diagnostic(text: &str) -> u8 {
    let compact: String = text
        .chars()
        .filter(|character| !character.is_ascii_whitespace())
        .collect();
    if text.contains("status 503")
        || text.contains("http 503")
        || has_json_code(&compact, "503")
        || compact.contains("\"status\":\"unavailable\"")
    {
        1
    } else if text.contains("status 429")
        || has_json_code(&compact, "429")
        || text.contains("quota exceeded")
        || text.contains("rate limit exceeded")
    {
        2
    } else if text.contains("failed to authenticate")
        || text.contains("oauth session expired")
        || text.contains("invalid api key")
        || text.contains("api key not valid")
    {
        3
    } else if text.contains("fetch failed")
        || text.contains("econnreset")
        || text.contains("enotfound")
        || text.contains("stream disconnected")
    {
        4
    } else {
        0
    }
}

fn has_json_code(text: &str, code: &str) -> bool {
    let field = format!("\"code\":{code}");
    text.match_indices(&field).any(|(start, _)| {
        text[start + field.len()..]
            .chars()
            .next()
            .is_some_and(|character| matches!(character, ',' | '}'))
    })
}
async fn drain_diagnostics(
    reader: &mut (impl tokio::io::AsyncRead + Unpin),
    diagnostic: Arc<AtomicU8>,
) -> std::io::Result<()> {
    let mut chunk = [0; 4096];
    let mut recent = String::new();
    loop {
        let count = reader.read(&mut chunk).await?;
        if count == 0 {
            return Ok(());
        }
        recent.push_str(&String::from_utf8_lossy(&chunk[..count]).to_ascii_lowercase());
        let kind = classify_diagnostic(&recent);
        if kind != 0 {
            diagnostic.store(kind, Ordering::Relaxed);
        }
        if recent.len() > 8192 {
            let mut start = recent.len() - 8192;
            while !recent.is_char_boundary(start) {
                start += 1;
            }
            recent.drain(..start);
        }
    }
}

async fn read_bounded(
    reader: &mut (impl tokio::io::AsyncRead + Unpin),
    limit: usize,
) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        let count = reader.read(&mut chunk).await?;
        if count == 0 {
            return Ok(bytes);
        }
        if bytes.len().saturating_add(count) > limit {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "output limit",
            ));
        }
        bytes.extend_from_slice(&chunk[..count]);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn structured_statuses_are_actionable_without_echoing_private_details() {
        for (code, expected) in [
            (
                serde_json::json!(429),
                "Provider rate limit or quota exceeded",
            ),
            (
                serde_json::json!("503"),
                "Provider service unavailable or overloaded; retry later",
            ),
            (
                serde_json::json!(403),
                "Provider authentication or access denied; check the CLI account and permissions",
            ),
        ] {
            let value = serde_json::json!({"error":{"type":"APIError","code":code,"message":"private-value"}});
            assert_eq!(provider_failure(&value, GENERIC_FAILURE), expected);
            assert!(!provider_failure(&value, GENERIC_FAILURE).contains("private-value"));
        }
        assert_eq!(classify_diagnostic("{\n  \"code\": 503\n}"), 1);
        assert_eq!(classify_diagnostic("{\n  \"code\": 429\n}"), 2);
        assert_eq!(classify_diagnostic("{\"code\":5030}"), 0);
        assert_eq!(classify_diagnostic("{\"code\":503"), 0);
        assert_eq!(
            provider_failure(
                &serde_json::json!({"error":{"code":1,"message":"private-value"}}),
                "Provider-specific failure"
            ),
            "Provider-specific failure"
        );
    }
    #[test]
    fn classifies_authentication_without_exposing_provider_text() {
        let output = br#"{"is_error":true,"result":"Failed to authenticate: OAuth session expired secret-value"}"#;
        let error = failure_message(output);
        assert!(error.contains("sign in"));
        assert!(!error.contains("secret-value"));
        assert!(
            !failure_message(br#"{"error":{"message":"private-value"}}"#).contains("private-value")
        );
    }
    #[tokio::test]
    async fn timeout_preserves_safe_upstream_overload_diagnostic() {
        let mut command = tokio::process::Command::new("sh");
        command.args(["-c", "cat >/dev/null; printf 'Attempt 1 failed with status 503 private-value' >&2; exec sleep 30"]);
        let error = run_with_timeout(
            command,
            String::new(),
            std::time::Duration::from_millis(200),
        )
        .await
        .unwrap_err();
        assert_eq!(
            error,
            "Provider service unavailable or overloaded; retry later"
        );
        assert!(!error.contains("private-value"));
    }
    #[tokio::test]
    async fn unrecognized_stderr_remains_a_generic_error() {
        let mut command = tokio::process::Command::new("sh");
        command.args(["-c", "cat >/dev/null; printf 'private-value' >&2; exit 1"]);
        assert_eq!(
            run(command, String::new()).await.unwrap_err(),
            GENERIC_FAILURE
        );
    }
    #[tokio::test]
    async fn closes_stdin_after_prompt() {
        let mut command = tokio::process::Command::new("sh");
        command.args(["-c", "cat >/dev/null; printf ready"]);
        let answer = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            run(command, "test prompt".into()),
        )
        .await
        .expect("stdin must close")
        .unwrap();
        assert_eq!(answer, b"ready");
    }
    #[tokio::test]
    async fn oversized_stdout_fails_without_waiting_for_timeout() {
        let mut command = tokio::process::Command::new("sh");
        command.args(["-c", "cat >/dev/null; head -c 3000000 /dev/zero"]);
        let error = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            run(command, String::new()),
        )
        .await
        .expect("must fail promptly")
        .unwrap_err();
        assert_eq!(error, "Provider CLI response exceeds size limit");
    }
    #[tokio::test]
    async fn large_stderr_is_drained_without_blocking() {
        let mut command = tokio::process::Command::new("sh");
        command.args([
            "-c",
            "cat >/dev/null; head -c 100000 /dev/zero >&2; printf ready",
        ]);
        assert_eq!(
            tokio::time::timeout(
                std::time::Duration::from_secs(3),
                run(command, String::new())
            )
            .await
            .unwrap()
            .unwrap(),
            b"ready"
        );
    }

    #[tokio::test]
    async fn failed_process_does_not_expose_diagnostics() {
        let mut command = tokio::process::Command::new("sh");
        command.args([
            "-c",
            "cat >/dev/null; printf private-diagnostic >&2; exit 1",
        ]);
        let error = run(command, String::new()).await.unwrap_err();
        assert!(!error.contains("private-diagnostic"));
    }

    #[tokio::test]
    async fn run_help_captures_stdout_and_stderr_without_leaking_failures() {
        let mut stderr_only = tokio::process::Command::new("sh");
        stderr_only.args(["-c", "printf 'usage: --gemini-dir' >&2"]);
        let out = run_help(stderr_only).await.unwrap();
        assert!(String::from_utf8_lossy(&out).contains("--gemini-dir"));

        let mut both = tokio::process::Command::new("sh");
        both.args(["-c", "printf 'out-flag'; printf 'err-flag' >&2"]);
        let out = run_help(both).await.unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("out-flag"));
        assert!(text.contains("err-flag"));

        let mut failed = tokio::process::Command::new("sh");
        failed.args(["-c", "printf 'private-help-error' >&2; exit 2"]);
        let error = run_help(failed).await.unwrap_err();
        assert_eq!(error, GENERIC_FAILURE);
        assert!(!error.contains("private-help-error"));
    }
}
