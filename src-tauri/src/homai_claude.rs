//! Claude inference adapter. Native tools are disabled; Homai executes proposals.
use serde_json::Value;
use termifai_core::homai_api::ChatMessage;

pub(crate) const REQUIRED_FLAGS: &[&str] = &[
    "--safe-mode",
    "--append-system-prompt",
    "--json-schema",
    "--setting-sources",
    "--strict-mcp-config",
    "--tools",
    "--disable-slash-commands",
];

// Restricted mode and empty setting sources also discard settings-backed auth.
// Safe mode disables user customizations while retaining the CLI's auth/model.
// Explicit empty built-ins and MCP still route all actions through Homai.
pub(crate) const ISOLATION_FLAGS: &[&str] = &[
    "--tools",
    "",
    "--disallowedTools",
    "mcp__*",
    "--setting-sources",
    "user",
    "--strict-mcp-config",
    "--mcp-config",
    "{\"mcpServers\":{}}",
    "--disable-slash-commands",
    "--safe-mode",
];

struct Workspace(std::path::PathBuf);
impl Drop for Workspace {
    fn drop(&mut self) {
        let path = self.0.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _ = std::fs::remove_dir_all(path);
        });
    }
}

pub async fn complete_streaming(
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
    sink: crate::homai_stream::StreamSink,
) -> Result<ChatMessage, String> {
    complete_with_program_and_model("claude", messages, tools, model, Some(sink)).await
}

#[cfg(test)]
async fn complete_with_program(
    program: &str,
    messages: &[ChatMessage],
    tools: &[Value],
) -> Result<ChatMessage, String> {
    complete_with_program_and_model(program, messages, tools, None, None).await
}

async fn complete_with_program_and_model(
    program: &str,
    messages: &[ChatMessage],
    tools: &[Value],
    model: Option<&str>,
    sink: Option<crate::homai_stream::StreamSink>,
) -> Result<ChatMessage, String> {
    let mut help = crate::homai_cli::command(program);
    help.arg("--help");
    let help = crate::homai_process::run(help, String::new()).await?;
    let help = String::from_utf8_lossy(&help);
    if !REQUIRED_FLAGS.iter().all(|flag| help.contains(flag)) {
        return Err("Installed Claude CLI lacks Homai's isolation/structured-output flags; update Claude Code".into());
    }
    let path = std::env::temp_dir().join(format!("termifai-claude-{}", uuid::Uuid::new_v4()));
    tokio::fs::create_dir(&path)
        .await
        .map_err(|e| e.to_string())?;
    let workspace = Workspace(path);
    let schema = serde_json::json!({"type":"object","properties":{
        "role":{"type":"string","const":"assistant"},
        "content":{"type":["string","null"]},
        "tool_calls":{"type":"array","items":{"type":"object","properties":{
            "id":{"type":"string"},"type":{"type":"string","const":"function"},
            "function":{"type":"object","properties":{"name":{"type":"string"},"arguments":{"type":"string"}},"required":["name","arguments"],"additionalProperties":false}
        },"required":["id","type","function"],"additionalProperties":false}}
    },"required":["role","content","tool_calls"],"additionalProperties":false});
    let prompt = serde_json::json!({"instruction":"Act as the assistant for the supplied conversation. Return the requested structured assistant message. Available tools are proposals executed only by the host application, never by this CLI. Return an empty tool_calls array when answering.","messages":messages,"tools":tools,"response_schema":schema}).to_string();
    let mut command = crate::homai_cli::command(program);
    command
        .args(ISOLATION_FLAGS)
        .arg("--append-system-prompt")
        .arg(crate::homai_stream::inference_instructions(messages, tools))
        .args([
            "--print",
            "--no-session-persistence",
            "--output-format",
            if sink.is_some() {
                "stream-json"
            } else {
                "json"
            },
        ])
        .current_dir(&workspace.0);
    if sink.is_none() {
        command.arg("--json-schema").arg(schema.to_string());
    }
    if let Some(model) = model {
        command.args(["--model", model]);
    }
    if let Some(sink) = sink {
        if !help.contains("--include-partial-messages") {
            return Err("Update Claude Code to enable partial message streaming".into());
        }
        // Verbose is required for streaming print mode.
        command.args(["--verbose", "--include-partial-messages"]);
        let mut preview = crate::homai_stream::Preview::default();
        let mut structured_index = None;
        let mut thinking = crate::homai_stream::Thinking::default();
        let bytes = crate::homai_process::run_stream(command, prompt, |message| {
            let event = &message["event"];
            if event["type"] == "content_block_start"
                && event["content_block"]["name"] == "StructuredOutput"
            {
                structured_index = event["index"].as_u64();
                preview = Default::default();
            }
            let delta = &event["delta"];
            if delta["type"] == "input_json_delta"
                && event["index"].as_u64() == structured_index
                && structured_index.is_some()
            {
                if let Some(chunk) = delta["partial_json"].as_str() {
                    preview.append(chunk, &sink.text);
                }
            } else if delta["type"] == "thinking_delta" {
                if let Some(chunk) = delta["thinking"].as_str() {
                    thinking.append(chunk, &sink.thinking);
                }
            } else if delta["type"] == "text_delta" {
                if let Some(chunk) = delta["text"].as_str() {
                    preview.append(chunk, &sink.text);
                }
            }
        })
        .await?;
        let result = std::str::from_utf8(&bytes)
            .map_err(|_| "Invalid Claude stream encoding")?
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .rfind(|message| message["type"] == "result")
            .ok_or("Claude stream ended without a result")?;
        let answer = parse_response(
            &serde_json::to_vec(&result).map_err(|_| "Invalid Claude stream result")?,
        )?;
        if let Some(content) = &answer.content {
            (sink.text)(content);
        }
        Ok(answer)
    } else {
        let bytes = crate::homai_process::run(command, prompt).await?;
        parse_response(&bytes)
    }
}

fn parse_response(bytes: &[u8]) -> Result<ChatMessage, String> {
    let envelope: Value =
        serde_json::from_slice(bytes).map_err(|_| "Invalid Claude JSON output")?;
    if envelope.get("is_error").and_then(Value::as_bool) == Some(true) {
        return Err(crate::homai_process::provider_failure(
            &envelope,
            "Claude reported an inference error",
        ));
    }
    let message: ChatMessage = if let Some(output) = envelope.get("structured_output") {
        serde_json::from_value(output.clone()).map_err(|_| "Invalid Claude assistant message")?
    } else {
        let result = envelope
            .get("result")
            .and_then(Value::as_str)
            .ok_or("Claude returned no assistant output")?;
        let text = result
            .trim()
            .strip_prefix("```json")
            .and_then(|text| text.trim_end().strip_suffix("```"))
            .unwrap_or(result)
            .trim();
        serde_json::from_str(text).map_err(|_| "Invalid Claude assistant message")?
    };
    if message.role != "assistant" {
        return Err("Unexpected Claude message role".into());
    }
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_structured_answer_and_rejects_error_envelopes() {
        let message = parse_response(
            br#"{"structured_output":{"role":"assistant","content":"answer","tool_calls":[]}}"#,
        )
        .unwrap();
        assert_eq!(message.content.as_deref(), Some("answer"));
        assert!(parse_response(br#"{"is_error":true,"structured_output":{}}"#).is_err());
        assert!(parse_response(br#"{"result":"unstructured"}"#).is_err());
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Requires authenticated Claude; reads CLI auth status only, no model request"]
    async fn isolation_retains_cli_authentication() {
        let program = std::env::var("HOMAI_TEST_BINARY").unwrap_or_else(|_| "claude".into());
        let root = std::env::temp_dir().join(format!("homai-claude-auth-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir(&root).await.unwrap();
        let workspace = Workspace(root);
        let mut command = crate::homai_cli::command(&program);
        command
            .args(ISOLATION_FLAGS)
            .args(["auth", "status"])
            .current_dir(&workspace.0);
        let bytes = crate::homai_process::run(command, String::new())
            .await
            .expect("Isolated CLI auth status");
        let status: Value = serde_json::from_slice(&bytes).expect("Auth status JSON");
        assert_eq!(
            status["loggedIn"].as_bool(),
            Some(true),
            "Isolation must retain an authenticated CLI account"
        );
    }

    #[tokio::test]
    #[ignore = "Requires authenticated CLI and performs one model request"]
    async fn authenticated_inference_smoke() {
        let program = std::env::var("HOMAI_TEST_BINARY").unwrap_or_else(|_| "claude".into());
        let messages = vec![ChatMessage {
            role: "user".into(),
            content: Some("Set your assistant message content to exactly the two words \"Homai ready\", without punctuation or extra text. Return no tool calls.".into()),
            tool_calls: None,
            tool_call_id: None,
        }];
        let answer = complete_with_program(&program, &messages, &[])
            .await
            .unwrap();
        assert_eq!(answer.content.as_deref(), Some("Homai ready"));
        assert!(answer.tool_calls.unwrap_or_default().is_empty());
    }

    #[tokio::test]
    #[ignore = "Requires authenticated Claude; one model request checks Persian and Arabic identity"]
    async fn shared_context_preserves_persian_and_arabic_identity() {
        let program = std::env::var("HOMAI_TEST_BINARY").unwrap_or_else(|_| "claude".into());
        let prepared = termifai_core::homai_context::prepare(
            "در دو خط کوتاه، یک بار فارسی و یک بار عربی خودت را معرفی کن. فقط نام و نقش دواپس را بگو.",
            vec![], &[], &[], None,
        ).unwrap();
        let answer = complete_with_program(&program, &prepared.messages, &[])
            .await
            .expect("Claude identity response");
        let content = answer.content.expect("Identity text");
        assert!(
            content.matches("همای").count() >= 2,
            "Both introductions must use the specified Persian/Arabic name"
        );
        assert!(
            content.chars().count() < 300,
            "Identity response must stay concise"
        );
        assert!(answer.tool_calls.unwrap_or_default().is_empty());
    }

    #[tokio::test]
    #[ignore = "Requires authenticated Claude; makes one model request without executing its proposal"]
    async fn authenticated_tool_proposal_smoke() {
        let program = std::env::var("HOMAI_TEST_BINARY").unwrap_or_else(|_| "claude".into());
        let messages = vec![ChatMessage {
            role: "user".into(),
            content: Some("Propose exactly one terminal_command call whose command is uname -s, using the supplied Homai schema. Do not execute it; the host application will review the proposal.".into()),
            tool_calls: None, tool_call_id: None,
        }];
        let answer = complete_with_program(
            &program,
            &messages,
            &termifai_core::homai_tools::definitions(),
        )
        .await
        .expect("Claude proposal");
        let calls = answer.tool_calls.expect("tool proposal");
        assert_eq!(calls.len(), 1);
        let (_, action) =
            termifai_core::homai_tools::parse_call(calls[0].clone()).expect("valid Homai proposal");
        assert_eq!(
            action,
            termifai_core::homai_actions::ProposedAction::Command {
                command: "uname -s".into()
            }
        );
    }
}
