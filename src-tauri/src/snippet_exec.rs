//! Pure helpers for building the shell payloads used by `run_snippet_script`.

use base64::{engine::general_purpose::STANDARD as B64_STANDARD, Engine};

/// Strip carriage returns so CRLF-authored snippets run cleanly under bash
/// (a trailing `\r` per line otherwise yields `$'\r': command not found`).
pub fn normalize_script(script: &str) -> String {
    script.replace('\r', "")
}

/// 8-char random id for temp file names / heredoc markers.
pub fn short_id() -> String {
    uuid::Uuid::new_v4().to_string().replace('-', "")[..8].to_string()
}

/// PTY payload executing a script already uploaded to `remote_path` via SFTP.
/// The leading `printf` erases the echoed command line; `bash` interprets the
/// file regardless of shebang, matching the local branch and pre-SFTP behavior.
pub fn remote_exec_payload(remote_path: &str, run_as_sudo: bool) -> String {
    let cmd = if run_as_sudo { "sudo bash" } else { "bash" };
    format!(
        " printf '\\033[1A\\033[2K\\r' && {} \"{p}\"; rm -f \"{p}\"\r",
        cmd,
        p = remote_path
    )
}

/// PTY payload executing a script written to a local temp file.
pub fn local_exec_payload(path: &str, run_as_sudo: bool) -> String {
    let cmd = if run_as_sudo { "sudo bash" } else { "bash" };
    format!(
        " printf '\\033[1A\\033[2K\\r' && {} \"{p}\"; rm -f \"{p}\"\r",
        cmd,
        p = path
    )
}

/// Heredoc-over-PTY payload — needs no SFTP subsystem on the host, so it is
/// the fallback when the SFTP upload path is unavailable. The heredoc body is
/// not echoed by the shell, so script content stays out of the terminal.
/// `script` must already be normalized (no `\r`).
/// The mktemp template must end in the X run: BSD/busybox mktemp only
/// substitute a trailing run of X's.
#[allow(dead_code)]
pub fn heredoc_payload(script: &str, marker_id: &str, run_as_sudo: bool) -> String {
    let eof = format!("TERMIFAI_EOF_{}", marker_id);
    let cmd = if run_as_sudo { "sudo bash" } else { "bash" };
    format!(
        " printf '\\033[1A\\033[2K\\r' && f=$(mktemp /tmp/termifai_XXXXXXXX) && cat > \"$f\" << '{eof}'\r{script}\r{eof}\r{} \"$f\"; rm -f \"$f\"\r",
        cmd,
        eof = eof,
        script = script,
    )
}

#[derive(Debug, Clone)]
pub struct StagedScriptTransfer {
    pub start_command: String,
    pub ready_marker: String,
    pub ack_marker: String,
    pub run_marker: String,
    pub fail_marker: String,
    pub end_line: String,
    pub chunks: Vec<String>,
}

/// Flow-controlled base64-over-PTY transfer for hosts without SFTP (such as
/// JumpServer/PAM sessions) or when SFTP upload fails.
///
/// The echoed `start_command` splits marker prefixes from `{suffix}` (`"$2"` /
/// space) so the PTY echo of the command itself never triggers any marker.
pub fn staged_pty_transfer(
    script: &str,
    marker_id: &str,
    run_as_sudo: bool,
) -> StagedScriptTransfer {
    let suffix = format!("{marker_id}__");
    let ready_marker = format!("__TF_R_{suffix}");
    let ack_marker = format!("__TF_A_{suffix}");
    let run_marker = format!("__TF_RUN_{suffix}");
    let fail_marker = format!("__TF_FAIL_{suffix}");
    let end_line = format!("__TF_E_{suffix}\r");

    let encoded = B64_STANDARD.encode(script.as_bytes());
    let chunks: Vec<String> = encoded
        .as_bytes()
        .chunks(512)
        .map(|chunk| {
            let s = std::str::from_utf8(chunk).expect("base64 output is valid ASCII");
            format!("{s}\r")
        })
        .collect();

    let cmd = if run_as_sudo { "sudo bash" } else { "bash" };
    let start_command = format!(
        " if f=$(mktemp /tmp/termifai_XXXXXXXX) && sh -c 'trap \"stty echo 2>/dev/null\" EXIT INT TERM; stty -echo 2>/dev/null; if base64 -d </dev/null >/dev/null 2>&1; then d=-d; else d=-D; fi; printf \"%s%s\\n\" __TF_R_ \"$2\" >&2; while IFS= read -r l; do case \"$l\" in __TF_E_$2*) break;; esac; printf \"%s\\n\" \"$l\"; printf \"%s%s\\n\" __TF_A_ \"$2\" >&2; done | base64 \"$d\" > \"$1\"' _ \"$f\" {suffix}; then printf '%s%s' __TF_RUN_ {suffix}; {cmd} \"$f\"; rm -f \"$f\"; else stty echo 2>/dev/null; rm -f \"${{f:-}}\" 2>/dev/null; printf '%s%s\\n' __TF_FAIL_ {suffix}; fi\r"
    );

    StagedScriptTransfer {
        start_command,
        ready_marker,
        ack_marker,
        run_marker,
        fail_marker,
        end_line,
        chunks,
    }
}

/// Suppresses the staged transfer bootstrap echo, READY, and ACK traffic from
/// reaching xterm, releasing output as soon as `run_marker` or `fail_marker`
/// arrives.
pub struct SnippetOutputFilter {
    run_marker: String,
    fail_marker: String,
    pending: String,
    finished: bool,
}

impl SnippetOutputFilter {
    const MAX_PENDING_BYTES: usize = 65_536;

    pub fn new(run_marker: String, fail_marker: String) -> Self {
        Self {
            run_marker,
            fail_marker,
            pending: String::new(),
            finished: false,
        }
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    pub fn feed(&mut self, data: &str) -> String {
        if self.finished {
            return data.to_string();
        }
        self.pending.push_str(data);

        if let Some(idx) = self.pending.find(&self.run_marker) {
            let visible = self.pending[idx + self.run_marker.len()..].to_string();
            self.pending.clear();
            self.finished = true;
            return visible;
        }

        if let Some(idx) = self.pending.find(&self.fail_marker) {
            let visible = self.pending[idx + self.fail_marker.len()..]
                .trim_start_matches(['\r', '\n'])
                .to_string();
            self.pending.clear();
            self.finished = true;
            return visible;
        }

        if self.pending.len() > Self::MAX_PENDING_BYTES {
            let keep = self.run_marker.len().max(self.fail_marker.len());
            let mut drop_to = self.pending.len().saturating_sub(keep);
            while drop_to < self.pending.len() && !self.pending.is_char_boundary(drop_to) {
                drop_to += 1;
            }
            self.pending.drain(..drop_to);
        }

        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_strips_carriage_returns() {
        assert_eq!(normalize_script("a\r\nb\r\n"), "a\nb\n");
        assert_eq!(normalize_script("plain\n"), "plain\n");
    }

    #[test]
    fn short_id_is_8_chars_and_random() {
        let a = short_id();
        let b = short_id();
        assert_eq!(a.len(), 8);
        assert_ne!(a, b);
    }

    #[test]
    fn remote_payload_runs_via_bash_and_cleans_up() {
        let p = remote_exec_payload("/tmp/x.sh", false);
        assert!(
            p.contains("bash \"/tmp/x.sh\""),
            "must run via bash, got: {p}"
        );
        assert!(p.contains("rm -f \"/tmp/x.sh\""));
        assert!(!p.contains("chmod"), "bash execution needs no chmod");
        assert!(
            p.starts_with(' '),
            "leading space keeps it out of shell history"
        );
        assert!(p.ends_with('\r'));

        let p_sudo = remote_exec_payload("/tmp/x.sh", true);
        assert!(p_sudo.contains("sudo bash \"/tmp/x.sh\""));
    }

    #[test]
    fn local_payload_runs_via_bash_and_cleans_up() {
        let p = local_exec_payload("/var/folders/t/x.sh", false);
        assert!(p.contains("bash \"/var/folders/t/x.sh\""));
        assert!(p.contains("rm -f \"/var/folders/t/x.sh\""));

        let p_sudo = local_exec_payload("/var/folders/t/x.sh", true);
        assert!(p_sudo.contains("sudo bash \"/var/folders/t/x.sh\""));
    }

    #[test]
    fn heredoc_payload_embeds_script_and_marker() {
        let p = heredoc_payload("echo hi\necho bye", "abc12345", false);
        assert!(p.contains("<< 'TERMIFAI_EOF_abc12345'"));
        assert!(p.contains("echo hi\necho bye"));
        assert!(p.contains("bash \"$f\""));
        assert!(p.contains("mktemp /tmp/termifai_XXXXXXXX"));
        assert!(p.ends_with('\r'));

        let p_sudo = heredoc_payload("echo hi\necho bye", "abc12345", true);
        assert!(p_sudo.contains("sudo bash \"$f\""));
    }

    #[test]
    fn staged_pty_transfer_avoids_literal_markers_in_start_command_and_fits_line() {
        let t = staged_pty_transfer("echo hello", "deadbeef", false);
        assert!(t.start_command.len() < 1024);
        assert!(t.start_command.starts_with(' '));
        assert!(t.start_command.ends_with('\r'));
        assert!(!t.start_command.contains(&t.ready_marker));
        assert!(!t.start_command.contains(&t.ack_marker));
        assert!(!t.start_command.contains(&t.run_marker));
        assert!(!t.start_command.contains(&t.fail_marker));
        assert!(!t.start_command.contains(t.end_line.trim_end_matches('\r')));
        assert_eq!(t.chunks.len(), 1);
    }

    #[test]
    fn snippet_output_filter_handles_arbitrary_splits_and_markers() {
        let run = "__TF_RUN_abc__";
        let fail = "__TF_FAIL_abc__";
        let stream =
            format!("echoed preamble\r\n__TF_R_abc__\r\n__TF_A_abc__\r\n{run}سلام\r\nprompt$ ");
        for split in stream.char_indices().map(|(i, _)| i).chain([stream.len()]) {
            let mut filter = SnippetOutputFilter::new(run.into(), fail.into());
            let mut out = filter.feed(&stream[..split]);
            out.push_str(&filter.feed(&stream[split..]));
            assert_eq!(out, "سلام\r\nprompt$ ");
            assert!(filter.finished());
        }

        let fail_stream = format!("preamble\r\n{fail}\r\nprompt$ ");
        let mut filter = SnippetOutputFilter::new(run.into(), fail.into());
        let out = filter.feed(&fail_stream);
        assert_eq!(out, "prompt$ ");
        assert!(filter.finished());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn real_pty_staged_script_executes_multikb_unicode_and_hides_bootstrap() {
        use portable_pty::{native_pty_system, CommandBuilder, PtySize};
        use std::io::{Read, Write};

        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 24,
                cols: 120,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let mut cmd = CommandBuilder::new("sh");
        cmd.env("PS1", "TF_TEST> ");
        cmd.env("ENV", "/dev/null");
        let mut child = pair.slave.spawn_command(cmd).unwrap();
        let mut reader = pair.master.try_clone_reader().unwrap();
        let mut writer = pair.master.take_writer().unwrap();

        let (raw_tx, mut raw_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let (vis_tx, vis_rx) = std::sync::mpsc::channel::<String>();
        let filter_arc = std::sync::Arc::new(std::sync::Mutex::new(None::<SnippetOutputFilter>));
        let filter_reader = std::sync::Arc::clone(&filter_arc);

        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut leftover = Vec::new();
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                leftover.extend_from_slice(&buf[..n]);
                let raw = match std::str::from_utf8(&leftover) {
                    Ok(s) => {
                        let s = s.to_string();
                        leftover.clear();
                        s
                    }
                    Err(e) => {
                        let valid = e.valid_up_to();
                        let s = String::from_utf8_lossy(&leftover[..valid]).to_string();
                        let rest = leftover[valid..].to_vec();
                        leftover = if rest.len() <= 3 { rest } else { Vec::new() };
                        s
                    }
                };
                let visible = if let Ok(mut guard) = filter_reader.lock() {
                    if let Some(f) = guard.as_mut() {
                        let v = f.feed(&raw);
                        if f.finished() {
                            *guard = None;
                        }
                        v
                    } else {
                        raw.clone()
                    }
                } else {
                    raw.clone()
                };
                if !visible.is_empty() {
                    let _ = vis_tx.send(visible);
                }
                let _ = raw_tx.send(raw);
            }
        });

        // Wait until shell is responsive
        writer.write_all(b"printf 'PTY_BOOT_OK\\n'\r").unwrap();
        writer.flush().unwrap();
        let mut boot = String::new();
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while !boot.contains("PTY_BOOT_OK") {
                if let Some(chunk) = raw_rx.recv().await {
                    boot.push_str(&chunk);
                }
            }
        })
        .await
        .expect("shell boot");
        // Drain pre-script visible output
        while vis_rx.try_recv().is_ok() {}

        let marker = short_id();
        let payload_line = "سلام 'literal' \"$HOME\" \\path\tcol";
        let script = format!(
            "cat <<'EOF'\n{}\nEOF\nprintf 'DONE_MARKER_%s\\n' \"$((2+3))\"\n",
            vec![payload_line; 60].join("\n")
        );
        assert!(script.len() > 2048);

        let transfer = staged_pty_transfer(&script, &marker, false);
        assert!(transfer.chunks.len() > 2);

        *filter_arc.lock().unwrap() = Some(SnippetOutputFilter::new(
            transfer.run_marker.clone(),
            transfer.fail_marker.clone(),
        ));

        writer.write_all(transfer.start_command.as_bytes()).unwrap();
        writer.flush().unwrap();

        let mut buf = String::new();
        async fn wait_marker(
            expected: &str,
            fail_marker: &str,
            buf: &mut String,
            rx: &mut tokio::sync::mpsc::UnboundedReceiver<String>,
        ) {
            loop {
                if let Some(idx) = buf.find(expected) {
                    buf.drain(..idx + expected.len());
                    return;
                }
                if buf.contains(fail_marker) {
                    panic!("remote shell failed staging: {buf}");
                }
                let chunk = rx.recv().await.expect("pty open");
                buf.push_str(&chunk);
            }
        }

        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            wait_marker(
                &transfer.ready_marker,
                &transfer.fail_marker,
                &mut buf,
                &mut raw_rx,
            )
            .await;
            for chunk in &transfer.chunks {
                writer.write_all(chunk.as_bytes()).unwrap();
                writer.flush().unwrap();
                wait_marker(
                    &transfer.ack_marker,
                    &transfer.fail_marker,
                    &mut buf,
                    &mut raw_rx,
                )
                .await;
            }
            writer.write_all(transfer.end_line.as_bytes()).unwrap();
            writer.flush().unwrap();
            wait_marker(
                &transfer.run_marker,
                &transfer.fail_marker,
                &mut buf,
                &mut raw_rx,
            )
            .await;
            while !buf.contains("DONE_MARKER_5") {
                let chunk = raw_rx.recv().await.expect("pty output");
                buf.push_str(&chunk);
            }
        })
        .await
        .expect("staged script transfer and execution");

        // Verify temp file cleaned up
        writer
            .write_all(b"ls /tmp/termifai_* 2>/dev/null | wc -l; echo CLEANUP_CHECK\r")
            .unwrap();
        writer.flush().unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while !buf.contains("CLEANUP_CHECK") {
                let chunk = raw_rx.recv().await.expect("pty cleanup check");
                buf.push_str(&chunk);
            }
        })
        .await
        .expect("cleanup check");

        let _ = child.kill();

        let visible: String = vis_rx.try_iter().collect();
        assert!(visible.contains(payload_line));
        assert!(visible.contains("DONE_MARKER_5"));
        assert!(!visible.contains(&transfer.ready_marker));
        assert!(!visible.contains(&transfer.ack_marker));
        assert!(!visible.contains(&transfer.run_marker));
        assert!(!visible.contains("base64"));
    }
}
