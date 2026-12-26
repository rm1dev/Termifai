//! Shared Homai contracts. Credentials and raw terminal output do not belong in memory or saved chats.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HomaiProvider {
    Codex,
    Claude,
    KiroCli,
    OpenCode,
    Antigravity,
    OpenAiCompatible,
}

pub fn valid_effort(level: &str) -> bool {
    !level.is_empty()
        && level.len() <= 32
        && level != "default"
        && level.as_bytes()[0].is_ascii_alphanumeric()
        && level
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

pub fn reasoning_efforts(entries: &serde_json::Value) -> Vec<String> {
    let mut result = Vec::new();
    if let Some(items) = entries.as_array() {
        for entry in items.iter().take(32) {
            let Some(level) = entry
                .as_str()
                .or_else(|| entry["reasoningEffort"].as_str())
                .or_else(|| entry["value"].as_str())
                .filter(|level| valid_effort(level))
            else {
                continue;
            };
            if !result.iter().any(|existing| existing == level) {
                result.push(level.to_owned());
            }
        }
    }
    result
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionMode {
    #[default]
    Supervised,
    ChatOnly,
}

impl PermissionMode {
    pub fn allows_actions(self) -> bool {
        self != Self::ChatOnly
    }

    pub fn requires_approval(self) -> bool {
        true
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

pub const MAX_HOMAI_CHATS: usize = 100;
pub const MAX_HOMAI_CHAT_MESSAGES: usize = 100;
pub const MAX_HOMAI_CHAT_MESSAGE_BYTES: usize = 32 * 1024;
pub const MAX_HOMAI_CHAT_BYTES: usize = 128 * 1024;
pub const MAX_HOMAI_CHATS_TOTAL_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_HOMAI_CHAT_TITLE_CHARS: usize = 100;
pub const MAX_HOMAI_CHAT_PREVIEW_CHARS: usize = 140;
pub const TRUNCATION_SUFFIX: &str = "\n… [truncated]";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HomaiChatRole {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomaiSavedMessage {
    pub role: HomaiChatRole,
    pub content: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub interrupted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<HomaiProvider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// Persisted and synced conversation record. Only sanitized user/assistant
/// text, interruption markers, and provider/model metadata are kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomaiChat {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub messages: Vec<HomaiSavedMessage>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomaiChatSummary {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub message_count: usize,
    pub preview: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomaiChatDetail {
    #[serde(flatten)]
    pub summary: HomaiChatSummary,
    pub messages: Vec<HomaiSavedMessage>,
}

fn default_chats_store_version() -> u32 {
    1
}

fn default_history_enabled() -> bool {
    true
}

/// Vault-encrypted local store envelope for Homai chat history.
/// Never stores plaintext transcripts on disk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncryptedHomaiChatsStore {
    #[serde(default = "default_chats_store_version")]
    pub version: u32,
    #[serde(default = "default_history_enabled")]
    pub history_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ciphertext: Option<String>,
}

impl Default for EncryptedHomaiChatsStore {
    fn default() -> Self {
        Self {
            version: default_chats_store_version(),
            history_enabled: default_history_enabled(),
            ciphertext: None,
        }
    }
}

/// Truncates `input` so the returned UTF-8 string never exceeds `max_bytes`,
/// cutting strictly on Unicode scalar boundaries and appending `suffix` when
/// truncation occurs (when `suffix` itself fits in `max_bytes`).
pub fn truncate_utf8_bytes(input: &str, max_bytes: usize, suffix: &str) -> String {
    if input.len() <= max_bytes {
        return input.to_string();
    }
    if suffix.len() >= max_bytes {
        let mut end = max_bytes;
        while end > 0 && !input.is_char_boundary(end) {
            end -= 1;
        }
        return input[..end].to_string();
    }
    let keep = max_bytes - suffix.len();
    let mut end = keep;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = String::with_capacity(end + suffix.len());
    out.push_str(&input[..end]);
    out.push_str(suffix);
    out
}

fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(input: &str, max_chars: usize, ellipsis: bool) -> String {
    let mut chars = input.chars();
    let count = input.chars().count();
    if count <= max_chars {
        return input.to_string();
    }
    if ellipsis && max_chars > 1 {
        let mut out: String = chars.by_ref().take(max_chars - 1).collect();
        out.push('…');
        out
    } else {
        chars.take(max_chars).collect()
    }
}

pub fn normalize_chat_title(raw: &str, messages: &[HomaiSavedMessage]) -> String {
    let cleaned = collapse_whitespace(raw);
    if !cleaned.is_empty() {
        return truncate_chars(&cleaned, MAX_HOMAI_CHAT_TITLE_CHARS, true);
    }
    if let Some(first_user) = messages
        .iter()
        .find(|m| m.role == HomaiChatRole::User && !m.content.trim().is_empty())
    {
        let fallback = collapse_whitespace(&first_user.content);
        if !fallback.is_empty() {
            return truncate_chars(&fallback, MAX_HOMAI_CHAT_TITLE_CHARS, true);
        }
    }
    "New chat".to_string()
}

pub fn chat_preview(messages: &[HomaiSavedMessage]) -> String {
    let Some(last) = messages.iter().rev().find(|m| !m.content.trim().is_empty()) else {
        return String::new();
    };
    let collapsed = collapse_whitespace(&last.content);
    truncate_chars(&collapsed, MAX_HOMAI_CHAT_PREVIEW_CHARS, true)
}

impl HomaiChat {
    pub fn to_summary(&self) -> HomaiChatSummary {
        HomaiChatSummary {
            id: self.id.clone(),
            title: self.title.clone(),
            host_id: self.host_id.clone(),
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
            message_count: self.messages.len(),
            preview: chat_preview(&self.messages),
        }
    }

    pub fn to_detail(&self) -> HomaiChatDetail {
        HomaiChatDetail {
            summary: self.to_summary(),
            messages: self.messages.clone(),
        }
    }
}

fn serialized_len<T: Serialize>(value: &T) -> usize {
    serde_json::to_vec(value).map(|v| v.len()).unwrap_or(0)
}

/// Drops the oldest complete turn pair when the front is `(User, Assistant)`,
/// otherwise drops the single oldest message. When more than one message
/// remains and an orphaned leading `Assistant` message is left behind, drops
/// that orphan too so history windows stay turn-aligned.
fn evict_oldest_turn(messages: &mut Vec<HomaiSavedMessage>) {
    if messages.is_empty() {
        return;
    }
    if messages.len() >= 2
        && messages[0].role == HomaiChatRole::User
        && messages[1].role == HomaiChatRole::Assistant
    {
        messages.drain(0..2);
    } else {
        messages.remove(0);
    }
    while messages.len() > 1 && messages[0].role == HomaiChatRole::Assistant {
        messages.remove(0);
    }
}

pub fn sanitize_and_bound_chat(chat: &mut HomaiChat) {
    for msg in &mut chat.messages {
        msg.content = truncate_utf8_bytes(&msg.content, MAX_HOMAI_CHAT_MESSAGE_BYTES, TRUNCATION_SUFFIX);
        msg.model = msg
            .model
            .take()
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty() && m.len() <= 256 && !m.chars().any(char::is_control));
    }
    chat.messages
        .retain(|msg| msg.interrupted || !msg.content.trim().is_empty());
    chat.title = normalize_chat_title(&chat.title, &chat.messages);

    while chat.messages.len() > MAX_HOMAI_CHAT_MESSAGES {
        let prev_len = chat.messages.len();
        evict_oldest_turn(&mut chat.messages);
        if chat.messages.len() == prev_len {
            break;
        }
    }

    while chat.messages.len() > 1 && serialized_len(chat) > MAX_HOMAI_CHAT_BYTES {
        let prev_len = chat.messages.len();
        evict_oldest_turn(&mut chat.messages);
        if chat.messages.len() == prev_len {
            break;
        }
    }

    // If a single remaining message still pushes the serialized chat over the
    // per-chat byte budget (e.g. JSON escaping overhead), shrink its content.
    loop {
        let current_len = serialized_len(chat);
        if current_len <= MAX_HOMAI_CHAT_BYTES {
            break;
        }
        let overflow = current_len.saturating_sub(MAX_HOMAI_CHAT_BYTES);
        let Some(msg) = chat.messages.first_mut() else {
            break;
        };
        if msg.content.is_empty() {
            break;
        }
        let target = msg.content.len().saturating_sub(overflow.max(64));
        let next = truncate_utf8_bytes(&msg.content, target, TRUNCATION_SUFFIX);
        if next == msg.content {
            break;
        }
        msg.content = next;
    }
}

/// Applies per-chat and collection-wide deterministic bounds.
/// Returns chats sorted ascending by `id` for canonical sync hashing.
pub fn enforce_chat_collection_bounds(chats: &mut Vec<HomaiChat>) {
    for chat in chats.iter_mut() {
        sanitize_and_bound_chat(chat);
    }
    chats.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| b.id.cmp(&a.id)));
    if chats.len() > MAX_HOMAI_CHATS {
        chats.truncate(MAX_HOMAI_CHATS);
    }

    let mut kept = Vec::with_capacity(chats.len());
    let mut total_bytes = 2usize; // `[]`
    for chat in chats.drain(..) {
        let entry_bytes = serialized_len(&chat) + usize::from(!kept.is_empty());
        if kept.is_empty() || total_bytes + entry_bytes <= MAX_HOMAI_CHATS_TOTAL_BYTES {
            total_bytes += entry_bytes;
            kept.push(chat);
        }
    }

    kept.sort_by(|a, b| a.id.cmp(&b.id));
    *chats = kept;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_modes_default_to_supervised_and_deny_chat_actions() {
        assert_eq!(PermissionMode::default(), PermissionMode::Supervised);
        assert!(!PermissionMode::ChatOnly.allows_actions());
        assert!(PermissionMode::ChatOnly.requires_approval());
        assert!(PermissionMode::Supervised.allows_actions());
        assert!(PermissionMode::Supervised.requires_approval());
        assert_eq!(
            serde_json::to_string(&PermissionMode::ChatOnly).unwrap(),
            "\"chatOnly\""
        );
        for removed in ["auto", "autoAcceptEdits", "fullAccess"] {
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
        HomaiProvider::Antigravity,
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
        assert_eq!(config.enabled_providers.len(), 6);
        assert_eq!(
            serde_json::to_string(&HomaiProvider::OpenCode).unwrap(),
            "\"openCode\""
        );
        assert_eq!(
            serde_json::to_string(&HomaiProvider::Antigravity).unwrap(),
            "\"antigravity\""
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

#[cfg(test)]
mod chat_model_tests {
    use super::*;

    fn msg(role: HomaiChatRole, content: &str) -> HomaiSavedMessage {
        HomaiSavedMessage {
            role,
            content: content.into(),
            interrupted: false,
            provider: None,
            model: None,
        }
    }

    fn chat(id: &str, updated_at: &str, messages: Vec<HomaiSavedMessage>) -> HomaiChat {
        HomaiChat {
            id: id.into(),
            title: format!("Chat {id}"),
            host_id: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: updated_at.into(),
            messages,
        }
    }

    #[test]
    fn utf8_truncation_respects_persian_and_emoji_boundaries() {
        let persian = "سلام دنیا 🚀 بررسی وضعیت سرور ".repeat(20);
        for limit in [25, 26, 27, 40, 100] {
            let truncated = truncate_utf8_bytes(&persian, limit, TRUNCATION_SUFFIX);
            assert!(truncated.len() <= limit);
            assert!(truncated.ends_with(TRUNCATION_SUFFIX));
            assert!(std::str::from_utf8(truncated.as_bytes()).is_ok());
        }
    }

    #[test]
    fn chat_bounds_evict_oldest_complete_turns_and_truncate_large_messages() {
        let mut messages = Vec::new();
        for i in 0..60 {
            messages.push(msg(HomaiChatRole::User, &format!("question {i}")));
            messages.push(msg(HomaiChatRole::Assistant, &format!("answer {i}")));
        }
        messages.push(msg(HomaiChatRole::User, &"ا".repeat(40_000)));
        let mut item = chat("c1", "2026-01-02T00:00:00Z", messages);
        sanitize_and_bound_chat(&mut item);

        assert!(item.messages.len() <= MAX_HOMAI_CHAT_MESSAGES);
        assert_eq!(item.messages.first().unwrap().role, HomaiChatRole::User);
        assert!(item.messages.last().unwrap().content.len() <= MAX_HOMAI_CHAT_MESSAGE_BYTES);
        assert!(item
            .messages
            .last()
            .unwrap()
            .content
            .ends_with(TRUNCATION_SUFFIX));
        assert!(serialized_len(&item) <= MAX_HOMAI_CHAT_BYTES);
    }

    #[test]
    fn chat_byte_limit_trims_to_128kib() {
        let mut messages = Vec::new();
        for i in 0..10 {
            messages.push(msg(HomaiChatRole::User, &format!("q{i} {}", "x".repeat(20_000))));
            messages.push(msg(
                HomaiChatRole::Assistant,
                &format!("a{i} {}", "y".repeat(20_000)),
            ));
        }
        let mut item = chat("big", "2026-01-02T00:00:00Z", messages);
        sanitize_and_bound_chat(&mut item);
        assert!(serialized_len(&item) <= MAX_HOMAI_CHAT_BYTES);
        assert!(!item.messages.is_empty());
    }

    #[test]
    fn collection_bounds_keep_newest_100_and_respect_total_size() {
        let mut items = Vec::new();
        for i in 0..120 {
            items.push(chat(
                &format!("c-{i:03}"),
                &format!("2026-01-01T{:02}:{:02}:00Z", i / 60, i % 60),
                vec![msg(HomaiChatRole::User, "hello")],
            ));
        }
        enforce_chat_collection_bounds(&mut items);
        assert_eq!(items.len(), MAX_HOMAI_CHATS);
        assert!(!items.iter().any(|c| c.id == "c-000"));
        assert!(items.iter().any(|c| c.id == "c-119"));

        // Verify 4 MiB total cap across 50 ~90 KiB chats
        let mut heavy = Vec::new();
        for i in 0..55 {
            heavy.push(chat(
                &format!("h-{i:03}"),
                &format!("2026-01-02T00:{:02}:00Z", i),
                vec![
                    msg(HomaiChatRole::User, &"a".repeat(30_000)),
                    msg(HomaiChatRole::Assistant, &"b".repeat(30_000)),
                    msg(HomaiChatRole::User, &"c".repeat(30_000)),
                ],
            ));
        }
        enforce_chat_collection_bounds(&mut heavy);
        assert!(serialized_len(&heavy) <= MAX_HOMAI_CHATS_TOTAL_BYTES);
        assert!(heavy.iter().any(|c| c.id == "h-054"));
        assert!(!heavy.iter().any(|c| c.id == "h-000"));
    }

    #[test]
    fn chat_summary_detail_and_store_roundtrip_camel_case() {
        let item = HomaiChat {
            id: "chat-1".into(),
            title: "  Debug   nginx  ".into(),
            host_id: Some("host-42".into()),
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:05:00Z".into(),
            messages: vec![
                HomaiSavedMessage {
                    role: HomaiChatRole::User,
                    content: "Check logs".into(),
                    interrupted: false,
                    provider: None,
                    model: None,
                },
                HomaiSavedMessage {
                    role: HomaiChatRole::Assistant,
                    content: "Partial output".into(),
                    interrupted: true,
                    provider: Some(HomaiProvider::Codex),
                    model: Some("gpt-test".into()),
                },
            ],
        };
        let detail = item.to_detail();
        let json = serde_json::to_value(&detail).unwrap();
        assert_eq!(json["hostId"], "host-42");
        assert_eq!(json["messageCount"], 2);
        assert_eq!(json["preview"], "Partial output");
        assert_eq!(json["messages"][1]["interrupted"], true);
        assert_eq!(json["messages"][1]["provider"], "codex");
        assert_eq!(json["messages"][0].get("interrupted"), None);

        let store = EncryptedHomaiChatsStore::default();
        assert!(store.history_enabled);
        assert_eq!(store.version, 1);
        assert_eq!(store.ciphertext, None);
    }
}
