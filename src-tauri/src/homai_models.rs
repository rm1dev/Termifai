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
pub async fn discover(provider: HomaiProvider) -> Result<Vec<Model>, String> {
    let workspace = Workspace::new().await?;
    let mut command = match provider {
        HomaiProvider::Codex => crate::homai_cli::command("codex"),
        HomaiProvider::Claude => crate::homai_cli::command("claude"),
        HomaiProvider::KiroCli => crate::homai_cli::command("kiro-cli"),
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
        _ => unreachable!(),
    }
    command.current_dir(&workspace.0);
    let mut process = RpcProcess::spawn(command)?;
    let result = tokio::time::timeout(std::time::Duration::from_secs(25), async {
        process.send(if provider == HomaiProvider::Claude { json!({"type":"control_request","request_id":"homai-models","request":{"subtype":"initialize"}}) } else { json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientInfo":{"name":"termifai_homai","version":"1.0"},"clientCapabilities":{}}}) }).await?;
        let mut collected = Vec::new();
        loop {
            let event = process.next().await?;
            if event.get("error").is_some() { return Err("CLI model discovery failed; check sign-in and CLI version".into()); }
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
    }).await.map_err(|_| "CLI model discovery timed out".to_string())?;
    process.stop().await;
    result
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
    #[tokio::test]
    #[ignore = "Requires installed authenticated CLIs; catalog handshakes only, no model requests"]
    async fn installed_cli_catalogs() {
        for provider in [
            HomaiProvider::Codex,
            HomaiProvider::Claude,
            HomaiProvider::KiroCli,
        ] {
            assert!(!discover(provider).await.expect("CLI catalog").is_empty());
        }
    }
}
