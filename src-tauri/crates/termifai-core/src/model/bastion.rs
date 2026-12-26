use serde::{Deserialize, Serialize};
use std::fmt;

pub const DEFAULT_JUMPSYNC_SSH_PORT: u16 = 2222;

fn default_koko_ssh_port() -> u16 {
    DEFAULT_JUMPSYNC_SSH_PORT
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BastionProviderKind {
    Jumpserver,
    Boundary,
    Teleport,
    Cyberark,
    SshJumpHost,
}

impl BastionProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Jumpserver => "jumpserver",
            Self::Boundary => "boundary",
            Self::Teleport => "teleport",
            Self::Cyberark => "cyberark",
            Self::SshJumpHost => "ssh_jump_host",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Jumpserver => "JumpServer",
            Self::Boundary => "HashiCorp Boundary",
            Self::Teleport => "Teleport",
            Self::Cyberark => "CyberArk PAM",
            Self::SshJumpHost => "SSH Jump Host",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderImplementationStatus {
    Available,
    Planned,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCapabilities {
    pub sync_hosts: bool,
    pub ssh: bool,
    pub sftp: bool,
    pub port_forward: bool,
    pub interactive_otp: bool,
    pub proxy_jump: bool,
    pub ephemeral_sessions: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDescriptor {
    pub kind: BastionProviderKind,
    pub display_name: String,
    pub short_badge: String,
    pub description: String,
    pub status: ProviderImplementationStatus,
    pub capabilities: ProviderCapabilities,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostSyncState {
    #[default]
    Synced,
    Stale,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostBastionMeta {
    pub provider_kind: BastionProviderKind,
    pub provider_id: String,
    pub external_asset_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_target_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_alias: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org_name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protocols: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sftp_allowed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port_forward_allowed: Option<bool>,
    #[serde(default)]
    pub disambiguate_by_id: bool,
    #[serde(default)]
    pub sync_state: HostSyncState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_name_override: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_group_override: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub synced_tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupBastionMeta {
    pub provider_kind: BastionProviderKind,
    pub provider_id: String,
    pub external_node_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_node_key: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JumpServerAuthMethod {
    #[default]
    AccessKey,
    PrivateToken,
    Password,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KokoUsernameFormat {
    #[default]
    Auto,
    At,
    Hash,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JumpServerProviderConfig {
    pub base_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_host: Option<String>,
    #[serde(default = "default_koko_ssh_port")]
    pub ssh_port: u16,
    pub username: String,
    #[serde(default)]
    pub auth_method: JumpServerAuthMethod,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_key_id: Option<String>,
    /// Encrypted `"v1:..."` vault token at rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_key_secret: Option<String>,
    /// Encrypted `"v1:..."` vault token at rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_token: Option<String>,
    /// Encrypted `"v1:..."` vault token at rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Optional separate SSH/KoKo gateway password (encrypted `"v1:..."` at rest).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_key_id: Option<String>,
    #[serde(default)]
    pub insecure_skip_tls_verify: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org_id: Option<String>,
    #[serde(default)]
    pub koko_format: KokoUsernameFormat,
    #[serde(default)]
    pub use_asset_id_for_login: bool,
}

fn redact_opt(value: &Option<String>) -> &'static str {
    if value.as_deref().is_some_and(|s| !s.is_empty()) {
        "<redacted>"
    } else {
        "<none>"
    }
}

impl fmt::Debug for JumpServerProviderConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JumpServerProviderConfig")
            .field("base_url", &self.base_url)
            .field("ssh_host", &self.ssh_host)
            .field("ssh_port", &self.ssh_port)
            .field("username", &self.username)
            .field("auth_method", &self.auth_method)
            .field("access_key_id", &self.access_key_id)
            .field("access_key_secret", &redact_opt(&self.access_key_secret))
            .field("private_token", &redact_opt(&self.private_token))
            .field("password", &redact_opt(&self.password))
            .field("ssh_password", &redact_opt(&self.ssh_password))
            .field("ssh_key_id", &self.ssh_key_id)
            .field("insecure_skip_tls_verify", &self.insecure_skip_tls_verify)
            .field("org_id", &self.org_id)
            .field("koko_format", &self.koko_format)
            .field("use_asset_id_for_login", &self.use_asset_id_for_login)
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProviderSpecificConfig {
    Jumpserver(JumpServerProviderConfig),
    Boundary {
        addr: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auth_method_id: Option<String>,
    },
    Teleport {
        proxy_addr: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cluster: Option<String>,
    },
    Cyberark {
        base_url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        psm_ssh_host: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    SshJumpHost {
        jump_host_id: String,
    },
}

impl ProviderSpecificConfig {
    pub fn kind(&self) -> BastionProviderKind {
        match self {
            Self::Jumpserver(_) => BastionProviderKind::Jumpserver,
            Self::Boundary { .. } => BastionProviderKind::Boundary,
            Self::Teleport { .. } => BastionProviderKind::Teleport,
            Self::Cyberark { .. } => BastionProviderKind::Cyberark,
            Self::SshJumpHost { .. } => BastionProviderKind::SshJumpHost,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BastionProviderRecord {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub config: ProviderSpecificConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sync_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_host_count: Option<usize>,
    pub created_at: String,
    pub updated_at: String,
}

fn default_true() -> bool {
    true
}

impl BastionProviderRecord {
    pub fn kind(&self) -> BastionProviderKind {
        self.config.kind()
    }
}

fn default_version() -> u32 {
    1
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BastionProvidersVault {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub providers: Vec<BastionProviderRecord>,
}

pub fn migrate_bastion_providers_vault(value: &mut serde_json::Value) {
    if value.get("version").is_none() {
        if let Some(obj) = value.as_object_mut() {
            obj.insert("version".to_string(), serde_json::Value::from(1u32));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jumpserver_config_debug_redacts_secrets() {
        let cfg = JumpServerProviderConfig {
            base_url: "https://jms.example.com".into(),
            ssh_host: Some("jms.example.com".into()),
            ssh_port: 2222,
            username: "alice".into(),
            auth_method: JumpServerAuthMethod::AccessKey,
            access_key_id: Some("ak-123".into()),
            access_key_secret: Some("super-secret-key".into()),
            private_token: Some("tok-secret".into()),
            password: Some("pass-secret".into()),
            ssh_password: Some("ssh-secret".into()),
            ssh_key_id: None,
            insecure_skip_tls_verify: false,
            org_id: None,
            koko_format: KokoUsernameFormat::Auto,
            use_asset_id_for_login: false,
        };
        let debug_str = format!("{cfg:?}");
        assert!(!debug_str.contains("super-secret-key"));
        assert!(!debug_str.contains("tok-secret"));
        assert!(!debug_str.contains("pass-secret"));
        assert!(!debug_str.contains("ssh-secret"));
        assert!(debug_str.contains("<redacted>"));
        assert!(debug_str.contains("ak-123"));
    }
}
