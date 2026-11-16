//! Typed model tool proposals. Parsing grants no execution permission.
use crate::homai_actions::ProposedAction;
use serde::Deserialize;
use serde_json::{json, Value};

pub fn definitions() -> Vec<Value> {
    definitions_for(crate::homai_shell::TerminalShell::Posix).expect("POSIX tool contract")
}

pub fn definitions_for(shell: crate::homai_shell::TerminalShell) -> Result<Vec<Value>, String> {
    let dialect = shell.description()?;
    let description = format!("Run a command through the bound terminal's {dialect} and return output and exit code. Each call inherits the terminal's current directory and exported environment; directory changes, variables and shell state do not persist between calls. Use one short command or pipeline per call and wait for its result. Use absolute paths when needed; do not batch work into scripts. Captured commands cannot accept passwords: use sudo -n, and terminal_input when authentication is required. Do not assume interactive aliases, functions or profiles exist. Application approval is required according to the selected permission mode.");
    Ok(vec![
        json!({"type":"function","function":{"name":"terminal_command","description":description,"parameters":{"type":"object","properties":{"command":{"type":"string"},"reason":{"type":"string","description":"Short user-facing explanation in the user language: what this step does and why it is needed"},"risk":{"type":"string","description":"Explain material access/security/data-loss risk; nonempty requires explicit confirmation even in Full access"}},"required":["command","reason"],"additionalProperties":false}}}),
        json!({"type":"function","function":{"name":"write_file","description":"Write exact content to a file on the bound host. Application approval is required according to the selected permission mode.","parameters":{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"},"reason":{"type":"string"},"risk":{"type":"string"}},"required":["path","content","reason"],"additionalProperties":false}}}),
        json!({"type":"function","function":{"name":"terminal_input","description":"Let the human enter credentials in the actual bound terminal. Never request a password in chat or send credentials to the model. The app runs only a fixed sudo -v or sudo passwd root command and returns its exit code after the human finishes. Root password changes always require confirmation.","parameters":{"type":"object","properties":{"purpose":{"type":"string","enum":["sudo_authentication","root_password"]},"reason":{"type":"string"},"risk":{"type":"string"}},"required":["purpose","reason"],"additionalProperties":false}}}),
    ])
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct CommandArgs {
    command: String,
    #[serde(default)] reason: String,
    #[serde(default)] risk: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct FileArgs {
    path: String,
    content: String,
    #[serde(default)] reason: String,
    #[serde(default)] risk: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct InputArgs {
    purpose: String,
    #[serde(default)] reason: String,
    #[serde(default)] risk: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FunctionCall {
    name: String,
    arguments: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolCall {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    function: FunctionCall,
}

pub fn parse_call(value: Value) -> Result<(String, ProposedAction), String> {
    let call: ToolCall =
        serde_json::from_value(value).map_err(|_| "Malformed tool call".to_string())?;
    if call.id.is_empty()
        || call.id.len() > 256
        || call.kind != "function"
        || call.function.arguments.len() > 262_144
    {
        return Err("Invalid tool call identity or arguments".into());
    }
    let action = match call.function.name.as_str() {
        "terminal_command" => {
            let args: CommandArgs = serde_json::from_str(&call.function.arguments)
                .map_err(|_| "Invalid terminal command arguments".to_string())?;
            if args.command.trim().is_empty()
                || args.command.len() > 32_768
                || args.command.contains('\0')
            {
                return Err("Invalid terminal command".into());
            }
            ProposedAction::Command {
                command: args.command,
            }
        }
        "write_file" => {
            let args: FileArgs = serde_json::from_str(&call.function.arguments)
                .map_err(|_| "Invalid file edit arguments".to_string())?;
            if args.path.trim().is_empty()
                || args.path.len() > 4096
                || args.path.contains('\0')
                || args.content.contains('\0')
            {
                return Err("Invalid file path or content".into());
            }
            ProposedAction::FileEdit {
                path: args.path,
                content: args.content,
            }
        }
        "terminal_input" => {
            let args: InputArgs = serde_json::from_str(&call.function.arguments).map_err(|_| "Invalid terminal input request")?;
            if !matches!(args.purpose.as_str(), "sudo_authentication" | "root_password") { return Err("Unsupported terminal input purpose".into()); }
            ProposedAction::TerminalInput { purpose: args.purpose }
        }
        _ => return Err("Unsupported Homai tool".into()),
    };
    Ok((call.id, action))
}

/// Validate the complete proposal before the caller performs any action.
/// Reused tool IDs cannot be correlated reliably with provider tool results.
pub fn parse_calls(values: Vec<Value>) -> Result<Vec<(String, ProposedAction)>, String> {
    if values.len() > 8 {
        return Err("Too many actions in one response".into());
    }
    let mut ids = std::collections::HashSet::new();
    let mut parsed = Vec::with_capacity(values.len());
    for value in values {
        let (id, action) = parse_call(value)?;
        if !ids.insert(id.clone()) {
            return Err("Provider returned duplicate tool call IDs".into());
        }
        parsed.push((id, action));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn call(name: &str, args: Value) -> Value {
        json!({"id":"call-1","type":"function","function":{"name":name,"arguments":args.to_string()}})
    }
    #[test]
    fn rejects_ambiguous_or_partially_invalid_batches_before_execution() {
        let first = call("terminal_command", json!({"command":"printf first"}));
        let second = call("write_file", json!({"path":"config", "content":"value"}));
        assert!(parse_calls(vec![first.clone(), second])
            .unwrap_err()
            .contains("duplicate"));
        let malformed =
            json!({"id":"call-2","type":"function","function":{"name":"unknown","arguments":"{}"}});
        assert!(parse_calls(vec![first.clone(), malformed]).is_err());
        assert!(parse_calls(vec![first; 9]).is_err());
    }
    #[test]
    fn valid_batch_preserves_action_order_and_arguments() {
        let first = call("terminal_command", json!({"command":"printf first"}));
        let mut second = call("write_file", json!({"path":"config", "content":"value\n"}));
        second["id"] = json!("call-2");
        let batch = parse_calls(vec![first, second]).unwrap();
        assert_eq!(batch[0].0, "call-1");
        assert_eq!(batch[1].0, "call-2");
        assert!(matches!(batch[0].1, ProposedAction::Command { .. }));
        assert_eq!(
            batch[1].1,
            ProposedAction::FileEdit {
                path: "config".into(),
                content: "value\n".into()
            }
        );
    }
    #[test]
    fn shell_writes_remain_commands() {
        let (_, action) = parse_call(call(
            "terminal_command",
            json!({"command":"echo value > config"}),
        ))
        .unwrap();
        assert!(matches!(action, ProposedAction::Command { .. }));
    }
    #[test]
    fn model_cannot_supply_approval_or_execution_target() {
        assert!(parse_call(call(
            "terminal_command",
            json!({"command":"uname", "approved":true})
        ))
        .is_err());
        assert!(parse_call(call(
            "terminal_command",
            json!({"command":"uname", "sessionId":"other"})
        ))
        .is_err());
        assert!(parse_call(call("unknown", json!({}))).is_err());
    }
    #[test]
    fn structured_edit_preserves_exact_content() {
        let (_, action) = parse_call(call(
            "write_file",
            json!({"path":"config", "content":"سلام\n"}),
        ))
        .unwrap();
        assert_eq!(
            action,
            ProposedAction::FileEdit {
                path: "config".into(),
                content: "سلام\n".into()
            }
        );
    }
}
