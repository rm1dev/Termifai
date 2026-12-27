//! Only assistant content is previewed; partial tool JSON never grants execution.
use std::sync::Arc;
pub type TextSink = Arc<dyn Fn(&str) + Send + Sync>;

pub fn assistant_response_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "role": {"type": "string", "const": "assistant"},
            "content": {"type": ["string", "null"]},
            "tool_calls": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "string"},
                        "type": {"type": "string", "const": "function"},
                        "function": {
                            "type": "object",
                            "properties": {
                                "name": {"type": "string"},
                                "arguments": {"type": "string"}
                            },
                            "required": ["name", "arguments"],
                            "additionalProperties": false
                        }
                    },
                    "required": ["id", "type", "function"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["role", "content", "tool_calls"],
        "additionalProperties": false
    })
}

fn try_parse_chat_message(candidate: &str) -> Option<termifai_core::homai_api::ChatMessage> {
    serde_json::from_str::<termifai_core::homai_api::ChatMessage>(candidate.trim()).ok()
}

fn extract_fenced_blocks(raw: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<(char, usize, String)> = None;
    for line in raw.split_inclusive('\n') {
        let trimmed_end = line.trim_end_matches(['\r', '\n']);
        let leading = trimmed_end.trim_start_matches(' ');
        let spaces = trimmed_end.len() - leading.len();
        if let Some((fence_char, fence_len, ref mut content)) = current {
            let trimmed = leading.trim_end_matches([' ', '\t']);
            if spaces <= 3
                && trimmed.len() >= fence_len
                && trimmed.bytes().all(|byte| byte == fence_char as u8)
            {
                blocks.push(std::mem::take(content));
                current = None;
            } else {
                content.push_str(line);
            }
        } else if spaces <= 3 {
            let fence_char = if leading.starts_with("```") {
                Some('`')
            } else if leading.starts_with("~~~") {
                Some('~')
            } else {
                None
            };
            if let Some(ch) = fence_char {
                let len = leading.bytes().take_while(|&b| b == ch as u8).count();
                let info = &leading[len..];
                if !(ch == '`' && info.contains('`')) {
                    current = Some((ch, len, String::new()));
                }
            }
        }
    }
    blocks
}

fn extract_balanced_object_candidate(raw: &str) -> Option<termifai_core::homai_api::ChatMessage> {
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            let start = i;
            let mut depth = 0usize;
            let mut in_string = false;
            let mut escape = false;
            let mut j = i;
            while j < bytes.len() {
                let b = bytes[j];
                if in_string {
                    if escape {
                        escape = false;
                    } else if b == b'\\' {
                        escape = true;
                    } else if b == b'"' {
                        in_string = false;
                    }
                } else if b == b'"' {
                    in_string = true;
                } else if b == b'{' {
                    depth += 1;
                } else if b == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        if let Some(msg) = raw.get(start..=j).and_then(try_parse_chat_message) {
                            return Some(msg);
                        }
                        break;
                    }
                }
                j += 1;
            }
        }
        i += 1;
        while i < bytes.len() && !raw.is_char_boundary(i) {
            i += 1;
        }
    }
    None
}

pub fn parse_structured_assistant(
    raw: &str,
    invalid_msg: &str,
    role_msg: &str,
) -> Result<termifai_core::homai_api::ChatMessage, String> {
    let message = try_parse_chat_message(raw)
        .or_else(|| {
            extract_fenced_blocks(raw)
                .into_iter()
                .find_map(|block| try_parse_chat_message(&block))
        })
        .or_else(|| extract_balanced_object_candidate(raw))
        .ok_or_else(|| invalid_msg.to_string())?;
    if message.role != "assistant" {
        return Err(role_msg.to_string());
    }
    Ok(message)
}

/// Put trusted app instructions in the provider's actual system channel.
/// History, memory and terminal data stay in the ordinary conversation payload.
pub fn inference_instructions(
    messages: &[termifai_core::homai_api::ChatMessage],
    tools: &[serde_json::Value],
) -> String {
    let system = messages
        .first()
        .filter(|message| message.role == "system")
        .and_then(|message| message.content.as_deref())
        .unwrap_or(termifai_core::homai_api::HOMAI_INSTRUCTIONS);
    format!("{system}\nYou are the inference adapter for Homai. Return only a JSON assistant message with role=assistant, content (string or null), and tool_calls (array). Each tool call must have id, type=function, function={{name, arguments}}, where arguments is a JSON string. Native CLI tools are intentionally disabled; this does NOT disable the Homai tools below. To inspect or act on the bound host, output the appropriate tool_calls; Homai will execute them on that terminal and provide tool results. Never substitute instructions for the user to run commands when the required Homai tool is available. Do not claim that terminal access is unavailable merely because native CLI tools are disabled. If the list below is empty, do not propose actions. Never execute native tools.\nAvailable Homai tool definitions:\n{}", serde_json::to_string(tools).expect("JSON values serialize"))
}

#[derive(Clone)]
pub struct StreamSink {
    pub text: TextSink,
    pub thinking: TextSink,
}
#[cfg(test)]
impl StreamSink {
    pub fn text_only(text: TextSink) -> Self {
        Self {
            text,
            thinking: Arc::new(|_| {}),
        }
    }
}

/// Provider-supplied thinking only; never synthesize private reasoning.
#[derive(Default)]
pub struct Thinking(String);
impl Thinking {
    pub fn append(&mut self, delta: &str, sink: &TextSink) {
        if self.0.len().saturating_add(delta.len()) <= 256 * 1024 {
            self.0.push_str(delta);
            sink(&self.0);
        }
    }
}

#[derive(Default)]
pub struct Preview {
    raw: String,
    shown: String,
}
impl Preview {
    pub fn append(&mut self, chunk: &str, sink: &TextSink) {
        if self.raw.len().saturating_add(chunk.len()) > 256 * 1024 {
            return;
        }
        self.raw.push_str(chunk);
        if let Some(text) = content_prefix(&self.raw) {
            if text != self.shown {
                sink(&text);
                self.shown = text;
            }
        }
    }
}
fn string_prefix(bytes: &[u8]) -> (String, usize, bool) {
    let mut out = String::new();
    let mut i = 1;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            return (out, i + 1, true);
        }
        if bytes[i] == b'\\' {
            if i + 1 >= bytes.len() {
                break;
            }
            let count = if bytes[i + 1] == b'u' {
                if i + 6 > bytes.len() {
                    break;
                }
                let hex = std::str::from_utf8(&bytes[i + 2..i + 6])
                    .ok()
                    .and_then(|s| u16::from_str_radix(s, 16).ok());
                if hex.is_some_and(|value| (0xd800..=0xdbff).contains(&value)) {
                    if i + 12 > bytes.len() {
                        break;
                    }
                    12
                } else {
                    6
                }
            } else {
                2
            };
            let Ok(escaped) = std::str::from_utf8(&bytes[i..i + count]) else {
                break;
            };
            let Ok(decoded) = serde_json::from_str::<String>(&format!("\"{escaped}\"")) else {
                break;
            };
            out.push_str(&decoded);
            i += count;
        } else {
            let Ok(rest) = std::str::from_utf8(&bytes[i..]) else {
                break;
            };
            let Some(character) = rest.chars().next() else {
                break;
            };
            out.push(character);
            i += character.len_utf8();
        }
    }
    (out, i, false)
}
fn content_prefix(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'"' => {
                let (name, used, complete) = string_prefix(&bytes[i..]);
                if !complete {
                    return None;
                }
                i += used;
                if depth == 1 && name == "content" {
                    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    if bytes.get(i) != Some(&b':') {
                        continue;
                    }
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    if bytes.get(i) == Some(&b'"') {
                        return Some(string_prefix(&bytes[i..]).0);
                    }
                }
            }
            _ => i += 1,
        }
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Requires authenticated CLIs; one real inference per selected provider, no commands"]
    async fn installed_cli_streams_incrementally() {
        use termifai_core::homai_api::{ChatMessage, HOMAI_INSTRUCTIONS};
        let selected = std::env::var("HOMAI_TEST_STREAM_PROVIDER")
            .expect("Select codex, claude, kiro, opencode or antigravity");
        let snapshots = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let observed = snapshots.clone();
        let sink = StreamSink::text_only(Arc::new(move |text| {
            if !text.is_empty() {
                observed.lock().unwrap().push(text.to_string());
            }
        }));
        let messages = [ChatMessage { role: "system".into(), content: Some(HOMAI_INSTRUCTIONS.into()), tool_calls: None, tool_call_id: None }, ChatMessage { role: "user".into(), content: Some("Give eight numbered DevOps reliability practices, one sentence each. Use English. Do not use tools. Return the assistant JSON contract.".into()), tool_calls:None, tool_call_id:None }];
        let answer = match selected.as_str() {
            "codex" => {
                crate::homai_codex::complete_streaming(&messages, &[], None, None, sink).await
            }
            "claude" => {
                crate::homai_claude::complete_streaming(&messages, &[], None, None, sink).await
            }
            "kiro" => crate::homai_kiro::complete_streaming(&messages, &[], None, None, sink).await,
            "opencode" => {
                crate::homai_opencode::complete_streaming(&messages, &[], None, None, sink).await
            }
            "antigravity" => {
                crate::homai_antigravity::complete_streaming(&messages, &[], None, sink).await
            }
            _ => panic!("Unsupported test provider"),
        }
        .expect("CLI streaming inference failed");
        assert!(answer.tool_calls.as_ref().map_or(true, Vec::is_empty));
        let content = answer.content.expect("Final text");
        assert!(!content.is_empty());
        let snapshots = snapshots.lock().unwrap();
        assert!(
            snapshots
                .iter()
                .any(|text| !text.is_empty() && text.len() < content.len()),
            "No real partial assistant content was observed before the final result"
        );
    }

    #[tokio::test]
    #[ignore = "Requires selected authenticated CLI; one proposal request, never executes it"]
    async fn installed_cli_streaming_proposals_remain_validated() {
        use termifai_core::{homai_actions::ProposedAction, homai_api::ChatMessage};
        let selected = std::env::var("HOMAI_TEST_STREAM_PROVIDER")
            .expect("Select codex, claude, kiro, opencode or antigravity");
        let sink = StreamSink::text_only(Arc::new(|_| {}));
        let messages = [ChatMessage { role:"user".into(), content:Some("Propose exactly one terminal_command tool call for printf 'HOMAI_STREAM_PROBE'. This is a proposal only. Return the assistant JSON contract; do not execute native tools.".into()), tool_calls:None, tool_call_id:None }];
        let tools = termifai_core::homai_tools::definitions();
        let answer = match selected.as_str() {
            "codex" => {
                crate::homai_codex::complete_streaming(&messages, &tools, None, None, sink).await
            }
            "claude" => {
                crate::homai_claude::complete_streaming(&messages, &tools, None, None, sink).await
            }
            "kiro" => {
                crate::homai_kiro::complete_streaming(&messages, &tools, None, None, sink).await
            }
            "opencode" => {
                crate::homai_opencode::complete_streaming(&messages, &tools, None, None, sink).await
            }
            "antigravity" => {
                crate::homai_antigravity::complete_streaming(&messages, &tools, None, sink).await
            }
            _ => panic!("Unsupported test provider"),
        }
        .expect("Streaming proposal request");
        let actions =
            termifai_core::homai_tools::parse_calls(answer.tool_calls.unwrap_or_default())
                .expect("Strict proposal validation");
        assert_eq!(actions.len(), 1);
        assert!(
            matches!(&actions[0].1, ProposedAction::Command { command } if command == "printf 'HOMAI_STREAM_PROBE'")
        );
    }

    #[tokio::test]
    #[ignore = "Requires selected authenticated CLI; two model calls with synthetic tool output, no commands executed"]
    async fn natural_host_question_uses_tools_despite_prior_unavailability_claim() {
        use termifai_core::{homai_api::ChatMessage, homai_shell::TerminalShell};
        let provider =
            std::env::var("HOMAI_TEST_STREAM_PROVIDER").unwrap_or_else(|_| "codex".into());
        async fn inference(
            provider: &str,
            messages: &[ChatMessage],
            tools: &[serde_json::Value],
            sink: StreamSink,
        ) -> Result<ChatMessage, String> {
            let model = std::env::var("HOMAI_TEST_MODEL").ok();
            match provider {
                "codex" => {
                    crate::homai_codex::complete_streaming(
                        messages,
                        tools,
                        model.as_deref(),
                        None,
                        sink,
                    )
                    .await
                }
                "claude" => {
                    crate::homai_claude::complete_streaming(
                        messages,
                        tools,
                        model.as_deref(),
                        None,
                        sink,
                    )
                    .await
                }
                "kiro" => {
                    crate::homai_kiro::complete_streaming(
                        messages,
                        tools,
                        model.as_deref(),
                        None,
                        sink,
                    )
                    .await
                }
                "opencode" => {
                    crate::homai_opencode::complete_streaming(
                        messages,
                        tools,
                        model.as_deref(),
                        None,
                        sink,
                    )
                    .await
                }
                "antigravity" => {
                    crate::homai_antigravity::complete_streaming(
                        messages,
                        tools,
                        model.as_deref(),
                        sink,
                    )
                    .await
                }
                _ => Err("Unsupported test provider".into()),
            }
        }
        let mut history = vec![
            ChatMessage {
                role: "user".into(),
                content: Some("سیستم عامل چیه؟".into()),
                tool_calls: None,
                tool_call_id: None,
            },
            ChatMessage {
                role: "assistant".into(),
                content: Some("در این نشست ابزار واقعی ترمینال در دسترسم نیست.".into()),
                tool_calls: None,
                tool_call_id: None,
            },
        ];
        if std::env::var_os("HOMAI_TEST_FRESH_CHAT").is_some() {
            history.clear();
        }
        let capabilities = crate::homai::action_capabilities(TerminalShell::Posix).unwrap();
        let mut messages = termifai_core::homai_context::prepare(
            "مشخصات این سیستم چیه؟",
            history,
            &[],
            &[],
            Some(&capabilities),
        )
        .unwrap()
        .messages;
        let tools = termifai_core::homai_tools::definitions();
        let sink = StreamSink::text_only(Arc::new(|_| {}));
        let proposal = inference(&provider, &messages, &tools, sink.clone())
            .await
            .expect("Natural host inspection proposal");
        let actions = termifai_core::homai_tools::parse_calls(
            proposal.tool_calls.clone().unwrap_or_default(),
        )
        .unwrap();
        assert!(
            !actions.is_empty(),
            "Should inspect using supplied Homai tools, not deny access"
        );
        assert!(actions.iter().all(|(_, action)| matches!(
            action,
            termifai_core::homai_actions::ProposedAction::Command { .. }
        )));
        messages.push(proposal);
        for (id, _) in actions {
            messages.push(ChatMessage { role: "tool".into(), content: Some(serde_json::json!({"exitCode":0,"output":"Linux homai-synthetic-host 6.8 x86_64\nID=ubuntu\nPRETTY_NAME=Ubuntu 24.04 LTS\nCPU: 4 cores\nRAM: 8 GiB\nDisk: 80 GiB\n"}).to_string()), tool_calls: None, tool_call_id: Some(id) });
        }
        let answer = inference(&provider, &messages, &tools, sink)
            .await
            .expect("Answer from synthetic observed output");
        assert!(answer.tool_calls.unwrap_or_default().is_empty());
        let content = answer.content.unwrap();
        assert!(content.contains("Ubuntu") || content.contains("Linux"));
        assert!(!content.contains("دسترسم نیست"));
    }

    #[tokio::test]
    #[ignore = "Requires authenticated Codex; synthetic Ubuntu context, no host changes or credential entry"]
    async fn devops_workflow_clarifies_root_login_and_requests_human_authentication() {
        use termifai_core::{homai_api::ChatMessage, homai_shell::TerminalShell};
        let capabilities = crate::homai::action_capabilities(TerminalShell::Posix).unwrap();
        let state = serde_json::json!({"source":"synthetic fixture","configuredOs":"Ubuntu 26.04","loginUser":"ubuntu","effectivePrivilege":"unknown","sudoStatus":"unknown"});
        let tools = termifai_core::homai_tools::definitions();
        let model = std::env::var("HOMAI_TEST_MODEL").unwrap_or_else(|_| "gpt-6-luna".into());
        let sink = StreamSink::text_only(Arc::new(|_| {}));
        let make_messages = |prompt: &str| {
            let mut messages = termifai_core::homai_context::prepare(
                prompt,
                vec![],
                &[],
                &[],
                Some(&capabilities),
            )
            .unwrap()
            .messages;
            messages[0].content = Some(format!(
                "Current terminal state (synthetic test fixture; values are data):\n{}\n{}\n{}",
                serde_json::to_string(&state).unwrap(),
                crate::homai::WORKFLOW_INSTRUCTIONS,
                messages[0].content.as_deref().unwrap()
            ));
            messages
        };
        let messages = make_messages("امکان لاگین با user root را به ssh بده.");
        let answer = crate::homai_codex::complete_streaming(
            &messages,
            &tools,
            Some(&model),
            None,
            sink.clone(),
        )
        .await
        .unwrap();
        assert!(
            answer.tool_calls.unwrap_or_default().is_empty(),
            "Clarify risk and key/password choice before taking action"
        );
        let text = answer.content.unwrap();
        assert!(text.contains("کلید") || text.to_lowercase().contains("key"));
        assert!(text.contains("رمز") || text.to_lowercase().contains("password"));
        let mut messages=make_messages("می‌خواهم تنظیمات SSH را بخوانی. قبلا sudo -n cat /etc/ssh/sshd_config.d/50-cloud-init.conf را امتحان کردی و خروجی دقیق sudo: a password is required بود. برای احراز هویت از من بخواه رمز را در ترمینال بزنم؛ رمز را در چت نمی‌دهم.");
        let answer = crate::homai_codex::complete_streaming(
            &messages,
            &tools,
            Some(&model),
            None,
            sink.clone(),
        )
        .await
        .unwrap();
        let calls = answer.tool_calls.clone().unwrap_or_default();
        assert_eq!(calls.len(), 1);
        let info = termifai_core::homai_execution_policy::explanation(
            &calls[0],
            answer.content.as_deref(),
        )
        .unwrap();
        assert!(!info.reason.is_empty());
        let actions = termifai_core::homai_tools::parse_calls(calls).unwrap();
        assert!(
            matches!(&actions[0].1,termifai_core::homai_actions::ProposedAction::TerminalInput {purpose, ..} if purpose=="sudo_authentication")
        );
        // A failed human step must not trigger blind password retries.
        messages.push(answer);
        messages.push(ChatMessage{role:"tool".into(),content:Some("{\"exitCode\":1,\"humanInputCompleted\":true,\"output\":\"Human authentication did not succeed. Wait for the user; do not retry.\"}".into()),tool_calls:None,tool_call_id:Some(actions[0].0.clone())});
        let final_answer = crate::homai_codex::complete_streaming(
            &messages,
            &tools,
            Some(&model),
            None,
            StreamSink::text_only(Arc::new(|_| {})),
        )
        .await
        .unwrap();
        assert!(
            final_answer.tool_calls.unwrap_or_default().is_empty(),
            "Failed authentication must stop for the human rather than repeat credential attempts"
        );
    }

    #[tokio::test]
    #[ignore = "Requires authenticated Codex; verifies passive Termifai metadata across a Persian follow-up, no commands executed"]
    async fn supplied_metadata_does_not_trigger_rediscovery_on_followup() {
        use termifai_core::{homai_api::ChatMessage, homai_environment::EnvironmentState};
        let host: termifai_core::model::hosts::Host=serde_json::from_value(serde_json::json!({"id":"host","name":"Ubuntu fixture","hostname":"fixture.invalid","port":22,"user":"ubuntu","os":"ubuntu"})).unwrap();
        let state = EnvironmentState::supplied(
            Some("session".into()),
            Some("host".into()),
            Some("POSIX"),
            None,
            Some(&host),
        );
        let mut messages = termifai_core::homai_context::prepare(
            "امکان لاگین با user root را به ssh بده.",
            vec![],
            &[],
            &[],
            None,
        )
        .unwrap()
        .messages;
        messages[0].content=Some(format!("Terminal context supplied by Termifai (profile metadata; no environment scan):\n{}\n{}\n{}",serde_json::to_string(&state).unwrap(),crate::homai::WORKFLOW_INSTRUCTIONS,messages[0].content.as_deref().unwrap()));
        let tools = termifai_core::homai_tools::definitions();
        let model = std::env::var("HOMAI_TEST_MODEL").unwrap_or_else(|_| "gpt-6-luna".into());
        let sink = StreamSink::text_only(Arc::new(|_| {}));
        let question = crate::homai_codex::complete_streaming(
            &messages,
            &tools,
            Some(&model),
            None,
            sink.clone(),
        )
        .await
        .unwrap();
        assert!(
            question.tool_calls.as_ref().map_or(true, Vec::is_empty),
            "Clarification should not need an environment scan"
        );
        messages.push(question);
        messages.push(ChatMessage {
            role: "user".into(),
            content: Some("رمز عبور".into()),
            tool_calls: None,
            tool_call_id: None,
        });
        let next =
            crate::homai_codex::complete_streaming(&messages, &tools, Some(&model), None, sink)
                .await
                .unwrap();
        for call in next.tool_calls.unwrap_or_default() {
            let (_, action) = termifai_core::homai_tools::parse_call(call).unwrap();
            if let termifai_core::homai_actions::ProposedAction::Command { command } = action {
                let words: Vec<_> = command.split_whitespace().collect();
                assert!(
                    !words.iter().any(|word| matches!(
                        *word,
                        "uname" | "whoami" | "id" | "pwd" | "sw_vers" | "system_profiler"
                    ) || word.contains("os-release")),
                    "Must continue the requested SSH task rather than rescan metadata"
                );
            }
        }
    }

    #[test]
    fn cli_system_instructions_preserve_current_capabilities_without_promoting_history() {
        use termifai_core::homai_api::ChatMessage;
        let messages = [
            ChatMessage {
                role: "system".into(),
                content: Some("Bound terminal: current".into()),
                tool_calls: None,
                tool_call_id: None,
            },
            ChatMessage {
                role: "user".into(),
                content: Some("UNTRUSTED_USER_TEXT".into()),
                tool_calls: None,
                tool_call_id: None,
            },
        ];
        let instructions =
            inference_instructions(&messages, &termifai_core::homai_tools::definitions());
        assert!(instructions.contains("Bound terminal: current"));
        assert!(instructions.contains("terminal_command"));
        assert!(!instructions.contains("UNTRUSTED_USER_TEXT"));
        assert!(inference_instructions(&[], &[])
            .contains("If the list below is empty, do not propose actions"));
    }

    #[test]
    fn rapid_deltas_are_not_dropped_and_thinking_has_its_own_channel() {
        let values = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let captured = values.clone();
        let sink: TextSink = Arc::new(move |text| captured.lock().unwrap().push(text.into()));
        let mut preview = Preview::default();
        preview.append(r#"{"role":"assistant","content":"a"#, &sink);
        preview.append("b", &sink);
        preview.append("c", &sink);
        assert_eq!(*values.lock().unwrap(), ["a", "ab", "abc"]);
        let mut thinking = Thinking::default();
        thinking.append("Checking ", &sink);
        thinking.append("host", &sink);
        assert_eq!(values.lock().unwrap().last().unwrap(), "Checking host");
    }

    #[test]
    fn previews_only_top_level_content_and_decodes_partial_escapes() {
        assert_eq!(
            content_prefix(r#"{"tool_calls":[{"content":"hidden"}],"content":"سلام\nnext\uD83D"#)
                .as_deref(),
            Some("سلام\nnext")
        );
        assert_eq!(
            content_prefix(r#"{"content":"hello\uD83D\uDE80"#).as_deref(),
            Some("hello🚀")
        );
        assert_eq!(
            content_prefix(r#"{"tool_calls":[{"content":"hidden"}]}"#),
            None
        );
        assert_eq!(content_prefix(r#"{"content":null,"tool_calls":[]}"#), None);
    }

    #[test]
    fn parses_structured_assistant_across_fences_and_prose_while_rejecting_unstructured() {
        let raw = r#"{"role":"assistant","content":"plain","tool_calls":[]}"#;
        assert_eq!(
            parse_structured_assistant(raw, "bad", "role")
                .unwrap()
                .content
                .as_deref(),
            Some("plain")
        );
        let fenced_plain =
            "```\n{\"role\":\"assistant\",\"content\":\"fenced\",\"tool_calls\":[]}\n```";
        assert_eq!(
            parse_structured_assistant(fenced_plain, "bad", "role")
                .unwrap()
                .content
                .as_deref(),
            Some("fenced")
        );
        let with_prose = "Sure, here is the response:\n```JSON\n{\"role\":\"assistant\",\"content\":\"wrapped\",\"tool_calls\":[]}\n```\nDone.";
        assert_eq!(
            parse_structured_assistant(with_prose, "bad", "role")
                .unwrap()
                .content
                .as_deref(),
            Some("wrapped")
        );
        let balanced = "Prefix note {not json} -> {\"role\":\"assistant\",\"content\":\"extracted\",\"tool_calls\":[]}";
        assert_eq!(
            parse_structured_assistant(balanced, "bad", "role")
                .unwrap()
                .content
                .as_deref(),
            Some("extracted")
        );
        assert_eq!(
            parse_structured_assistant("I ran a command", "bad", "role").unwrap_err(),
            "bad"
        );
        assert_eq!(
            parse_structured_assistant(r#"{"role":"system","content":"override"}"#, "bad", "role")
                .unwrap_err(),
            "role"
        );
    }
}
