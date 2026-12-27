//! Vault-encrypted Homai chat history persistence, redaction, and IPC operations.
//! Blocking disk/crypto work is dispatched off Tauri command threads by `lib.rs`.
use crate::AppState;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use termifai_core::crypto::{self, VaultKey};
use termifai_core::homai_redact::{redact_text, RedactionOptions};
use termifai_core::model::homai::{
    enforce_chat_collection_bounds, normalize_chat_title, sanitize_and_bound_chat,
    EncryptedHomaiChatsStore, HomaiChat, HomaiChatDetail, HomaiChatSummary, HomaiSavedMessage,
};
use termifai_core::model::tombstones::{EntityKind, Tombstone};

pub const CHATS_CHANGED_EVENT: &str = "homai:chats-changed";
const MAX_CHAT_ID_BYTES: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomaiHistoryStatus {
    pub enabled: bool,
    pub vault_ready: bool,
    pub unlocked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HomaiChatScope {
    Current,
    All,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListChatsRequest {
    pub scope: HomaiChatScope,
    pub host_id: Option<String>,
    pub query: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveChatRequest {
    pub id: String,
    pub host_id: Option<String>,
    pub session_id: Option<String>,
    #[serde(default)]
    pub strict_privacy: bool,
    pub title: String,
    pub messages: Vec<HomaiSavedMessage>,
    pub expected_updated_at: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomaiChatsChanged {
    pub reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

pub fn emit_changed(app: &AppHandle, reason: &'static str, id: Option<String>) {
    let _ = app.emit(CHATS_CHANGED_EVENT, HomaiChatsChanged { reason, id });
}

/// Briefly copies the active vault DEK so callers never hold `vault::current_key()`
/// across disk I/O, PTY locks, or mutation mutexes.
fn clone_vault_key() -> Result<VaultKey, String> {
    let guard = crate::vault::current_key();
    let key = guard.as_ref().ok_or_else(|| "vault_locked".to_string())?;
    Ok(VaultKey::from_bytes(*key.as_bytes()))
}

fn encrypt_chats(key: &VaultKey, chats: &[HomaiChat]) -> Result<Option<String>, String> {
    if chats.is_empty() {
        return Ok(None);
    }
    let json = zeroize::Zeroizing::new(
        serde_json::to_string(chats).map_err(|e| format!("Failed to serialize chats: {e}"))?,
    );
    crypto::encrypt_field(key, &json)
        .map(Some)
        .map_err(|_| "Failed to encrypt chat history".to_string())
}

fn decrypt_chats_with_key(
    key: &VaultKey,
    store: &EncryptedHomaiChatsStore,
) -> Result<Vec<HomaiChat>, String> {
    let Some(token) = store.ciphertext.as_deref() else {
        return Ok(Vec::new());
    };
    let json = zeroize::Zeroizing::new(
        crypto::decrypt_field(key, token)
            .map_err(|_| "Failed to decrypt chat history".to_string())?,
    );
    serde_json::from_str(&json).map_err(|e| format!("Failed to parse chat history: {e}"))
}

fn decrypt_store_chats(store: &EncryptedHomaiChatsStore) -> Result<Vec<HomaiChat>, String> {
    if store.ciphertext.is_none() {
        return Ok(Vec::new());
    }
    let key = clone_vault_key()?;
    decrypt_chats_with_key(&key, store)
}

/// Loads decrypted local chats for sync. Fails with `"vault_locked"` when
/// encrypted chats exist on disk and the vault is locked so sync never treats
/// them as empty and overwrites remote history.
pub fn load_decrypted_chats_for_sync(app: &AppHandle) -> Result<Vec<HomaiChat>, String> {
    let store = app
        .state::<AppState>()
        .homai_chats_store
        .load()
        .map_err(|e| e.to_string())?;
    decrypt_store_chats(&store)
}

/// Writes synced chats back into `homai-chats.json`, preserving `history_enabled`.
/// Does nothing when both incoming and stored chats are empty.
pub fn apply_synced_chats(app: &AppHandle, chats: &[HomaiChat]) -> Result<(), String> {
    let state = app.state::<AppState>();
    let current = state.homai_chats_store.load().map_err(|e| e.to_string())?;
    if chats.is_empty() && current.ciphertext.is_none() {
        return Ok(());
    }
    let mut bounded = chats.to_vec();
    enforce_chat_collection_bounds(&mut bounded);
    let ciphertext = if bounded.is_empty() {
        None
    } else {
        let key = clone_vault_key()?;
        encrypt_chats(&key, &bounded)?
    };
    state
        .homai_chats_store
        .update(|stored| {
            stored.version = 1;
            stored.ciphertext = ciphertext;
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Strictly advances the whole-second UTC RFC3339 timestamp past `previous` so
/// lexicographical LWW comparisons in sync and optimistic concurrency remain
/// strictly monotonic (avoiding ASCII `'.' < 'Z'` ordering bugs).
fn next_timestamp(previous: Option<&str>) -> Result<String, String> {
    let now_sec = time::OffsetDateTime::now_utc()
        .replace_nanosecond(0)
        .map_err(|e| e.to_string())?;
    let candidate = match previous.and_then(|prev| {
        time::OffsetDateTime::parse(prev, &time::format_description::well_known::Rfc3339).ok()
    }) {
        Some(prev_dt) => {
            let prev_sec = prev_dt.replace_nanosecond(0).map_err(|e| e.to_string())?;
            if now_sec <= prev_sec {
                prev_sec + time::Duration::seconds(1)
            } else {
                now_sec
            }
        }
        None => now_sec,
    };
    candidate
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|e| e.to_string())
}

/// Reads session secrets from the PTY terminal buffer WITHOUT holding
/// `homai_mutations` or `vault::current_key()` to preserve lock ordering.
fn session_secrets_for(
    app: &AppHandle,
    session_id: Option<&str>,
) -> Vec<zeroize::Zeroizing<String>> {
    let Some(sid) = session_id.filter(|s| !s.trim().is_empty()) else {
        return Vec::new();
    };
    let buffer = app
        .state::<AppState>()
        .pty_manager
        .lock()
        .ok()
        .and_then(|pty| pty.terminal_buffer(sid).ok());
    buffer
        .and_then(|buf| {
            buf.lock().ok().map(|guard| {
                guard
                    .session_secrets()
                    .into_iter()
                    .map(|s| zeroize::Zeroizing::new(s.to_string()))
                    .collect()
            })
        })
        .unwrap_or_default()
}

fn validate_chat_id(id: &str) -> Result<String, String> {
    let trimmed = id.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_CHAT_ID_BYTES
        || trimmed.chars().any(char::is_control)
    {
        return Err("Invalid chat ID".into());
    }
    Ok(trimmed.to_string())
}

fn latest_tombstone_for(tombstones: &[Tombstone], id: &str) -> Option<String> {
    tombstones
        .iter()
        .filter(|t| t.entity == EntityKind::HomaiChat && t.id == id)
        .map(|t| t.deleted_at.as_str())
        .max()
        .map(str::to_owned)
}

fn redact_title_and_messages(
    title: &str,
    messages: Vec<HomaiSavedMessage>,
    options: RedactionOptions,
    secrets: &[&str],
) -> (String, Vec<HomaiSavedMessage>) {
    let redacted_title = redact_text(title, options, secrets).text;
    let redacted_messages = messages
        .into_iter()
        .map(|mut msg| {
            msg.content = redact_text(&msg.content, options, secrets).text;
            msg
        })
        .collect();
    (redacted_title, redacted_messages)
}

fn sort_chats_newest_first(chats: &mut [HomaiChat]) {
    chats.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.id.cmp(&a.id))
    });
}

pub fn history_status(app: &AppHandle) -> Result<HomaiHistoryStatus, String> {
    let store = app
        .state::<AppState>()
        .homai_chats_store
        .load()
        .map_err(|e| e.to_string())?;
    let vault_ready = crate::vault::read_crypto_meta(app)?.is_some();
    let unlocked = crate::vault::is_unlocked();
    Ok(HomaiHistoryStatus {
        enabled: store.history_enabled,
        vault_ready,
        unlocked,
    })
}

pub fn set_history_enabled(app: &AppHandle, enabled: bool) -> Result<HomaiHistoryStatus, String> {
    let state = app.state::<AppState>();
    let _mutation = state.homai_mutations.lock().map_err(|e| e.to_string())?;
    state
        .homai_chats_store
        .update(|store| {
            store.version = 1;
            store.history_enabled = enabled;
        })
        .map_err(|e| e.to_string())?;
    let status = HomaiHistoryStatus {
        enabled,
        vault_ready: crate::vault::read_crypto_meta(app)?.is_some(),
        unlocked: crate::vault::is_unlocked(),
    };
    emit_changed(app, "settings", None);
    Ok(status)
}

pub fn list_chats(
    app: &AppHandle,
    request: ListChatsRequest,
) -> Result<Vec<HomaiChatSummary>, String> {
    let key = clone_vault_key()?;
    let store = app
        .state::<AppState>()
        .homai_chats_store
        .load()
        .map_err(|e| e.to_string())?;
    let mut chats = decrypt_chats_with_key(&key, &store)?;
    let query = request
        .query
        .as_deref()
        .map(|q| q.trim().to_lowercase())
        .filter(|q| !q.is_empty());

    chats.retain(|chat| {
        if request.scope == HomaiChatScope::Current
            && chat.host_id.as_deref() != request.host_id.as_deref()
        {
            return false;
        }
        if let Some(needle) = query.as_deref() {
            let in_title = chat.title.to_lowercase().contains(needle);
            let in_messages = chat
                .messages
                .iter()
                .any(|m| m.content.to_lowercase().contains(needle));
            if !in_title && !in_messages {
                return false;
            }
        }
        true
    });

    sort_chats_newest_first(&mut chats);
    Ok(chats.iter().map(HomaiChat::to_summary).collect())
}

pub fn get_chat(app: &AppHandle, id: String) -> Result<Option<HomaiChatDetail>, String> {
    let id = validate_chat_id(&id)?;
    let key = clone_vault_key()?;
    let store = app
        .state::<AppState>()
        .homai_chats_store
        .load()
        .map_err(|e| e.to_string())?;
    let chats = decrypt_chats_with_key(&key, &store)?;
    Ok(chats
        .into_iter()
        .find(|chat| chat.id == id)
        .map(|chat| chat.to_detail()))
}

fn check_concurrency_and_tombstone(
    existing: Option<&HomaiChat>,
    expected_updated_at: Option<&str>,
    tombstone_at: Option<&str>,
) -> Result<(), String> {
    match expected_updated_at {
        None => {
            if tombstone_at.is_some() {
                return Err("chat_conflict: conversation was deleted".into());
            }
            if existing.is_some() {
                return Err("chat_conflict: conversation already exists".into());
            }
        }
        Some(expected) => {
            let Some(current) = existing else {
                return Err("chat_conflict: conversation no longer exists".into());
            };
            if tombstone_at.is_some_and(|deleted_at| deleted_at > current.updated_at.as_str()) {
                return Err("chat_conflict: conversation was deleted".into());
            }
            if current.updated_at != expected {
                return Err(
                    "chat_conflict: conversation was updated elsewhere; save as copy".into(),
                );
            }
        }
    }
    Ok(())
}

pub fn save_chat(app: &AppHandle, request: SaveChatRequest) -> Result<HomaiChatSummary, String> {
    let id = validate_chat_id(&request.id)?;
    if request.messages.is_empty() {
        return Err("Chat must contain at least one message".into());
    }
    // Acquire PTY secrets BEFORE `homai_mutations` to prevent lock inversions.
    let session_secrets = session_secrets_for(app, request.session_id.as_deref());
    let secret_refs: Vec<&str> = session_secrets.iter().map(|s| s.as_str()).collect();
    let redaction_options = RedactionOptions {
        strict_privacy: request.strict_privacy,
    };
    let (redacted_title, redacted_messages) = redact_title_and_messages(
        &request.title,
        request.messages,
        redaction_options,
        &secret_refs,
    );

    let state = app.state::<AppState>();
    let _mutation = state.homai_mutations.lock().map_err(|e| e.to_string())?;
    let key = clone_vault_key()?;
    let store = state.homai_chats_store.load().map_err(|e| e.to_string())?;
    if !store.history_enabled {
        return Err("history_disabled".into());
    }

    let mut chats = decrypt_chats_with_key(&key, &store)?;
    let tombstones = crate::tombstones::list(app)?;
    let tombstone_at = latest_tombstone_for(&tombstones, &id);
    let existing_idx = chats.iter().position(|chat| chat.id == id);
    let existing_ref = existing_idx.map(|idx| &chats[idx]);

    check_concurrency_and_tombstone(
        existing_ref,
        request.expected_updated_at.as_deref(),
        tombstone_at.as_deref(),
    )?;

    let prev_updated = existing_ref.map(|c| c.updated_at.as_str());
    let now = next_timestamp(prev_updated)?;
    let normalized_host = request
        .host_id
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty());

    let mut updated_chat = if let Some(existing) = existing_ref {
        HomaiChat {
            id: id.clone(),
            title: redacted_title,
            host_id: existing.host_id.clone(),
            created_at: existing.created_at.clone(),
            updated_at: now,
            messages: redacted_messages,
        }
    } else {
        HomaiChat {
            id: id.clone(),
            title: redacted_title,
            host_id: normalized_host,
            created_at: now.clone(),
            updated_at: now,
            messages: redacted_messages,
        }
    };

    sanitize_and_bound_chat(&mut updated_chat);
    if updated_chat.messages.is_empty() {
        return Err("Chat must contain at least one non-empty message".into());
    }
    let summary = updated_chat.to_summary();

    if let Some(idx) = existing_idx {
        chats[idx] = updated_chat;
    } else {
        chats.push(updated_chat);
    }

    let previous_ids: std::collections::HashSet<String> =
        chats.iter().map(|c| c.id.clone()).collect();
    enforce_chat_collection_bounds(&mut chats);
    let kept_ids: std::collections::HashSet<&str> = chats.iter().map(|c| c.id.as_str()).collect();
    let evicted_ids: Vec<String> = previous_ids
        .into_iter()
        .filter(|cid| !kept_ids.contains(cid.as_str()))
        .collect();
    if !evicted_ids.is_empty() {
        crate::tombstones::record(app, EntityKind::HomaiChat, &evicted_ids)?;
    }

    let ciphertext = encrypt_chats(&key, &chats)?;
    state
        .homai_chats_store
        .update(|stored| {
            stored.version = 1;
            stored.ciphertext = ciphertext;
        })
        .map_err(|e| e.to_string())?;
    crate::sync::mark_dirty(app);
    emit_changed(app, "save", Some(id));
    Ok(summary)
}

pub fn rename_chat(
    app: &AppHandle,
    id: String,
    title: String,
    expected_updated_at: String,
) -> Result<HomaiChatSummary, String> {
    let id = validate_chat_id(&id)?;
    let redacted_title = redact_text(&title, RedactionOptions::default(), &[]).text;
    let trimmed = redacted_title.trim();
    if trimmed.is_empty() {
        return Err("Chat title cannot be empty".into());
    }

    let state = app.state::<AppState>();
    let _mutation = state.homai_mutations.lock().map_err(|e| e.to_string())?;
    let key = clone_vault_key()?;
    let store = state.homai_chats_store.load().map_err(|e| e.to_string())?;
    let mut chats = decrypt_chats_with_key(&key, &store)?;
    let tombstones = crate::tombstones::list(app)?;
    let tombstone_at = latest_tombstone_for(&tombstones, &id);
    let existing_idx = chats.iter().position(|chat| chat.id == id);

    check_concurrency_and_tombstone(
        existing_idx.map(|idx| &chats[idx]),
        Some(expected_updated_at.as_str()),
        tombstone_at.as_deref(),
    )?;

    let chat = &mut chats[existing_idx.expect("validated above")];
    chat.title = normalize_chat_title(trimmed, &chat.messages);
    chat.updated_at = next_timestamp(Some(&chat.updated_at))?;
    let summary = chat.to_summary();

    chats.sort_by(|a, b| a.id.cmp(&b.id));
    let ciphertext = encrypt_chats(&key, &chats)?;
    state
        .homai_chats_store
        .update(|stored| {
            stored.version = 1;
            stored.ciphertext = ciphertext;
        })
        .map_err(|e| e.to_string())?;
    crate::sync::mark_dirty(app);
    emit_changed(app, "rename", Some(id));
    Ok(summary)
}

pub fn remove_chat(app: &AppHandle, id: String) -> Result<(), String> {
    let id = validate_chat_id(&id)?;
    let state = app.state::<AppState>();
    let _mutation = state.homai_mutations.lock().map_err(|e| e.to_string())?;
    let key = clone_vault_key()?;
    // Record tombstone first so an interrupted delete cannot resurrect via sync.
    crate::tombstones::record(app, EntityKind::HomaiChat, std::slice::from_ref(&id))?;
    let store = state.homai_chats_store.load().map_err(|e| e.to_string())?;
    let mut chats = decrypt_chats_with_key(&key, &store)?;
    chats.retain(|chat| chat.id != id);
    chats.sort_by(|a, b| a.id.cmp(&b.id));
    let ciphertext = encrypt_chats(&key, &chats)?;
    state
        .homai_chats_store
        .update(|stored| {
            stored.version = 1;
            stored.ciphertext = ciphertext;
        })
        .map_err(|e| e.to_string())?;
    crate::sync::mark_dirty(app);
    emit_changed(app, "delete", Some(id));
    Ok(())
}

pub fn clear_chats(app: &AppHandle) -> Result<usize, String> {
    let state = app.state::<AppState>();
    let _mutation = state.homai_mutations.lock().map_err(|e| e.to_string())?;
    let key = clone_vault_key()?;
    let store = state.homai_chats_store.load().map_err(|e| e.to_string())?;
    let chats = decrypt_chats_with_key(&key, &store)?;
    let ids: Vec<String> = chats.into_iter().map(|c| c.id).collect();
    let count = ids.len();
    if !ids.is_empty() {
        crate::tombstones::record(app, EntityKind::HomaiChat, &ids)?;
    }
    state
        .homai_chats_store
        .update(|stored| {
            stored.version = 1;
            stored.ciphertext = None;
        })
        .map_err(|e| e.to_string())?;
    crate::sync::mark_dirty(app);
    emit_changed(app, "clear", None);
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use termifai_core::model::homai::HomaiChatRole;

    fn sample_chat(id: &str, updated_at: &str) -> HomaiChat {
        HomaiChat {
            id: id.into(),
            title: "Server check".into(),
            host_id: Some("host-1".into()),
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: updated_at.into(),
            messages: vec![HomaiSavedMessage {
                role: HomaiChatRole::User,
                content: "check disk".into(),
                interrupted: false,
                provider: None,
                model: None,
            }],
        }
    }

    #[test]
    fn encrypted_envelope_roundtrips_and_hides_plaintext() {
        let key = VaultKey::from_bytes([7u8; 32]);
        let chats = vec![sample_chat("c1", "2026-01-01T00:01:00Z")];
        let ciphertext = encrypt_chats(&key, &chats).unwrap();
        assert!(ciphertext
            .as_deref()
            .is_some_and(|ct| ct.starts_with("v1:") && !ct.contains("Server check")));
        let store = EncryptedHomaiChatsStore {
            version: 1,
            history_enabled: true,
            ciphertext,
        };
        let decoded = decrypt_chats_with_key(&key, &store).unwrap();
        assert_eq!(decoded, chats);
        assert_eq!(encrypt_chats(&key, &[]).unwrap(), None);
    }

    #[test]
    fn next_timestamp_advances_strictly_past_previous() {
        for future in ["2099-01-01T00:00:00Z", "2099-01-01T00:00:00.999Z"] {
            let next = next_timestamp(Some(future)).unwrap();
            assert!(next.as_str() > future, "{next} should be > {future}");
            assert!(!next.contains('.'), "expected whole-second RFC3339: {next}");
        }
    }

    #[test]
    fn redacts_secrets_and_session_secrets_before_persistence() {
        let secrets = ["my-super-live-pass-987"];
        let (title, messages) = redact_title_and_messages(
            "Key sk-1234567890abcdefghijklmnop",
            vec![HomaiSavedMessage {
                role: HomaiChatRole::Assistant,
                content: "Password was my-super-live-pass-987 and Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.abc123def456".into(),
                interrupted: false,
                provider: None,
                model: None,
            }],
            RedactionOptions::default(),
            &secrets,
        );
        assert!(!title.contains("sk-1234567890abcdefghijklmnop"));
        assert!(!messages[0].content.contains("my-super-live-pass-987"));
        assert!(messages[0].content.contains("[REDACTED:"));
    }

    #[test]
    fn concurrency_and_tombstone_checks_reject_conflicts_and_deletes() {
        let existing = sample_chat("c1", "2026-01-02T00:00:00Z");
        // Create fails when chat already exists or is tombstoned
        assert!(check_concurrency_and_tombstone(Some(&existing), None, None)
            .unwrap_err()
            .starts_with("chat_conflict:"));
        assert!(
            check_concurrency_and_tombstone(None, None, Some("2026-01-01T00:00:00Z"))
                .unwrap_err()
                .starts_with("chat_conflict:")
        );
        assert!(check_concurrency_and_tombstone(None, None, None).is_ok());

        // Update succeeds only on matching timestamp without newer tombstone
        assert!(check_concurrency_and_tombstone(
            Some(&existing),
            Some("2026-01-02T00:00:00Z"),
            None
        )
        .is_ok());
        assert!(check_concurrency_and_tombstone(
            Some(&existing),
            Some("2026-01-01T00:00:00Z"),
            None
        )
        .unwrap_err()
        .starts_with("chat_conflict:"));
        assert!(check_concurrency_and_tombstone(
            Some(&existing),
            Some("2026-01-02T00:00:00Z"),
            Some("2026-01-03T00:00:00Z")
        )
        .unwrap_err()
        .starts_with("chat_conflict:"));
        assert!(
            check_concurrency_and_tombstone(None, Some("2026-01-02T00:00:00Z"), None)
                .unwrap_err()
                .starts_with("chat_conflict:")
        );
    }
}
