//! Codex inference transport with native execution features disabled.
use serde_json::{json, Value};
use termifai_core::homai_api::ChatMessage;
pub(crate) const REQUIRED_FLAGS: &[&str] = &[
    "--ignore-user-config",
    "--ignore-rules",
    "--ephemeral",
    "--skip-git-repo-check",
    "--sandbox",
    "--json",
    "--disable",
];

fn configured_model(contents: &str) -> Result<Option<String>, String> {
    let config: toml::Value =
        toml::from_str(contents).map_err(|_| "Invalid Codex configuration".to_string())?;
    if config
        .get("model_provider")
        .and_then(toml::Value::as_str)
        .is_some_and(|provider| provider != "openai")
    {
        return Err("Homai's isolated Codex adapter does not import custom provider settings; configure that server through Homai's OpenAI-compatible API provider".into());
    }
    Ok(config
        .get("model")
        .and_then(toml::Value::as_str)
        .map(str::to_string))
}

#[cfg(test)]
struct Workspace(std::path::PathBuf);
#[cfg(test)]
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
pub async fn complete(messages: &[ChatMessage], tools: &[Value]) -> Result<ChatMessage, String> {
    complete_with_model(messages, tools, None).await
}

#[cfg(test)]
pub async fn complete_with_model(
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
) -> Result<ChatMessage, String> {
    let mut help = crate::homai_cli::command("codex");
    help.args(["exec", "--help"]);
    let help = crate::homai_process::run(help, String::new()).await?;
    let help = String::from_utf8_lossy(&help);
    if !REQUIRED_FLAGS.iter().all(|flag| help.contains(flag)) {
        return Err(
            "Installed Codex CLI lacks Homai's isolation/output flags; update Codex CLI".into(),
        );
    }
    let workspace = tokio::task::spawn_blocking(|| {
        let path = std::env::temp_dir().join(format!("termifai-codex-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).map_err(|e| e.to_string())?;
        Ok::<_, String>(Workspace(path))
    })
    .await
    .map_err(|e| e.to_string())??;
    let configured_model = tokio::task::spawn_blocking(|| {
        let home = std::env::var_os("CODEX_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .or_else(|| std::env::var_os("USERPROFILE"))
                    .map(|home| std::path::PathBuf::from(home).join(".codex"))
            });
        let Some(path) = home.map(|path| path.join("config.toml")) else {
            return Ok(None);
        };
        let contents = match std::fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("Cannot read Codex model configuration".to_string()),
        };
        configured_model(&contents)
    })
    .await
    .map_err(|e| e.to_string())??;
    let prompt = json!({"instruction":"You are an inference engine for Homai. Return only a JSON object with role=assistant, content (string or null), and tool_calls (array). Never execute native tools. Supplied tools are proposals for the host application. Each call has id, type=function, function={name,arguments}, where arguments is a JSON string. Return empty tool_calls for a final answer.","messages":messages,"tools":tools}).to_string();
    let mut command = crate::homai_cli::command("codex");
    command.args([
        "exec",
        "--ignore-user-config",
        "--ignore-rules",
        "--ephemeral",
        "--skip-git-repo-check",
        "--sandbox",
        "read-only",
        "--json",
        "--color",
        "never",
    ]);
    if let Some(model) = model.or(configured_model.as_deref()) {
        command.args(["--model", model]);
    }
    for feature in [
        "shell_tool",
        "unified_exec",
        "code_mode",
        "code_mode_host",
        "apps",
        "plugins",
        "hooks",
        "multi_agent",
        "view_image",
        "image_generation",
        "browser_use",
        "computer_use",
        "memories",
        "skill_search",
    ] {
        command.args(["--disable", feature]);
    }
    command.args([
        "-c",
        "web_search=\"disabled\"",
        "-c",
        "features.skip_host_skill_discovery=true",
        "-",
    ]);
    command.current_dir(&workspace.0);
    let bytes = crate::homai_process::run(command, prompt).await?;
    parse_output(&bytes)
}

fn failure_message(event: &Value) -> String {
    let detail = event
        .pointer("/error/message")
        .or_else(|| event.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let message = if detail.contains("rate limit")
        || detail.contains("usage limit")
        || detail.contains("quota exceeded")
    {
        "Codex rate limit or quota exceeded"
    } else if detail.contains("failed to authenticate")
        || detail.contains("not authenticated")
        || detail.contains("not logged in")
        || detail.contains("refresh token")
    {
        "Codex authentication expired or missing; sign in using Codex CLI"
    } else if detail.contains("stream disconnected")
        || detail.contains("connection closed")
        || detail.contains("connection reset")
        || detail.contains("timed out")
        || detail.contains("error sending request")
    {
        "Codex connection failed or timed out; check provider connectivity"
    } else {
        "Codex inference failed"
    };
    message.into()
}

fn parse_output(bytes: &[u8]) -> Result<ChatMessage, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "Invalid Codex output encoding")?;
    let mut answer = None;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let event: Value = serde_json::from_str(line).map_err(|_| "Invalid Codex event")?;
        if event["type"] == "error" || event["type"] == "turn.failed" {
            return Err(failure_message(&event));
        }
        if event["type"] == "item.completed" && event["item"]["type"] == "agent_message" {
            answer = event["item"]["text"].as_str().map(str::to_string);
        }
    }
    let answer = answer.ok_or("Codex returned no assistant response")?;
    crate::homai_stream::parse_structured_assistant(
        &answer,
        "Codex returned invalid structured response",
        "Unexpected Codex response role",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reasoning_is_a_per_turn_override() {
        let turn = turn_start("thread", "text", Some("low"));
        assert_eq!(turn["method"], "turn/start");
        assert_eq!(turn["params"]["effort"], "low");
        assert!(turn_start("thread", "text", None)["params"]
            .get("effort")
            .is_none());
    }

    #[test]
    fn custom_provider_model_is_not_sent_to_default_provider() {
        assert_eq!(
            configured_model("model = 'example'\nmodel_provider = 'openai'")
                .unwrap()
                .as_deref(),
            Some("example")
        );
        assert_eq!(configured_model("").unwrap(), None);
        let error = configured_model("model = 'private-model'\nmodel_provider = 'private-server'")
            .unwrap_err();
        assert!(error.contains("custom provider"));
        assert!(!error.contains("private-server"));
        assert!(!error.contains("private-model"));
    }
    #[test]
    fn nonfatal_items_do_not_mask_a_valid_answer_but_fatal_events_do() {
        let answer = json!({"type":"item.completed","item":{"type":"agent_message","text":json!({"role":"assistant","content":"ready","tool_calls":[]}).to_string()}}).to_string();
        let recoverable = format!(
            "{}\n{answer}",
            json!({"type":"item.completed","item":{"type":"error","message":"temporary item failure"}})
        );
        assert_eq!(
            parse_output(recoverable.as_bytes())
                .unwrap()
                .content
                .as_deref(),
            Some("ready")
        );
        let failed = format!(
            "{answer}\n{}",
            json!({"type":"turn.failed","error":{"message":"stream disconnected private-value"}})
        );
        let error = parse_output(failed.as_bytes()).unwrap_err();
        assert!(error.contains("connection failed"));
        assert!(!error.contains("private-value"));
    }
    #[test]
    fn provider_error_details_are_classified_without_echoing_them() {
        assert!(
            failure_message(&json!({"message":"Usage limit reached secret"})).contains("quota")
        );
        assert!(
            failure_message(&json!({"error":{"message":"refresh token expired secret"}}))
                .contains("sign in")
        );
        assert_eq!(
            failure_message(&json!({"message":"private-value"})),
            "Codex inference failed"
        );
    }
    #[test]
    fn parses_final_message_from_event_stream() {
        let event = json!({"type":"item.completed","item":{"type":"agent_message","text":json!({"role":"assistant","content":"ready","tool_calls":[]}).to_string()}});
        assert_eq!(
            parse_output(event.to_string().as_bytes())
                .unwrap()
                .content
                .as_deref(),
            Some("ready")
        );
        assert!(parse_output(b"{\"type\":\"turn.failed\"}").is_err());
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Requires authenticated Codex; evaluates one public DevOps question with actual upstream context"]
    async fn skill_backed_docker_build_review() {
        let prompt = "در Dockerfile چندمرحله‌ای Node.js، اجرای npm ci --only=production قبل از npm run build چه ریسکی دارد؟ فقط سه خط فنی بده: علت، اصلاح مرحله build و اصلاح image نهایی. هیچ فرمانی اجرا نکن.";
        let prepared =
            termifai_core::homai_context::prepare(prompt, vec![], &[], &[], None).unwrap();
        assert!(prepared.skills.iter().any(|id| id == "devops-engineer"));
        assert!(prepared
            .references
            .iter()
            .any(|path| path.ends_with("docker-patterns.md")));
        let answer = complete(&prepared.messages, &[])
            .await
            .expect("Skill-backed Codex answer");
        assert!(answer.tool_calls.unwrap_or_default().is_empty());
        let content = answer.content.expect("Technical answer");
        assert!(!content.trim().is_empty());
        assert!(
            content.chars().count() <= 1200,
            "Keep the technical answer concise"
        );
        println!("Skill-backed public Docker review:\n{content}");
    }

    #[tokio::test]
    #[ignore = "Requires authenticated Codex; evaluates three public DevOps questions with actual upstream context"]
    async fn skill_backed_sre_monitoring_and_terraform_reviews() {
        let cases = [
            ("SRE", "برای SLO دسترس‌پذیری 99.9% در یک ماه دقیقاً 30روزه، error budget زمانی چند دقیقه است؟ فرمول و نتیجه را در حداکثر سه خط فنی فارسی بنویس. این یک مثال فرضی است؛ هیچ فرمانی اجرا نکن.", "sre-engineer", Some("error-budget-policy.md")),
            ("Monitoring", "در Prometheus برای متریک request_duration از raw URL مثل /users/1234/orders/99 و user_id به‌عنوان label استفاده شده است. در سه خط فنی فارسی خطر و جایگزین مناسب را بگو. هیچ فرمانی اجرا نکن.", "monitoring-expert", Some("prometheus-metrics.md")),
            ("Terraform", "در Terraform برای متغیر secret فقط sensitive=true گذاشته‌ایم. آیا این کار state را رمزگذاری می‌کند؟ در حداکثر سه خط فنی فارسی پاسخ و اقدام درست را بگو. هیچ فرمانی اجرا نکن.", "terraform-style-guide", None),
        ];
        for (label, prompt, skill, reference) in cases {
            let prepared =
                termifai_core::homai_context::prepare(prompt, vec![], &[], &[], None).unwrap();
            assert!(prepared.skills.iter().any(|id| id == skill));
            if let Some(reference) = reference {
                assert!(prepared
                    .references
                    .iter()
                    .any(|path| path.ends_with(reference)));
            }
            let answer = complete(&prepared.messages, &[])
                .await
                .expect("Skill-backed Codex answer");
            assert!(answer.tool_calls.unwrap_or_default().is_empty());
            let content = answer.content.expect("Technical answer");
            assert!(!content.trim().is_empty());
            assert!(
                content.chars().count() <= 1200,
                "Keep the technical answer concise"
            );
            println!("Skill-backed public {label} review:\n{content}");
        }
    }

    #[tokio::test]
    #[ignore = "Requires authenticated Codex CLI and performs one model request"]
    async fn authenticated_inference_smoke() {
        let answer = complete(&[ChatMessage { role: "user".into(), content: Some("Return a JSON assistant message with content exactly Homai ready and empty tool_calls. No tools.".into()), tool_calls: None, tool_call_id: None }], &[]).await.expect("Codex inference");
        assert_eq!(answer.content.as_deref(), Some("Homai ready"));
        assert!(answer.tool_calls.unwrap_or_default().is_empty());
    }
}

fn turn_start(thread: &str, prompt: &str, effort: Option<&str>) -> Value {
    let mut params = json!({"threadId":thread,"input":[{"type":"text","text":prompt}],"outputSchema":crate::homai_stream::assistant_response_schema()});
    if let Some(level) = effort {
        params["effort"] = json!(level);
    }
    json!({"id":3,"method":"turn/start","params":params})
}

/// App-server exposes true agent-message deltas; exec JSONL only has completed items.
pub async fn complete_streaming(
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
    effort: Option<&str>,
    sink: crate::homai_stream::StreamSink,
) -> Result<ChatMessage, String> {
    use crate::homai_rpc::{RpcProcess, Workspace};
    let workspace = Workspace::new().await?;
    let configured = tokio::task::spawn_blocking(|| {
        let home = std::env::var_os("CODEX_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .or_else(|| std::env::var_os("USERPROFILE"))
                    .map(|home| std::path::PathBuf::from(home).join(".codex"))
            });
        let contents = match home.map(|home| std::fs::read_to_string(home.join("config.toml"))) {
            Some(Ok(contents)) => contents,
            Some(Err(error)) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err("Cannot read Codex model configuration".to_string())
            }
            _ => String::new(),
        };
        let model = configured_model(&contents)?;
        Ok::<_, String>(model)
    })
    .await
    .map_err(|e| e.to_string())??;
    let mut command = crate::homai_cli::command("codex");
    command.arg("app-server");
    for feature in [
        "shell_tool",
        "unified_exec",
        "code_mode",
        "code_mode_host",
        "apps",
        "plugins",
        "hooks",
        "multi_agent",
        "view_image",
        "image_generation",
        "browser_use",
        "computer_use",
        "memories",
        "skill_search",
    ] {
        command.args(["--disable", feature]);
    }
    command.args([
        "-c",
        "web_search=\"disabled\"",
        "-c",
        "features.skip_host_skill_discovery=true",
        "-c",
        "project_doc_max_bytes=0",
        "-c",
        "developer_instructions=\"\"",
        "-c",
        "mcp_servers={}",
    ]);
    command.current_dir(&workspace.0);
    let mut process = RpcProcess::spawn(command)?;
    let instructions = crate::homai_stream::inference_instructions(messages, tools);
    let prompt = json!({"instruction":"Return only a JSON assistant message with role=assistant, content, and tool_calls. Never execute native tools. All supplied tool definitions are proposals for Homai, never native capabilities.","messages":messages,"tools":tools}).to_string();
    let result = tokio::time::timeout(std::time::Duration::from_secs(120), async {
        process.send(json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"termifai_homai","version":"1.0"}}})).await?;
        let mut answer = String::new();
        let mut preview = crate::homai_stream::Preview::default();
        let mut thinking = crate::homai_stream::Thinking::default();
        loop {
            let event = process.next().await?;
            if event.get("error").is_some() { return Err(failure_message(&event)); }
            if event["id"] == 1 {
                process.send(json!({"method":"initialized","params":{}})).await?;
                process.send(json!({"id":2,"method":"thread/start","params":{"cwd":workspace.0,"model":model.or(configured.as_deref()),"ephemeral":true,"sandbox":"read-only","approvalPolicy":"on-request","baseInstructions":instructions,"config":{"web_search":"disabled","project_doc_max_bytes":0,"features.skip_host_skill_discovery":true}}})).await?;
            } else if event["id"] == 2 {
                let thread = event["result"]["thread"]["id"].as_str().ok_or("Codex returned no thread ID")?;
                process.send(turn_start(thread, &prompt, effort)).await?;
            } else if event["method"] == "item/agentMessage/delta" {
                if let Some(delta) = event["params"]["delta"].as_str() {
                    if answer.len().saturating_add(delta.len()) > 2 * 1024 * 1024 { return Err("Codex response exceeds size limit".into()); }
                    answer.push_str(delta); preview.append(delta, &sink.text);
                }
            } else if event["method"] == "item/reasoning/summaryTextDelta" {
                if let Some(delta) = event["params"]["delta"].as_str() { thinking.append(delta, &sink.thinking); }
            } else if event["method"] == "item/reasoning/summaryPartAdded" {
                thinking.append("\n\n", &sink.thinking);
            } else if event["method"] == "item/completed" && event["params"]["item"]["type"] == "agentMessage" {
                if let Some(text) = event["params"]["item"]["text"].as_str() { answer = text.into(); }
            } else if event["method"] == "turn/completed" {
                if event["params"]["turn"]["status"] != "completed" { return Err(failure_message(&event["params"]["turn"])); }
                let message = parse_output(json!({"type":"item.completed","item":{"type":"agent_message","text":answer}}).to_string().as_bytes())?;
                if let Some(content) = &message.content { (sink.text)(content); }
                return Ok(message);
            } else if event.get("method").is_some() && event.get("id").is_some() {
                // Never approve a native command, edit, or MCP request.
                return Err("Codex requested a native capability unavailable in Homai".into());
            }
        }
    }).await.map_err(|_| "Codex streaming request timed out".to_string())?;
    process.stop().await;
    result
}
