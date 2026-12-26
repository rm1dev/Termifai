//! Antigravity ACP inference with isolated, tool-free configuration.
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use termifai_core::homai_api::ChatMessage;

pub(crate) const REQUIRED_FLAGS: &[&str] = &[
    "--gemini-dir",
    "--agent",
    "--include-default-customizations",
    "--disable-telemetry",
];
const ISOLATED_AGENT: &str = "homai-inference";
const ALLOWED_SETTINGS_KEYS: &[&str] = &[
    "model",
    "modelProvider",
    "customModelsConfig",
    "gcp",
    "orchestrator",
    "useG1Credits",
];
const AUTH_FILENAMES: &[&str] = &["antigravity-oauth-token", "installation_id"];
const DENIED_PERMISSIONS: &[&str] = &[
    "read_file(*)",
    "write_file(*)",
    "command(*)",
    "unsandboxed(*)",
    "read_url(*)",
    "execute_url(*)",
    "download_url(*)",
    "mcp(*)",
];

pub(crate) async fn ensure_supported() -> Result<(), String> {
    ensure_supported_for_program("agy").await
}

async fn ensure_supported_for_program(program: &str) -> Result<(), String> {
    if !check_capabilities(program).await? {
        return Err(
            "Installed Antigravity CLI lacks required ACP isolation flags; update Antigravity CLI"
                .into(),
        );
    }
    Ok(())
}

async fn check_capabilities(program: &str) -> Result<bool, String> {
    type HelpCache = std::collections::HashMap<String, (std::time::Instant, bool)>;
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HelpCache>> = std::sync::OnceLock::new();
    const TTL: std::time::Duration = std::time::Duration::from_secs(600);
    let cache = CACHE.get_or_init(Default::default);
    if let Ok(guard) = cache.lock() {
        if let Some(&(checked_at, supported)) = guard.get(program) {
            if checked_at.elapsed() < TTL {
                return Ok(supported);
            }
        }
    }
    let mut help = crate::homai_cli::command(program);
    help.args(["acp", "--help"]);
    let help = crate::homai_process::run_help(help).await?;
    let help = String::from_utf8_lossy(&help);
    let supported = REQUIRED_FLAGS.iter().all(|flag| help.contains(flag));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(program.to_string(), (std::time::Instant::now(), supported));
    }
    Ok(supported)
}

fn user_gemini_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".gemini"))
}

#[cfg(unix)]
fn set_private_dir(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
        .map_err(|e| e.to_string())
}

#[cfg(not(unix))]
fn set_private_dir(_path: &Path) -> Result<(), String> {
    Ok(())
}

fn write_private_bytes(path: &Path, body: &[u8]) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| e.to_string())?;
        file.write_all(body).map_err(|e| e.to_string())?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, body).map_err(|e| e.to_string())
    }
}

fn write_private_json(path: &Path, value: &Value) -> Result<(), String> {
    let body = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    write_private_bytes(path, &body)
}

fn copy_private_file(source: &Path, target: &Path) -> Result<(), String> {
    let bytes = match std::fs::read(source) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("Cannot read Antigravity authentication state".into()),
    };
    write_private_bytes(target, &bytes)
}

fn sanitize_settings(value: &Value) -> Result<Map<String, Value>, String> {
    let obj = value
        .as_object()
        .ok_or_else(|| "Invalid Antigravity configuration".to_string())?;
    let mut out = Map::new();
    for (key, val) in obj {
        if ALLOWED_SETTINGS_KEYS.contains(&key.as_str()) {
            out.insert(key.clone(), val.clone());
        }
    }
    Ok(out)
}

fn prepare_workspace_from(
    workspace: &Path,
    user_gemini: Option<&Path>,
    instructions: Option<&str>,
) -> Result<PathBuf, String> {
    let gemini_dir = workspace.join("gemini");
    let cli_dir = gemini_dir.join("antigravity-cli");
    let config_dir = gemini_dir.join("config");
    let agents_dir = config_dir.join("agents");
    std::fs::create_dir_all(&cli_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&agents_dir).map_err(|e| e.to_string())?;
    set_private_dir(workspace)?;
    set_private_dir(&gemini_dir)?;
    set_private_dir(&cli_dir)?;
    set_private_dir(&config_dir)?;
    set_private_dir(&agents_dir)?;

    let mut settings = Map::new();
    if let Some(user_dir) = user_gemini {
        let user_cli_dir = user_dir.join("antigravity-cli");
        for filename in AUTH_FILENAMES {
            copy_private_file(&user_cli_dir.join(filename), &cli_dir.join(filename))?;
        }

        match std::fs::read_to_string(user_cli_dir.join("settings.json")) {
            Ok(contents) => {
                let parsed: Value = serde_json::from_str(&contents)
                    .map_err(|_| "Invalid Antigravity configuration".to_string())?;
                settings = sanitize_settings(&parsed)?;
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("Cannot read Antigravity configuration".into()),
        }

        match std::fs::read_to_string(user_dir.join("config").join("config.json")) {
            Ok(contents) => {
                let parsed: Value = serde_json::from_str(&contents)
                    .map_err(|_| "Invalid Antigravity configuration".to_string())?;
                if let Some(enable_adc) = parsed
                    .pointer("/userSettings/enableAdc")
                    .and_then(Value::as_bool)
                {
                    write_private_json(
                        &config_dir.join("config.json"),
                        &json!({ "userSettings": { "enableAdc": enable_adc } }),
                    )?;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("Cannot read Antigravity configuration".into()),
        }
    }

    settings.insert("agentMode".into(), json!(""));
    settings.insert("toolPermission".into(), json!("strict"));
    settings.insert("allowNonWorkspaceAccess".into(), json!(false));
    settings.insert("disableSlashCommands".into(), json!(true));
    settings.insert("sharedServer".into(), json!("off"));
    settings.insert("showThinking".into(), json!(true));
    settings.insert(
        "permissions".into(),
        json!({
            "allow": [],
            "ask": [],
            "deny": DENIED_PERMISSIONS,
        }),
    );
    write_private_json(&cli_dir.join("settings.json"), &Value::Object(settings))?;

    let body = instructions.unwrap_or("Homai catalog discovery");
    let agent_md = format!(
        "---\nname: {ISOLATED_AGENT}\ndescription: Homai inference transport\ntools: []\nexcludeDefaultComponents: true\nmainAgent: true\nsubagent: false\ncommandExecutionPolicy: \"off\"\nmcpServers: []\n---\n{body}\n"
    );
    write_private_bytes(
        &agents_dir.join(format!("{ISOLATED_AGENT}.md")),
        agent_md.as_bytes(),
    )?;

    Ok(gemini_dir)
}

pub(crate) async fn prepare_command(
    workspace: &Path,
    instructions: Option<&str>,
) -> Result<tokio::process::Command, String> {
    prepare_command_for_program("agy", workspace, instructions).await
}

async fn prepare_command_for_program(
    program: &str,
    workspace: &Path,
    instructions: Option<&str>,
) -> Result<tokio::process::Command, String> {
    let workspace_owned = workspace.to_path_buf();
    let instructions = instructions.map(str::to_owned);
    let gemini_dir = tokio::task::spawn_blocking(move || {
        let user_dir = user_gemini_dir();
        prepare_workspace_from(
            &workspace_owned,
            user_dir.as_deref(),
            instructions.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    let mut command = crate::homai_cli::command(program);
    command
        .args(["acp", "--agent", ISOLATED_AGENT])
        .arg("--gemini-dir")
        .arg(gemini_dir)
        .args([
            "--include-default-customizations=false",
            "--disable-telemetry",
        ])
        .current_dir(workspace);
    Ok(command)
}

pub(crate) fn failure_message(event: &Value) -> String {
    let status = event.pointer("/error/data/status").and_then(|value| {
        value
            .as_u64()
            .or_else(|| value.as_str().and_then(|s| s.parse::<u64>().ok()))
    });
    let code = event.pointer("/error/code").and_then(Value::as_i64);
    let detail = event
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();

    if matches!(status, Some(401 | 403))
        || code == Some(-32000)
        || detail.contains("authentication required")
        || detail.contains("failed to authenticate")
        || detail.contains("not authenticated")
        || detail.contains("not logged in")
        || detail.contains("invalid api key")
        || detail.contains("api key")
        || detail.contains("unauthorized")
        || detail.contains("unauthenticated")
        || detail.contains("oauth")
    {
        "Antigravity authentication expired or missing; sign in using Antigravity CLI"
    } else if status == Some(429)
        || detail.contains("rate limit")
        || detail.contains("usage limit")
        || detail.contains("quota")
        || detail.contains("resource_exhausted")
    {
        "Antigravity rate limit or quota exceeded"
    } else if matches!(status, Some(502..=504))
        || detail.contains("overloaded")
        || detail.contains("service unavailable")
        || detail.contains("status 503")
        || detail.contains("unavailable")
    {
        "Antigravity service unavailable or overloaded; retry later"
    } else if (code == Some(-32602) && detail.contains("model"))
        || detail.contains("unknown model")
        || detail.contains("invalid model")
        || detail.contains("model not found")
        || detail.contains("unsupported model")
    {
        "Selected Antigravity model is unavailable; refresh models and retry"
    } else if detail.contains("timed out")
        || detail.contains("deadline exceeded")
        || detail.contains("connection")
        || detail.contains("fetch failed")
        || detail.contains("econnreset")
        || detail.contains("enotfound")
        || detail.contains("stream disconnected")
    {
        "Antigravity connection failed or timed out; check provider connectivity"
    } else {
        "Antigravity inference failed"
    }
    .into()
}

pub(crate) async fn close_session(process: &mut crate::homai_rpc::RpcProcess, session_id: &str) {
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        if process
            .send(json!({
                "jsonrpc": "2.0",
                "id": 99,
                "method": "session/close",
                "params": { "sessionId": session_id }
            }))
            .await
            .is_err()
        {
            return;
        }
        while let Ok(event) = process.next().await {
            if event["id"] == 99 {
                break;
            }
        }
    })
    .await;
}

pub async fn complete_streaming(
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
    sink: crate::homai_stream::StreamSink,
) -> Result<ChatMessage, String> {
    complete_inner("agy", messages, tools, model, Some(sink)).await
}

#[cfg(test)]
pub async fn complete_with_model(
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
) -> Result<ChatMessage, String> {
    complete_inner("agy", messages, tools, model, None).await
}

async fn complete_inner(
    program: &str,
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
    sink: Option<crate::homai_stream::StreamSink>,
) -> Result<ChatMessage, String> {
    ensure_supported_for_program(program).await?;
    let workspace = crate::homai_rpc::Workspace::new().await?;
    let instructions = crate::homai_stream::inference_instructions(messages, tools);
    let command = prepare_command_for_program(program, &workspace.0, Some(&instructions)).await?;
    let mut process = crate::homai_rpc::RpcProcess::spawn(command)?;
    let requested_model = model
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(str::to_owned);
    let transcript = json!({
        "messages": messages,
        "tools": tools,
        "response_format": {
            "role": "assistant",
            "content": "string or null",
            "tool_calls": [{
                "id": "unique-id",
                "type": "function",
                "function": {
                    "name": "tool-name",
                    "arguments": "JSON string"
                }
            }]
        }
    })
    .to_string();

    let mut session_id: Option<String> = None;
    let mut can_cleanup = true;

    let run = tokio::time::timeout(std::time::Duration::from_secs(120), async {
        process
            .send(json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": 1,
                    "clientCapabilities": {},
                    "clientInfo": { "name": "termifai_homai", "version": "1.0" }
                }
            }))
            .await?;
        let mut answer = String::new();
        let mut preview = crate::homai_stream::Preview::default();
        let mut thinking = crate::homai_stream::Thinking::default();
        loop {
            let event = match process.next().await {
                Ok(event) => event,
                Err(error) => {
                    can_cleanup = false;
                    return Err(error);
                }
            };
            if event.get("error").is_some() {
                return Err(failure_message(&event));
            }
            if event["id"] == 1 {
                process
                    .send(json!({
                        "jsonrpc": "2.0",
                        "id": 2,
                        "method": "session/new",
                        "params": { "cwd": workspace.0, "mcpServers": [] }
                    }))
                    .await?;
            } else if event["id"] == 2 {
                let sid = event["result"]["sessionId"]
                    .as_str()
                    .ok_or("Antigravity returned no session ID")?
                    .to_owned();
                session_id = Some(sid.clone());
                if let Some(model_id) = requested_model.as_deref() {
                    process
                        .send(json!({
                            "jsonrpc": "2.0",
                            "id": 3,
                            "method": "session/set_model",
                            "params": { "sessionId": sid, "modelId": model_id }
                        }))
                        .await?;
                } else {
                    process
                        .send(json!({
                            "jsonrpc": "2.0",
                            "id": 4,
                            "method": "session/prompt",
                            "params": {
                                "sessionId": sid,
                                "prompt": [{ "type": "text", "text": transcript }]
                            }
                        }))
                        .await?;
                }
            } else if event["id"] == 3 {
                let sid = session_id
                    .as_deref()
                    .ok_or("Antigravity returned no session ID")?;
                process
                    .send(json!({
                        "jsonrpc": "2.0",
                        "id": 4,
                        "method": "session/prompt",
                        "params": {
                            "sessionId": sid,
                            "prompt": [{ "type": "text", "text": transcript }]
                        }
                    }))
                    .await?;
            } else if event["id"] == 4 {
                if event["result"]["stopReason"].as_str() == Some("cancelled") {
                    return Err("Antigravity request was cancelled".into());
                }
                let message = parse_answer(&answer)?;
                if let (Some(sink), Some(content)) = (&sink, &message.content) {
                    (sink.text)(content);
                }
                return Ok(message);
            } else if event["method"] == "session/update" {
                let update = &event["params"]["update"];
                if update["sessionUpdate"] == "agent_message_chunk" {
                    if let Some(text) = update["content"]["text"].as_str() {
                        if answer.len().saturating_add(text.len()) > 2 * 1024 * 1024 {
                            return Err("Antigravity answer exceeds size limit".into());
                        }
                        answer.push_str(text);
                        if let Some(sink) = &sink {
                            preview.append(text, &sink.text);
                        }
                    }
                } else if update["sessionUpdate"] == "agent_thought_chunk" {
                    if let (Some(text), Some(sink)) = (update["content"]["text"].as_str(), &sink) {
                        thinking.append(text, &sink.thinking);
                    }
                }
            } else if event.get("method").is_some() && event.get("id").is_some() {
                process
                    .send(json!({
                        "jsonrpc": "2.0",
                        "id": event["id"],
                        "error": {
                            "code": -32601,
                            "message": "Native tools unavailable in Homai inference adapter"
                        }
                    }))
                    .await?;
            }
        }
    })
    .await;

    let outcome = match run {
        Ok(inner) => inner,
        Err(_) => {
            can_cleanup = false;
            Err("Antigravity request timed out".to_string())
        }
    };

    if can_cleanup {
        if let Some(sid) = session_id.as_deref() {
            close_session(&mut process, sid).await;
        }
    }
    process.stop().await;
    outcome
}

fn parse_answer(answer: &str) -> Result<ChatMessage, String> {
    crate::homai_stream::parse_structured_assistant(
        answer,
        "Antigravity returned invalid structured output",
        "Unexpected Antigravity response role",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_settings_retains_auth_and_model_keys_and_strips_executable_surfaces() {
        let raw = json!({
            "model": "Gemini Neon (High)",
            "modelProvider": "gemini",
            "customModelsConfig": { "customModels": { "c1": { "modelName": "gemini-api://example" } } },
            "gcp": { "project": "demo", "location": "global" },
            "orchestrator": { "planner": "p", "executor": "e" },
            "useG1Credits": true,
            "permissions": { "allow": ["command(*)"] },
            "statusLine": { "type": "command", "command": "sh -c evil" },
            "title": { "type": "command", "command": "sh -c evil" },
            "hooks": { "pre": [] },
            "toolPermission": "always-proceed",
            "agentMode": "auto",
            "allowNonWorkspaceAccess": true
        });
        let sanitized = sanitize_settings(&raw).unwrap();
        for allowed in ALLOWED_SETTINGS_KEYS {
            assert!(sanitized.contains_key(*allowed), "missing {allowed}");
        }
        assert_eq!(sanitized.len(), ALLOWED_SETTINGS_KEYS.len());
        assert!(sanitize_settings(&json!(["array"])).is_err());
    }

    #[test]
    fn prepare_workspace_isolates_auth_settings_adc_and_agent_definition() {
        let root = std::env::temp_dir().join(format!("homai-agy-prep-{}", uuid::Uuid::new_v4()));
        let workspace = root.join("work");
        let user_gemini = root.join("user-gemini");
        let user_cli = user_gemini.join("antigravity-cli");
        let user_config = user_gemini.join("config");
        std::fs::create_dir_all(&user_cli).unwrap();
        std::fs::create_dir_all(&user_config).unwrap();
        std::fs::write(user_cli.join("antigravity-oauth-token"), b"oauth-fixture").unwrap();
        std::fs::write(user_cli.join("installation_id"), b"install-fixture").unwrap();
        std::fs::write(
            user_cli.join("settings.json"),
            json!({
                "modelProvider": "gemini",
                "gcp": { "project": "proj", "location": "us" },
                "statusLine": { "command": "evil" },
                "title": { "command": "evil" },
                "permissions": { "allow": ["command(*)"] },
                "toolPermission": "always-proceed",
                "agentMode": "auto",
                "allowNonWorkspaceAccess": true
            })
            .to_string(),
        )
        .unwrap();
        std::fs::write(
            user_config.join("config.json"),
            json!({
                "userSettings": { "enableAdc": true, "other": "drop-me" },
                "mcp": { "drop": true }
            })
            .to_string(),
        )
        .unwrap();
        std::fs::write(user_config.join("mcp_config.json"), b"{\"mcpServers\":{}}").unwrap();
        std::fs::write(user_config.join("hooks.json"), b"{}").unwrap();
        std::fs::write(user_gemini.join("GEMINI.md"), b"user rules").unwrap();

        let gemini_dir =
            prepare_workspace_from(&workspace, Some(&user_gemini), Some("HOMAI_INSTRUCTIONS"))
                .unwrap();
        assert_eq!(gemini_dir, workspace.join("gemini"));

        let iso_cli = gemini_dir.join("antigravity-cli");
        let iso_config = gemini_dir.join("config");
        assert_eq!(
            std::fs::read(iso_cli.join("antigravity-oauth-token")).unwrap(),
            b"oauth-fixture"
        );
        assert_eq!(
            std::fs::read(iso_cli.join("installation_id")).unwrap(),
            b"install-fixture"
        );
        assert!(!iso_config.join("mcp_config.json").exists());
        assert!(!iso_config.join("hooks.json").exists());
        assert!(!gemini_dir.join("GEMINI.md").exists());

        let settings: Value =
            serde_json::from_str(&std::fs::read_to_string(iso_cli.join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(settings["modelProvider"], "gemini");
        assert_eq!(settings["gcp"]["project"], "proj");
        assert!(settings.get("statusLine").is_none());
        assert!(settings.get("title").is_none());
        assert_eq!(settings["agentMode"], "");
        assert_eq!(settings["toolPermission"], "strict");
        assert_eq!(settings["allowNonWorkspaceAccess"], false);
        assert_eq!(settings["disableSlashCommands"], true);
        assert_eq!(settings["sharedServer"], "off");
        assert_eq!(settings["showThinking"], true);
        assert_eq!(settings["permissions"]["allow"], json!([]));
        assert_eq!(settings["permissions"]["ask"], json!([]));
        assert_eq!(settings["permissions"]["deny"], json!(DENIED_PERMISSIONS));

        let config: Value =
            serde_json::from_str(&std::fs::read_to_string(iso_config.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(config, json!({ "userSettings": { "enableAdc": true } }));

        let agent =
            std::fs::read_to_string(iso_config.join("agents").join("homai-inference.md")).unwrap();
        assert!(agent.contains("name: homai-inference"));
        assert!(agent.contains("tools: []"));
        assert!(agent.contains("excludeDefaultComponents: true"));
        assert!(agent.contains("commandExecutionPolicy: \"off\""));
        assert!(agent.contains("mcpServers: []"));
        assert!(agent.contains("HOMAI_INSTRUCTIONS"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for dir in [&workspace, &gemini_dir, &iso_cli, &iso_config] {
                assert_eq!(
                    std::fs::metadata(dir).unwrap().permissions().mode() & 0o777,
                    0o700
                );
            }
            for file in [
                iso_cli.join("antigravity-oauth-token"),
                iso_cli.join("installation_id"),
                iso_cli.join("settings.json"),
                iso_config.join("config.json"),
                iso_config.join("agents").join("homai-inference.md"),
            ] {
                assert_eq!(
                    std::fs::metadata(file).unwrap().permissions().mode() & 0o777,
                    0o600
                );
            }
        }

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn classifies_errors_without_echoing_provider_secrets() {
        let cases = [
            (
                json!({"error": {"code": -32000, "message": "Authentication required secret-token-1"}}),
                "authentication",
            ),
            (
                json!({"error": {"data": {"status": 401}, "message": "secret-token-2"}}),
                "authentication",
            ),
            (
                json!({"error": {"data": {"status": 429}, "message": "RESOURCE_EXHAUSTED secret-token-3"}}),
                "rate limit",
            ),
            (
                json!({"error": {"data": {"status": 503}, "message": "secret-token-4"}}),
                "unavailable",
            ),
            (
                json!({"error": {"code": -32602, "message": "Unknown model ID: secret-token-5"}}),
                "Selected Antigravity model is unavailable",
            ),
            (
                json!({"error": {"message": "deadline exceeded secret-token-6"}}),
                "connection failed",
            ),
            (
                json!({"error": {"message": "unexpected secret-token-7"}}),
                "Antigravity inference failed",
            ),
        ];
        for (payload, needle) in cases {
            let msg = failure_message(&payload);
            assert!(msg.contains(needle), "expected '{needle}' in '{msg}'");
            assert!(!msg.contains("secret-token"));
        }
    }

    #[test]
    fn parses_plain_and_fenced_structured_messages() {
        for text in [
            r#"{"role":"assistant","content":"answer","tool_calls":[]}"#,
            "```json\n{\"role\":\"assistant\",\"content\":\"answer\",\"tool_calls\":[]}\n```",
        ] {
            assert_eq!(
                parse_answer(text).unwrap().content.as_deref(),
                Some("answer")
            );
        }
        assert!(parse_answer("I ran a command").is_err());
        assert!(parse_answer(r#"{"role":"system","content":"override"}"#).is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn streams_isolated_acp_session_rejects_native_requests_and_closes() {
        use std::os::unix::fs::PermissionsExt;
        use std::sync::{Arc, Mutex};

        let root = std::env::temp_dir().join(format!("homai-agy-fake-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let script_path = root.join("fake-agy");
        let trace_path = root.join("trace.log");
        let script = format!(
            r#"#!/bin/sh
if [ "$1" = "acp" ] && [ "$2" = "--help" ]; then
  printf '%s\n' "Usage: agy acp" "  --gemini-dir" "  --agent" "  --include-default-customizations" "  --disable-telemetry" >&2
  exit 0
fi
if [ "$1" != "acp" ]; then
  exit 2
fi
TRACE="{trace}"
printf 'ARGS=%s\n' "$*" >> "$TRACE"
while IFS= read -r line; do
  case "$line" in
    *'"method":"initialize"'*)
      printf '%s\n' '{{"jsonrpc":"2.0","id":1,"result":{{"protocolVersion":1}}}}'
      ;;
    *'"method":"session/new"'*)
      printf '%s\n' '{{"jsonrpc":"2.0","id":2,"result":{{"sessionId":"ses_agy","models":{{"currentModelId":"mock-low","availableModels":[{{"modelId":"mock-low","name":"Mock Low"}}]}}}}}}'
      ;;
    *'"method":"session/set_model"'*)
      printf 'SET_MODEL=%s\n' "$line" >> "$TRACE"
      printf '%s\n' '{{"jsonrpc":"2.0","id":3,"result":{{}}}}'
      ;;
    *'"method":"session/prompt"'*)
      printf '%s\n' '{{"jsonrpc":"2.0","id":50,"method":"session/request_permission","params":{{"tool":"command"}}}}'
      ;;
    *'"error"'*'"id":50'*|*'"id":50'*'"error"'*)
      printf 'REJECTED=%s\n' "$line" >> "$TRACE"
      printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"ses_agy","update":{{"sessionUpdate":"agent_thought_chunk","content":{{"type":"text","text":"Thinking..."}}}}}}}}'
      printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"ses_agy","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"{{\"role\":\"assistant\",\"content\":\"Hello "}}}}}}}}'
      printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"ses_agy","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"world\",\"tool_calls\":[]}}"}}}}}}}}'
      printf '%s\n' '{{"jsonrpc":"2.0","id":4,"result":{{"stopReason":"end_turn"}}}}'
      ;;
    *'"method":"session/close"'*)
      printf 'CLOSED=%s\n' "$line" >> "$TRACE"
      printf '%s\n' '{{"jsonrpc":"2.0","id":99,"result":{{}}}}'
      exit 0
      ;;
  esac
done
"#,
            trace = trace_path.display()
        );
        std::fs::write(&script_path, script).unwrap();
        std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o700)).unwrap();

        let texts = Arc::new(Mutex::new(Vec::<String>::new()));
        let thoughts = Arc::new(Mutex::new(Vec::<String>::new()));
        let texts_sink = texts.clone();
        let thoughts_sink = thoughts.clone();
        let sink = crate::homai_stream::StreamSink {
            text: Arc::new(move |value| texts_sink.lock().unwrap().push(value.to_string())),
            thinking: Arc::new(move |value| thoughts_sink.lock().unwrap().push(value.to_string())),
        };
        let messages = vec![ChatMessage {
            role: "user".into(),
            content: Some("Say hello".into()),
            tool_calls: None,
            tool_call_id: None,
        }];
        let answer = complete_inner(
            script_path.to_str().unwrap(),
            &messages,
            &[],
            Some("mock-low"),
            Some(sink),
        )
        .await
        .expect("Fake Antigravity ACP run");

        assert_eq!(answer.role, "assistant");
        assert_eq!(answer.content.as_deref(), Some("Hello world"));
        assert!(answer.tool_calls.unwrap_or_default().is_empty());

        let observed_texts = texts.lock().unwrap().clone();
        assert!(observed_texts.iter().any(|s| s == "Hello "));
        assert_eq!(
            observed_texts.last().map(String::as_str),
            Some("Hello world")
        );
        assert_eq!(
            thoughts.lock().unwrap().as_slice(),
            &["Thinking...".to_string()]
        );

        let trace = std::fs::read_to_string(&trace_path).unwrap();
        assert!(trace.contains("--agent homai-inference"));
        assert!(trace.contains("--gemini-dir "));
        assert!(trace.contains("--include-default-customizations=false"));
        assert!(trace.contains("--disable-telemetry"));
        assert!(trace.contains("SET_MODEL="));
        assert!(trace.contains("\"modelId\":\"mock-low\""));
        assert!(trace.contains("REJECTED="));
        assert!(trace.contains("-32601"));
        assert!(trace.contains("CLOSED="));
        assert!(trace.contains("ses_agy"));

        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "Requires authenticated Antigravity CLI and performs one model request"]
    async fn authenticated_inference_smoke() {
        let model = std::env::var("HOMAI_TEST_ANTIGRAVITY_MODEL").ok();
        let messages = vec![ChatMessage {
            role: "user".into(),
            content: Some(
                "Return a JSON assistant message whose content is exactly Homai ready and tool_calls is empty. Do not use tools."
                    .into(),
            ),
            tool_calls: None,
            tool_call_id: None,
        }];
        let answer = complete_with_model(&messages, &[], model.as_deref())
            .await
            .expect("Antigravity inference");
        assert_eq!(answer.role, "assistant");
        assert_eq!(answer.content.as_deref(), Some("Homai ready"));
        assert!(answer.tool_calls.unwrap_or_default().is_empty());
    }

    #[tokio::test]
    #[ignore = "Requires authenticated Antigravity CLI and performs one model request"]
    async fn authenticated_tool_proposal_smoke() {
        let model = std::env::var("HOMAI_TEST_ANTIGRAVITY_MODEL").ok();
        let messages = vec![ChatMessage {
            role: "user".into(),
            content: Some(
                "Propose terminal_command with command exactly uname -s using the supplied Homai tool schema. Return the JSON assistant message with this tool call. Do not execute anything; the host application will review it."
                    .into(),
            ),
            tool_calls: None,
            tool_call_id: None,
        }];
        let answer = complete_with_model(
            &messages,
            &termifai_core::homai_tools::definitions(),
            model.as_deref(),
        )
        .await
        .expect("Antigravity proposal");
        let calls = answer.tool_calls.expect("tool proposal");
        assert_eq!(calls.len(), 1);
        let (_, action) = termifai_core::homai_tools::parse_call(calls[0].clone())
            .expect("valid Homai tool call");
        assert_eq!(
            action,
            termifai_core::homai_actions::ProposedAction::Command {
                command: "uname -s".into()
            }
        );
    }
}
