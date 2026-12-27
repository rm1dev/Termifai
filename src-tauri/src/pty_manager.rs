use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use tauri::{AppHandle, Emitter};

static COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Serialize)]
pub struct TabInfo {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Serialize)]
struct ConnectionStatusPayload {
    stage: String,
    status: String,
    message: String,
    log: Option<String>,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SessionOwner {
    Main,
    QuickTerminal,
}

#[derive(Clone)]
pub struct BastionTerminalContext {
    pub provider_kind: termifai_core::model::bastion::BastionProviderKind,
    pub provider_name: String,
    pub skip_remote_bootstrap: bool,
    pub app: AppHandle,
    pub otp_broker: Arc<crate::bastion::otp::OtpBroker>,
}

pub struct SessionMetadata {
    pub host_id: Option<String>,
    pub shell: termifai_core::homai_shell::TerminalShell,
    pub initial_directory: Option<String>,
}

struct SilentCdFilter {
    marker: String,
    clear_screen: bool,
    pending: String,
    started_at: std::time::Instant,
    finished: bool,
}

impl SilentCdFilter {
    const MAX_PENDING_BYTES: usize = 16_384;
    const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

    fn new(marker: String, clear_screen: bool) -> Self {
        Self {
            marker,
            clear_screen,
            pending: String::new(),
            started_at: std::time::Instant::now(),
            finished: false,
        }
    }

    fn finished(&self) -> bool {
        self.finished
    }

    fn feed(&mut self, data: &str) -> String {
        if self.finished {
            return data.to_string();
        }
        if self.started_at.elapsed() > Self::TIMEOUT {
            self.finished = true;
            let mut out = std::mem::take(&mut self.pending);
            out.push_str(data);
            return out;
        }
        self.pending.push_str(data);
        if let Some(idx) = self.pending.find(&self.marker) {
            let after_marker = &self.pending[idx + self.marker.len()..];
            if after_marker.is_empty() || after_marker == "\r" {
                return String::new();
            }
            let rest = after_marker
                .strip_prefix("\r\n")
                .or_else(|| after_marker.strip_prefix('\n'))
                .unwrap_or(after_marker);
            let prefix = if self.clear_screen {
                "\x1b[3J\x1b[2J\x1b[H"
            } else {
                "\r\x1b[2K"
            };
            self.finished = true;
            let out = format!("{prefix}{rest}");
            self.pending.clear();
            return out;
        }
        if self.pending.len() > Self::MAX_PENDING_BYTES {
            self.finished = true;
            return std::mem::take(&mut self.pending);
        }
        String::new()
    }
}

fn silent_cd_display_output(filter: &Mutex<Option<SilentCdFilter>>, data: &str) -> String {
    if let Ok(mut filter) = filter.lock() {
        if let Some(display) = filter.as_mut() {
            let visible = display.feed(data);
            if display.finished() {
                *filter = None;
            }
            return visible;
        }
    }
    data.to_string()
}

fn build_silent_cd_payload(
    shell: termifai_core::homai_shell::TerminalShell,
    path: &str,
    nonce: &str,
) -> Result<(String, String), String> {
    if path.is_empty() || path.len() > 4096 || path.contains(['\0', '\r', '\n']) {
        return Err("Invalid directory path".into());
    }
    let marker = format!("__TF_CD_{nonce}__");
    let cmd = match shell {
        termifai_core::homai_shell::TerminalShell::Posix => {
            let quoted = format!("'{}'", path.replace('\'', "'\\''"));
            format!(" cd {quoted} >/dev/null 2>&1; printf '%s%s\\n' '__TF_CD_' '{nonce}__'\r")
        }
        termifai_core::homai_shell::TerminalShell::Fish => {
            let quoted = format!("'{}'", path.replace('\\', "\\\\").replace('\'', "\\'"));
            format!(" cd {quoted} >/dev/null 2>&1; printf '%s%s\\n' '__TF_CD_' '{nonce}__'\r")
        }
        termifai_core::homai_shell::TerminalShell::PowerShell => {
            let quoted = format!("'{}'", path.replace('\'', "''"));
            format!(" Set-Location -LiteralPath {quoted} -ErrorAction SilentlyContinue; [Console]::WriteLine('__TF_CD_' + '{nonce}__')\r")
        }
        termifai_core::homai_shell::TerminalShell::Unsupported => {
            if cfg!(windows) {
                let escaped = path.replace('"', "");
                format!(" cd /d \"{escaped}\" >nul 2>&1 & echo __TF_CD_%__TF_EMPTY%{nonce}__\r")
            } else {
                let quoted = format!("'{}'", path.replace('\'', "'\\''"));
                format!(" cd {quoted} >/dev/null 2>&1; printf '%s%s\\n' '__TF_CD_' '{nonce}__'\r")
            }
        }
    };
    Ok((cmd, marker))
}

struct Session {
    homai_shell: termifai_core::homai_shell::TerminalShell,
    homai_state: Arc<crate::homai_dispatch::SessionState>,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    host_id: Option<String>,
    shell_pid: Option<u32>,
    input_revision: u64,
    initial_directory: Option<String>,
    action_display: Arc<Mutex<Option<termifai_core::homai_display::ActionDisplay>>>,
    snippet_display: Arc<Mutex<Option<crate::snippet_exec::SnippetOutputFilter>>>,
    silent_cd_display: Arc<Mutex<Option<SilentCdFilter>>>,
    terminal_buffer: Arc<Mutex<termifai_core::homai_terminal_buffer::TerminalBuffer>>,
    alive: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    owner: SessionOwner,
    output: tokio::sync::broadcast::Sender<Option<String>>,
}

fn action_display_output(
    filter: &Mutex<Option<termifai_core::homai_display::ActionDisplay>>,
    data: &str,
) -> String {
    if let Ok(mut filter) = filter.lock() {
        if let Some(display) = filter.as_mut() {
            let visible = display.feed(data);
            if display.finished() {
                *filter = None;
            }
            return visible;
        }
    }
    data.to_string()
}

fn snippet_display_output(
    filter: &Mutex<Option<crate::snippet_exec::SnippetOutputFilter>>,
    data: &str,
) -> String {
    if let Ok(mut filter) = filter.lock() {
        if let Some(display) = filter.as_mut() {
            let visible = display.feed(data);
            if display.finished() {
                *filter = None;
            }
            return visible;
        }
    }
    data.to_string()
}

fn parse_protocol_report_prefix(rest: &str) -> Option<usize> {
    if rest.starts_with("\x1b[I") || rest.starts_with("\x1b[O") {
        return Some(3);
    }
    if rest.starts_with("\x1b[0n") {
        return Some(4);
    }
    if let Some(after) = rest.strip_prefix("\x1b[") {
        if let Some(da_body) = after
            .strip_prefix('?')
            .or_else(|| after.strip_prefix('>'))
            .or_else(|| after.strip_prefix('='))
        {
            if let Some(c_pos) = da_body.find('c') {
                let params = &da_body[..c_pos];
                if !params.is_empty()
                    && params.len() <= 64
                    && params.bytes().all(|b| b.is_ascii_digit() || b == b';')
                    && params.bytes().any(|b| b.is_ascii_digit())
                {
                    return Some(3 + c_pos + 1);
                }
            }
        }
        let (q_len, body) = match after.strip_prefix('?') {
            Some(b) => (1usize, b),
            None => (0usize, after),
        };
        if let Some(r_pos) = body.find('R') {
            let params = &body[..r_pos];
            if let Some((row, column)) = params.split_once(';') {
                if [row, column].iter().all(|value| {
                    !value.is_empty()
                        && value.bytes().all(|byte| byte.is_ascii_digit())
                        && value.parse::<u16>().is_ok_and(|number| number > 0)
                }) {
                    return Some(2 + q_len + r_pos + 1);
                }
            }
        }
        return None;
    }
    if let Some(after) = rest.strip_prefix("\x1b]") {
        let payload = after
            .strip_prefix("10;rgb:")
            .or_else(|| after.strip_prefix("11;rgb:"))
            .or_else(|| after.strip_prefix("12;rgb:"))?;
        let len = payload
            .bytes()
            .take_while(|b| b.is_ascii_hexdigit() || *b == b'/')
            .count();
        if len == 0 || len > 64 || !payload[..len].bytes().any(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let tail = &payload[len..];
        let terminator_len = if tail.starts_with('\x07') {
            1
        } else if tail.starts_with("\x1b\\") {
            2
        } else {
            return None;
        };
        return Some(2 + 7 + len + terminator_len);
    }
    None
}

/// xterm answers cursor/device/color queries and reports focus through onData too.
/// Only messages consisting solely of known protocol replies are exempt from revoking consent.
fn is_terminal_protocol_report(data: &str) -> bool {
    if data.is_empty() {
        return false;
    }
    let mut offset = 0;
    while offset < data.len() {
        let Some(consumed) = parse_protocol_report_prefix(&data[offset..]) else {
            return false;
        };
        offset += consumed;
    }
    true
}

fn check_local_foreground(session: &Session) -> Result<(), String> {
    if session.host_id.is_some() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        let foreground = session.master.process_group_leader().map(|pid| pid as u32);
        if foreground.is_none() || foreground != session.shell_pid {
            return Err(
                "Local terminal has a foreground job; return to an empty shell prompt".into(),
            );
        }
    }
    Ok(())
}

pub struct PtyManager {
    sessions: Arc<Mutex<HashMap<String, Session>>>,
}

impl PtyManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_session(
        &self,
        app: &AppHandle,
        session_id: &str,
        cwd: &str,
        initial_command: Option<&str>,
        initial_password: Option<&str>,
        ready_marker: Option<&str>,
        host_id: Option<&str>,
        owner: SessionOwner,
        cols: u16,
        rows: u16,
        bastion_ctx: Option<BastionTerminalContext>,
    ) -> Result<TabInfo, String> {
        let pty_system = native_pty_system();

        let size = PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        };

        let pair = pty_system
            .openpty(size)
            .map_err(|e| format!("Failed to open PTY: {}", e))?;

        let mut cmd = build_shell_command(initial_command);
        let homai_shell = termifai_core::homai_shell::TerminalShell::from_executable(
            &cmd.get_argv()[0].to_string_lossy(),
            host_id.is_some(),
        );
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");

        let cwd_path = if !cwd.is_empty() {
            Some(cwd.to_string())
        } else {
            std::env::var("HOME")
                .ok()
                .or_else(|| std::env::var("USERPROFILE").ok())
        };
        if let Some(path) = cwd_path.as_ref() {
            cmd.cwd(path);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("Failed to spawn shell: {}", e))?;

        let session_id = session_id.to_string();
        let seq = COUNTER.fetch_add(1, Ordering::SeqCst) + 1;
        let label = format!("Terminal {}", seq);

        // Read thread: read PTY output and emit to frontend
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("Failed to clone reader: {}", e))?;

        let event_name = format!("term:{}:output", session_id);
        let exit_event = format!("term:{}:exited", session_id);
        let app_handle = app.clone();
        let password_for_prompt = initial_password
            .filter(|password| !password.is_empty())
            .map(|password| password.to_string());
        let ready_marker = ready_marker
            .filter(|marker| !marker.is_empty())
            .map(|marker| marker.to_string());
        let password_session_id = session_id.clone();
        let sessions_for_password = self.sessions.clone();
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("Failed to take writer: {}", e))?;
        let alive = Arc::new(AtomicBool::new(true));
        let alive_for_reader = alive.clone();
        let ready = Arc::new(AtomicBool::new(ready_marker.is_none()));
        let ready_for_reader = ready.clone();
        let (output, _) = tokio::sync::broadcast::channel(4096);
        let output_for_reader = output.clone();
        let action_display = Arc::new(Mutex::new(
            None::<termifai_core::homai_display::ActionDisplay>,
        ));
        let display_for_reader = action_display.clone();
        let snippet_display =
            Arc::new(Mutex::new(None::<crate::snippet_exec::SnippetOutputFilter>));
        let snippet_display_for_reader = snippet_display.clone();
        let silent_cd_display = Arc::new(Mutex::new(None::<SilentCdFilter>));
        let silent_cd_display_for_reader = silent_cd_display.clone();
        let mut initial_buffer =
            termifai_core::homai_terminal_buffer::TerminalBuffer::new(rows, cols);
        if let Some(secret) = password_for_prompt.as_deref() {
            initial_buffer.register_session_secret(secret);
        }
        let terminal_buffer = Arc::new(Mutex::new(initial_buffer));
        let buffer_for_reader = terminal_buffer.clone();
        let session = Session {
            homai_shell,
            homai_state: Default::default(),
            action_display,
            snippet_display,
            silent_cd_display,
            terminal_buffer,
            input_revision: 0,
            initial_directory: cwd_path,
            master: pair.master,
            writer,
            host_id: host_id.map(|s| s.to_string()),
            shell_pid: child.process_id(),
            alive,
            ready,
            owner,
            output,
        };

        self.sessions
            .lock()
            .unwrap()
            .insert(session_id.clone(), session);

        let mut connection_tracker = ConnectionTracker::new(app.clone(), ready_marker.as_deref());
        connection_tracker.start();

        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let event_name_clone = event_name.clone();
        let app_handle_clone = app.clone();
        thread::spawn(move || {
            let mut buffer = String::new();
            let mut last_flush = std::time::Instant::now();
            loop {
                match rx.recv_timeout(std::time::Duration::from_millis(10)) {
                    Ok(data) => {
                        buffer.push_str(&data);
                        if buffer.len() >= 8192
                            || last_flush.elapsed() >= std::time::Duration::from_millis(10)
                        {
                            if !buffer.is_empty() {
                                let _ = app_handle_clone.emit(&event_name_clone, &buffer);
                                buffer.clear();
                            }
                            last_flush = std::time::Instant::now();
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        if !buffer.is_empty() {
                            let _ = app_handle_clone.emit(&event_name_clone, &buffer);
                            buffer.clear();
                        }
                        last_flush = std::time::Instant::now();
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        if !buffer.is_empty() {
                            let _ = app_handle_clone.emit(&event_name_clone, &buffer);
                        }
                        break;
                    }
                }
            }
        });

        thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut recent_output = String::new();
            let mut password_sent = false;
            let otp_in_flight = Arc::new(AtomicBool::new(false));
            let otp_cancelled = Arc::new(AtomicBool::new(false));
            let auth_completed_for_otp = Arc::new(AtomicBool::new(false));
            let active_otp_challenge_id: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
            let otp_abort_reason: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
            let mut otp_detector = PtyOtpDetector::new();
            let skip_remote_bootstrap = bastion_ctx
                .as_ref()
                .is_some_and(|ctx| ctx.skip_remote_bootstrap);
            let mut ready = ready_marker.is_none();
            let mut pending_output = String::new();
            let mut leftover: Vec<u8> = Vec::new();
            let cancel_active_otp =
                |bctx_opt: &Option<BastionTerminalContext>,
                 active_id: &Arc<Mutex<Option<String>>>| {
                    let cid = active_id.lock().ok().and_then(|mut guard| guard.take());
                    if let (Some(bctx), Some(cid)) = (bctx_opt.as_ref(), cid) {
                        bctx.otp_broker.cancel_challenge(&bctx.app, &cid);
                    }
                };
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => {
                        cancel_active_otp(&bastion_ctx, &active_otp_challenge_id);
                        if !ready {
                            let abort_msg = otp_abort_reason.lock().ok().and_then(|mut g| g.take());
                            if let Some(msg) = abort_msg.as_deref() {
                                connection_tracker.fail("authenticating", msg);
                            } else {
                                connection_tracker.fail_current(
                                    "Connection failed before the SSH session became ready.",
                                );
                            }
                            let display_msg = abort_msg
                                .as_deref()
                                .unwrap_or("Connection failed before SSH session became ready.");
                            let _ = tx.send(format!("\r\n\x1b[31m{display_msg}\x1b[0m\r\n"));
                        }
                        alive_for_reader.store(false, Ordering::Release);
                        let _ = output_for_reader.send(None);
                        let _ = app_handle.emit(&exit_event, true);
                        break;
                    }
                    Ok(n) => {
                        leftover.extend_from_slice(&buf[..n]);
                        let data = match std::str::from_utf8(&leftover) {
                            Ok(s) => {
                                let s = s.to_string();
                                leftover.clear();
                                s
                            }
                            Err(e) => {
                                let valid_up_to = e.valid_up_to();
                                let s =
                                    String::from_utf8_lossy(&leftover[..valid_up_to]).to_string();
                                let rest = leftover[valid_up_to..].to_vec();
                                // A genuine truncated UTF-8 sequence is at most 3 trailing
                                // bytes; anything longer is malformed input, not a split
                                // multi-byte char, so don't hold onto it indefinitely.
                                leftover = if rest.len() <= 3 { rest } else { Vec::new() };
                                s
                            }
                        };
                        if !ready
                            && otp_abort_reason
                                .lock()
                                .ok()
                                .and_then(|g| g.clone())
                                .is_none()
                        {
                            connection_tracker.handle_output(&data, ready_marker.as_deref());
                        }
                        if !password_sent && !ready {
                            if let Some(password) = password_for_prompt.as_deref() {
                                push_bounded(&mut recent_output, &data.to_lowercase(), 2048);
                                if recent_output.contains("password:")
                                    && !recent_output.contains("one-time password:")
                                    && detect_ssh_otp_prompt(&data).is_none()
                                {
                                    if let Ok(mut sessions) = sessions_for_password.lock() {
                                        if let Some(session) =
                                            sessions.get_mut(&password_session_id)
                                        {
                                            let _ = session
                                                .writer
                                                .write_all(format!("{}\r", password).as_bytes());
                                            let _ = session.writer.flush();
                                            password_sent = true;
                                        }
                                    }
                                }
                            }
                        }
                        if !ready {
                            if let Some(ref bctx) = bastion_ctx {
                                match otp_detector.feed(
                                    &data,
                                    otp_in_flight.load(Ordering::Acquire),
                                    otp_cancelled.load(Ordering::Acquire),
                                ) {
                                    PtyOtpEvent::AuthCompleted => {
                                        auth_completed_for_otp.store(true, Ordering::Release);
                                        cancel_active_otp(&bastion_ctx, &active_otp_challenge_id);
                                    }
                                    PtyOtpEvent::Prompt(prompt_line) => {
                                        otp_in_flight.store(true, Ordering::Release);
                                        let challenge_id = format!(
                                            "pty-otp-{}-{}",
                                            password_session_id,
                                            otp_detector.attempts()
                                        );
                                        if let Ok(mut guard) = active_otp_challenge_id.lock() {
                                            *guard = Some(challenge_id.clone());
                                        }
                                        connection_tracker.advance(
                                            "authenticating",
                                            "Waiting for OTP verification...",
                                        );
                                        let sessions_otp = sessions_for_password.clone();
                                        let sid_otp = password_session_id.clone();
                                        let bctx_clone = bctx.clone();
                                        let in_flight = Arc::clone(&otp_in_flight);
                                        let cancelled_flag = Arc::clone(&otp_cancelled);
                                        let auth_done = Arc::clone(&auth_completed_for_otp);
                                        let active_id = Arc::clone(&active_otp_challenge_id);
                                        let abort_reason = Arc::clone(&otp_abort_reason);
                                        let cid_for_thread = challenge_id.clone();
                                        thread::spawn(move || {
                                            if auth_done.load(Ordering::Acquire) {
                                                if let Ok(mut guard) = active_id.lock() {
                                                    if guard.as_deref()
                                                        == Some(cid_for_thread.as_str())
                                                    {
                                                        *guard = None;
                                                    }
                                                }
                                                in_flight.store(false, Ordering::Release);
                                                return;
                                            }
                                            let challenge =
                                                termifai_core::bastion::InteractiveChallenge {
                                                    challenge_id,
                                                    provider_kind: bctx_clone.provider_kind,
                                                    provider_name: bctx_clone.provider_name.clone(),
                                                    title: format!(
                                                        "{} OTP Verification",
                                                        bctx_clone.provider_name
                                                    ),
                                                    prompt: prompt_line,
                                                    hint: None,
                                                    echo: false,
                                                    kind: termifai_core::bastion::InteractiveChallengeKind::Otp,
                                                    session_id: Some(sid_otp.clone()),
                                                };
                                            match bctx_clone.otp_broker.request_challenge(
                                                &bctx_clone.app,
                                                challenge,
                                                std::time::Duration::from_secs(120),
                                            ) {
                                                Ok(code) => {
                                                    if !auth_done.load(Ordering::Acquire) {
                                                        if let Ok(mut sessions) =
                                                            sessions_otp.lock()
                                                        {
                                                            if let Some(session) =
                                                                sessions.get_mut(&sid_otp)
                                                            {
                                                                if !auth_done
                                                                    .load(Ordering::Acquire)
                                                                    && !session
                                                                        .ready
                                                                        .load(Ordering::Acquire)
                                                                    && session
                                                                        .alive
                                                                        .load(Ordering::Acquire)
                                                                {
                                                                    let _ =
                                                                        session.writer.write_all(
                                                                            format!("{code}\r")
                                                                                .as_bytes(),
                                                                        );
                                                                    let _ = session.writer.flush();
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                Err(err) => {
                                                    if !auth_done.load(Ordering::Acquire) {
                                                        cancelled_flag
                                                            .store(true, Ordering::Release);
                                                        let reason = match err {
                                                            termifai_core::bastion::BastionError::OtpCancelled => {
                                                                "OTP verification cancelled.".to_string()
                                                            }
                                                            other => other.to_string(),
                                                        };
                                                        if let Ok(mut guard) = abort_reason.lock() {
                                                            *guard = Some(reason);
                                                        }
                                                        if let Ok(mut sessions) =
                                                            sessions_otp.lock()
                                                        {
                                                            if let Some(session) =
                                                                sessions.get_mut(&sid_otp)
                                                            {
                                                                if !auth_done
                                                                    .load(Ordering::Acquire)
                                                                    && !session
                                                                        .ready
                                                                        .load(Ordering::Acquire)
                                                                    && session
                                                                        .alive
                                                                        .load(Ordering::Acquire)
                                                                {
                                                                    let _ = session
                                                                        .writer
                                                                        .write_all(b"\x03");
                                                                    let _ = session.writer.flush();
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            if let Ok(mut guard) = active_id.lock() {
                                                if guard.as_deref() == Some(cid_for_thread.as_str())
                                                {
                                                    *guard = None;
                                                }
                                            }
                                            in_flight.store(false, Ordering::Release);
                                        });
                                    }
                                    PtyOtpEvent::None => {}
                                }
                            }
                        }
                        if ready {
                            let raw = data.clone();
                            let visible = action_display_output(&display_for_reader, &data);
                            let visible =
                                snippet_display_output(&snippet_display_for_reader, &visible);
                            let visible =
                                silent_cd_display_output(&silent_cd_display_for_reader, &visible);
                            if !visible.is_empty() {
                                if let Ok(mut buffer) = buffer_for_reader.lock() {
                                    buffer.feed(&visible);
                                }
                            }
                            // Finish presentation framing before waking the tool
                            // loop, which may immediately dispatch its next action.
                            let _ = output_for_reader.send(Some(raw));
                            if !visible.is_empty() {
                                let _ = tx.send(visible);
                            }
                        } else if let Some(marker) = ready_marker.as_deref() {
                            push_bounded(&mut pending_output, &data, 16_384);
                            let interactive_tail = if skip_remote_bootstrap {
                                find_entering_interactive_tail(&pending_output)
                            } else {
                                None
                            };
                            let has_otp_prompt = bastion_ctx.is_some()
                                && !otp_cancelled.load(Ordering::Acquire)
                                && (otp_in_flight.load(Ordering::Acquire)
                                    || detect_ssh_otp_prompt(&pending_output).is_some());
                            let allow_otp_fallback =
                                bastion_ctx.is_none() || otp_cancelled.load(Ordering::Acquire);

                            if let Some(marker_end) =
                                find_ready_marker_line(&pending_output, marker)
                            {
                                auth_completed_for_otp.store(true, Ordering::Release);
                                cancel_active_otp(&bastion_ctx, &active_otp_challenge_id);
                                ready = true;
                                ready_for_reader.store(true, Ordering::Release);
                                connection_tracker.complete();
                                let _ = tx.send("\x1b[2J\x1b[H".to_string());
                                let cleaned = pending_output[marker_end..]
                                    .trim_start_matches('\r')
                                    .trim_start_matches('\n')
                                    .to_string();
                                if !cleaned.is_empty() {
                                    if let Ok(mut buffer) = buffer_for_reader.lock() {
                                        buffer.feed(&cleaned);
                                    }
                                    let _ = tx.send(cleaned);
                                }
                                pending_output.clear();
                            } else if let Some(tail) = interactive_tail {
                                auth_completed_for_otp.store(true, Ordering::Release);
                                cancel_active_otp(&bastion_ctx, &active_otp_challenge_id);
                                ready = true;
                                ready_for_reader.store(true, Ordering::Release);
                                connection_tracker.complete();
                                let mut cleaned = strip_debug_logs(tail);
                                if !cleaned.is_empty() && tail.ends_with('\n') {
                                    cleaned.push_str("\r\n");
                                }
                                if !cleaned.is_empty() {
                                    if let Ok(mut buffer) = buffer_for_reader.lock() {
                                        buffer.feed(&cleaned);
                                    }
                                    let _ = tx.send(cleaned);
                                }
                                pending_output.clear();
                            } else if !has_otp_prompt
                                && is_password_change_or_interactive_prompt_ex(
                                    &pending_output,
                                    password_sent,
                                    password_for_prompt.is_none(),
                                    allow_otp_fallback,
                                )
                            {
                                ready = true;
                                ready_for_reader.store(true, Ordering::Release);
                                connection_tracker.complete();
                                let _ = tx.send(strip_debug_logs(&pending_output));
                                pending_output.clear();
                            } else if pending_output.len() > 8192 {
                                push_bounded(&mut pending_output, "", 8192);
                            }
                        }
                    }
                    Err(_) => {
                        cancel_active_otp(&bastion_ctx, &active_otp_challenge_id);
                        if !ready {
                            let abort_msg = otp_abort_reason.lock().ok().and_then(|mut g| g.take());
                            if let Some(msg) = abort_msg.as_deref() {
                                connection_tracker.fail("authenticating", msg);
                            } else {
                                connection_tracker.fail_current(
                                    "Connection failed before the SSH session became ready.",
                                );
                            }
                            let display_msg = abort_msg
                                .as_deref()
                                .unwrap_or("Connection failed before SSH session became ready.");
                            let _ = tx.send(format!("\r\n\x1b[31m{display_msg}\x1b[0m\r\n"));
                        }
                        alive_for_reader.store(false, Ordering::Release);
                        let _ = output_for_reader.send(None);
                        let _ = app_handle.emit(&exit_event, true);
                        break;
                    }
                }
            }
        });

        Ok(TabInfo {
            id: session_id,
            label,
        })
    }

    pub fn input_revision(&self, session_id: &str) -> Result<u64, String> {
        let sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        if !session.ready.load(Ordering::Acquire) {
            return Err("Terminal is still connecting; wait for the shell prompt".into());
        }
        session.homai_shell.description()?;
        Ok(session.input_revision)
    }

    pub fn reset_homai_uncertain(&self, session_id: &str) -> Result<u64, String> {
        let sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        if !session.ready.load(Ordering::Acquire) {
            return Err("Terminal is still connecting; wait for the shell prompt".into());
        }
        session.homai_shell.description()?;
        check_local_foreground(session)?;
        if let Ok(mut display) = session.action_display.lock() {
            if let Some(d) = display.as_mut() {
                d.cancel();
            }
            *display = None;
        }
        session
            .homai_state
            .uncertain
            .store(false, Ordering::Release);
        Ok(session.input_revision)
    }

    pub fn homai_shell(
        &self,
        session_id: &str,
    ) -> Result<termifai_core::homai_shell::TerminalShell, String> {
        let sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        Ok(session.homai_shell)
    }

    pub fn session_metadata(&self, session_id: &str) -> Result<SessionMetadata, String> {
        let sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        Ok(SessionMetadata {
            host_id: session.host_id.clone(),
            shell: session.homai_shell,
            initial_directory: session.initial_directory.clone(),
        })
    }

    pub fn homai_state(
        &self,
        session_id: &str,
    ) -> Result<Arc<crate::homai_dispatch::SessionState>, String> {
        let sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        Ok(session.homai_state.clone())
    }

    pub fn write_to_session(&self, session_id: &str, data: &str) -> Result<(), String> {
        self.write_checked(session_id, data, None, None, None)
    }

    pub fn silent_cd(
        &self,
        session_id: &str,
        path: &str,
        clear_screen: bool,
    ) -> Result<(), String> {
        let mut sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get_mut(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        if !session.ready.load(Ordering::Acquire) {
            return Err("Terminal is still connecting; wait for the shell prompt".into());
        }
        check_local_foreground(session)?;
        let nonce = crate::snippet_exec::short_id();
        let (payload, marker) = build_silent_cd_payload(session.homai_shell, path, &nonce)?;
        session.input_revision = session
            .input_revision
            .checked_add(1)
            .ok_or("Terminal input counter exhausted; reconnect")?;
        *session
            .silent_cd_display
            .lock()
            .map_err(|e| e.to_string())? = Some(SilentCdFilter::new(marker, clear_screen));
        session
            .writer
            .write_all(payload.as_bytes())
            .map_err(|e| format!("Write failed: {}", e))?;
        let _ = session.writer.flush();
        Ok(())
    }

    /// Compare and dispatch under the same session lock. Any user input since
    /// consent invalidates Homai's right to inject into that shell prompt.
    #[cfg(test)]
    pub fn write_homai_action(
        &self,
        session_id: &str,
        command: &str,
        token: &str,
        revision: u64,
        dispatched: &mut bool,
    ) -> Result<(), String> {
        let payload = self.homai_shell(session_id)?.payload(token, command)?;
        self.write_homai_action_start(session_id, command, token, &payload, revision, dispatched)
    }

    pub fn write_homai_action_start(
        &self,
        session_id: &str,
        command: &str,
        token: &str,
        payload: &str,
        revision: u64,
        dispatched: &mut bool,
    ) -> Result<(), String> {
        let display = termifai_core::homai_display::ActionDisplay::new(token, command)?;
        self.write_checked(
            session_id,
            payload,
            Some(revision),
            Some(dispatched),
            Some(display),
        )
    }

    pub fn write_homai_transfer_chunk(
        &self,
        session_id: &str,
        payload: &str,
        revision: u64,
    ) -> Result<(), String> {
        self.write_checked(session_id, payload, Some(revision), None, None)
    }

    pub fn dispatch_interactive_session(
        &self,
        session_id: &str,
        command: &str,
        revision: u64,
    ) -> Result<u64, String> {
        if command.trim().is_empty() || command.len() > 4096 || command.contains(['\0', '\n', '\r'])
        {
            return Err("Invalid interactive session command".into());
        }
        let mut sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get_mut(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        check_local_foreground(session)?;
        if session.input_revision != revision {
            return Err("Terminal input changed since Homai was enabled; return to an empty shell prompt and enable actions again".into());
        }
        session.input_revision = session
            .input_revision
            .checked_add(1)
            .ok_or("Terminal input counter exhausted; reconnect")?;
        let next_revision = session.input_revision;
        session
            .writer
            .write_all(format!("{command}\r").as_bytes())
            .map_err(|e| format!("Write failed: {}", e))?;
        Ok(next_revision)
    }

    /// Do not interrupt a user's subsequent input/program after Homai lost consent.
    pub fn interrupt_homai_action(&self, session_id: &str, revision: u64) -> Result<(), String> {
        self.write_checked(session_id, "\u{3}", Some(revision), None, None)
    }

    pub fn cancel_homai_display(&self, session_id: &str) {
        if let Ok(sessions) = self.sessions.lock() {
            if let Some(session) = sessions.get(session_id) {
                if let Ok(mut display) = session.action_display.lock() {
                    if let Some(display) = display.as_mut() {
                        display.cancel();
                    }
                }
            }
        }
    }

    pub fn set_snippet_display(
        &self,
        session_id: &str,
        filter: Option<crate::snippet_exec::SnippetOutputFilter>,
    ) -> Result<(), String> {
        let sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        *session.snippet_display.lock().map_err(|e| e.to_string())? = filter;
        Ok(())
    }

    fn write_checked(
        &self,
        session_id: &str,
        data: &str,
        revision: Option<u64>,
        dispatched: Option<&mut bool>,
        display: Option<termifai_core::homai_display::ActionDisplay>,
    ) -> Result<(), String> {
        let mut sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get_mut(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        if let Some(revision) = revision {
            if session.input_revision != revision {
                return Err("Terminal input changed since Homai was enabled; return to an empty shell prompt and enable actions again".into());
            }
        } else if !is_terminal_protocol_report(data) {
            session.input_revision = session
                .input_revision
                .checked_add(1)
                .ok_or("Terminal input counter exhausted; reconnect")?;
        }
        if !is_terminal_protocol_report(data) && data.contains('\u{3}') {
            if let Ok(mut filter) = session.silent_cd_display.lock() {
                *filter = None;
            }
        }
        if let Some(display) = display {
            *session.action_display.lock().map_err(|e| e.to_string())? = Some(display);
        }
        if let Some(dispatched) = dispatched {
            *dispatched = true;
        }
        session
            .writer
            .write_all(data.as_bytes())
            .map_err(|e| format!("Write failed: {}", e))
    }

    /// For a local terminal, reject commands when a child job owns the PTY.
    /// SSH remote foreground state cannot be inferred from the local SSH PID.
    pub fn ensure_local_shell_foreground(&self, session_id: &str) -> Result<(), String> {
        let sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        check_local_foreground(session)
    }

    /// Subscribe before sending an action. Lagged output is an explicit error:
    /// callers must not infer a complete result after dropping terminal data.
    pub fn subscribe_output(
        &self,
        session_id: &str,
    ) -> Result<tokio::sync::broadcast::Receiver<Option<String>>, String> {
        let sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        Ok(session.output.subscribe())
    }

    pub fn get_host_id(&self, session_id: &str) -> Result<Option<String>, String> {
        let sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get(session_id)
            .ok_or_else(|| format!("Session not found: {}", session_id))?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        Ok(session.host_id.clone())
    }

    pub fn terminal_buffer(
        &self,
        session_id: &str,
    ) -> Result<Arc<Mutex<termifai_core::homai_terminal_buffer::TerminalBuffer>>, String> {
        let sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions
            .get(session_id)
            .ok_or("Terminal session no longer exists")?;
        if !session.alive.load(Ordering::Acquire) {
            return Err("Terminal session has disconnected".into());
        }
        Ok(session.terminal_buffer.clone())
    }

    pub fn set_terminal_capture_suppressed(&self, session_id: &str, suppressed: bool) {
        let buffer = self
            .sessions
            .lock()
            .ok()
            .and_then(|sessions| sessions.get(session_id).map(|s| s.terminal_buffer.clone()));
        if let Some(buffer) = buffer {
            if let Ok(mut guard) = buffer.lock() {
                guard.set_suppressed(suppressed);
            }
        }
    }

    pub fn resize_session(&self, session_id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let buffer = {
            let sessions = self.sessions.lock().unwrap();
            let session = sessions
                .get(session_id)
                .ok_or_else(|| format!("Session not found: {}", session_id))?;
            session
                .master
                .resize(PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(|e| format!("Resize failed: {}", e))?;
            session.terminal_buffer.clone()
        };
        if let Ok(mut guard) = buffer.lock() {
            guard.resize(rows, cols);
        }
        Ok(())
    }

    pub fn close_session(&self, session_id: &str) -> Result<(), String> {
        self.sessions.lock().unwrap().remove(session_id);
        Ok(())
    }

    /// Drops sessions owned by the specified window while preserving independent sessions.
    pub fn kill_by_owner(&self, owner: SessionOwner) {
        self.sessions
            .lock()
            .unwrap()
            .retain(|_, session| session.owner != owner);
    }

    /// Drops every session for a full application shutdown.
    pub fn kill_all(&self) {
        self.sessions.lock().unwrap().clear();
    }
}

fn build_shell_command(initial_command: Option<&str>) -> CommandBuilder {
    #[cfg(target_os = "windows")]
    {
        // SSH command: parse the POSIX-quoted command line and invoke the executable
        // directly — bypasses PowerShell so Unix-style quoting is preserved intact.
        if let Some(command) = initial_command.filter(|c| !c.trim().is_empty()) {
            let args = parse_posix_command(command);
            if !args.is_empty() {
                let mut cmd = CommandBuilder::new(&args[0]);
                for arg in &args[1..] {
                    cmd.arg(arg);
                }
                return cmd;
            }
        }

        // Local terminal (no initial_command): prefer PowerShell, fall back to cmd.exe.
        // Force UTF-8 encoding so Arabic/Persian text isn't mangled by the default codepage.
        let pwsh = ["pwsh.exe", "powershell.exe"]
            .iter()
            .find(|&&name| which_exists(name))
            .map(|s| s.to_string());

        if let Some(ps) = pwsh {
            let mut cmd = CommandBuilder::new(&ps);
            cmd.arg("-NoExit");
            cmd.arg("-Command");
            // Set UTF-8 encoding, then remove PSReadLine so its partial BiDi rendering
            // (which misplaces the first RTL word) is replaced by the simple Console
            // readline that renders characters exactly in typed order — matching
            // the LTR pass-through behaviour of Unix PTY on macOS/Linux.
            cmd.arg("$OutputEncoding = [Console]::InputEncoding = [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); Remove-Module PSReadLine -ErrorAction SilentlyContinue");
            cmd
        } else {
            let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".to_string());
            let mut cmd = CommandBuilder::new(&comspec);
            cmd.arg("/K");
            cmd.arg("chcp 65001 > nul");
            cmd
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
        let mut cmd = CommandBuilder::new(&shell);
        if let Some(command) = initial_command.filter(|c| !c.trim().is_empty()) {
            cmd.arg("-lc");
            cmd.arg(command);
        } else {
            cmd.arg("-l");
        }
        cmd
    }
}

/// Parse a POSIX-style shell command line into individual arguments.
/// Handles single-quoted strings, double-quoted strings, and backslash escapes —
/// including the `'\''` pattern used by shellQuote to embed single quotes.
#[cfg(target_os = "windows")]
fn parse_posix_command(cmd: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_arg = false;
    let mut chars = cmd.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => {
                if in_arg {
                    args.push(std::mem::take(&mut current));
                    in_arg = false;
                }
            }
            '\'' => {
                in_arg = true;
                // Read until closing single quote (no escaping inside SQ)
                for ch in chars.by_ref() {
                    if ch == '\'' {
                        break;
                    }
                    current.push(ch);
                }
            }
            '"' => {
                in_arg = true;
                // Double-quoted: only \\ \" \$ \` \<newline> are special
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(ch @ ('"' | '\\' | '$' | '`' | '\n')) => current.push(ch),
                            Some(ch) => {
                                current.push('\\');
                                current.push(ch);
                            }
                            None => break,
                        },
                        Some(ch) => current.push(ch),
                        None => break,
                    }
                }
            }
            '\\' => {
                in_arg = true;
                if let Some(ch) = chars.next() {
                    current.push(ch);
                }
            }
            _ => {
                in_arg = true;
                current.push(c);
            }
        }
    }

    if in_arg {
        args.push(current);
    }

    args
}

#[cfg(target_os = "windows")]
fn which_exists(name: &str) -> bool {
    std::process::Command::new("where")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

struct ConnectionTracker {
    app: AppHandle,
    event_name: Option<String>,
    stage: &'static str,
    failed: bool,
}

impl ConnectionTracker {
    fn new(app: AppHandle, ready_marker: Option<&str>) -> Self {
        Self {
            app,
            event_name: ready_marker.map(|marker| format!("term:{}:connection-status", marker)),
            stage: "connecting",
            failed: false,
        }
    }

    fn start(&self) {
        self.emit(
            "connecting",
            "active",
            "Opening TCP connection to SSH server...",
            None,
        );
    }

    fn handle_output(&mut self, data: &str, ready_marker: Option<&str>) {
        if self.event_name.is_none() || self.failed {
            return;
        }

        for line in data.split(['\r', '\n']) {
            if let Some(log) = sanitize_connection_log(line, ready_marker) {
                self.emit(self.stage, "active", self.message_for_stage(), Some(log));
            }
        }

        let lower = data.to_lowercase();
        match classify_connection_output(&lower, self.stage) {
            Some(ConnectionOutputUpdate::Fail { stage, message }) => self.fail(stage, message),
            Some(ConnectionOutputUpdate::Advance { stage, message }) => {
                self.advance(stage, message)
            }
            None => {}
        }
    }

    fn complete(&mut self) {
        self.failed = false;
        self.stage = "shell";
        self.emit("shell", "done", "Connected. Opening terminal...", None);
    }

    fn fail_current(&mut self, message: &str) {
        if self.failed {
            return;
        }
        self.fail(self.stage, message);
    }

    fn advance(&mut self, stage: &'static str, message: &str) {
        if self.failed || stage_order(stage) < stage_order(self.stage) {
            return;
        }

        self.stage = stage;
        self.emit(stage, "active", message, None);
    }

    fn fail(&mut self, stage: &'static str, message: &str) {
        self.failed = true;
        self.stage = stage;
        self.emit(stage, "failed", message, None);
    }

    fn emit(&self, stage: &str, status: &str, message: &str, log: Option<String>) {
        if let Some(event_name) = self.event_name.as_deref() {
            let _ = self.app.emit(
                event_name,
                ConnectionStatusPayload {
                    stage: stage.to_string(),
                    status: status.to_string(),
                    message: message.to_string(),
                    log,
                },
            );
        }
    }

    fn message_for_stage(&self) -> &'static str {
        match self.stage {
            "connecting" => "Opening TCP connection to SSH server...",
            "handshaking" => "Handshaking with SSH server...",
            "authenticating" => "Authenticating with SSH server...",
            "shell" => "Opening remote shell...",
            _ => "Connecting...",
        }
    }
}

fn stage_order(stage: &str) -> u8 {
    match stage {
        "connecting" => 0,
        "handshaking" => 1,
        "authenticating" => 2,
        "shell" => 3,
        _ => 0,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ConnectionOutputUpdate {
    Fail {
        stage: &'static str,
        message: &'static str,
    },
    Advance {
        stage: &'static str,
        message: &'static str,
    },
}

fn has_fatal_permission_denied(lower: &str) -> bool {
    lower.split(['\r', '\n']).any(|line| {
        line.contains("permission denied") && !line.contains("permission denied, please try again")
    })
}

fn classify_connection_output(
    lower: &str,
    current_stage: &'static str,
) -> Option<ConnectionOutputUpdate> {
    if lower.contains("could not resolve hostname")
        || lower.contains("name or service not known")
        || lower.contains("nodename nor servname provided")
    {
        Some(ConnectionOutputUpdate::Fail {
            stage: "connecting",
            message: "Hostname could not be resolved.",
        })
    } else if lower.contains("connection refused") {
        Some(ConnectionOutputUpdate::Fail {
            stage: "connecting",
            message: "SSH connection was refused by the server.",
        })
    } else if lower.split(['\r', '\n']).any(|line| {
        line.trim().starts_with("connection to ") && line.trim().ends_with(" timed out")
    }) {
        Some(ConnectionOutputUpdate::Fail {
            stage: current_stage,
            message: if current_stage == "handshaking" {
                "SSH handshake timed out before authentication."
            } else {
                "SSH connection timed out."
            },
        })
    } else if lower.contains("operation timed out")
        || lower.contains("connection timed out")
        || lower.contains("no route to host")
        || lower.contains("network is unreachable")
    {
        Some(ConnectionOutputUpdate::Fail {
            stage: "connecting",
            message: "SSH connection timed out.",
        })
    } else if lower.contains("are you sure you want to continue connecting") {
        // Host key not yet in known_hosts — accept-new flag should handle this automatically,
        // but if it doesn't (older SSH), surface it as a handshake failure
        Some(ConnectionOutputUpdate::Fail {
            stage: "handshaking",
            message: "Host key not verified. Check SSH client version.",
        })
    } else if lower.contains("remote host identification has changed")
        || (lower.contains("host key for") && lower.contains("has changed"))
        || (lower.contains("host key verification failed") && lower.contains("offending"))
    {
        Some(ConnectionOutputUpdate::Fail {
            stage: "handshaking",
            message: "Host key verification failed: Remote host key has changed.",
        })
    } else if lower.contains("host key verification failed")
        || lower.contains("no matching host key type")
        || lower.contains("no matching key exchange method")
        || lower.contains("kex_exchange_identification")
    {
        Some(ConnectionOutputUpdate::Fail {
            stage: "handshaking",
            message: "SSH handshake failed.",
        })
    } else if has_fatal_permission_denied(lower)
        || lower.contains("too many authentication failures")
        || lower.contains("authentication failed")
    {
        Some(ConnectionOutputUpdate::Fail {
            stage: "authenticating",
            message: "SSH authentication failed.",
        })
    } else if lower.contains("connection closed")
        || lower.contains("connection reset")
        || lower.contains("broken pipe")
    {
        Some(ConnectionOutputUpdate::Fail {
            stage: current_stage,
            message: "SSH connection closed before the shell opened.",
        })
    } else if lower.contains("authenticated to")
        || lower.contains("authentication succeeded")
        || lower.contains("debug1: entering interactive session")
    {
        Some(ConnectionOutputUpdate::Advance {
            stage: "shell",
            message: "Opening remote shell...",
        })
    } else if lower.contains("authentications that can continue")
        || lower.contains("next authentication method")
        || lower.contains("password:")
    {
        Some(ConnectionOutputUpdate::Advance {
            stage: "authenticating",
            message: "Authenticating with SSH server...",
        })
    } else if lower.contains("connection established")
        || lower.contains("authenticating to")
        || lower.contains("remote protocol version")
        || lower.contains("local version string")
        || lower.contains("ssh2_msg_kexinit")
        || lower.contains("expecting ssh2_msg")
        || lower.contains("server host key")
        || lower.contains("kex:")
    {
        Some(ConnectionOutputUpdate::Advance {
            stage: "handshaking",
            message: "Handshaking with SSH server...",
        })
    } else if lower.contains("connecting to ") {
        Some(ConnectionOutputUpdate::Advance {
            stage: "connecting",
            message: "Opening TCP connection to SSH server...",
        })
    } else {
        None
    }
}

fn sanitize_connection_log(line: &str, ready_marker: Option<&str>) -> Option<String> {
    let mut cleaned = line.replace('\u{1b}', "");
    if let Some(marker) = ready_marker {
        cleaned = cleaned.replace(marker, "");
    }
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn find_ready_marker_line(output: &str, marker: &str) -> Option<usize> {
    let mut search_from = 0;
    while let Some(relative_start) = output[search_from..].find(marker) {
        let marker_start = search_from + relative_start;
        let before = &output[..marker_start];
        let line_start = before
            .rfind(['\r', '\n'])
            .map(|index| index + 1)
            .unwrap_or(0);
        let marker_end = marker_start + marker.len();
        let after = &output[marker_end..];
        let line_end = after
            .find(['\r', '\n'])
            .map(|index| marker_end + index)
            .unwrap_or(output.len());

        if output[line_start..marker_start].trim().is_empty()
            && output[marker_end..line_end].trim().is_empty()
        {
            return Some(line_end);
        }

        search_from = marker_end;
    }

    None
}

fn push_bounded(buf: &mut String, data: &str, max_len: usize) {
    buf.push_str(data);
    if buf.len() > max_len {
        let mut keep_from = buf.len().saturating_sub(max_len);
        while keep_from < buf.len() && !buf.is_char_boundary(keep_from) {
            keep_from += 1;
        }
        *buf = buf[keep_from..].to_string();
    }
}

pub(crate) fn detect_ssh_auth_completed(text: &str) -> bool {
    let lower = strip_ansi_escapes(text).to_ascii_lowercase();
    lower.contains("debug1: authentication succeeded")
        || lower.contains("authenticated to ")
        || lower.contains("debug1: entering interactive session")
}

pub(crate) fn find_entering_interactive_tail(pending: &str) -> Option<&str> {
    let lower = pending.to_ascii_lowercase();
    let start = lower.find("debug1: entering interactive session")?;
    let after = pending.get(start..)?;
    match after.find('\n') {
        Some(nl) => Some(&after[nl + 1..]),
        None => Some(""),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PtyOtpEvent {
    None,
    AuthCompleted,
    Prompt(String),
}

pub(crate) struct PtyOtpDetector {
    recent_for_otp: String,
    auth_tail: String,
    auth_completed: bool,
    attempts: u8,
}

impl PtyOtpDetector {
    pub(crate) fn new() -> Self {
        Self {
            recent_for_otp: String::new(),
            auth_tail: String::new(),
            auth_completed: false,
            attempts: 0,
        }
    }

    pub(crate) fn attempts(&self) -> u8 {
        self.attempts
    }

    pub(crate) fn feed(&mut self, chunk: &str, in_flight: bool, cancelled: bool) -> PtyOtpEvent {
        push_bounded(&mut self.auth_tail, chunk, 1024);
        if !self.auth_completed && detect_ssh_auth_completed(&self.auth_tail) {
            self.auth_completed = true;
            self.recent_for_otp.clear();
            return PtyOtpEvent::AuthCompleted;
        }
        if self.auth_completed || cancelled || self.attempts >= 3 {
            self.recent_for_otp.clear();
            return PtyOtpEvent::None;
        }
        if in_flight {
            // Drop any trailing sub-prompts or echoed bytes belonging to the
            // currently-active challenge (for instance "[MFA auth]: " followed
            // by "\r\nOPT> ") so they cannot fire a second modal after submit.
            self.recent_for_otp.clear();
            return PtyOtpEvent::None;
        }

        push_bounded(&mut self.recent_for_otp, chunk, 1024);
        if let Some(prompt) = detect_ssh_otp_prompt(&self.recent_for_otp) {
            self.attempts += 1;
            self.recent_for_otp.clear();
            return PtyOtpEvent::Prompt(prompt);
        }
        PtyOtpEvent::None
    }
}

pub(crate) fn detect_ssh_otp_prompt(text: &str) -> Option<String> {
    let stripped = strip_ansi_escapes(text);
    let (preceding, current_line) = match stripped.rfind(['\r', '\n']) {
        Some(idx) => (&stripped[..idx], &stripped[idx + 1..]),
        None => ("", stripped.as_str()),
    };
    let candidate = current_line.trim();
    if candidate.is_empty() {
        return None;
    }
    let lower = candidate.to_ascii_lowercase();
    if lower.starts_with("debug1:") || lower.starts_with("debug2:") || lower.starts_with("debug3:")
    {
        return None;
    }
    if !(candidate.ends_with(':')
        || candidate.ends_with('>')
        || candidate.ends_with('：')
        || candidate.ends_with('?'))
    {
        return None;
    }
    let otp_markers = [
        "[mfa",
        "mfa auth",
        "opt>",
        "otp>",
        "otp:",
        "otp：",
        "otp code",
        "mfa code",
        "one-time password",
        "passcode",
        "verification code",
        "google authenticator",
        "two-factor",
        "2fa",
    ];
    if otp_markers.iter().any(|m| lower.contains(m)) {
        return Some(candidate.to_string());
    }
    if candidate == ">" || candidate == ":" || candidate == "：" {
        if let Some(prev_line) = preceding
            .split(['\r', '\n'])
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty())
        {
            let prev_lower = prev_line.to_ascii_lowercase();
            if !prev_lower.starts_with("debug1:")
                && !prev_lower.starts_with("debug2:")
                && !prev_lower.starts_with("debug3:")
                && otp_markers.iter().any(|m| prev_lower.contains(m))
            {
                return Some(prev_line.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
fn is_password_change_or_interactive_prompt(
    pending: &str,
    password_sent: bool,
    password_for_prompt_is_none: bool,
) -> bool {
    is_password_change_or_interactive_prompt_ex(
        pending,
        password_sent,
        password_for_prompt_is_none,
        true,
    )
}

fn is_password_change_or_interactive_prompt_ex(
    pending: &str,
    password_sent: bool,
    password_for_prompt_is_none: bool,
    allow_otp_fallback: bool,
) -> bool {
    let lower = pending.to_lowercase();
    let cleaned = strip_ansi_escapes(&lower);

    let password_change_keywords = [
        "changing password for",
        "password has expired",
        "password expired",
        "must change password",
        "must change your password",
        "current password",
        "current unix password",
        "(current) unix password",
        "(current) password",
        "enter current password",
        "enter existing password",
        "new password",
        "retype new password",
        "confirm new password",
        "enter new password",
        "enter new unix password",
    ];

    for kw in &password_change_keywords {
        if cleaned.contains(kw) {
            return true;
        }
    }

    if allow_otp_fallback {
        let otp_prompts = [
            "passcode:",
            "verification code:",
            "otp:",
            "two-factor",
            "2fa",
        ];
        for prompt in &otp_prompts {
            if cleaned.contains(prompt) {
                return true;
            }
        }
    }

    // If no password was provided in vault, open terminal on initial password prompt so user can type it
    if password_for_prompt_is_none && cleaned.contains("password:") {
        return true;
    }

    // If stored password was auto-injected, open terminal ONLY if a SECOND password prompt appears (auth failure retry)
    if password_sent && cleaned.contains("password:") {
        // Count how many times 'password:' appears to distinguish the initial prompt (1) from retry prompt (2)
        let count = cleaned.matches("password:").count();
        if count > 1 {
            return true;
        }
    }

    false
}

fn strip_debug_logs(output: &str) -> String {
    output
        .lines()
        .filter(|line| {
            let bare = strip_ansi_escapes(line.trim_start());
            !bare.starts_with("debug1: ")
                && !bare.starts_with("debug2: ")
                && !bare.starts_with("debug3: ")
        })
        .collect::<Vec<_>>()
        .join("\r\n")
}

fn strip_ansi_escapes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if let Some(&next) = chars.peek() {
                if next == '[' || next == ']' {
                    chars.next(); // Consume '[' or ']'
                    while let Some(&inner) = chars.peek() {
                        chars.next();
                        if inner.is_ascii_alphabetic() || inner == '\x07' || inner == '\x1b' {
                            break;
                        }
                    }
                    continue;
                }
            }
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    const SSH_PROBE_COMMAND: &str = "printf '%s\\n' \"$HOMAI_SSH_SIDE\"; pwd; uname -s; exit 9";

    use super::*;

    #[test]
    fn only_exact_protocol_reports_are_exempt_from_input_revision() {
        for data in [
            "\x1b[1;1R",
            "\x1b[24;160R",
            "\x1b[?1;1R",
            "\x1b[I",
            "\x1b[O",
            "\x1b[0n",
            "\x1b[?62;1;2;6;7;8c",
            "\x1b[>1;10;0c",
            "\x1b]10;rgb:ffff/ffff/ffff\x07",
            "\x1b]11;rgb:1e1e/1e1e/1e1e\x1b\\",
            "\x1b[I\x1b[24;80R\x1b[0n\x1b[?62;1c\x1b]11;rgb:0000/0000/0000\x07",
        ] {
            assert!(is_terminal_protocol_report(data), "{data:?}");
        }
        for data in [
            "",
            "\x1b[6n",
            "\x1b[0;1R",
            "\x1b[1;999999R",
            "\x1b[1;1R\n",
            "command\x1b[1;1R",
            "\x1b[Icommand",
            "\x1b[O\n",
            "\x1b[A",
            "\x1b[1;1Rcommand",
            "\x1b[1;2;3R",
            "\x1b[?c",
            "\x1b[?;c",
            "\x1b]11;rgb:\x07",
            "\x1b]11;rgb:1234;rm\x07",
            "\x1b]11;rgb:1234/5678\x07ls\r",
        ] {
            assert!(!is_terminal_protocol_report(data), "{data:?}");
        }
    }

    #[test]
    fn detects_password_change_prompts() {
        assert!(is_password_change_or_interactive_prompt(
            "WARNING: Your password has expired.\nChanging password for user603.\n(current) UNIX password:",
            true,
            false
        ));
        assert!(is_password_change_or_interactive_prompt(
            "\x1b[31mNew password:\x1b[0m",
            false,
            false
        ));
        assert!(is_password_change_or_interactive_prompt(
            "Enter current password:",
            false,
            false
        ));
    }

    #[test]
    fn detects_secondary_password_prompt_after_sent() {
        // Single password prompt when password_sent is true should NOT trigger ready (keeps debug logs hidden)
        assert!(!is_password_change_or_interactive_prompt(
            "debug1: Next authentication method: password\nreza@192.168.2.22's password: ",
            true,
            false
        ));
        // Double password prompt (auth retry) when password_sent is true SHOULD trigger ready
        assert!(is_password_change_or_interactive_prompt(
            "reza@192.168.2.22's password: \nPermission denied, please try again.\nreza@192.168.2.22's password: ",
            true,
            false
        ));
        // Single password prompt when password_for_prompt is none SHOULD trigger ready (for manual password entry)
        assert!(is_password_change_or_interactive_prompt(
            "reza@192.168.2.22's password: ",
            false,
            true
        ));
    }

    #[test]
    fn connection_tracker_recognizes_openssh_handshake_timeout() {
        assert!(matches!(
            classify_connection_output("debug1: authenticating to gateway:2222", "handshaking"),
            Some(ConnectionOutputUpdate::Advance {
                stage: "handshaking",
                ..
            })
        ));
        assert_eq!(
            classify_connection_output(
                "connection to 192.0.2.1 port 2222 timed out\r\n",
                "handshaking"
            ),
            Some(ConnectionOutputUpdate::Fail {
                stage: "handshaking",
                message: "SSH handshake timed out before authentication.",
            })
        );
    }

    #[test]
    fn connection_tracker_ignores_retryable_permission_denied_but_fails_final_auth_error() {
        assert_eq!(
            classify_connection_output(
                "permission denied, please try again.\r\ndebug1: next authentication method: keyboard-interactive",
                "authenticating",
            ),
            Some(ConnectionOutputUpdate::Advance {
                stage: "authenticating",
                message: "Authenticating with SSH server...",
            })
        );
        assert_eq!(
            classify_connection_output("permission denied, please try again.", "authenticating"),
            None
        );
        assert_eq!(
            classify_connection_output(
                "permission denied (publickey,keyboard-interactive).",
                "authenticating",
            ),
            Some(ConnectionOutputUpdate::Fail {
                stage: "authenticating",
                message: "SSH authentication failed.",
            })
        );
        assert_eq!(
            classify_connection_output(
                "permission denied, please try again.\r\npermission denied (publickey,keyboard-interactive).",
                "authenticating",
            ),
            Some(ConnectionOutputUpdate::Fail {
                stage: "authenticating",
                message: "SSH authentication failed.",
            })
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn homai_captures_real_pty_output_and_exit_code() {
        exercise_posix_pty("printf 'Homai result'; exit 7", "Homai result", 7, false).await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn homai_long_file_write_survives_canonical_and_interactive_pty_input() {
        let root = std::env::temp_dir().join(format!("homai-long-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("همای 'literal' $value.txt");
        let content = "همای '$HOME' $(literal) \\path\r\n".repeat(300);
        let write = termifai_core::homai_shell::TerminalShell::Posix
            .file_write(path.to_str().unwrap(), &content)
            .unwrap();
        assert!(write.len() > 8192);
        let action = format!("{write}; printf 'Long file ready'; #");
        let action = format!("{action}{}", "x".repeat(32_768 - action.len()));
        assert_eq!(action.len(), 32_768);
        for canonical in [true, false] {
            exercise_posix_pty(&action, "Long file ready", 0, canonical).await;
            assert_eq!(std::fs::read(&path).unwrap(), content.as_bytes());
        }
        let actual = std::fs::read(path);
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(actual.unwrap(), content.as_bytes());
    }

    #[cfg(unix)]
    async fn exercise_posix_pty(command: &str, expected: &str, status: i32, canonical: bool) {
        exercise_shell_pty(
            command,
            expected,
            status,
            canonical,
            termifai_core::homai_shell::TerminalShell::Posix,
            false,
        )
        .await;
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "Requires official Fish and HOMAI_TEST_FISH; no model request"]
    async fn homai_stages_long_commands_on_real_fish_pty() {
        let command = format!("printf 'Fish staged result'; exit 7; #{}", "x".repeat(8192));
        exercise_shell_pty(
            &command,
            "Fish staged result",
            7,
            false,
            termifai_core::homai_shell::TerminalShell::Fish,
            false,
        )
        .await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn homai_input_change_before_transfer_commit_prevents_file_write() {
        let root = std::env::temp_dir().join(format!("homai-revoked-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let file = root.join("must-not-exist");
        let command = termifai_core::homai_shell::TerminalShell::Posix
            .file_write(file.to_str().unwrap(), "must not execute")
            .unwrap();
        exercise_shell_pty(
            &command,
            "",
            0,
            false,
            termifai_core::homai_shell::TerminalShell::Posix,
            true,
        )
        .await;
        let executed = file.exists();
        std::fs::remove_dir_all(root).unwrap();
        assert!(
            !executed,
            "Changed user input must prevent the final DONE record"
        );
    }

    #[cfg(unix)]
    async fn exercise_shell_pty(
        command: &str,
        expected: &str,
        status: i32,
        canonical: bool,
        homai_shell: termifai_core::homai_shell::TerminalShell,
        revoke_before_commit: bool,
    ) {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 24,
                cols: 120,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let mut shell_command = if homai_shell == termifai_core::homai_shell::TerminalShell::Fish {
            let mut builder =
                CommandBuilder::new(std::env::var_os("HOMAI_TEST_FISH").expect("Fish executable"));
            builder.args([
                "--no-config",
                "--init-command",
                "function fish_prompt; printf 'HOMAI_PROMPT> '; end",
            ]);
            builder
        } else {
            CommandBuilder::new("sh")
        };
        shell_command.env("PS1", "HOMAI_PROMPT> ");
        shell_command.env("ENV", "/dev/null");
        if canonical {
            shell_command.arg("/dev/stdin");
        }
        let mut shell = pair.slave.spawn_command(shell_command).unwrap();
        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer = pair.master.take_writer().unwrap();
        let (output, _) = tokio::sync::broadcast::channel(64);
        let read_output = output.clone();
        let mgr = PtyManager::new();
        mgr.sessions.lock().unwrap().insert(
            "homai-capture".into(),
            Session {
                homai_shell,
                homai_state: Default::default(),
                input_revision: 0,
                initial_directory: None,
                action_display: Default::default(),
                snippet_display: Default::default(),
                silent_cd_display: Default::default(),
                terminal_buffer: Arc::new(Mutex::new(
                    termifai_core::homai_terminal_buffer::TerminalBuffer::new(24, 80),
                )),
                master: pair.master,
                writer,
                host_id: None,
                shell_pid: shell.process_id(),
                alive: Arc::new(AtomicBool::new(true)),
                ready: Arc::new(AtomicBool::new(true)),
                owner: SessionOwner::Main,
                output,
            },
        );
        let display = mgr
            .sessions
            .lock()
            .unwrap()
            .get("homai-capture")
            .unwrap()
            .action_display
            .clone();
        let (visible_tx, visible_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            while let Ok(count) = reader.read(&mut buffer) {
                if count == 0 {
                    break;
                }
                let raw = String::from_utf8_lossy(&buffer[..count]).to_string();
                let _ = visible_tx.send(action_display_output(&display, &raw));
                let _ = read_output.send(Some(raw));
            }
        });
        let mut receiver = mgr.subscribe_output("homai-capture").unwrap();
        let session_state = mgr.homai_state("homai-capture").unwrap();
        let same_session = mgr.homai_state("homai-capture").unwrap();
        let execution = session_state.execution.try_lock().unwrap();
        assert!(
            same_session.execution.try_lock().is_err(),
            "One terminal must share its execution gate"
        );
        drop(execution);
        mgr.write_to_session("homai-capture", "printf '%s%s' HOMAI_ FIXTURE_READY\r")
            .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            let mut ready = String::new();
            loop {
                if let Some(text) = receiver.recv().await.unwrap() {
                    ready.push_str(&text);
                    if let Some(start) = ready.find("HOMAI_FIXTURE_READY") {
                        if canonical || ready[start..].contains("HOMAI_PROMPT> ") {
                            break;
                        }
                    }
                }
            }
        })
        .await
        .expect("Shell fixture initialized");
        #[cfg(target_os = "macos")]
        if !canonical {
            tokio::time::timeout(std::time::Duration::from_secs(3), async {
                loop {
                    let raw = mgr
                        .sessions
                        .lock()
                        .unwrap()
                        .get("homai-capture")
                        .unwrap()
                        .master
                        .get_termios()
                        .unwrap()
                        .local_flags
                        .bits()
                        & libc::ICANON
                        == 0;
                    if raw {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
            })
            .await
            .expect("Interactive shell input initialized");
        }
        if canonical {
            let sessions = mgr.sessions.lock().unwrap();
            let settings = sessions
                .get("homai-capture")
                .unwrap()
                .master
                .get_termios()
                .unwrap();
            assert_ne!(
                settings.local_flags.bits() & libc::ICANON,
                0,
                "Long-input fixture must exercise canonical mode"
            );
        }
        let token = "1234567890abcdef1234567890abcdef";
        let original_revision = mgr.input_revision("homai-capture").unwrap();
        mgr.write_to_session("homai-capture", "\x1b[I").unwrap();
        mgr.write_to_session("homai-capture", "\x1b[O").unwrap();
        assert_eq!(
            mgr.input_revision("homai-capture").unwrap(),
            original_revision,
            "Focus reports must not revoke Homai consent"
        );
        mgr.write_to_session("homai-capture", "printf ").unwrap();
        let mut dispatched = false;
        assert!(mgr
            .write_homai_action(
                "homai-capture",
                "printf 'Homai result'; exit 7",
                token,
                original_revision,
                &mut dispatched
            )
            .is_err());
        assert!(
            !dispatched,
            "Stale consent must fail before writing or scheduling an interrupt"
        );
        // Clear the user's partial line explicitly, then authorize a new action.
        mgr.write_to_session("homai-capture", "\u{15}").unwrap();
        let revision = mgr.input_revision("homai-capture").unwrap();
        let transfer = mgr
            .homai_shell("homai-capture")
            .unwrap()
            .transfer(token, command)
            .unwrap();
        let mut initial = true;
        let finish_write = match &transfer {
            termifai_core::homai_shell::TerminalTransfer::Staged { chunks, .. } => chunks.len() + 2,
            _ => 1,
        };
        let mut writes = 0;
        let writer = |payload: String| {
            writes += 1;
            let revoke = revoke_before_commit && writes == finish_write;
            let first = std::mem::replace(&mut initial, false);
            let write_manager = PtyManager {
                sessions: mgr.sessions.clone(),
            };
            let command = command.to_string();
            async move {
                tokio::task::spawn_blocking(move || {
                    if revoke {
                        write_manager.write_to_session("homai-capture", "user typed")?;
                    }
                    if first {
                        let mut sent = false;
                        write_manager.write_homai_action_start(
                            "homai-capture",
                            &command,
                            token,
                            &payload,
                            revision,
                            &mut sent,
                        )?;
                        assert!(sent);
                        Ok(())
                    } else {
                        write_manager.write_homai_transfer_chunk(
                            "homai-capture",
                            &payload,
                            revision,
                        )
                    }
                })
                .await
                .unwrap()
            }
        };
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(15),
            crate::homai_transfer::run(transfer, token, receiver, writer),
        )
        .await;
        assert_eq!(
            mgr.input_revision("homai-capture").unwrap(),
            revision + u64::from(revoke_before_commit)
        );
        if revoke_before_commit {
            assert!(mgr
                .interrupt_homai_action("homai-capture", revision)
                .is_err());
            assert_eq!(
                mgr.input_revision("homai-capture").unwrap(),
                revision + 1,
                "A stale cleanup must not write an interrupt"
            );
            mgr.cancel_homai_display("homai-capture");
            mgr.write_to_session("homai-capture", "\u{3}").unwrap();
        }
        let _ = shell.kill();
        mgr.kill_all();
        assert!(mgr.homai_state("homai-capture").is_err());
        let result = result.unwrap_or_else(|_| {
            let trace: String = visible_rx.try_iter().collect();
            panic!(
                "PTY completion marker; fixture display tail: {:?}",
                trace
                    .chars()
                    .rev()
                    .take(2000)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
            );
        });
        if revoke_before_commit {
            assert!(result.unwrap_err().contains("Terminal input changed"));
            return;
        }
        let result = result.expect("PTY transfer result");
        assert_eq!(result.output, expected);
        assert_eq!(result.exit_code, status);
        let visible: String = visible_rx.try_iter().collect();
        assert!(visible.contains("[Homai] "));
        assert!(visible.contains(expected));
        assert!(
            !visible.contains(token),
            "Capture markers and shell wrapper echo must not reach the display"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "Requires official PowerShell and HOMAI_TEST_PWSH; no model request"]
    async fn homai_captures_real_powershell_pty_and_preserves_parent() {
        exercise_powershell_pty(false).await;
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "Requires official PowerShell and HOMAI_TEST_PWSH; no model request"]
    async fn homai_captures_powershell_pty_without_psreadline() {
        exercise_powershell_pty(true).await;
    }

    #[cfg(unix)]
    async fn exercise_powershell_pty(without_psreadline: bool) {
        let program = std::env::var_os("HOMAI_TEST_PWSH").expect("PowerShell test executable");
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 24,
                cols: 160,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let mut command = CommandBuilder::new(program);
        let startup_script = if without_psreadline {
            "Remove-Module PSReadLine -ErrorAction SilentlyContinue; [Console]::Write('HOMAI_PS_READY')"
        } else {
            "[Console]::Write('HOMAI_PS_READY')"
        };
        command.args([
            "-NoLogo",
            "-NoProfile",
            "-NoExit",
            "-Command",
            startup_script,
        ]);
        let mut child = pair.slave.spawn_command(command).unwrap();
        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer = pair.master.take_writer().unwrap();
        let (output, _) = tokio::sync::broadcast::channel(64);
        let read_output = output.clone();
        let display = Arc::new(Mutex::new(None));
        let reader_display = display.clone();
        let raw_trace = Arc::new(Mutex::new(String::new()));
        let reader_trace = raw_trace.clone();
        let (visible_tx, visible_rx) = std::sync::mpsc::channel();
        let mgr = PtyManager::new();
        mgr.sessions.lock().unwrap().insert(
            "homai-powershell".into(),
            Session {
                homai_shell: termifai_core::homai_shell::TerminalShell::PowerShell,
                homai_state: Default::default(),
                input_revision: 0,
                initial_directory: None,
                action_display: display,
                snippet_display: Default::default(),
                silent_cd_display: Default::default(),
                terminal_buffer: Arc::new(Mutex::new(
                    termifai_core::homai_terminal_buffer::TerminalBuffer::new(24, 160),
                )),
                master: pair.master,
                writer,
                host_id: None,
                shell_pid: child.process_id(),
                alive: Arc::new(AtomicBool::new(true)),
                ready: Arc::new(AtomicBool::new(true)),
                owner: SessionOwner::Main,
                output,
            },
        );
        let mut receiver = mgr.subscribe_output("homai-powershell").unwrap();
        let query_manager = PtyManager {
            sessions: mgr.sessions.clone(),
        };
        std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            let mut terminal = vt100::Parser::new(24, 160, 0);
            let mut query_tail = Vec::new();
            while let Ok(count) = reader.read(&mut buffer) {
                if count == 0 {
                    break;
                }
                let raw = String::from_utf8_lossy(&buffer[..count]).to_string();
                let mut trace = reader_trace.lock().unwrap();
                trace.push_str(&raw);
                if trace.len() > 8192 {
                    let mut start = trace.len() - 8192;
                    while !trace.is_char_boundary(start) {
                        start += 1;
                    }
                    trace.drain(..start);
                }
                drop(trace);
                for byte in &buffer[..count] {
                    terminal.process(&[*byte]);
                    query_tail.push(*byte);
                    if query_tail.ends_with(b"\x1b[6n") {
                        let (row, column) = terminal.screen().cursor_position();
                        let report = format!("\x1b[{};{}R", row + 1, column + 1);
                        let _ = query_manager.write_to_session("homai-powershell", &report);
                    }
                    if query_tail.len() > 4 {
                        query_tail.remove(0);
                    }
                }
                let _ = visible_tx.send(action_display_output(&reader_display, &raw));
                let _ = read_output.send(Some(raw));
            }
        });
        let run = async {
            let mut startup = String::new();
            while !startup.contains("HOMAI_PS_READY") || !startup.contains("PS ") {
                if let Some(raw) = receiver.recv().await.map_err(|e| e.to_string())? {
                    startup.push_str(&raw);
                }
            }
            // The startup script's marker precedes the interactive reader.
            // Wait for character input mode before sending CR-terminated text.
            loop {
                let ready = {
                    let sessions = mgr.sessions.lock().unwrap();
                    sessions
                        .get("homai-powershell")
                        .unwrap()
                        .master
                        .get_termios()
                        .is_some_and(|settings| settings.local_flags.bits() & libc::ICANON == 0)
                };
                if ready {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            for (token, command, expected, status) in [
                (
                    "1234567890abcdef",
                    "Write-Output 'Homai PowerShell'; exit 7",
                    "Homai PowerShell",
                    7,
                ),
                (
                    "abcdef1234567890",
                    "Write-Output 'Parent still ready'",
                    "Parent still ready",
                    0,
                ),
            ] {
                mgr.ensure_local_shell_foreground("homai-powershell")?;
                if mgr.input_revision("homai-powershell")? != 0 {
                    return Err("Terminal protocol replies must not count as user input".into());
                }
                let mut dispatched = false;
                mgr.write_homai_action(
                    "homai-powershell",
                    command,
                    token,
                    mgr.input_revision("homai-powershell")?,
                    &mut dispatched,
                )?;
                if !dispatched {
                    return Err("PowerShell action was not dispatched".into());
                }
                let mut capture = termifai_core::homai_output::OutputCapture::new(token, 4096)?;
                loop {
                    if let Some(raw) = receiver.recv().await.map_err(|e| e.to_string())? {
                        if let Some(result) = capture.feed(&raw) {
                            if result.exit_code != status || !result.output.contains(expected) {
                                return Err("Unexpected PowerShell fixture result".into());
                            }
                            break;
                        }
                    }
                }
            }
            Ok::<_, String>(())
        };
        let result = tokio::time::timeout(std::time::Duration::from_secs(15), run).await;
        let _ = child.kill();
        mgr.kill_all();
        result
            .unwrap_or_else(|_| {
                panic!(
                    "PowerShell PTY completion; fixture-only trace: {:?}",
                    raw_trace.lock().unwrap()
                )
            })
            .expect("PowerShell PTY action");
        let visible: String = visible_rx.try_iter().collect();
        assert!(visible.contains("[Homai] Write-Output"));
        assert!(!visible.contains("1234567890abcdef"));
        assert!(!visible.contains("abcdef1234567890"));
    }

    #[cfg(unix)]
    async fn observe_bound_ssh_server() -> termifai_core::homai_output::CommandOutput {
        let root = std::path::PathBuf::from(
            std::env::var("HOMAI_SSH_FIXTURE_ROOT").expect("isolated SSH fixture directory"),
        );
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 30,
                cols: 100,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let mut command = CommandBuilder::new("ssh");
        command.args([
            "-F",
            "/dev/null",
            "-tt",
            "-p",
            "18762",
            "-o",
            "IdentitiesOnly=yes",
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=yes",
        ]);
        command.arg("-i");
        command.arg(root.join("client_key"));
        command.arg("-o");
        command.arg(format!(
            "UserKnownHostsFile={}",
            root.join("known_hosts").display()
        ));
        command.arg("homai@127.0.0.1");
        command.arg("printf '\\036SSH_READY\\037'; exec /bin/sh -i");
        command.env("HOMAI_SSH_SIDE", "client");
        let mut child = pair.slave.spawn_command(command).unwrap();
        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer = pair.master.take_writer().unwrap();
        let (output, _) = tokio::sync::broadcast::channel(64);
        let raw_output = output.clone();
        let display = Arc::new(Mutex::new(None));
        let read_display = display.clone();
        let (visible_tx, visible_rx) = std::sync::mpsc::channel();
        let mgr = PtyManager::new();
        mgr.sessions.lock().unwrap().insert(
            "homai-ssh".into(),
            Session {
                homai_shell: termifai_core::homai_shell::TerminalShell::Posix,
                homai_state: Default::default(),
                input_revision: 0,
                initial_directory: None,
                action_display: display,
                snippet_display: Default::default(),
                silent_cd_display: Default::default(),
                terminal_buffer: Arc::new(Mutex::new(
                    termifai_core::homai_terminal_buffer::TerminalBuffer::new(24, 80),
                )),
                master: pair.master,
                writer,
                host_id: Some("fixture-server".into()),
                shell_pid: child.process_id(),
                alive: Arc::new(AtomicBool::new(true)),
                ready: Arc::new(AtomicBool::new(true)),
                owner: SessionOwner::Main,
                output,
            },
        );
        let mut receiver = mgr.subscribe_output("homai-ssh").unwrap();
        std::thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(count) = reader.read(&mut bytes) {
                if count == 0 {
                    break;
                }
                let raw = String::from_utf8_lossy(&bytes[..count]).to_string();
                let _ = visible_tx.send(action_display_output(&read_display, &raw));
                let _ = raw_output.send(Some(raw));
            }
        });
        let result = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            let mut preamble = String::new();
            loop {
                if let Some(text) = receiver.recv().await.unwrap() {
                    preamble.push_str(&text);
                    if preamble.contains("\x1eSSH_READY\x1f") {
                        break;
                    }
                }
            }
            assert_eq!(
                mgr.get_host_id("homai-ssh").unwrap().as_deref(),
                Some("fixture-server")
            );
            mgr.ensure_local_shell_foreground("homai-ssh").unwrap();
            let token = "abcdef1234567890abcdef1234567890";
            let transfer = mgr
                .homai_shell("homai-ssh")
                .unwrap()
                .transfer(token, SSH_PROBE_COMMAND)
                .unwrap();
            let mut initial = true;
            let writer = |payload: String| {
                let first = std::mem::replace(&mut initial, false);
                let manager = PtyManager {
                    sessions: mgr.sessions.clone(),
                };
                async move {
                    tokio::task::spawn_blocking(move || {
                        if first {
                            let mut dispatched = false;
                            manager.write_homai_action_start(
                                "homai-ssh",
                                SSH_PROBE_COMMAND,
                                token,
                                &payload,
                                0,
                                &mut dispatched,
                            )?;
                            assert!(dispatched);
                            Ok(())
                        } else {
                            manager.write_homai_transfer_chunk("homai-ssh", &payload, 0)
                        }
                    })
                    .await
                    .unwrap()
                }
            };
            crate::homai_transfer::run(transfer, token, receiver, writer)
                .await
                .unwrap()
        })
        .await;
        let _ = child.kill();
        mgr.kill_all();
        let result = result.expect("SSH action must complete");
        assert_eq!(result.exit_code, 9);
        let lines: Vec<_> = result.output.lines().collect();
        assert_eq!(lines.first().copied(), Some("server"));
        assert!(lines
            .iter()
            .any(|line| line.ends_with("termifai-ssh-validation/remote")));
        assert!(lines
            .iter()
            .any(|line| *line == "Darwin" || *line == "Linux"));
        let visible: String = visible_rx.try_iter().collect();
        assert!(!visible.contains("abcdef1234567890"));
        assert!(visible.contains("[Homai]"));
        result
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "Requires the authenticated loopback SSH fixture and HOMAI_SSH_FIXTURE_ROOT"]
    async fn homai_executes_on_bound_ssh_server() {
        observe_bound_ssh_server().await;
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "Requires loopback SSH fixture and authenticated Codex; makes one model request"]
    async fn homai_answers_in_persian_from_observed_ssh_host() {
        use termifai_core::homai_api::{ChatMessage, HOMAI_INSTRUCTIONS};
        let observed = observe_bound_ssh_server().await;
        let os = observed
            .output
            .lines()
            .find(|line| *line == "Darwin" || *line == "Linux")
            .unwrap()
            .to_string();
        let messages = vec![
            ChatMessage { role: "system".into(), content: Some(HOMAI_INSTRUCTIONS.into()), tool_calls: None, tool_call_id: None },
            ChatMessage { role: "user".into(), content: Some("خودت را به فارسی معرفی کن و سیستم‌عامل هاست جاری را فقط بر اساس نتیجهٔ ابزار بگو. نام دقیق خروجی uname را حفظ کن. پاسخ حداکثر دو جمله باشد؛ ابزار دیگری اجرا نکن.".into()), tool_calls: None, tool_call_id: None },
            ChatMessage { role: "assistant".into(), content: None, tool_calls: Some(vec![serde_json::json!({"id":"observed-ssh","type":"function","function":{"name":"terminal_command","arguments":serde_json::json!({"command":SSH_PROBE_COMMAND}).to_string()}})]), tool_call_id: None },
            ChatMessage { role: "tool".into(), content: Some(serde_json::json!({"output":observed.output,"exitCode":observed.exit_code,"truncated":observed.truncated}).to_string()), tool_calls: None, tool_call_id: Some("observed-ssh".into()) },
        ];
        let answer = crate::homai_codex::complete(&messages, &[]).await.unwrap();
        assert!(answer.tool_calls.unwrap_or_default().is_empty());
        let text = answer.content.unwrap();
        assert!(text.contains("همای"));
        assert!(text.contains(&os));
        assert!(
            text.chars().count() <= 400,
            "Host answer should remain concise"
        );
    }

    #[cfg(unix)]
    #[test]
    fn homai_rejects_local_foreground_jobs() {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let mut shell = pair.slave.spawn_command(CommandBuilder::new("sh")).unwrap();
        let pid = shell.process_id().unwrap();
        let mut reader = pair.master.try_clone_reader().unwrap();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut pending = String::new();
            let mut buffer = [0; 4096];
            while let Ok(count) = reader.read(&mut buffer) {
                if count == 0 {
                    break;
                }
                pending.push_str(&String::from_utf8_lossy(&buffer[..count]));
                if pending.contains("\x1eREADY\x1f") {
                    let _ = ready_tx.send(());
                    break;
                }
            }
        });
        let writer = pair.master.take_writer().unwrap();
        let mgr = PtyManager::new();
        mgr.sessions.lock().unwrap().insert(
            "homai-test".into(),
            Session {
                homai_shell: termifai_core::homai_shell::TerminalShell::Posix,
                homai_state: Default::default(),
                input_revision: 0,
                initial_directory: None,
                action_display: Default::default(),
                snippet_display: Default::default(),
                silent_cd_display: Default::default(),
                terminal_buffer: Arc::new(Mutex::new(
                    termifai_core::homai_terminal_buffer::TerminalBuffer::new(24, 80),
                )),
                master: pair.master,
                writer,
                host_id: None,
                shell_pid: Some(pid),
                alive: Arc::new(AtomicBool::new(true)),
                ready: Arc::new(AtomicBool::new(true)),
                owner: SessionOwner::Main,
                output: tokio::sync::broadcast::channel(64).0,
            },
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while mgr.ensure_local_shell_foreground("homai-test").is_err()
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(mgr.ensure_local_shell_foreground("homai-test").is_ok());
        let payload = termifai_core::homai_output::shell_payload(
            "1234567890abcdef",
            "printf '\\036READY\\037'; sleep 30",
        )
        .unwrap();
        mgr.write_to_session("homai-test", &payload).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
        while mgr.ensure_local_shell_foreground("homai-test").is_ok()
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(mgr.ensure_local_shell_foreground("homai-test").is_err());
        ready_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("child shell must start before testing interrupt delivery");
        let revision = mgr.input_revision("homai-test").unwrap();
        mgr.interrupt_homai_action("homai-test", revision).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while mgr.ensure_local_shell_foreground("homai-test").is_err()
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let recovered = mgr.ensure_local_shell_foreground("homai-test").is_ok();
        let _ = shell.kill();
        mgr.kill_all();
        assert!(
            recovered,
            "Ctrl-C must interrupt the real Homai payload and return control to the shell"
        );
    }

    #[test]
    fn detect_ssh_otp_prompt_matches_koko_and_openssh_mfa_only() {
        assert_eq!(
            detect_ssh_otp_prompt(
                "debug1: Next authentication method: keyboard-interactive\r\n[MFA auth]: "
            )
            .as_deref(),
            Some("[MFA auth]:")
        );
        assert_eq!(
            detect_ssh_otp_prompt("\x1b[32mOPT>\x1b[0m ").as_deref(),
            Some("OPT>")
        );
        assert_eq!(
            detect_ssh_otp_prompt("Verification code: ").as_deref(),
            Some("Verification code:")
        );
        assert_eq!(
            detect_ssh_otp_prompt("[MFA auth]\r\n> ").as_deref(),
            Some("[MFA auth]")
        );
        assert_eq!(
            detect_ssh_otp_prompt("[MFA 认证]: ").as_deref(),
            Some("[MFA 认证]:")
        );
        assert!(detect_ssh_otp_prompt("[MFA auth]\r\n").is_none());
        assert!(detect_ssh_otp_prompt("OPT> \r\n").is_none());
        assert!(detect_ssh_otp_prompt("OPT> 123456").is_none());
        assert!(detect_ssh_otp_prompt("[MFA auth] succeeded").is_none());
        assert!(detect_ssh_otp_prompt("debug1: Authenticating to jms:2222 as alice").is_none());
        assert!(detect_ssh_otp_prompt("alice@jms's password: ").is_none());
        assert!(detect_ssh_otp_prompt("[user@prod-web ~]$ ").is_none());
    }

    #[test]
    fn pty_otp_detector_two_chunk_koko_prompt_triggers_only_once() {
        let mut detector = PtyOtpDetector::new();

        // Chunk 1: keyboard-interactive primary prompt arrives.
        assert_eq!(
            detector.feed(
                "debug1: Next authentication method: keyboard-interactive\r\n[MFA auth]: ",
                false,
                false,
            ),
            PtyOtpEvent::Prompt("[MFA auth]:".to_string())
        );

        // Chunk 2 arrives while modal #1 is open (in_flight = true). Must be ignored.
        assert_eq!(detector.feed("\r\nOPT> ", true, false), PtyOtpEvent::None);

        // User submits OTP #1 (in_flight becomes false); OpenSSH echoes newline / code.
        assert_eq!(detector.feed("\r\n", false, false), PtyOtpEvent::None);
        assert_eq!(detector.feed("123456\r\n", false, false), PtyOtpEvent::None);

        // Auth completes and shell banner opens; must fire AuthCompleted and never another Prompt.
        assert_eq!(
            detector.feed(
                "debug1: Authentication succeeded (keyboard-interactive).\r\n",
                false,
                false,
            ),
            PtyOtpEvent::AuthCompleted
        );
        assert_eq!(
            detector.feed(
                "debug1: Entering interactive session.\r\n[2026-12-14 17:41:00] root@seacup-backend ~ # ",
                false,
                false,
            ),
            PtyOtpEvent::None
        );
        assert_eq!(detector.attempts(), 1);
    }

    #[test]
    fn pty_otp_detector_instruction_then_opt_prompt_triggers_only_once() {
        let mut detector = PtyOtpDetector::new();

        assert_eq!(
            detector.feed("[MFA auth]\r\n", false, false),
            PtyOtpEvent::None
        );
        assert_eq!(
            detector.feed("OPT> ", false, false),
            PtyOtpEvent::Prompt("OPT>".to_string())
        );

        assert_eq!(detector.feed("\r\n", false, false), PtyOtpEvent::None);
        assert_eq!(
            detector.feed(
                "debug1: Authenticated to jms.example.com ([10.0.0.10]:2222) using \"keyboard-interactive\".\r\n",
                false,
                false,
            ),
            PtyOtpEvent::AuthCompleted
        );
        assert_eq!(detector.attempts(), 1);
    }

    #[test]
    fn pty_otp_detector_allows_genuine_retry_after_failed_otp() {
        let mut detector = PtyOtpDetector::new();

        // OpenSSH partial success after pubkey/password must NOT mark auth completed.
        assert_eq!(
            detector.feed("Authenticated with partial success.\r\n", false, false),
            PtyOtpEvent::None
        );
        assert_eq!(
            detector.feed(
                "debug1: Next authentication method: keyboard-interactive\r\n[MFA auth]: ",
                false,
                false,
            ),
            PtyOtpEvent::Prompt("[MFA auth]:".to_string())
        );

        // Wrong OTP rejected; OpenSSH retries keyboard-interactive.
        assert_eq!(detector.feed("\r\n", false, false), PtyOtpEvent::None);
        assert_eq!(
            detector.feed(
                "Permission denied, please try again.\r\ndebug1: Next authentication method: keyboard-interactive\r\n[MFA auth]: ",
                false,
                false,
            ),
            PtyOtpEvent::Prompt("[MFA auth]:".to_string())
        );
        assert_eq!(detector.attempts(), 2);
    }

    #[test]
    fn find_entering_interactive_tail_extracts_post_session_output() {
        let raw = concat!(
            "debug1: Next authentication method: keyboard-interactive\r\n",
            "[MFA auth]: \r\n",
            "debug1: Authentication succeeded (keyboard-interactive).\r\n",
            "debug1: Entering interactive session.\r\n",
            "debug1: pledge: filesystem\r\n",
            "[2026-12-14 17:41:00] root@seacup-backend ~ # ",
        );
        let tail = find_entering_interactive_tail(raw).expect("interactive tail");
        let cleaned = strip_debug_logs(tail);
        assert_eq!(cleaned, "[2026-12-14 17:41:00] root@seacup-backend ~ # ");
    }

    #[test]
    fn kill_all_empties_sessions() {
        let mgr = PtyManager::new();
        // Build a real Session without an AppHandle: open a pty and spawn a shell.
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("openpty");
        let _child = pair
            .slave
            .spawn_command(CommandBuilder::new(if cfg!(windows) {
                "cmd"
            } else {
                "sh"
            }))
            .expect("spawn");
        let writer = pair.master.take_writer().expect("writer");
        mgr.sessions.lock().unwrap().insert(
            "t1".into(),
            Session {
                homai_shell: termifai_core::homai_shell::TerminalShell::Posix,
                homai_state: Default::default(),
                input_revision: 0,
                initial_directory: None,
                action_display: Default::default(),
                snippet_display: Default::default(),
                silent_cd_display: Default::default(),
                terminal_buffer: Arc::new(Mutex::new(
                    termifai_core::homai_terminal_buffer::TerminalBuffer::new(24, 80),
                )),
                master: pair.master,
                writer,
                host_id: None,
                shell_pid: None,
                alive: Arc::new(AtomicBool::new(true)),
                ready: Arc::new(AtomicBool::new(true)),
                owner: SessionOwner::Main,
                output: tokio::sync::broadcast::channel(64).0,
            },
        );
        assert_eq!(mgr.sessions.lock().unwrap().len(), 1);
        mgr.sessions
            .lock()
            .unwrap()
            .get("t1")
            .unwrap()
            .alive
            .store(false, Ordering::Release);
        assert!(mgr.get_host_id("t1").is_err());
        assert!(mgr.subscribe_output("t1").is_err());
        assert!(mgr.ensure_local_shell_foreground("t1").is_err());
        assert!(mgr.write_to_session("t1", "must-not-run\r").is_err());
        mgr.kill_all();
        assert!(mgr.sessions.lock().unwrap().is_empty());
    }

    #[test]
    fn silent_cd_filter_hides_echo_and_marker_across_all_splits() {
        let nonce = "a1b2c3d4";
        let marker = format!("__TF_CD_{nonce}__");
        let raw = format!(
            " cd '/opt/test' >/dev/null 2>&1; printf '%s%s\\n' '__TF_CD_' '{nonce}__'\r\n{marker}\r\nroot@devbox:/opt/test# "
        );
        for (clear_screen, expected_prefix) in
            [(false, "\r\x1b[2K"), (true, "\x1b[3J\x1b[2J\x1b[H")]
        {
            let expected = format!("{expected_prefix}root@devbox:/opt/test# ");
            for split in raw.char_indices().map(|(idx, _)| idx).chain([raw.len()]) {
                let mut filter = SilentCdFilter::new(marker.clone(), clear_screen);
                let out = filter.feed(&raw[..split]) + &filter.feed(&raw[split..]);
                assert_eq!(out, expected, "split={split}, clear_screen={clear_screen}");
                assert!(filter.finished());
            }
        }
        // Verify splitting specifically between '\r' and '\n' after the marker does not leak '\n'.
        let marker_end = raw.find(&marker).unwrap() + marker.len();
        let mut filter = SilentCdFilter::new(marker, false);
        let first = filter.feed(&raw[..marker_end + 1]);
        assert_eq!(first, "");
        assert!(!filter.finished());
        let second = filter.feed(&raw[marker_end + 1..]);
        assert_eq!(second, "\r\x1b[2Kroot@devbox:/opt/test# ");
        assert!(filter.finished());
    }

    #[test]
    fn build_silent_cd_payload_never_contains_literal_marker() {
        let nonce = "deadbeef";
        for shell in [
            termifai_core::homai_shell::TerminalShell::Posix,
            termifai_core::homai_shell::TerminalShell::Fish,
            termifai_core::homai_shell::TerminalShell::PowerShell,
            termifai_core::homai_shell::TerminalShell::Unsupported,
        ] {
            let (payload, marker) =
                build_silent_cd_payload(shell, "/opt/my app's dir", nonce).expect("payload");
            assert_eq!(marker, format!("__TF_CD_{nonce}__"));
            assert!(
                !payload.contains(&marker),
                "payload for {shell:?} must not contain literal marker: {payload}"
            );
            assert!(payload.ends_with('\r'));
        }
        assert!(build_silent_cd_payload(
            termifai_core::homai_shell::TerminalShell::Posix,
            "/opt/bad\npath",
            nonce,
        )
        .is_err());
        assert!(build_silent_cd_payload(
            termifai_core::homai_shell::TerminalShell::Posix,
            "",
            nonce,
        )
        .is_err());
    }
}
