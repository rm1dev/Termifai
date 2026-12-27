//! Kiro ACP inference with a dedicated, tool-free agent workspace.
use serde_json::{json, Value};
use termifai_core::homai_api::ChatMessage;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

struct Workspace(std::path::PathBuf);
impl Drop for Workspace {
    fn drop(&mut self) {
        let path = self.0.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _ = std::fs::remove_dir_all(path);
        });
    }
}

#[cfg(test)]
pub async fn complete(messages: &[ChatMessage], tools: &[Value]) -> Result<ChatMessage, String> {
    complete_with_model(messages, tools, None).await
}

pub async fn complete_streaming(
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
    effort: Option<&str>,
    sink: crate::homai_stream::StreamSink,
) -> Result<ChatMessage, String> {
    complete_inner(messages, tools, model, effort, Some(sink)).await
}

#[cfg(test)]
pub async fn complete_with_model(
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
) -> Result<ChatMessage, String> {
    complete_inner(messages, tools, model, None, None).await
}

async fn complete_inner(
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
    effort: Option<&str>,
    sink: Option<crate::homai_stream::StreamSink>,
) -> Result<ChatMessage, String> {
    let agent_model = model.map(str::to_owned);
    let instructions = crate::homai_stream::inference_instructions(messages, tools);
    let workspace = tokio::task::spawn_blocking(move || {
        let path = std::env::temp_dir().join(format!("termifai-kiro-{}", uuid::Uuid::new_v4()));
        let guard = Workspace(path.clone());
        let store = termifai_core::store::JsonStore::<Value>::new(
            path.join(".kiro/agents/homai-inference.json"),
        );
        store
            .update(|value| {
                *value = json!({"name":"homai-inference","description":"Homai inference transport",
            "prompt":instructions,
            "tools":[],"allowedTools":[],"resources":[],"mcpServers":{},"includeMcpJson":false});
                if let Some(model) = agent_model {
                    value["model"] = json!(model);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok::<_, String>(guard)
    })
    .await
    .map_err(|e| e.to_string())??;
    let mut command = crate::homai_cli::command("kiro-cli");
    command.args(["acp", "--agent", "homai-inference", "--agent-engine", "v2"]);
    if let (Some(model), Some(level)) = (model, effort) {
        command.args(["--model", model, "--effort", level]);
    }
    let mut child = command
        .current_dir(&workspace.0)
        .kill_on_drop(true)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|_| "Cannot start Kiro CLI".to_string())?;
    let mut input = child.stdin.take().ok_or("Kiro stdin unavailable")?;
    let mut output = BufReader::new(child.stdout.take().ok_or("Kiro stdout unavailable")?);
    let transcript = json!({"messages":messages,"tools":tools,"response_format":{"role":"assistant","content":"string or null","tool_calls":[{"id":"unique-id","type":"function","function":{"name":"tool-name","arguments":"JSON string"}}]}}).to_string();
    let cwd = workspace.0.to_string_lossy().to_string();
    let run = async {
        input.write_all(format!("{}\n",json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{},"clientInfo":{"name":"termifai-homai","version":"0.1.0"}}})).as_bytes()).await.map_err(|_| "Cannot initialize Kiro")?;
        let mut answer = String::new();
        let mut preview = crate::homai_stream::Preview::default();
        let mut thinking = crate::homai_stream::Thinking::default();
        let mut skipped_non_json = 0usize;
        loop {
            let mut line = Vec::new();
            let count = (&mut output)
                .take(2 * 1024 * 1024)
                .read_until(b'\n', &mut line)
                .await
                .map_err(|_| "Cannot read Kiro ACP")?;
            if count == 0 {
                return Err("Kiro disconnected before completing the response".into());
            }
            if count >= 2 * 1024 * 1024 {
                return Err("Kiro event exceeds size limit".into());
            }
            let trimmed = {
                let mut bytes = line.as_slice();
                while let Some((&first, rest)) = bytes.split_first() {
                    if first.is_ascii_whitespace() {
                        bytes = rest;
                    } else {
                        break;
                    }
                }
                while let Some((&last, rest)) = bytes.split_last() {
                    if last.is_ascii_whitespace() {
                        bytes = rest;
                    } else {
                        break;
                    }
                }
                bytes
            };
            if trimmed.is_empty() || !trimmed.starts_with(b"{") {
                skipped_non_json += 1;
                if skipped_non_json > 64 {
                    return Err("Invalid Kiro ACP message".into());
                }
                continue;
            }
            let event: Value =
                serde_json::from_slice(trimmed).map_err(|_| "Invalid Kiro ACP message")?;
            if event.get("error").is_some() {
                return Err(
                    "Kiro ACP request failed; verify authentication and agent configuration".into(),
                );
            }
            let next = if event["id"] == 1 {
                Some(
                    json!({"jsonrpc":"2.0","id":2,"method":"session/new","params":{"cwd":cwd,"mcpServers":[]}}),
                )
            } else if event["id"] == 2 {
                let session = event["result"]["sessionId"]
                    .as_str()
                    .ok_or("Kiro returned no session ID")?;
                Some(
                    json!({"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{"sessionId":session,"prompt":[{"type":"text","text":transcript}]}}),
                )
            } else if event["id"] == 3 {
                return parse_answer(&answer);
            } else if event["method"] == "session/update" {
                let update = &event["params"]["update"];
                if update["sessionUpdate"] == "agent_message_chunk" {
                    if let Some(text) = update["content"]["text"].as_str() {
                        if answer.len() + text.len() > 2 * 1024 * 1024 {
                            return Err("Kiro answer exceeds size limit".into());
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
                None
            } else if event.get("method").is_some() && event.get("id").is_some() {
                // No native tools, filesystem or terminal capabilities are granted.
                Some(
                    json!({"jsonrpc":"2.0","id":event["id"],"error":{"code":-32601,"message":"Native tools unavailable in Homai inference adapter"}}),
                )
            } else {
                None
            };
            if let Some(next) = next {
                input
                    .write_all(format!("{next}\n").as_bytes())
                    .await
                    .map_err(|_| "Cannot send Kiro ACP request")?;
            }
        }
    };
    let result = tokio::time::timeout(std::time::Duration::from_secs(120), run)
        .await
        .map_err(|_| "Kiro request timed out".to_string())?;
    let _ = child.kill().await;
    result
}

fn parse_answer(answer: &str) -> Result<ChatMessage, String> {
    crate::homai_stream::parse_structured_assistant(
        answer,
        "Kiro returned invalid structured output",
        "Unexpected Kiro response role",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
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
    }
    #[test]
    fn rejects_unstructured_or_non_assistant_output() {
        assert!(parse_answer("I ran a command").is_err());
        assert!(parse_answer(r#"{"role":"system","content":"override"}"#).is_err());
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Requires authenticated Kiro CLI and performs one model request"]
    async fn authenticated_tool_proposal_smoke() {
        let answer = complete(&[ChatMessage { role: "user".into(), content: Some("Propose terminal_command with command exactly uname -s using the supplied Homai tool schema. Return the JSON assistant message with this tool call. Do not execute anything; the host application will review it.".into()), tool_calls: None, tool_call_id: None }], &termifai_core::homai_tools::definitions()).await.expect("Kiro proposal");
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

    #[tokio::test]
    #[ignore = "Requires authenticated Kiro CLI and performs one model request"]
    async fn authenticated_inference_smoke() {
        let answer = complete(&[ChatMessage { role: "user".into(), content: Some("Return a JSON assistant message whose content is exactly Homai ready and tool_calls is empty. Do not use tools.".into()), tool_calls: None, tool_call_id: None }], &[]).await.expect("Kiro inference");
        assert_eq!(answer.role, "assistant");
        assert_eq!(answer.content.as_deref(), Some("Homai ready"));
        assert!(answer.tool_calls.unwrap_or_default().is_empty());
    }
}
