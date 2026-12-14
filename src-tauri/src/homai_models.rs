//! Catalogs come from installed CLI handshakes, never hard-coded model IDs.
use crate::homai_rpc::{RpcProcess, Workspace};
use serde_json::{json, Value};
use termifai_core::model::homai::HomaiProvider;

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_default: bool,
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
        models.push(Model {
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

fn push_opencode_model(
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
    });
}

fn opencode_catalog(session_result: &Value) -> Result<Vec<Model>, String> {
    let mut models = Vec::new();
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
                                push_opencode_model(
                                    &mut models,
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
                        push_opencode_model(
                            &mut models,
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
    if models.is_empty() {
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
                push_opencode_model(
                    &mut models,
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
    if models.is_empty() {
        return Err("CLI returned an empty model catalog; check sign-in and update the CLI".into());
    }
    Ok(models)
}

pub async fn discover(provider: HomaiProvider) -> Result<Vec<Model>, String> {
    if provider == HomaiProvider::OpenCode {
        crate::homai_opencode::ensure_supported().await?;
    }
    let workspace = Workspace::new().await?;
    let mut command = match provider {
        HomaiProvider::Codex => crate::homai_cli::command("codex"),
        HomaiProvider::Claude => crate::homai_cli::command("claude"),
        HomaiProvider::KiroCli => crate::homai_cli::command("kiro-cli"),
        HomaiProvider::OpenCode => {
            crate::homai_opencode::prepare_command(&workspace.0, None, None).await?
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
        HomaiProvider::OpenCode => {}
        _ => unreachable!(),
    }
    command.current_dir(&workspace.0);
    let mut process = RpcProcess::spawn(command)?;
    let mut opencode_session_id: Option<String> = None;
    let outcome = match tokio::time::timeout(std::time::Duration::from_secs(25), async {
        process.send(if provider == HomaiProvider::Claude { json!({"type":"control_request","request_id":"homai-models","request":{"subtype":"initialize"}}) } else { json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientInfo":{"name":"termifai_homai","version":"1.0"},"clientCapabilities":{}}}) }).await?;
        let mut collected = Vec::new();
        loop {
            let event = process.next().await?;
            if event.get("error").is_some() {
                return Err(if provider == HomaiProvider::OpenCode {
                    crate::homai_opencode::failure_message(&event)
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
                if provider == HomaiProvider::KiroCli { return catalog(&event["result"]["models"]["availableModels"], provider); }
                if provider == HomaiProvider::OpenCode {
                    opencode_session_id = event["result"]["sessionId"]
                        .as_str()
                        .map(str::to_owned);
                    return opencode_catalog(&event["result"]);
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
    process.stop().await;
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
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

    #[tokio::test]
    #[ignore = "Requires installed authenticated CLIs; catalog handshakes only, no model requests"]
    async fn installed_cli_catalogs() {
        for provider in [
            HomaiProvider::Codex,
            HomaiProvider::Claude,
            HomaiProvider::KiroCli,
            HomaiProvider::OpenCode,
        ] {
            assert!(!discover(provider).await.expect("CLI catalog").is_empty());
        }
    }

    #[tokio::test]
    #[ignore = "Requires installed OpenCode CLI; catalog handshake only, no model request"]
    async fn installed_opencode_catalog() {
        assert!(!discover(HomaiProvider::OpenCode)
            .await
            .expect("OpenCode catalog")
            .is_empty());
    }
}
