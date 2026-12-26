//! Discover selectable models and their capabilities through installed CLI handshakes.
use crate::homai_rpc::{RpcProcess, Workspace};
use serde_json::{json, Value};
use termifai_core::model::homai::{reasoning_efforts, HomaiProvider};

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_default: bool,
    pub reasoning_efforts: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_reasoning_effort: Option<String>,
}

// Kiro ACP v2 can omit effort metadata. Only use documented schemas for
// exact catalog IDs, and only when this installation supports --effort.
// https://kiro.dev/docs/models/effort/
fn kiro_levels(id: &str) -> Vec<String> {
    let levels: &[&str] = match id {
        "claude-opus-4.6" | "claude-sonnet-4.6" => &["low", "medium", "high", "max"],
        "claude-opus-4.7" | "claude-opus-4.8" | "claude-opus-5" | "claude-sonnet-5"
        | "amazon-ergo" => &["low", "medium", "high", "xhigh", "max"],
        "gpt-5.6-terra" | "gpt-5.6-sol" | "gpt-5.6-luna" => {
            &["none", "low", "medium", "high", "xhigh", "max"]
        }
        _ => &[],
    };
    levels.iter().map(|s| s.to_string()).collect()
}

fn model_levels(value: &Value, provider: HomaiProvider, id: &str) -> Vec<String> {
    if value["supportsEffort"] == false {
        return Vec::new();
    }
    if let Some(entries) = value
        .get("supportedReasoningEfforts")
        .or_else(|| value.get("supportedEffortLevels"))
    {
        return reasoning_efforts(entries);
    }
    if provider == HomaiProvider::KiroCli {
        return kiro_levels(id);
    }
    Vec::new()
}

fn catalog(values: &Value, provider: HomaiProvider) -> Result<Vec<Model>, String> {
    let entries = values.as_array().ok_or("CLI returned no model catalog")?;
    let mut models = Vec::new();
    for value in entries.iter().take(2000) {
        let id = match provider {
            HomaiProvider::Codex => value.get("model").or_else(|| value.get("id")),
            HomaiProvider::Claude => value.get("value"),
            _ => value.get("modelId"),
        }
        .and_then(Value::as_str)
        .unwrap_or("");
        if id.is_empty()
            || id.len() > 256
            || id.chars().any(char::is_control)
            || models.iter().any(|model: &Model| model.id == id)
        {
            continue;
        }
        let name = value
            .get("displayName")
            .or_else(|| value.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(id);
        let reasoning_efforts = model_levels(value, provider, id);
        let default_reasoning_effort = value["defaultReasoningEffort"]
            .as_str()
            .filter(|level| reasoning_efforts.iter().any(|entry| entry == level))
            .map(str::to_owned);
        models.push(Model {
            reasoning_efforts,
            default_reasoning_effort,
            id: id.into(),
            name: name.chars().take(256).collect(),
            description: value
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .take(512)
                .collect(),
            is_default: value
                .get("isDefault")
                .and_then(Value::as_bool)
                .unwrap_or(id == "default" || id == "auto"),
        });
    }
    if models.is_empty() {
        return Err("CLI returned an empty model catalog; check sign-in and update the CLI".into());
    }
    Ok(models)
}

fn push_acp_model(
    models: &mut Vec<Model>,
    id: &str,
    name: Option<&str>,
    description: Option<&str>,
    current: Option<&str>,
) {
    if id.is_empty()
        || id.len() > 256
        || id.starts_with('-')
        || id.chars().any(char::is_control)
        || models.len() >= 2000
        || models.iter().any(|model| model.id == id)
    {
        return;
    }
    models.push(Model {
        id: id.into(),
        name: name.unwrap_or(id).chars().take(256).collect(),
        description: description.unwrap_or("").chars().take(512).collect(),
        is_default: current == Some(id),
        reasoning_efforts: vec![],
        default_reasoning_effort: None,
    });
}

fn push_config_option_models(models: &mut Vec<Model>, session_result: &Value) {
    if let Some(options) = session_result
        .get("configOptions")
        .and_then(Value::as_array)
    {
        if let Some(model_opt) = options.iter().find(|opt| {
            opt.get("id").and_then(Value::as_str) == Some("model")
                || opt.get("category").and_then(Value::as_str) == Some("model")
        }) {
            let current = model_opt.get("currentValue").and_then(Value::as_str);
            if let Some(entries) = model_opt.get("options").and_then(Value::as_array) {
                for entry in entries.iter().take(2000) {
                    if let Some(group_entries) = entry.get("options").and_then(Value::as_array) {
                        for item in group_entries {
                            if let Some(id) = item.get("value").and_then(Value::as_str) {
                                push_acp_model(
                                    models,
                                    id,
                                    item.get("name").and_then(Value::as_str),
                                    item.get("description").and_then(Value::as_str),
                                    current,
                                );
                            }
                            if models.len() >= 2000 {
                                break;
                            }
                        }
                    } else if let Some(id) = entry.get("value").and_then(Value::as_str) {
                        push_acp_model(
                            models,
                            id,
                            entry.get("name").and_then(Value::as_str),
                            entry.get("description").and_then(Value::as_str),
                            current,
                        );
                    }
                    if models.len() >= 2000 {
                        break;
                    }
                }
            }
        }
    }
}

fn push_available_models(models: &mut Vec<Model>, session_result: &Value) {
    if let Some(entries) = session_result
        .pointer("/models/availableModels")
        .and_then(Value::as_array)
    {
        let current = session_result
            .pointer("/models/currentModelId")
            .and_then(Value::as_str);
        for entry in entries.iter().take(2000) {
            let id = entry
                .get("modelId")
                .or_else(|| entry.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            push_acp_model(
                models,
                id,
                entry
                    .get("name")
                    .or_else(|| entry.get("displayName"))
                    .and_then(Value::as_str),
                entry.get("description").and_then(Value::as_str),
                current,
            );
        }
    }
}

// ACP thought levels describe the session's active model only.
pub(crate) fn acp_effort_option<'a>(session: &'a Value, model: &str) -> Option<&'a Value> {
    let options = session["configOptions"].as_array()?;
    let current = options
        .iter()
        .find(|o| o["category"] == "model" || o["id"] == "model")
        .and_then(|o| o["currentValue"].as_str())
        .or_else(|| session.pointer("/models/currentModelId")?.as_str());
    if current != Some(model) {
        return None;
    }
    options.iter().find(|o| {
        o["category"] == "thought_level" || o["id"] == "effort" || o["id"] == "thought_level"
    })
}

pub(crate) fn acp_efforts(option: &Value) -> Vec<String> {
    let mut result = reasoning_efforts(&option["options"]);
    let order = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];
    result.sort_by_key(|level| order.iter().position(|v| v == level).unwrap_or(order.len()));
    result
}

fn opencode_catalog(session_result: &Value) -> Result<Vec<Model>, String> {
    let mut models = Vec::new();
    push_config_option_models(&mut models, session_result);
    if models.is_empty() {
        push_available_models(&mut models, session_result);
    }
    if models.is_empty() {
        return Err("CLI returned an empty model catalog; check sign-in and update the CLI".into());
    }
    for model in &mut models {
        if let Some(option) = acp_effort_option(session_result, &model.id) {
            model.reasoning_efforts = acp_efforts(option);
        }
    }
    Ok(models)
}

fn antigravity_catalog(session_result: &Value) -> Result<Vec<Model>, String> {
    let mut models = Vec::new();
    // Prefer availableModels so every model+effort slug is directly selectable.
    push_available_models(&mut models, session_result);
    if models.is_empty() {
        push_config_option_models(&mut models, session_result);
    }
    if models.is_empty() {
        return Err("CLI returned an empty model catalog; check sign-in and update the CLI".into());
    }
    Ok(models)
}

pub async fn discover(
    provider: HomaiProvider,
    selected_model: Option<&str>,
) -> Result<Vec<Model>, String> {
    if provider == HomaiProvider::OpenCode {
        crate::homai_opencode::ensure_supported().await?;
    } else if provider == HomaiProvider::Antigravity {
        crate::homai_antigravity::ensure_supported().await?;
    }
    let kiro_effort = if provider == HomaiProvider::KiroCli {
        let mut help = crate::homai_cli::command("kiro-cli");
        help.args(["acp", "--help"]);
        crate::homai_process::run_help(help)
            .await
            .is_ok_and(|bytes| {
                String::from_utf8_lossy(&bytes)
                    .split_whitespace()
                    .any(|arg| arg == "--effort")
            })
    } else {
        false
    };
    let workspace = Workspace::new().await?;
    let mut command = match provider {
        HomaiProvider::Codex => crate::homai_cli::command("codex"),
        HomaiProvider::Claude => crate::homai_cli::command("claude"),
        HomaiProvider::KiroCli => crate::homai_cli::command("kiro-cli"),
        HomaiProvider::OpenCode => {
            crate::homai_opencode::prepare_command(&workspace.0, None, selected_model).await?
        }
        HomaiProvider::Antigravity => {
            crate::homai_antigravity::prepare_command(&workspace.0, None).await?
        }
        _ => return Err("Use the configured API for this provider".into()),
    };
    match provider {
        HomaiProvider::Codex => {
            command.args([
                "app-server",
                "--disable",
                "hooks",
                "--disable",
                "plugins",
                "--disable",
                "apps",
            ]);
        }
        HomaiProvider::Claude => {
            command.args(crate::homai_claude::ISOLATION_FLAGS).args([
                "--print",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--no-session-persistence",
            ]);
        }
        HomaiProvider::KiroCli => {
            let path = workspace.0.join(".kiro/agents");
            tokio::fs::create_dir_all(&path)
                .await
                .map_err(|e| e.to_string())?;
            tokio::fs::write(path.join("homai-inference.json"), json!({"name":"homai-inference","description":"Homai catalog discovery","tools":[],"allowedTools":[],"resources":[],"mcpServers":{},"includeMcpJson":false}).to_string()).await.map_err(|e| e.to_string())?;
            command.args(["acp", "--agent", "homai-inference", "--agent-engine", "v2"]);
        }
        HomaiProvider::OpenCode | HomaiProvider::Antigravity => {}
        _ => unreachable!(),
    }
    command.current_dir(&workspace.0);
    let mut process = RpcProcess::spawn(command)?;
    let mut opencode_session_id: Option<String> = None;
    let mut antigravity_session_id: Option<String> = None;
    let outcome = match tokio::time::timeout(std::time::Duration::from_secs(25), async {
        process.send(if provider == HomaiProvider::Claude { json!({"type":"control_request","request_id":"homai-models","request":{"subtype":"initialize"}}) } else { json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientInfo":{"name":"termifai_homai","version":"1.0"},"clientCapabilities":{}}}) }).await?;
        let mut collected = Vec::new();
        loop {
            let event = process.next().await?;
            if event.get("error").is_some() {
                return Err(if provider == HomaiProvider::OpenCode {
                    crate::homai_opencode::failure_message(&event)
                } else if provider == HomaiProvider::Antigravity {
                    crate::homai_antigravity::failure_message(&event)
                } else {
                    "CLI model discovery failed; check sign-in and CLI version".into()
                });
            }
            if provider == HomaiProvider::Claude && event["type"] == "control_response" {
                if event["response"]["subtype"] != "success" { return Err("Claude model discovery failed; check sign-in".into()); }
                return catalog(&event["response"]["response"]["models"], provider);
            }
            if event["id"] == 1 {
                if provider == HomaiProvider::Codex {
                    process.send(json!({"method":"initialized","params":{}})).await?;
                    process.send(json!({"id":2,"method":"model/list","params":{"limit":100,"includeHidden":false}})).await?;
                } else {
                    process.send(json!({"jsonrpc":"2.0","id":2,"method":"session/new","params":{"cwd":workspace.0,"mcpServers":[]}})).await?;
                }
            } else if event["id"] == 2 {
                if provider == HomaiProvider::KiroCli {
                    let mut models = catalog(&event["result"]["models"]["availableModels"], provider)?;
                    if !kiro_effort {
                        for model in &mut models {
                            model.reasoning_efforts.clear();
                            model.default_reasoning_effort = None;
                        }
                    }
                    return Ok(models);
                }
                if provider == HomaiProvider::OpenCode {
                    opencode_session_id = event["result"]["sessionId"]
                        .as_str()
                        .map(str::to_owned);
                    return opencode_catalog(&event["result"]);
                }
                if provider == HomaiProvider::Antigravity {
                    antigravity_session_id = event["result"]["sessionId"]
                        .as_str()
                        .map(str::to_owned);
                    return antigravity_catalog(&event["result"]);
                }
                collected.extend(event["result"]["data"].as_array().ok_or("Codex returned no model catalog")?.iter().cloned());
                if let Some(cursor) = event["result"]["nextCursor"].as_str().filter(|_| collected.len() < 2000) {
                    process.send(json!({"id":2,"method":"model/list","params":{"limit":100,"includeHidden":false,"cursor":cursor}})).await?;
                } else { return catalog(&Value::Array(collected), provider); }
            } else if event.get("method").is_some() && event.get("id").is_some() {
                process
                    .send(json!({
                        "jsonrpc": "2.0",
                        "id": event["id"],
                        "error": {"code": -32601, "message": "Method unavailable during model discovery"}
                    }))
                    .await?;
            }
        }
    }).await {
        Ok(inner) => inner,
        Err(_) => Err("CLI model discovery timed out".to_string()),
    };
    if let Some(sid) = opencode_session_id.as_deref() {
        crate::homai_opencode::delete_session(&mut process, sid).await;
    }
    if let Some(sid) = antigravity_session_id.as_deref() {
        crate::homai_antigravity::close_session(&mut process, sid).await;
    }
    process.stop().await;
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn efforts_follow_each_catalog_entry_and_ignore_invalid_values() {
        let codex = catalog(&json!([
            {"model":"gpt-6.3-astra","defaultReasoningEffort":"low","supportedReasoningEfforts":[
                {"reasoningEffort":"low"}, {"reasoningEffort":"high"}, {"reasoningEffort":"persistent"},
                {"reasoningEffort":"low"}, {"reasoningEffort":"--invalid"}, {"reasoningEffort":"bad\ninput"}]},
            {"model":"other","defaultReasoningEffort":"high"}
        ]), HomaiProvider::Codex).unwrap();
        assert_eq!(codex[0].reasoning_efforts, ["low", "high", "persistent"]);
        assert_eq!(codex[0].default_reasoning_effort.as_deref(), Some("low"));
        assert!(codex[1].reasoning_efforts.is_empty());
        assert_eq!(codex[1].default_reasoning_effort, None);
        let claude = catalog(
            &json!([
                {"value":"opus","supportedEffortLevels":["low","medium","max"]},
                {"value":"haiku","supportsEffort":false,"supportedEffortLevels":["low"]}
            ]),
            HomaiProvider::Claude,
        )
        .unwrap();
        assert_eq!(claude[0].reasoning_efforts, ["low", "medium", "max"]);
        assert!(claude[1].reasoning_efforts.is_empty());
        let kiro = catalog(
            &json!([
                {"modelId":"auto"}, {"modelId":"claude-opus-4.6"},
                {"modelId":"claude-sonnet-4.6","supportedEffortLevels":["default","low"]}
            ]),
            HomaiProvider::KiroCli,
        )
        .unwrap();
        assert!(kiro[0].reasoning_efforts.is_empty());
        assert_eq!(kiro[1].reasoning_efforts, ["low", "medium", "high", "max"]);
        assert_eq!(kiro[2].reasoning_efforts, ["low"]);
    }

    #[test]
    fn opencode_efforts_belong_to_the_active_model_only() {
        let session = json!({"configOptions":[
            {"id":"model","currentValue":"b","options":[{"value":"a"},{"value":"b"}]},
            {"id":"effort","category":"thought_level","options":[
                {"value":"high"},{"value":"default"},{"value":"low"},{"value":"xhigh"}]}
        ]});
        let models = opencode_catalog(&session).unwrap();
        assert!(models[0].reasoning_efforts.is_empty());
        assert_eq!(models[1].reasoning_efforts, ["low", "high", "xhigh"]);
        assert!(acp_effort_option(&session, "a").is_none());
    }

    #[test]
    fn catalogs_use_provider_identifiers_and_reject_control_characters() {
        let entries = json!([{"id":"display-id","model":"actual-model","displayName":"Model","isDefault":true},{"model":"actual-model"},{"model":"bad\nmodel"}]);
        let models = catalog(&entries, HomaiProvider::Codex).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "actual-model");
        assert!(models[0].is_default);
        assert_eq!(
            catalog(
                &json!([{"value":"sonnet","displayName":"Sonnet"}]),
                HomaiProvider::Claude
            )
            .unwrap()[0]
                .id,
            "sonnet"
        );
        assert_eq!(
            catalog(
                &json!([{"modelId":"auto","name":"Auto"}]),
                HomaiProvider::KiroCli
            )
            .unwrap()[0]
                .id,
            "auto"
        );
    }

    #[test]
    fn opencode_catalog_supports_v2_flat_grouped_and_v1_formats() {
        let flat = json!({
            "configOptions": [{
                "id": "model",
                "category": "model",
                "currentValue": "prov/m2",
                "options": [
                    {"value": "prov/m1", "name": "Prov / M1", "description": "First"},
                    {"value": "prov/m2", "name": "Prov / M2"},
                    {"value": "prov/m2", "name": "Duplicate"},
                    {"value": "-bad-flag", "name": "Invalid Flag"},
                    {"value": "bad\ncontrol", "name": "Invalid Control"}
                ]
            }]
        });
        let models = opencode_catalog(&flat).unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "prov/m1");
        assert_eq!(models[0].description, "First");
        assert!(!models[0].is_default);
        assert_eq!(models[1].id, "prov/m2");
        assert!(models[1].is_default);

        let grouped = json!({
            "configOptions": [{
                "category": "model",
                "currentValue": "g2/b",
                "options": [
                    {"group": "G1", "options": [{"value": "g1/a", "name": "A"}]},
                    {"group": "G2", "options": [{"value": "g2/b", "name": "B"}]}
                ]
            }]
        });
        let grouped_models = opencode_catalog(&grouped).unwrap();
        assert_eq!(grouped_models.len(), 2);
        assert!(!grouped_models[0].is_default);
        assert_eq!(grouped_models[1].id, "g2/b");
        assert!(grouped_models[1].is_default);

        let legacy = json!({
            "models": {
                "currentModelId": "legacy/one",
                "availableModels": [
                    {"modelId": "legacy/one", "name": "Legacy One"},
                    {"id": "legacy/two", "displayName": "Legacy Two"}
                ]
            }
        });
        let legacy_models = opencode_catalog(&legacy).unwrap();
        assert_eq!(legacy_models.len(), 2);
        assert!(legacy_models[0].is_default);
        assert_eq!(legacy_models[1].id, "legacy/two");
        assert_eq!(legacy_models[1].name, "Legacy Two");
        assert!(!legacy_models[1].is_default);
    }

    #[test]
    fn antigravity_catalog_prefers_available_models_and_falls_back_to_config_options() {
        let with_both = json!({
            "models": {
                "currentModelId": "gemini-4-neon-high",
                "availableModels": [
                    {"modelId": "gemini-4-neon-high", "name": "Gemini Neon (High)"},
                    {"modelId": "gemini-helium-low", "name": "Gemini Helium (Low)"},
                    {"modelId": "-invalid", "name": "Invalid"}
                ]
            },
            "configOptions": [{
                "id": "model",
                "category": "model",
                "currentValue": "gemini-4-neon",
                "options": [{"value": "gemini-4-neon", "name": "Gemini Neon"}]
            }]
        });
        let models = antigravity_catalog(&with_both).unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "gemini-4-neon-high");
        assert!(models[0].is_default);
        assert_eq!(models[1].id, "gemini-helium-low");
        assert!(!models[1].is_default);

        let fallback = json!({
            "configOptions": [{
                "id": "model",
                "currentValue": "gemini-helium",
                "options": [
                    {"value": "gemini-4-neon", "name": "Gemini Neon"},
                    {"value": "gemini-helium", "name": "Gemini Helium"}
                ]
            }]
        });
        let fallback_models = antigravity_catalog(&fallback).unwrap();
        assert_eq!(fallback_models.len(), 2);
        assert!(!fallback_models[0].is_default);
        assert_eq!(fallback_models[1].id, "gemini-helium");
        assert!(fallback_models[1].is_default);
    }

    #[tokio::test]
    #[ignore = "Requires installed authenticated CLIs; catalog handshakes only, no model requests"]
    async fn installed_cli_catalogs() {
        for provider in [
            HomaiProvider::Codex,
            HomaiProvider::Claude,
            HomaiProvider::KiroCli,
            HomaiProvider::OpenCode,
            HomaiProvider::Antigravity,
        ] {
            assert!(!discover(provider, None)
                .await
                .expect("CLI catalog")
                .is_empty());
        }
    }

    #[tokio::test]
    #[ignore = "Requires installed OpenCode CLI; catalog handshake only, no model request"]
    async fn installed_opencode_catalog() {
        assert!(!discover(HomaiProvider::OpenCode, None)
            .await
            .expect("OpenCode catalog")
            .is_empty());
    }

    #[tokio::test]
    #[ignore = "Requires installed Antigravity CLI; catalog handshake only, no model request"]
    async fn installed_antigravity_catalog() {
        assert!(!discover(HomaiProvider::Antigravity, None)
            .await
            .expect("Antigravity catalog")
            .is_empty());
    }
}
