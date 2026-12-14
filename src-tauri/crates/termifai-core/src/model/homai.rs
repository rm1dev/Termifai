//! Shared Homai contracts. Credentials and conversation output do not belong in memory.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HomaiProvider {
    Codex,
    Claude,
    KiroCli,
    OpenCode,
    OpenAiCompatible,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionMode {
    #[default]
    Supervised,
    ChatOnly,
    FullAccess,
}

impl PermissionMode {
    pub fn allows_actions(self) -> bool {
        self != Self::ChatOnly
    }

    pub fn requires_approval(self) -> bool {
        self != Self::FullAccess
    }
}

/// Each item is independently mergeable by ID and updated_at. Deletions must
/// use sync tombstones rather than concatenating/replacing an aggregate string.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomaiMemory {
    pub id: String,
    pub content: String,
    /// None means a user preference shared across hosts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_modes_default_to_supervised_and_deny_chat_actions() {
        assert_eq!(PermissionMode::default(), PermissionMode::Supervised);
        assert!(!PermissionMode::ChatOnly.allows_actions());
        assert!(PermissionMode::Supervised.allows_actions());
        assert!(PermissionMode::Supervised.requires_approval());
        assert!(PermissionMode::FullAccess.allows_actions());
        assert!(!PermissionMode::FullAccess.requires_approval());
        assert_eq!(
            serde_json::to_string(&PermissionMode::ChatOnly).unwrap(),
            "\"chatOnly\""
        );
        for removed in ["auto", "autoAcceptEdits"] {
            assert!(serde_json::from_value::<PermissionMode>(serde_json::json!(removed)).is_err());
        }
    }

    #[test]
    fn memory_records_preserve_independent_identity() {
        let json = r#"[{"id":"a","content":"Prefer concise answers","createdAt":"1","updatedAt":"1"},{"id":"b","content":"Use Docker Compose","hostId":"host-1","createdAt":"2","updatedAt":"2"}]"#;
        let items: Vec<HomaiMemory> = serde_json::from_str(json).unwrap();
        assert_eq!(items.len(), 2);
        assert_ne!(items[0].id, items[1].id);
        assert_eq!(items[0].host_id, None);
        assert_eq!(items[1].host_id.as_deref(), Some("host-1"));
        assert_eq!(
            serde_json::from_str::<Vec<HomaiMemory>>(&serde_json::to_string(&items).unwrap())
                .unwrap(),
            items
        );
    }
}

#[cfg(test)]
mod sync_tests {
    use super::*;
    use crate::model::tombstones::{EntityKind, Tombstone};
    use crate::sync::merge::merge_entities;

    fn memory(id: &str, content: &str, updated_at: &str) -> HomaiMemory {
        HomaiMemory {
            id: id.into(),
            content: content.into(),
            host_id: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: updated_at.into(),
        }
    }

    #[test]
    fn concurrent_additions_survive_and_newer_edits_win() {
        let local = vec![memory("a", "old", "2026-01-01T00:00:00Z")];
        let remote = vec![
            memory("a", "new", "2026-01-02T00:00:00Z"),
            memory("b", "independent", "2026-01-01T00:00:00Z"),
        ];
        let forward = merge_entities(
            local.clone(),
            remote.clone(),
            &[],
            EntityKind::HomaiMemory,
            "local",
            "remote",
        );
        let reverse = merge_entities(
            remote,
            local,
            &[],
            EntityKind::HomaiMemory,
            "remote",
            "local",
        );
        assert_eq!(forward, reverse);
        assert_eq!(forward.len(), 2);
        assert_eq!(forward[0].content, "new");
    }

    #[test]
    fn deletion_does_not_remove_unrelated_memories() {
        let tombstones = vec![Tombstone {
            entity: EntityKind::HomaiMemory,
            id: "a".into(),
            deleted_at: "2026-01-02T00:00:00Z".into(),
        }];
        let merged = merge_entities(
            vec![memory("a", "deleted", "2026-01-01T00:00:00Z")],
            vec![memory("b", "retained", "2026-01-01T00:00:00Z")],
            &tombstones,
            EntityKind::HomaiMemory,
            "local",
            "remote",
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].id, "b");
    }
}

/// Non-secret HTTP provider configuration. API keys live in the OS keychain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibleApiConfig {
    pub base_url: String,
    pub model: String,
    /// None migrates the legacy single-model setting; Some([]) selects no models.
    #[serde(default)]
    pub models: Option<Vec<String>>,
    #[serde(default = "all_providers")]
    pub enabled_providers: Vec<HomaiProvider>,
}

fn all_providers() -> Vec<HomaiProvider> {
    vec![
        HomaiProvider::OpenAiCompatible,
        HomaiProvider::Codex,
        HomaiProvider::Claude,
        HomaiProvider::KiroCli,
        HomaiProvider::OpenCode,
    ]
}

impl Default for CompatibleApiConfig {
    fn default() -> Self {
        Self {
            base_url: "https://api.openai.com/v1".into(),
            model: String::new(),
            models: None,
            enabled_providers: all_providers(),
        }
    }
}

impl CompatibleApiConfig {
    pub fn configured_models(&self) -> Vec<String> {
        self.models.clone().unwrap_or_else(|| {
            if self.model.is_empty() {
                vec![]
            } else {
                vec![self.model.clone()]
            }
        })
    }

    pub fn normalized(mut self) -> Result<Self, String> {
        let mut models = Vec::new();
        let configured = self.configured_models();
        if configured.len() > 2000 {
            return Err("Too many selected API models".into());
        }
        for id in configured {
            if id.trim().is_empty()
                || id.len() > 256
                || id.starts_with('-')
                || id.chars().any(char::is_control)
            {
                return Err("Invalid selected API model ID".into());
            }
            if !models.contains(&id) {
                models.push(id);
            }
        }
        self.model = models.first().cloned().unwrap_or_default();
        self.models = Some(models);
        let mut providers = Vec::new();
        for provider in self.enabled_providers {
            if !providers.contains(&provider) {
                providers.push(provider);
            }
        }
        self.enabled_providers = providers;
        Ok(self)
    }

    pub fn ensure_provider_enabled(&self, provider: HomaiProvider) -> Result<(), String> {
        if !self.enabled_providers.contains(&provider) {
            return Err("Provider is disabled in Settings → AI".into());
        }
        Ok(())
    }

    pub fn resolve_model(&self, selected: Option<&str>) -> Result<String, String> {
        let models = self.configured_models();
        let default = models.first().ok_or("Select API models in Settings → AI")?;
        let selected = selected
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(default);
        if !models.iter().any(|id| id == selected) {
            return Err("API model is not enabled in Settings → AI".into());
        }
        Ok(selected.to_string())
    }

    /// Preserve custom deployment prefixes while adding the standard endpoint.
    /// Reject URL credentials/query/fragment so secrets cannot leak into logs.
    pub fn chat_endpoint(&self) -> Result<reqwest::Url, String> {
        if self.model.trim().is_empty() {
            return Err("Choose an API model".into());
        }
        let mut url = reqwest::Url::parse(self.base_url.trim())
            .map_err(|_| "Invalid API base URL".to_string())?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err("API base URL must use HTTP or HTTPS".into());
        }
        if !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err("API base URL cannot contain credentials, a query, or a fragment".into());
        }
        let path = format!("{}/chat/completions", url.path().trim_end_matches('/'));
        url.set_path(&path);
        Ok(url)
    }
}

#[cfg(test)]
mod api_config_tests {
    use super::*;
    #[test]
    fn endpoints_preserve_custom_server_prefixes() {
        for (base, endpoint) in [
            (
                "https://api.openai.com/v1",
                "https://api.openai.com/v1/chat/completions",
            ),
            (
                "http://localhost:1234/v1/",
                "http://localhost:1234/v1/chat/completions",
            ),
            (
                "https://example.com/custom/api",
                "https://example.com/custom/api/chat/completions",
            ),
        ] {
            let config = CompatibleApiConfig {
                base_url: base.into(),
                model: "user-selected-model".into(),
                ..Default::default()
            };
            assert_eq!(config.chat_endpoint().unwrap().as_str(), endpoint);
        }
    }
    #[test]
    fn invalid_configuration_is_rejected() {
        assert!(CompatibleApiConfig::default().chat_endpoint().is_err());
        for base in [
            "file:///tmp/socket",
            "https://user:secret@example.com",
            "https://example.com?key=secret",
            "https://example.com#fragment",
        ] {
            assert!(CompatibleApiConfig {
                base_url: base.into(),
                model: "model".into(),
                ..Default::default()
            }
            .chat_endpoint()
            .is_err());
        }
    }
}

#[cfg(test)]
mod provider_selection_tests {
    use super::*;

    #[test]
    fn legacy_configuration_keeps_only_its_selected_model() {
        let config: CompatibleApiConfig =
            serde_json::from_str(r#"{"baseUrl":"https://example.com/v1","model":"legacy"}"#)
                .unwrap();
        let config = config.normalized().unwrap();
        assert_eq!(config.configured_models(), vec!["legacy"]);
        assert_eq!(config.enabled_providers.len(), 5);
        assert_eq!(
            serde_json::to_string(&HomaiProvider::OpenCode).unwrap(),
            "\"openCode\""
        );
    }

    #[test]
    fn selected_models_keep_order_and_the_first_is_the_default() {
        let config = CompatibleApiConfig {
            model: "stale".into(),
            models: Some(vec!["second".into(), "first".into(), "second".into()]),
            ..Default::default()
        }
        .normalized()
        .unwrap();
        assert_eq!(config.configured_models(), vec!["second", "first"]);
        assert_eq!(config.model, "second");
        assert_eq!(config.resolve_model(None).unwrap(), "second");
        assert_eq!(config.resolve_model(Some("first")).unwrap(), "first");
        assert!(config.resolve_model(Some("hidden-model")).is_err());
        let reordered = CompatibleApiConfig {
            models: Some(vec!["first".into(), "second".into()]),
            ..config
        }
        .normalized()
        .unwrap();
        assert_eq!(reordered.resolve_model(None).unwrap(), "first");
    }

    #[test]
    fn clearing_models_or_disabling_every_provider_stays_empty_after_reload() {
        let config = CompatibleApiConfig {
            model: "old-model".into(),
            models: Some(vec![]),
            enabled_providers: vec![],
            ..Default::default()
        }
        .normalized()
        .unwrap();
        let restored: CompatibleApiConfig =
            serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.model, "");
        assert!(restored.configured_models().is_empty());
        assert!(restored.resolve_model(None).is_err());
        for provider in all_providers() {
            assert!(restored.ensure_provider_enabled(provider).is_err());
        }
    }

    #[test]
    fn providers_can_be_disabled_independently_and_bad_model_ids_are_rejected() {
        for disabled in all_providers() {
            let config = CompatibleApiConfig {
                enabled_providers: all_providers()
                    .into_iter()
                    .filter(|provider| *provider != disabled)
                    .collect(),
                ..Default::default()
            };
            for provider in all_providers() {
                assert_eq!(
                    config.ensure_provider_enabled(provider).is_ok(),
                    provider != disabled
                );
            }
        }
        for id in ["", "bad\nmodel", "-model"] {
            assert!(CompatibleApiConfig {
                models: Some(vec![id.into()]),
                ..Default::default()
            }
            .normalized()
            .is_err());
        }
    }
}
