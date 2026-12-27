pub mod otp;

use crate::AppState;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use termifai_core::bastion::jumpserver::koko::validate_koko_segment;
use termifai_core::bastion::sync::{reconcile_synced_hosts, SyncDiffSummary, SyncReconcileOptions};
use termifai_core::bastion::{
    BastionProviderRegistry, ConnectionProtocol, DecryptedSecrets, ProviderContext,
    ResolvedConnection, TestConnectionOutput,
};
use termifai_core::model::bastion::{
    migrate_bastion_providers_vault, BastionProviderKind, BastionProviderRecord,
    JumpServerAuthMethod, JumpServerProviderConfig, KokoUsernameFormat, ProviderDescriptor,
    ProviderSpecificConfig, DEFAULT_JUMPSYNC_SSH_PORT,
};
use termifai_core::model::hosts::{migrate_hosts_vault, Host};
use zeroize::Zeroize;

const PENDING_LAUNCH_SECRET_TTL: Duration = Duration::from_secs(120);

struct PendingSecret {
    value: String,
    expires_at: Instant,
}

impl Drop for PendingSecret {
    fn drop(&mut self) {
        self.value.zeroize();
    }
}

impl fmt::Debug for PendingSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PendingSecret")
            .field("value", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

#[derive(Default)]
pub struct PendingLaunchSecrets {
    entries: Mutex<HashMap<String, PendingSecret>>,
}

impl fmt::Debug for PendingLaunchSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let len = self.entries.lock().map(|m| m.len()).unwrap_or(0);
        f.debug_struct("PendingLaunchSecrets")
            .field("count", &len)
            .finish()
    }
}

impl PendingLaunchSecrets {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn store(&self, marker: &str, secret: String) {
        if marker.trim().is_empty() || secret.is_empty() {
            return;
        }
        let now = Instant::now();
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, entry| entry.expires_at > now);
        guard.insert(
            marker.to_string(),
            PendingSecret {
                value: secret,
                expires_at: now + PENDING_LAUNCH_SECRET_TTL,
            },
        );
    }

    pub fn get(&self, marker: &str) -> Option<String> {
        let now = Instant::now();
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, entry| entry.expires_at > now);
        guard.get(marker).map(|entry| entry.value.clone())
    }

    pub fn clear(&self) {
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.clear();
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ResolveOptions {
    pub allow_interactive_otp: bool,
    pub allow_direct_fallback: bool,
}

impl Default for ResolveOptions {
    fn default() -> Self {
        Self {
            allow_interactive_otp: true,
            allow_direct_fallback: true,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BastionProviderViewConfig {
    Jumpserver {
        #[serde(rename = "baseUrl")]
        base_url: String,
        #[serde(rename = "sshHost")]
        ssh_host: Option<String>,
        #[serde(rename = "sshPort")]
        ssh_port: u16,
        username: String,
        #[serde(rename = "authMethod")]
        auth_method: JumpServerAuthMethod,
        #[serde(rename = "accessKeyId")]
        access_key_id: Option<String>,
        #[serde(rename = "sshKeyId")]
        ssh_key_id: Option<String>,
        #[serde(rename = "insecureSkipTlsVerify")]
        insecure_skip_tls_verify: bool,
        #[serde(rename = "orgId")]
        org_id: Option<String>,
        #[serde(rename = "kokoFormat")]
        koko_format: KokoUsernameFormat,
        #[serde(rename = "useAssetIdForLogin")]
        use_asset_id_for_login: bool,
    },
    #[allow(dead_code)]
    Boundary {
        addr: String,
        #[serde(rename = "authMethodId")]
        auth_method_id: Option<String>,
    },
    #[allow(dead_code)]
    Teleport {
        #[serde(rename = "proxyAddr")]
        proxy_addr: String,
        cluster: Option<String>,
    },
    #[allow(dead_code)]
    Cyberark {
        #[serde(rename = "baseUrl")]
        base_url: String,
        #[serde(rename = "psmSshHost")]
        psm_ssh_host: Option<String>,
    },
    #[allow(dead_code)]
    SshJumpHost {
        #[serde(rename = "jumpHostId")]
        jump_host_id: String,
    },
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BastionProviderView {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub kind: BastionProviderKind,
    pub config: BastionProviderViewConfig,
    pub has_access_key_secret: bool,
    pub has_private_token: bool,
    pub has_password: bool,
    pub has_ssh_password: bool,
    pub last_synced_at: Option<String>,
    pub last_sync_error: Option<String>,
    pub last_synced_host_count: Option<usize>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<&BastionProviderRecord> for BastionProviderView {
    fn from(rec: &BastionProviderRecord) -> Self {
        let (config, has_access_key_secret, has_private_token, has_password, has_ssh_password) =
            match &rec.config {
                ProviderSpecificConfig::Jumpserver(cfg) => (
                    BastionProviderViewConfig::Jumpserver {
                        base_url: cfg.base_url.clone(),
                        ssh_host: cfg.ssh_host.clone(),
                        ssh_port: cfg.ssh_port,
                        username: cfg.username.clone(),
                        auth_method: cfg.auth_method,
                        access_key_id: cfg.access_key_id.clone(),
                        ssh_key_id: cfg.ssh_key_id.clone(),
                        insecure_skip_tls_verify: cfg.insecure_skip_tls_verify,
                        org_id: cfg.org_id.clone(),
                        koko_format: cfg.koko_format,
                        use_asset_id_for_login: cfg.use_asset_id_for_login,
                    },
                    cfg.access_key_secret
                        .as_deref()
                        .is_some_and(|s| !s.is_empty()),
                    cfg.private_token.as_deref().is_some_and(|s| !s.is_empty()),
                    cfg.password.as_deref().is_some_and(|s| !s.is_empty()),
                    cfg.ssh_password.as_deref().is_some_and(|s| !s.is_empty()),
                ),
                ProviderSpecificConfig::Boundary {
                    addr,
                    auth_method_id,
                } => (
                    BastionProviderViewConfig::Boundary {
                        addr: addr.clone(),
                        auth_method_id: auth_method_id.clone(),
                    },
                    false,
                    false,
                    false,
                    false,
                ),
                ProviderSpecificConfig::Teleport {
                    proxy_addr,
                    cluster,
                } => (
                    BastionProviderViewConfig::Teleport {
                        proxy_addr: proxy_addr.clone(),
                        cluster: cluster.clone(),
                    },
                    false,
                    false,
                    false,
                    false,
                ),
                ProviderSpecificConfig::Cyberark {
                    base_url,
                    psm_ssh_host,
                } => (
                    BastionProviderViewConfig::Cyberark {
                        base_url: base_url.clone(),
                        psm_ssh_host: psm_ssh_host.clone(),
                    },
                    false,
                    false,
                    false,
                    false,
                ),
                ProviderSpecificConfig::SshJumpHost { jump_host_id } => (
                    BastionProviderViewConfig::SshJumpHost {
                        jump_host_id: jump_host_id.clone(),
                    },
                    false,
                    false,
                    false,
                    false,
                ),
            };

        Self {
            id: rec.id.clone(),
            name: rec.name.clone(),
            enabled: rec.enabled,
            kind: rec.kind(),
            config,
            has_access_key_secret,
            has_private_token,
            has_password,
            has_ssh_password,
            last_synced_at: rec.last_synced_at.clone(),
            last_sync_error: rec.last_sync_error.clone(),
            last_synced_host_count: rec.last_synced_host_count,
            created_at: rec.created_at.clone(),
            updated_at: rec.updated_at.clone(),
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum SaveProviderConfigInput {
    Jumpserver {
        #[serde(rename = "baseUrl")]
        base_url: String,
        #[serde(rename = "sshHost")]
        ssh_host: Option<String>,
        #[serde(rename = "sshPort")]
        ssh_port: Option<u16>,
        username: String,
        #[serde(rename = "authMethod")]
        auth_method: JumpServerAuthMethod,
        #[serde(rename = "accessKeyId")]
        access_key_id: Option<String>,
        #[serde(rename = "accessKeySecret")]
        access_key_secret: Option<String>,
        #[serde(default, rename = "clearAccessKeySecret")]
        clear_access_key_secret: bool,
        #[serde(rename = "privateToken")]
        private_token: Option<String>,
        #[serde(default, rename = "clearPrivateToken")]
        clear_private_token: bool,
        password: Option<String>,
        #[serde(default, rename = "clearPassword")]
        clear_password: bool,
        #[serde(rename = "sshPassword")]
        ssh_password: Option<String>,
        #[serde(default, rename = "clearSshPassword")]
        clear_ssh_password: bool,
        #[serde(rename = "sshKeyId")]
        ssh_key_id: Option<String>,
        #[serde(default, rename = "insecureSkipTlsVerify")]
        insecure_skip_tls_verify: bool,
        #[serde(rename = "orgId")]
        org_id: Option<String>,
        #[serde(default, rename = "kokoFormat")]
        koko_format: KokoUsernameFormat,
        #[serde(default, rename = "useAssetIdForLogin")]
        use_asset_id_for_login: bool,
    },
    #[allow(dead_code)]
    Boundary {
        addr: String,
        #[serde(rename = "authMethodId")]
        auth_method_id: Option<String>,
    },
    #[allow(dead_code)]
    Teleport {
        #[serde(rename = "proxyAddr")]
        proxy_addr: String,
        cluster: Option<String>,
    },
    #[allow(dead_code)]
    Cyberark {
        #[serde(rename = "baseUrl")]
        base_url: String,
        #[serde(rename = "psmSshHost")]
        psm_ssh_host: Option<String>,
    },
    #[allow(dead_code)]
    SshJumpHost {
        #[serde(rename = "jumpHostId")]
        jump_host_id: String,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveBastionProviderRequest {
    pub id: Option<String>,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub config: SaveProviderConfigInput,
}

fn default_true() -> bool {
    true
}

impl fmt::Debug for SaveBastionProviderRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SaveBastionProviderRequest")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("enabled", &self.enabled)
            .field("config", &"<redacted>")
            .finish()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestBastionProviderRequest {
    pub provider_id: Option<String>,
    pub draft: Option<SaveBastionProviderRequest>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BastionSyncResult {
    pub provider_id: String,
    pub diff: SyncDiffSummary,
    pub warnings: Vec<String>,
    pub synced_host_count: usize,
    pub synced_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedSshLaunch {
    pub command: String,
    pub connection_label: String,
    pub connection_title: String,
    pub display_target: String,
}

pub fn list_provider_descriptors() -> Vec<ProviderDescriptor> {
    BastionProviderRegistry::with_builtin_providers().descriptors()
}

pub fn list_providers(app: &AppHandle) -> Result<Vec<BastionProviderView>, String> {
    let state = app.state::<AppState>();
    let vault = state
        .bastion_providers_store
        .load_with_migration(migrate_bastion_providers_vault)
        .map_err(|e| e.to_string())?;
    Ok(vault
        .providers
        .iter()
        .map(BastionProviderView::from)
        .collect())
}

fn load_provider_record(
    app: &AppHandle,
    provider_id: &str,
) -> Result<BastionProviderRecord, String> {
    let state = app.state::<AppState>();
    let vault = state
        .bastion_providers_store
        .load_with_migration(migrate_bastion_providers_vault)
        .map_err(|e| e.to_string())?;
    vault
        .providers
        .into_iter()
        .find(|p| p.id == provider_id)
        .ok_or_else(|| format!("Bastion provider '{}' not found", provider_id))
}

fn encrypt_secret_for_save(
    new_val: Option<String>,
    existing_encrypted: Option<&str>,
    clear: bool,
) -> Result<Option<String>, String> {
    if clear {
        return Ok(None);
    }
    let Some(raw) = new_val.filter(|s| !s.is_empty()) else {
        return Ok(existing_encrypted.map(str::to_string));
    };
    if raw.starts_with("v1:") {
        return Ok(Some(raw));
    }
    let guard = crate::vault::current_key();
    let key = guard
        .as_ref()
        .ok_or("Vault is locked — unlock it to save provider credentials")?;
    termifai_core::crypto::encrypt_field(key, &raw)
        .map(Some)
        .map_err(|e| format!("Failed to encrypt provider secret: {:?}", e))
}

fn decrypt_secret(stored: Option<&str>) -> Result<Option<String>, String> {
    let Some(val) = stored.filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if !val.starts_with("v1:") {
        return Ok(Some(val.to_string()));
    }
    let guard = crate::vault::current_key();
    let key = guard
        .as_ref()
        .ok_or("Vault is locked — unlock it to use saved bastion credentials")?;
    let mut current = termifai_core::crypto::decrypt_field(key, val)
        .map_err(|_| "Failed to decrypt saved bastion credential".to_string())?;
    for _ in 0..4 {
        if !current.starts_with("v1:") {
            break;
        }
        match termifai_core::crypto::decrypt_field(key, &current) {
            Ok(inner) => current = inner,
            Err(_) => break,
        }
    }
    Ok(Some(current))
}

fn build_record_from_request(
    req: SaveBastionProviderRequest,
    existing: Option<&BastionProviderRecord>,
    encrypt: bool,
) -> Result<BastionProviderRecord, String> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err("Provider name is required".to_string());
    }
    let id = req
        .id
        .filter(|s| !s.trim().is_empty())
        .or_else(|| existing.map(|e| e.id.clone()))
        .unwrap_or_else(|| format!("bp-{}", uuid::Uuid::new_v4()));

    let existing_jms = existing.and_then(|e| match &e.config {
        ProviderSpecificConfig::Jumpserver(c) => Some(c),
        _ => None,
    });

    let config = match req.config {
        SaveProviderConfigInput::Jumpserver {
            base_url,
            ssh_host,
            ssh_port,
            username,
            auth_method,
            access_key_id,
            access_key_secret,
            clear_access_key_secret,
            private_token,
            clear_private_token,
            password,
            clear_password,
            ssh_password,
            clear_ssh_password,
            ssh_key_id,
            insecure_skip_tls_verify,
            org_id,
            koko_format,
            use_asset_id_for_login,
        } => {
            let trimmed_url = base_url.trim().to_string();
            termifai_core::bastion::jumpserver::api::validate_base_url(&trimmed_url)
                .map_err(String::from)?;

            let trimmed_user = username.trim().to_string();
            validate_koko_segment("JumpServer username", &trimmed_user).map_err(String::from)?;

            let trimmed_ssh_host = ssh_host
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Some(ref sh) = trimmed_ssh_host {
                validate_koko_segment("KoKo SSH host", sh).map_err(String::from)?;
            }

            let port = ssh_port
                .filter(|p| *p > 0)
                .unwrap_or(DEFAULT_JUMPSYNC_SSH_PORT);

            let trimmed_ak_id = access_key_id
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let trimmed_ssh_key_id = ssh_key_id
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let trimmed_org_id = org_id
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let resolve_secret = |new_val: Option<String>,
                                  existing_val: Option<&str>,
                                  clear: bool|
             -> Result<Option<String>, String> {
                if encrypt {
                    encrypt_secret_for_save(new_val, existing_val, clear)
                } else if clear {
                    Ok(None)
                } else {
                    Ok(new_val
                        .filter(|s| !s.is_empty())
                        .or_else(|| existing_val.map(str::to_string)))
                }
            };

            let stored_ak_secret = resolve_secret(
                access_key_secret,
                existing_jms.and_then(|c| c.access_key_secret.as_deref()),
                clear_access_key_secret,
            )?;
            let stored_private_token = resolve_secret(
                private_token,
                existing_jms.and_then(|c| c.private_token.as_deref()),
                clear_private_token,
            )?;
            let stored_password = resolve_secret(
                password,
                existing_jms.and_then(|c| c.password.as_deref()),
                clear_password,
            )?;
            let stored_ssh_password = resolve_secret(
                ssh_password,
                existing_jms.and_then(|c| c.ssh_password.as_deref()),
                clear_ssh_password,
            )?;

            match auth_method {
                JumpServerAuthMethod::AccessKey => {
                    if trimmed_ak_id.is_none() {
                        return Err("JumpServer Access Key ID is required".to_string());
                    }
                    if stored_ak_secret.as_deref().map_or(true, str::is_empty) {
                        return Err("JumpServer Access Key Secret is required".to_string());
                    }
                }
                JumpServerAuthMethod::PrivateToken => {
                    if stored_private_token.as_deref().map_or(true, str::is_empty) {
                        return Err("JumpServer Private Token is required".to_string());
                    }
                }
                JumpServerAuthMethod::Password => {
                    if stored_password.as_deref().map_or(true, str::is_empty) {
                        return Err("JumpServer password is required".to_string());
                    }
                }
            }

            ProviderSpecificConfig::Jumpserver(JumpServerProviderConfig {
                base_url: trimmed_url,
                ssh_host: trimmed_ssh_host,
                ssh_port: port,
                username: trimmed_user,
                auth_method,
                access_key_id: trimmed_ak_id,
                access_key_secret: stored_ak_secret,
                private_token: stored_private_token,
                password: stored_password,
                ssh_password: stored_ssh_password,
                ssh_key_id: trimmed_ssh_key_id,
                insecure_skip_tls_verify,
                org_id: trimmed_org_id,
                koko_format,
                use_asset_id_for_login,
            })
        }
        SaveProviderConfigInput::Boundary { .. } => {
            return Err(
                "HashiCorp Boundary provider support is planned for a future release".into(),
            );
        }
        SaveProviderConfigInput::Teleport { .. } => {
            return Err("Teleport provider support is planned for a future release".into());
        }
        SaveProviderConfigInput::Cyberark { .. } => {
            return Err("CyberArk PAM provider support is planned for a future release".into());
        }
        SaveProviderConfigInput::SshJumpHost { .. } => {
            return Err("SSH Jump Host provider support is planned for a future release".into());
        }
    };

    let now = now_iso();
    Ok(BastionProviderRecord {
        id,
        name,
        enabled: req.enabled,
        config,
        last_synced_at: existing.and_then(|e| e.last_synced_at.clone()),
        last_sync_error: existing.and_then(|e| e.last_sync_error.clone()),
        last_synced_host_count: existing.and_then(|e| e.last_synced_host_count),
        created_at: existing
            .map(|e| e.created_at.clone())
            .unwrap_or_else(|| now.clone()),
        updated_at: now,
    })
}

fn build_decrypted_secrets(
    app: &AppHandle,
    record: &BastionProviderRecord,
) -> Result<DecryptedSecrets, String> {
    match &record.config {
        ProviderSpecificConfig::Jumpserver(cfg) => {
            let private_key_path = if let Some(ref key_id) = cfg.ssh_key_id {
                if key_id.trim().is_empty() {
                    None
                } else {
                    Some(crate::ssh_keys::private_key_path(app, key_id)?)
                }
            } else {
                None
            };
            Ok(DecryptedSecrets {
                access_key_secret: decrypt_secret(cfg.access_key_secret.as_deref())?,
                private_token: decrypt_secret(cfg.private_token.as_deref())?,
                password: decrypt_secret(cfg.password.as_deref())?,
                ssh_password: decrypt_secret(cfg.ssh_password.as_deref())?,
                private_key_path,
            })
        }
        _ => Ok(DecryptedSecrets::default()),
    }
}

pub fn save_provider(
    app: &AppHandle,
    request: SaveBastionProviderRequest,
) -> Result<BastionProviderView, String> {
    let state = app.state::<AppState>();
    let existing = if let Some(id) = request.id.as_ref().filter(|s| !s.trim().is_empty()) {
        load_provider_record(app, id).ok()
    } else {
        None
    };

    let record = build_record_from_request(request, existing.as_ref(), true)?;
    let view = BastionProviderView::from(&record);

    state
        .bastion_providers_store
        .update_with_migration(migrate_bastion_providers_vault, |vault| {
            if let Some(slot) = vault.providers.iter_mut().find(|p| p.id == record.id) {
                *slot = record.clone();
            } else {
                vault.providers.insert(0, record.clone());
            }
        })
        .map_err(|e| e.to_string())?;

    state.bastion_session_cache.invalidate_provider(&record.id);

    Ok(view)
}

pub fn remove_provider(
    app: &AppHandle,
    id: String,
    remove_synced_hosts: bool,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut found = false;
    state
        .bastion_providers_store
        .update_with_migration(migrate_bastion_providers_vault, |vault| {
            let before = vault.providers.len();
            vault.providers.retain(|p| p.id != id);
            found = vault.providers.len() != before;
        })
        .map_err(|e| e.to_string())?;

    if !found {
        return Err(format!("Bastion provider '{}' not found", id));
    }

    state.bastion_session_cache.invalidate_provider(&id);

    if remove_synced_hosts {
        let mut removed_host_ids = Vec::new();
        let mut removed_group_ids = Vec::new();
        state
            .hosts_store
            .update_with_migration(migrate_hosts_vault, |vault| {
                let mut next_hosts = Vec::with_capacity(vault.hosts.len());
                for host in vault.hosts.drain(..) {
                    let belongs = host.bastion.as_ref().is_some_and(|m| m.provider_id == id);
                    if belongs && host.sync_server != Some(true) {
                        removed_host_ids.push(host.id);
                    } else {
                        next_hosts.push(host);
                    }
                }
                vault.hosts = next_hosts;

                let used_groups: HashSet<String> = vault
                    .hosts
                    .iter()
                    .filter_map(|h| h.group_id.clone())
                    .collect();
                let mut next_groups = Vec::with_capacity(vault.groups.len());
                for group in vault.groups.drain(..) {
                    let belongs = group.bastion.as_ref().is_some_and(|m| m.provider_id == id);
                    if belongs && !used_groups.contains(&group.id) {
                        removed_group_ids.push(group.id);
                    } else {
                        next_groups.push(group);
                    }
                }
                vault.groups = next_groups;
            })
            .map_err(|e| e.to_string())?;

        if !removed_host_ids.is_empty() {
            crate::tombstones::record(app, crate::tombstones::EntityKind::Host, &removed_host_ids)?;
        }
        if !removed_group_ids.is_empty() {
            crate::tombstones::record(
                app,
                crate::tombstones::EntityKind::Group,
                &removed_group_ids,
            )?;
        }
        if !removed_host_ids.is_empty() || !removed_group_ids.is_empty() {
            crate::sync::mark_dirty(app);
        }
    }

    Ok(())
}

pub fn test_provider_connection(
    app: &AppHandle,
    request: TestBastionProviderRequest,
) -> Result<TestConnectionOutput, String> {
    let is_draft = request.draft.is_some();
    let record = if let Some(draft) = request.draft {
        let existing = draft
            .id
            .as_ref()
            .filter(|s| !s.trim().is_empty())
            .and_then(|id| load_provider_record(app, id).ok());
        build_record_from_request(draft, existing.as_ref(), false)?
    } else if let Some(id) = request.provider_id {
        load_provider_record(app, &id)?
    } else {
        return Err("Provide either a saved providerId or a draft configuration".to_string());
    };

    let secrets = build_decrypted_secrets(app, &record)?;
    let state = app.state::<AppState>();
    let handler = otp::TauriChallengeHandler {
        app: app.clone(),
        broker: Arc::clone(&state.otp_broker),
    };
    let ctx = ProviderContext {
        record: &record,
        secrets: &secrets,
        challenge_handler: Some(&handler),
        session_cache: if is_draft {
            None
        } else {
            Some(&state.bastion_session_cache)
        },
        allow_direct_fallback: true,
    };

    let registry = BastionProviderRegistry::with_builtin_providers();
    registry.test_connection(&ctx).map_err(String::from)
}

pub fn sync_provider(app: &AppHandle, provider_id: String) -> Result<BastionSyncResult, String> {
    let record = load_provider_record(app, &provider_id)?;
    if !record.enabled {
        return Err(format!(
            "Provider '{}' is disabled — enable it to sync",
            record.name
        ));
    }
    let secrets = build_decrypted_secrets(app, &record)?;
    let state = app.state::<AppState>();
    let handler = otp::TauriChallengeHandler {
        app: app.clone(),
        broker: Arc::clone(&state.otp_broker),
    };
    let ctx = ProviderContext {
        record: &record,
        secrets: &secrets,
        challenge_handler: Some(&handler),
        session_cache: Some(&state.bastion_session_cache),
        allow_direct_fallback: true,
    };

    let registry = BastionProviderRegistry::with_builtin_providers();
    let sync_output = match registry.sync_hosts(&ctx) {
        Ok(out) => out,
        Err(err) => {
            let err_msg = err.to_string();
            let _ = state.bastion_providers_store.update_with_migration(
                migrate_bastion_providers_vault,
                |vault| {
                    if let Some(p) = vault.providers.iter_mut().find(|p| p.id == provider_id) {
                        p.last_sync_error = Some(err_msg.clone());
                    }
                },
            );
            return Err(err_msg);
        }
    };

    let now = now_iso();
    let mut diff = SyncDiffSummary::default();
    let synced_host_count = sync_output.hosts.len();

    state
        .hosts_store
        .update_with_migration(migrate_hosts_vault, |vault| {
            diff = reconcile_synced_hosts(
                vault,
                &record.id,
                record.kind(),
                &record.name,
                &sync_output,
                &SyncReconcileOptions {
                    remove_missing: true,
                    now_iso: now.clone(),
                },
            );
        })
        .map_err(|e| e.to_string())?;

    if !diff.removed_host_ids.is_empty() {
        crate::tombstones::record(
            app,
            crate::tombstones::EntityKind::Host,
            &diff.removed_host_ids,
        )?;
    }
    if !diff.removed_group_ids.is_empty() {
        crate::tombstones::record(
            app,
            crate::tombstones::EntityKind::Group,
            &diff.removed_group_ids,
        )?;
    }

    state
        .bastion_providers_store
        .update_with_migration(migrate_bastion_providers_vault, |vault| {
            if let Some(p) = vault.providers.iter_mut().find(|p| p.id == provider_id) {
                p.last_synced_at = Some(now.clone());
                p.last_sync_error = None;
                p.last_synced_host_count = Some(synced_host_count);
                p.updated_at = now.clone();
            }
        })
        .map_err(|e| e.to_string())?;

    if diff.added > 0
        || diff.updated > 0
        || diff.removed > 0
        || diff.groups_added > 0
        || diff.groups_updated > 0
        || diff.groups_removed > 0
    {
        crate::sync::mark_dirty(app);
    }

    Ok(BastionSyncResult {
        provider_id,
        diff,
        warnings: sync_output.warnings,
        synced_host_count,
        synced_at: now,
    })
}

pub fn ensure_provider_session(
    app: &AppHandle,
    host: &Host,
    allow_interactive_otp: bool,
) -> Result<(), String> {
    let Some(ref meta) = host.bastion else {
        return Ok(());
    };
    let record = load_provider_record(app, &meta.provider_id)?;
    if !record.enabled {
        return Err(format!(
            "Bastion provider '{}' is disabled — enable it in Providers settings to connect",
            record.name
        ));
    }
    let secrets = build_decrypted_secrets(app, &record)?;
    let state = app.state::<AppState>();
    let handler = otp::TauriChallengeHandler {
        app: app.clone(),
        broker: Arc::clone(&state.otp_broker),
    };
    let ctx = ProviderContext {
        record: &record,
        secrets: &secrets,
        challenge_handler: if allow_interactive_otp {
            Some(&handler)
        } else {
            None
        },
        session_cache: Some(&state.bastion_session_cache),
        allow_direct_fallback: false,
    };

    let registry = BastionProviderRegistry::with_builtin_providers();
    registry.ensure_session(&ctx).map_err(String::from)
}

pub fn resolve_host_connection(
    app: &AppHandle,
    host: &Host,
    protocol: ConnectionProtocol,
) -> Result<Option<(ResolvedConnection, String)>, String> {
    resolve_host_connection_with_options(app, host, protocol, ResolveOptions::default())
}

pub fn resolve_host_connection_with_options(
    app: &AppHandle,
    host: &Host,
    protocol: ConnectionProtocol,
    opts: ResolveOptions,
) -> Result<Option<(ResolvedConnection, String)>, String> {
    let Some(ref meta) = host.bastion else {
        return Ok(None);
    };
    let record = load_provider_record(app, &meta.provider_id)?;
    if !record.enabled {
        return Err(format!(
            "Bastion provider '{}' is disabled — enable it in Providers settings to connect",
            record.name
        ));
    }
    let secrets = build_decrypted_secrets(app, &record)?;
    let state = app.state::<AppState>();
    let handler = otp::TauriChallengeHandler {
        app: app.clone(),
        broker: Arc::clone(&state.otp_broker),
    };
    let ctx = ProviderContext {
        record: &record,
        secrets: &secrets,
        challenge_handler: if opts.allow_interactive_otp {
            Some(&handler)
        } else {
            None
        },
        session_cache: Some(&state.bastion_session_cache),
        allow_direct_fallback: opts.allow_direct_fallback,
    };

    let registry = BastionProviderRegistry::with_builtin_providers();
    let resolved = registry
        .resolve_connection(&ctx, host, protocol)
        .map_err(String::from)?;
    Ok(Some((resolved, record.name)))
}

pub fn resolve_host_ssh_password(app: &AppHandle, host: &Host) -> Option<String> {
    let meta = host.bastion.as_ref()?;
    let record = load_provider_record(app, &meta.provider_id).ok()?;
    let secrets = build_decrypted_secrets(app, &record).ok()?;
    secrets
        .ssh_password
        .filter(|s| !s.is_empty())
        .or_else(|| secrets.password.filter(|s| !s.is_empty()))
}

pub fn provider_display_name(app: &AppHandle, provider_id: &str) -> Option<String> {
    load_provider_record(app, provider_id).ok().map(|r| r.name)
}

fn posix_shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub fn prepare_ssh_launch(
    app: &AppHandle,
    host_id: &str,
    ready_marker: &str,
) -> Result<PreparedSshLaunch, String> {
    let vault = crate::hosts::list_hosts(app)?;
    let host = vault
        .hosts
        .into_iter()
        .find(|h| h.id == host_id)
        .ok_or_else(|| format!("Host '{}' not found", host_id))?;

    let (resolved, _provider_name) = resolve_host_connection(app, &host, ConnectionProtocol::Ssh)?
        .ok_or_else(|| format!("Host '{}' is not managed by a bastion provider", host.name))?;

    crate::hosts::validate_bastion_ssh_identity(&resolved.username, &resolved.hostname)?;

    if let Some(secret) = resolved.password.filter(|s| !s.is_empty()) {
        if !ready_marker.trim().is_empty() {
            app.state::<AppState>()
                .bastion_launch_secrets
                .store(ready_marker, secret);
        }
    }

    let mut parts: Vec<String> = vec![
        "ssh".into(),
        "-v".into(),
        "-tt".into(),
        "-o".into(),
        "StrictHostKeyChecking=accept-new".into(),
        "-o".into(),
        "ServerAliveInterval=5".into(),
        "-o".into(),
        "ServerAliveCountMax=3".into(),
    ];

    for (k, v) in &resolved.extra_ssh_options {
        parts.push("-o".into());
        parts.push(posix_shell_quote(&format!("{k}={v}")));
    }

    if let Some(ref pj) = resolved.proxy_jump {
        crate::hosts::validate_bastion_ssh_identity(&pj.username, &pj.hostname)?;
        parts.push("-J".into());
        let jump_spec = if pj.port != 22 {
            format!("{}@{}:{}", pj.username, pj.hostname, pj.port)
        } else {
            format!("{}@{}", pj.username, pj.hostname)
        };
        parts.push(posix_shell_quote(&jump_spec));
    }

    if let Some(ref key_path) = resolved.private_key_path {
        if !key_path.trim().is_empty() {
            parts.push("-i".into());
            parts.push(posix_shell_quote(key_path));
        }
    }

    if resolved.port != 22 {
        parts.push("-p".into());
        parts.push(resolved.port.to_string());
    }

    if resolved.use_login_flag {
        parts.push("-l".into());
        parts.push(posix_shell_quote(&resolved.username));
        parts.push("--".into());
        parts.push(posix_shell_quote(&resolved.hostname));
    } else {
        parts.push("--".into());
        parts.push(posix_shell_quote(&format!(
            "{}@{}",
            resolved.username, resolved.hostname
        )));
    }

    let connection_title = if host.name.trim().is_empty() {
        host.hostname.clone()
    } else {
        host.name.clone()
    };

    Ok(PreparedSshLaunch {
        command: parts.join(" "),
        connection_label: resolved.display_target.clone(),
        connection_title,
        display_target: resolved.display_target,
    })
}

fn now_iso() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_save_request(base_url: &str, secret: Option<&str>) -> SaveBastionProviderRequest {
        SaveBastionProviderRequest {
            id: None,
            name: "Lab JumpServer".into(),
            enabled: true,
            config: SaveProviderConfigInput::Jumpserver {
                base_url: base_url.into(),
                ssh_host: None,
                ssh_port: Some(2222),
                username: "alice".into(),
                auth_method: JumpServerAuthMethod::AccessKey,
                access_key_id: Some("ak-id".into()),
                access_key_secret: secret.map(str::to_string),
                clear_access_key_secret: false,
                private_token: None,
                clear_private_token: false,
                password: None,
                clear_password: false,
                ssh_password: Some("ssh-secret-pw".into()),
                clear_ssh_password: false,
                ssh_key_id: None,
                insecure_skip_tls_verify: false,
                org_id: None,
                koko_format: KokoUsernameFormat::Auto,
                use_asset_id_for_login: false,
            },
        }
    }

    #[test]
    fn save_request_debug_redacts_all_secrets() {
        let req = sample_save_request("https://jms.example.com", Some("super-secret-ak"));
        let dbg = format!("{req:?}");
        assert!(!dbg.contains("super-secret-ak"));
        assert!(!dbg.contains("ssh-secret-pw"));
        assert!(dbg.contains("<redacted>"));
    }

    #[test]
    fn build_record_validates_url_and_required_auth_fields() {
        assert!(build_record_from_request(
            sample_save_request("ftp://jms.example.com", Some("sec")),
            None,
            false
        )
        .is_err());
        assert!(build_record_from_request(
            sample_save_request("https://jms.example.com", None),
            None,
            false
        )
        .is_err());
        let rec = build_record_from_request(
            sample_save_request("https://jms.example.com", Some("sec")),
            None,
            false,
        )
        .unwrap();
        assert_eq!(rec.name, "Lab JumpServer");
        assert_eq!(rec.kind(), BastionProviderKind::Jumpserver);
    }

    #[test]
    fn pending_launch_secrets_store_get_clear_ttl_and_redact() {
        let store = PendingLaunchSecrets::new();
        store.store("marker-1", "super-secret-token".into());

        let dbg = format!("{store:?}");
        assert!(!dbg.contains("super-secret-token"));
        assert!(dbg.contains("count: 1"));

        // Non-destructive read so StrictMode double-mounts still retrieve the secret
        assert_eq!(store.get("marker-1").as_deref(), Some("super-secret-token"));
        assert_eq!(store.get("marker-1").as_deref(), Some("super-secret-token"));

        // Expired entry is dropped on read
        {
            let mut guard = store.entries.lock().unwrap();
            guard.insert(
                "marker-expired".into(),
                PendingSecret {
                    value: "old-secret".into(),
                    expires_at: Instant::now() - Duration::from_secs(1),
                },
            );
        }
        assert_eq!(store.get("marker-expired"), None);

        store.clear();
        assert_eq!(store.get("marker-1"), None);
    }
}
