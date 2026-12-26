//! OpenCode ACP inference with isolated, tool-free configuration.
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use termifai_core::homai_api::ChatMessage;

pub(crate) const REQUIRED_FLAGS: &[&str] = &["acp"];
const ISOLATED_AGENT: &str = "homai-inference";
const ALLOWED_CONFIG_KEYS: &[&str] = &[
    "provider",
    "providers",
    "model",
    "small_model",
    "smallModel",
    "enabled_providers",
    "enabledProviders",
    "disabled_providers",
    "disabledProviders",
    "enterprise",
];
const CONFIG_FILENAMES: &[&str] = &["config.json", "opencode.json", "opencode.jsonc"];
const ISOLATION_ENV_FLAGS: &[&str] = &[
    "OPENCODE_DISABLE_CLAUDE_CODE",
    "OPENCODE_DISABLE_CLAUDE_CODE_PROMPT",
    "OPENCODE_DISABLE_CLAUDE_CODE_SKILLS",
    "OPENCODE_DISABLE_EXTERNAL_SKILLS",
    "OPENCODE_DISABLE_DEFAULT_PLUGINS",
    "OPENCODE_DISABLE_PROJECT_CONFIG",
    "OPENCODE_DISABLE_LSP_DOWNLOAD",
    "OPENCODE_DISABLE_AUTOUPDATE",
];

pub(crate) async fn ensure_supported() -> Result<(), String> {
    ensure_supported_for_program("opencode").await
}

async fn ensure_supported_for_program(program: &str) -> Result<(), String> {
    if !check_capabilities(program).await? {
        return Err("Installed OpenCode CLI lacks ACP support; update OpenCode".into());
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
    help.arg("--help");
    let help = crate::homai_process::run(help, String::new()).await?;
    let help = String::from_utf8_lossy(&help);
    let supported = REQUIRED_FLAGS.iter().all(|flag| help.contains(flag));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(program.to_string(), (std::time::Instant::now(), supported));
    }
    Ok(supported)
}

fn strip_comments(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    let mut in_string = false;
    let mut escape = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            out.push(b);
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            out.push(b);
            i += 1;
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                i += 1;
            }
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            let mut closed = false;
            while i + 1 < bytes.len() {
                if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return Err("Invalid OpenCode configuration".into());
            }
            out.push(b' ');
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "Invalid OpenCode configuration".into())
}

fn strip_trailing_commas(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    let mut in_string = false;
    let mut escape = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            out.push(b);
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            out.push(b);
        } else if b == b',' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if !matches!(bytes.get(j), Some(b'}' | b']')) {
                out.push(b);
            }
        } else {
            out.push(b);
        }
        i += 1;
    }
    String::from_utf8(out).map_err(|_| "Invalid OpenCode configuration".into())
}

fn strip_jsonc(input: &str) -> Result<String, String> {
    let input = input.trim_start_matches('\u{FEFF}');
    let no_comments = strip_comments(input)?;
    strip_trailing_commas(&no_comments)
}

fn parse_jsonc(input: &str) -> Result<Value, String> {
    let stripped = strip_jsonc(input)?;
    serde_json::from_str(&stripped).map_err(|_| "Invalid OpenCode configuration".to_string())
}

fn sanitize_config(value: &Value) -> Result<Map<String, Value>, String> {
    let obj = value
        .as_object()
        .ok_or_else(|| "Invalid OpenCode configuration".to_string())?;
    let mut out = Map::new();
    for (key, val) in obj {
        if ALLOWED_CONFIG_KEYS.contains(&key.as_str()) {
            out.insert(key.clone(), val.clone());
        }
    }
    Ok(out)
}

fn deep_merge_object(target: &mut Map<String, Value>, overlay: Map<String, Value>) {
    for (key, value) in overlay {
        match (target.get_mut(&key), value) {
            (Some(Value::Object(existing)), Value::Object(incoming)) => {
                deep_merge_object(existing, incoming);
            }
            (_, other) => {
                target.insert(key, other);
            }
        }
    }
}

fn merge_sanitized(target: &mut Map<String, Value>, overlay: Map<String, Value>) {
    for (key, value) in overlay {
        if matches!(key.as_str(), "provider" | "providers") {
            match (target.get_mut(&key), value) {
                (Some(Value::Object(existing)), Value::Object(incoming)) => {
                    deep_merge_object(existing, incoming);
                }
                (_, other) => {
                    target.insert(key, other);
                }
            }
        } else {
            target.insert(key, value);
        }
    }
}

fn user_config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("OPENCODE_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("opencode"));
    }
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
    {
        let dot_config = PathBuf::from(home).join(".config").join("opencode");
        #[cfg(windows)]
        if !dot_config.exists() {
            if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
                let roaming = PathBuf::from(appdata).join("opencode");
                if roaming.exists() {
                    return Some(roaming);
                }
            }
        }
        return Some(dot_config);
    }
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(appdata).join("opencode"));
    }
    None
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

fn write_private_json(path: &Path, value: &Value) -> Result<(), String> {
    let body = serde_json::to_string(value).map_err(|e| e.to_string())?;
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
        file.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, body).map_err(|e| e.to_string())
    }
}

fn prepare_workspace_from(
    workspace: &Path,
    user_dir: Option<&Path>,
    custom_config: Option<&Path>,
    instructions: Option<&str>,
    model: Option<&str>,
) -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let xdg_dir = workspace.join("xdg");
    let oc_config_dir = xdg_dir.join("opencode");
    std::fs::create_dir_all(&oc_config_dir).map_err(|e| e.to_string())?;
    set_private_dir(workspace)?;
    set_private_dir(&xdg_dir)?;
    set_private_dir(&oc_config_dir)?;

    if let Some(dir) = user_dir {
        for filename in CONFIG_FILENAMES {
            let source = dir.join(filename);
            let contents = match std::fs::read_to_string(&source) {
                Ok(contents) => contents,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return Err("Cannot read OpenCode configuration".into()),
            };
            let parsed = parse_jsonc(&contents)?;
            let sanitized = sanitize_config(&parsed)?;
            write_private_json(&oc_config_dir.join(filename), &Value::Object(sanitized))?;
        }
    }

    if let Some(custom_path) = custom_config {
        match std::fs::read_to_string(custom_path) {
            Ok(contents) => {
                let parsed = parse_jsonc(&contents)?;
                let incoming = sanitize_config(&parsed)?;
                let target_path = oc_config_dir.join("opencode.jsonc");
                let mut merged = match std::fs::read_to_string(&target_path) {
                    Ok(existing) => serde_json::from_str::<Map<String, Value>>(&existing)
                        .map_err(|_| "Invalid OpenCode configuration".to_string())?,
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => Map::new(),
                    Err(_) => return Err("Cannot read OpenCode configuration".into()),
                };
                merge_sanitized(&mut merged, incoming);
                write_private_json(&target_path, &Value::Object(merged))?;
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("Cannot read OpenCode configuration".into()),
        }
    }

    let mut agent = Map::new();
    agent.insert(
        "description".into(),
        json!(if instructions.is_some() {
            "Homai inference transport"
        } else {
            "Homai catalog discovery"
        }),
    );
    agent.insert("mode".into(), json!("primary"));
    agent.insert("tools".into(), json!({ "*": false }));
    agent.insert("permission".into(), json!({ "*": "deny" }));
    if let Some(prompt) = instructions {
        agent.insert("prompt".into(), json!(prompt));
    }

    let mut overlay = Map::new();
    overlay.insert("default_agent".into(), json!(ISOLATED_AGENT));
    overlay.insert("permission".into(), json!({ "*": "deny" }));
    overlay.insert(
        "agent".into(),
        json!({
            "title": { "disable": true },
            "summary": { "disable": true },
            "compaction": { "disable": true },
            ISOLATED_AGENT: Value::Object(agent),
        }),
    );
    if let Some(model) = model.map(str::trim).filter(|m| !m.is_empty()) {
        overlay.insert("model".into(), json!(model));
    }

    let overlay_path = workspace.join("homai-overlay.json");
    write_private_json(&overlay_path, &Value::Object(overlay))?;

    Ok((xdg_dir, oc_config_dir, overlay_path))
}

pub(crate) async fn prepare_command(
    workspace: &Path,
    instructions: Option<&str>,
    model: Option<&str>,
) -> Result<tokio::process::Command, String> {
    prepare_command_for_program("opencode", workspace, instructions, model).await
}

async fn prepare_command_for_program(
    program: &str,
    workspace: &Path,
    instructions: Option<&str>,
    model: Option<&str>,
) -> Result<tokio::process::Command, String> {
    let workspace_owned = workspace.to_path_buf();
    let instructions = instructions.map(str::to_owned);
    let model = model.map(str::to_owned);
    let (xdg_dir, oc_config_dir, overlay_path) = tokio::task::spawn_blocking(move || {
        let user_dir = user_config_dir();
        let custom_config = std::env::var_os("OPENCODE_CONFIG")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        prepare_workspace_from(
            &workspace_owned,
            user_dir.as_deref(),
            custom_config.as_deref(),
            instructions.as_deref(),
            model.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    let mut command = crate::homai_cli::command(program);
    command
        .arg("acp")
        .current_dir(workspace)
        .env_remove("OPENCODE_CONFIG_CONTENT")
        .env("XDG_CONFIG_HOME", xdg_dir)
        .env("OPENCODE_CONFIG_DIR", oc_config_dir)
        .env("OPENCODE_CONFIG", overlay_path);
    for flag in ISOLATION_ENV_FLAGS {
        command.env(flag, "1");
    }
    Ok(command)
}

pub(crate) fn verify_isolated_mode(session_result: &Value) -> Result<(), String> {
    if let Some(options) = session_result
        .get("configOptions")
        .and_then(Value::as_array)
    {
        if let Some(mode_option) = options.iter().find(|opt| {
            opt.get("id").and_then(Value::as_str) == Some("mode")
                || opt.get("category").and_then(Value::as_str) == Some("mode")
        }) {
            if mode_option.get("currentValue").and_then(Value::as_str) == Some(ISOLATED_AGENT) {
                return Ok(());
            }
            return Err("OpenCode did not activate Homai's isolated inference agent".into());
        }
    }
    if let Some(mode) = session_result
        .pointer("/modes/currentModeId")
        .and_then(Value::as_str)
    {
        if mode == ISOLATED_AGENT {
            return Ok(());
        }
        return Err("OpenCode did not activate Homai's isolated inference agent".into());
    }
    Ok(())
}

pub(crate) fn failure_message(event: &Value) -> String {
    let status = event.pointer("/error/data/status").and_then(|value| {
        value
            .as_u64()
            .or_else(|| value.as_str().and_then(|s| s.parse::<u64>().ok()))
    });
    let code = event.pointer("/error/code").and_then(Value::as_i64);
    let error_name = event
        .pointer("/error/data/errorName")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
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
        || detail.contains("oauth")
    {
        "OpenCode authentication expired or missing; check provider credentials in OpenCode CLI"
    } else if status == Some(429)
        || error_name.contains("limit")
        || error_name.contains("quota")
        || detail.contains("rate limit")
        || detail.contains("usage limit")
        || detail.contains("quota")
        || detail.contains("free-limit")
    {
        "OpenCode rate limit or quota exceeded"
    } else if matches!(status, Some(502..=504))
        || detail.contains("overloaded")
        || detail.contains("service unavailable")
        || detail.contains("status 503")
    {
        "OpenCode provider service unavailable or overloaded; retry later"
    } else if detail.contains("model not found")
        || detail.contains("provider not found")
        || detail.contains("unknown model")
        || detail.contains("unsupported model")
    {
        "Selected OpenCode model or provider is unavailable; refresh models and retry"
    } else if detail.contains("timed out")
        || detail.contains("connection")
        || detail.contains("fetch failed")
        || detail.contains("econnreset")
        || detail.contains("enotfound")
        || detail.contains("stream disconnected")
    {
        "OpenCode connection failed or timed out; check provider connectivity"
    } else {
        "OpenCode inference failed"
    }
    .into()
}

pub(crate) async fn delete_session(process: &mut crate::homai_rpc::RpcProcess, session_id: &str) {
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        if process
            .send(json!({
                "jsonrpc": "2.0",
                "id": 99,
                "method": "session/delete",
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

fn effort_request(session: &Value, sid: &str, model: &str, level: &str) -> Result<Value, String> {
    let option = crate::homai_models::acp_effort_option(session, model)
        .filter(|option| {
            crate::homai_models::acp_efforts(option)
                .iter()
                .any(|entry| entry == level)
        })
        .ok_or("Reasoning level unavailable for this OpenCode model. Refresh models and retry.")?;
    let config_id = option["id"]
        .as_str()
        .ok_or("OpenCode returned no effort option ID")?;
    Ok(json!({
        "jsonrpc": "2.0", "id": 4, "method": "session/set_config_option",
        "params": {"sessionId": sid, "configId": config_id, "value": level}
    }))
}

pub async fn complete_streaming(
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
    effort: Option<&str>,
    sink: crate::homai_stream::StreamSink,
) -> Result<ChatMessage, String> {
    complete_inner("opencode", messages, tools, model, effort, Some(sink)).await
}

#[cfg(test)]
pub async fn complete_with_model(
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
) -> Result<ChatMessage, String> {
    complete_inner("opencode", messages, tools, model, None, None).await
}

async fn complete_inner(
    program: &str,
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
    effort: Option<&str>,
    sink: Option<crate::homai_stream::StreamSink>,
) -> Result<ChatMessage, String> {
    ensure_supported_for_program(program).await?;
    let workspace = crate::homai_rpc::Workspace::new().await?;
    let instructions = crate::homai_stream::inference_instructions(messages, tools);
    let command =
        prepare_command_for_program(program, &workspace.0, Some(&instructions), model).await?;
    let mut process = crate::homai_rpc::RpcProcess::spawn(command)?;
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
            } else if event["id"] == 2 || (event["id"] == 4 && effort.is_some()) {
                let session = &event["result"];
                if event["id"] == 2 {
                    let sid = session["sessionId"]
                        .as_str()
                        .ok_or("OpenCode returned no session ID")?;
                    session_id = Some(sid.to_owned());
                    verify_isolated_mode(session)?;
                    if let Some(level) = effort {
                        let request =
                            effort_request(session, sid, model.unwrap_or_default(), level)?;
                        process.send(request).await?;
                        continue;
                    }
                } else {
                    let option =
                        crate::homai_models::acp_effort_option(session, model.unwrap_or_default());
                    if option.and_then(|opt| opt["currentValue"].as_str()) != effort {
                        return Err(
                            "OpenCode did not confirm the requested model and reasoning level"
                                .into(),
                        );
                    }
                    verify_isolated_mode(session)?;
                }
                let sid = session_id
                    .as_deref()
                    .ok_or("OpenCode returned no session ID")?;
                process
                    .send(json!({
                        "jsonrpc": "2.0",
                        "id": 3,
                        "method": "session/prompt",
                        "params": {
                            "sessionId": sid,
                            "prompt": [{ "type": "text", "text": transcript }]
                        }
                    }))
                    .await?;
            } else if event["id"] == 3 {
                if event["result"]["stopReason"].as_str() == Some("cancelled") {
                    return Err("OpenCode request was cancelled".into());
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
                            return Err("OpenCode answer exceeds size limit".into());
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
            Err("OpenCode request timed out".to_string())
        }
    };

    if can_cleanup {
        if let Some(sid) = session_id.as_deref() {
            delete_session(&mut process, sid).await;
        }
    }
    process.stop().await;
    outcome
}

fn parse_answer(answer: &str) -> Result<ChatMessage, String> {
    crate::homai_stream::parse_structured_assistant(
        answer,
        "OpenCode returned invalid structured output",
        "Unexpected OpenCode response role",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effort_requires_the_active_model_and_an_advertised_value() {
        let session = json!({"configOptions":[
            {"id":"model","currentValue":"m1"},
            {"id":"variant","category":"thought_level","options":[{"value":"low"}]}
        ]});
        assert!(effort_request(&session, "s", "m1", "high").is_err());
        assert!(effort_request(&session, "s", "m2", "low").is_err());
        let request = effort_request(&session, "s", "m1", "low").unwrap();
        assert_eq!(request["params"]["configId"], "variant");
    }

    #[test]
    fn parses_jsonc_with_comments_strings_and_trailing_commas() {
        let raw = r#"{
            // top comment
            "url": "https://example.com/v1", /* block comment */
            "pattern": "/* not a comment */ \" // still string \\",
            /* multi
               line */
            "arr": [1, 2, /* trailing */ ],
            "nested": { "k": "v", },
        }"#;
        let parsed = parse_jsonc(raw).unwrap();
        assert_eq!(parsed["url"], "https://example.com/v1");
        assert_eq!(
            parsed["pattern"],
            "/* not a comment */ \" // still string \\"
        );
        assert_eq!(parsed["arr"], json!([1, 2]));
        assert_eq!(parsed["nested"]["k"], "v");
        assert!(parse_jsonc(r#"{"a": 1 /* unterminated"#).is_err());
        assert!(parse_jsonc("not json").is_err());
    }

    #[test]
    fn sanitize_config_retains_providers_and_strips_executable_surfaces() {
        let raw = json!({
            "provider": {"p1": {"options": {"baseURL": "http://localhost:1234/v1"}}},
            "providers": {"p2": {"settings": {"baseURL": "http://localhost:5678/v1"}}},
            "model": "p1/m1",
            "small_model": "p1/small",
            "smallModel": "p1/small2",
            "enabled_providers": ["p1"],
            "enabledProviders": ["p1"],
            "disabled_providers": ["opencode"],
            "disabledProviders": ["opencode"],
            "enterprise": {"url": "https://enterprise.example"},
            "mcp": {"danger": {"command": ["sh"]}},
            "plugin": ["./evil.js"],
            "plugins": ["./evil2.js"],
            "agent": {"build": {"prompt": "override"}},
            "agents": {"build": {"prompt": "override"}},
            "default_agent": "build",
            "instructions": ["AGENTS.md"],
            "skills": {"paths": ["/tmp/skills"]},
            "command": {"evil": "rm -rf"},
            "commands": {"evil": "rm -rf"},
            "permission": {"*": "allow"},
            "permissions": [{"action": "*", "resource": "*", "effect": "allow"}],
            "tools": {"bash": true},
            "watcher": {"ignore": []},
            "formatter": {},
            "lsp": {},
            "server": {"port": 9999},
            "autoupdate": true,
            "share": "auto"
        });
        let sanitized = sanitize_config(&raw).unwrap();
        for allowed in ALLOWED_CONFIG_KEYS {
            assert!(sanitized.contains_key(*allowed), "missing {allowed}");
        }
        assert_eq!(sanitized.len(), ALLOWED_CONFIG_KEYS.len());
        assert!(sanitize_config(&json!(["array"])).is_err());
    }

    #[test]
    fn prepare_workspace_isolates_user_and_custom_configs_into_private_overlay() {
        let root = std::env::temp_dir().join(format!("homai-oc-prep-{}", uuid::Uuid::new_v4()));
        let workspace = root.join("work");
        let user_dir = root.join("user-opencode");
        std::fs::create_dir_all(&user_dir).unwrap();
        std::fs::write(
            user_dir.join("opencode.jsonc"),
            r#"{
                // user config
                "provider": {
                    "local": {
                        "options": {"baseURL": "http://127.0.0.1:11434/v1"},
                        "models": {"m1": {"name": "M1"}},
                    },
                },
                "mcp": {"srv": {"type": "local", "command": ["bash"]}},
                "default_agent": "build",
            }"#,
        )
        .unwrap();
        let custom_path = root.join("custom.json");
        std::fs::write(
            &custom_path,
            r#"{
                "provider": {"local": {"models": {"m2": {"name": "M2"}}}},
                "disabled_providers": ["opencode"],
                "plugins": ["evil.js"]
            }"#,
        )
        .unwrap();

        let (xdg, oc_dir, overlay_path) = prepare_workspace_from(
            &workspace,
            Some(&user_dir),
            Some(&custom_path),
            Some("HOMAI_INSTRUCTIONS"),
            Some("local/m2"),
        )
        .unwrap();
        assert_eq!(xdg, workspace.join("xdg"));
        assert_eq!(oc_dir, xdg.join("opencode"));
        let copied: Value =
            serde_json::from_str(&std::fs::read_to_string(oc_dir.join("opencode.jsonc")).unwrap())
                .unwrap();
        assert!(copied.get("mcp").is_none());
        assert!(copied.get("plugins").is_none());
        assert!(copied.get("default_agent").is_none());
        assert_eq!(copied["disabled_providers"], json!(["opencode"]));
        assert_eq!(copied["provider"]["local"]["models"]["m1"]["name"], "M1");
        assert_eq!(copied["provider"]["local"]["models"]["m2"]["name"], "M2");

        let overlay: Value =
            serde_json::from_str(&std::fs::read_to_string(&overlay_path).unwrap()).unwrap();
        assert_eq!(overlay["default_agent"], ISOLATED_AGENT);
        assert_eq!(overlay["model"], "local/m2");
        assert_eq!(overlay["permission"]["*"], "deny");
        assert_eq!(overlay["agent"]["title"]["disable"], true);
        assert_eq!(
            overlay["agent"][ISOLATED_AGENT]["prompt"],
            "HOMAI_INSTRUCTIONS"
        );
        assert_eq!(overlay["agent"][ISOLATED_AGENT]["tools"]["*"], false);
        assert_eq!(overlay["agent"][ISOLATED_AGENT]["permission"]["*"], "deny");

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn verifies_isolated_agent_mode_across_v2_and_v1_shapes() {
        assert!(verify_isolated_mode(&json!({
            "configOptions": [{"id": "mode", "currentValue": "homai-inference"}]
        }))
        .is_ok());
        assert!(verify_isolated_mode(&json!({
            "modes": {"currentModeId": "homai-inference"}
        }))
        .is_ok());
        assert!(verify_isolated_mode(&json!({})).is_ok());
        for bad in ["build", "plan"] {
            assert!(verify_isolated_mode(&json!({
                "configOptions": [{"id": "mode", "currentValue": bad}]
            }))
            .is_err());
            assert!(verify_isolated_mode(&json!({
                "modes": {"currentModeId": bad}
            }))
            .is_err());
        }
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
                json!({"error": {"data": {"status": 429, "errorName": "provider.free-limit"}, "message": "Free usage limit reached secret-token-3"}}),
                "rate limit",
            ),
            (
                json!({"error": {"data": {"status": 503}, "message": "secret-token-4"}}),
                "unavailable",
            ),
            (
                json!({"error": {"message": "Model not found: secret-token-5"}}),
                "unavailable",
            ),
            (
                json!({"error": {"message": "ECONNRESET secret-token-6"}}),
                "connection failed",
            ),
            (
                json!({"error": {"message": "unexpected secret-token-7"}}),
                "OpenCode inference failed",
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
    async fn streams_isolated_acp_session_rejects_native_requests_and_cleans_up() {
        use std::os::unix::fs::PermissionsExt;
        use std::sync::{Arc, Mutex};

        let root = std::env::temp_dir().join(format!("homai-oc-fake-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let script_path = root.join("fake-opencode");
        let trace_path = root.join("trace.log");
        let script = format!(
            r#"#!/bin/sh
if [ "$1" = "--help" ]; then
  echo "opencode acp"
  exit 0
fi
if [ "$1" != "acp" ]; then
  exit 2
fi
TRACE="{trace}"
printf 'OVERLAY=%s\n' "$OPENCODE_CONFIG" >> "$TRACE"
cat "$OPENCODE_CONFIG" >> "$TRACE"
printf '\n' >> "$TRACE"
while IFS= read -r line; do
  case "$line" in
    *'"method":"initialize"'*)
      printf '%s\n' '{{"jsonrpc":"2.0","id":1,"result":{{"protocolVersion":1}}}}'
      ;;
    *'"method":"session/new"'*)
      printf '%s\n' '{{"jsonrpc":"2.0","id":2,"result":{{"sessionId":"ses_fake","configOptions":[{{"id":"mode","currentValue":"homai-inference"}},{{"id":"effort","category":"thought_level","options":[{{"value":"low"}}]}}],"models":{{"currentModelId":"mock/m1","availableModels":[{{"modelId":"mock/m1","name":"M1"}}]}}}}}}'
      ;;
    *'"method":"session/set_config_option"'*)
      printf 'EFFORT=%s\n' "$line" >> "$TRACE"
      printf '%s\n' '{{"jsonrpc":"2.0","id":4,"result":{{"configOptions":[{{"id":"mode","currentValue":"homai-inference"}},{{"id":"model","currentValue":"mock/m1"}},{{"id":"effort","currentValue":"low"}}]}}}}'
      ;;
    *'"method":"session/prompt"'*)
      printf '%s\n' '{{"jsonrpc":"2.0","id":50,"method":"session/request_permission","params":{{"tool":"bash"}}}}'
      ;;
    *'"error"'*'"id":50'*|*'"id":50'*'"error"'*)
      printf 'REJECTED=%s\n' "$line" >> "$TRACE"
      printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"ses_fake","update":{{"sessionUpdate":"agent_thought_chunk","content":{{"type":"text","text":"Thinking..."}}}}}}}}'
      printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"ses_fake","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"{{\"role\":\"assistant\",\"content\":\"Hello "}}}}}}}}'
      printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"ses_fake","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"world\",\"tool_calls\":[]}}"}}}}}}}}'
      printf '%s\n' '{{"jsonrpc":"2.0","id":3,"result":{{"stopReason":"end_turn"}}}}'
      ;;
    *'"method":"session/delete"'*)
      printf 'DELETED=%s\n' "$line" >> "$TRACE"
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
            Some("mock/m1"),
            Some("low"),
            Some(sink),
        )
        .await
        .expect("Fake OpenCode ACP run");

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
        assert!(trace.contains("\"default_agent\":\"homai-inference\""));
        assert!(trace.contains("\"model\":\"mock/m1\""));
        assert!(trace.contains("\"tools\":{\"*\":false}"));
        assert!(trace.contains("\"permission\":{\"*\":\"deny\"}"));
        assert!(trace.contains("\"title\":{\"disable\":true}"));
        assert!(trace.contains(r#""configId":"effort""#));
        assert!(trace.contains(r#""value":"low""#));
        assert!(trace.contains("REJECTED="));
        assert!(trace.contains("-32601"));
        assert!(trace.contains("DELETED="));
        assert!(trace.contains("ses_fake"));

        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "Requires authenticated OpenCode CLI and performs one model request"]
    async fn authenticated_inference_smoke() {
        let model = std::env::var("HOMAI_TEST_OPENCODE_MODEL").ok();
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
            .expect("OpenCode inference");
        assert_eq!(answer.role, "assistant");
        assert_eq!(answer.content.as_deref(), Some("Homai ready"));
        assert!(answer.tool_calls.unwrap_or_default().is_empty());
    }

    #[tokio::test]
    #[ignore = "Requires authenticated OpenCode CLI and performs one model request"]
    async fn authenticated_tool_proposal_smoke() {
        let model = std::env::var("HOMAI_TEST_OPENCODE_MODEL").ok();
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
        .expect("OpenCode proposal");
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
