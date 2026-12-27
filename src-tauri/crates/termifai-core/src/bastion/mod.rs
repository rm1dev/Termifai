pub mod jumpserver;
pub mod session_cache;
pub mod stubs;
pub mod sync;

pub use session_cache::{BastionSessionCache, CachedJumpServerAuth};

use crate::model::bastion::{BastionProviderKind, BastionProviderRecord, ProviderDescriptor};
use crate::model::hosts::{Host, OsKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionProtocol {
    Ssh,
    Sftp,
    PortForward,
}

impl ConnectionProtocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ssh => "ssh",
            Self::Sftp => "sftp",
            Self::PortForward => "port_forward",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BastionError {
    Config(String),
    Auth(String),
    MfaRequired {
        prompt: String,
    },
    OtpCancelled,
    Network(String),
    Api {
        status: u16,
        message: String,
    },
    AclDenied {
        protocol: ConnectionProtocol,
        reason: String,
    },
    UnsupportedProvider {
        kind: BastionProviderKind,
        operation: &'static str,
    },
    NotFound(String),
}

impl fmt::Display for BastionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(msg) => write!(f, "Configuration error: {msg}"),
            Self::Auth(msg) => write!(f, "Authentication failed: {msg}"),
            Self::MfaRequired { prompt } => write!(f, "MFA verification required: {prompt}"),
            Self::OtpCancelled => write!(f, "OTP verification was cancelled"),
            Self::Network(msg) => write!(f, "Network error: {msg}"),
            Self::Api { status, message } => write!(f, "API error ({status}): {message}"),
            Self::AclDenied { protocol, reason } => {
                write!(
                    f,
                    "{} denied by bastion ACL policy: {reason}",
                    protocol.as_str().to_uppercase()
                )
            }
            Self::UnsupportedProvider { kind, operation } => write!(
                f,
                "{} provider does not support '{}' yet",
                kind.display_name(),
                operation
            ),
            Self::NotFound(msg) => write!(f, "Not found: {msg}"),
        }
    }
}

impl std::error::Error for BastionError {}

impl From<BastionError> for String {
    fn from(err: BastionError) -> String {
        err.to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractiveChallengeKind {
    Otp,
    Password,
    Confirmation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractiveChallenge {
    pub challenge_id: String,
    pub provider_kind: BastionProviderKind,
    pub provider_name: String,
    pub title: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    pub echo: bool,
    pub kind: InteractiveChallengeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

pub trait InteractiveChallengeHandler: Send + Sync {
    fn prompt(&self, challenge: &InteractiveChallenge) -> Result<String, BastionError>;
}

#[derive(Clone, Default)]
pub struct DecryptedSecrets {
    pub access_key_secret: Option<String>,
    pub private_token: Option<String>,
    pub password: Option<String>,
    pub ssh_password: Option<String>,
    pub private_key_path: Option<String>,
}

fn redact_secret(v: &Option<String>) -> &'static str {
    if v.as_deref().is_some_and(|s| !s.is_empty()) {
        "<redacted>"
    } else {
        "<none>"
    }
}

impl fmt::Debug for DecryptedSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DecryptedSecrets")
            .field("access_key_secret", &redact_secret(&self.access_key_secret))
            .field("private_token", &redact_secret(&self.private_token))
            .field("password", &redact_secret(&self.password))
            .field("ssh_password", &redact_secret(&self.ssh_password))
            .field("private_key_path", &self.private_key_path)
            .finish()
    }
}

pub struct ProviderContext<'a> {
    pub record: &'a BastionProviderRecord,
    pub secrets: &'a DecryptedSecrets,
    pub challenge_handler: Option<&'a dyn InteractiveChallengeHandler>,
    pub session_cache: Option<&'a BastionSessionCache>,
    pub allow_direct_fallback: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncedGroup {
    pub external_id: String,
    pub external_key: Option<String>,
    pub name: String,
    pub parent_external_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncedHost {
    pub external_asset_id: String,
    pub name: String,
    pub address: String,
    pub port: u16,
    pub os: OsKind,
    pub account_name: Option<String>,
    pub account_alias: Option<String>,
    pub group_external_id: Option<String>,
    pub remote_target_hint: Option<String>,
    pub org_id: Option<String>,
    pub org_name: Option<String>,
    pub protocols: Vec<String>,
    pub sftp_allowed: Option<bool>,
    pub port_forward_allowed: Option<bool>,
    pub disambiguate_by_id: bool,
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncHostsOutput {
    pub groups: Vec<SyncedGroup>,
    pub hosts: Vec<SyncedHost>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyJumpSpec {
    pub hostname: String,
    pub port: u16,
    pub username: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EphemeralSessionMeta {
    pub session_id: String,
    pub expires_at: Option<String>,
    pub cert_path: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ResolvedConnection {
    pub protocol: ConnectionProtocol,
    pub provider_kind: BastionProviderKind,
    pub provider_id: String,
    pub hostname: String,
    pub port: u16,
    pub username: String,
    pub password: Option<String>,
    pub private_key_path: Option<String>,
    pub default_remote_path: Option<String>,
    pub proxy_jump: Option<ProxyJumpSpec>,
    pub ephemeral_session: Option<EphemeralSessionMeta>,
    /// Pass username via `-l <user> -- <host>` so `@` / `#` inside KoKo strings are preserved cleanly.
    pub use_login_flag: bool,
    /// Bastion PTY logins open directly on the gateway/target shell and do not support inline `cd`/`printf` bootstrap.
    pub skip_remote_bootstrap: bool,
    pub allow_keyboard_interactive: bool,
    pub display_target: String,
    pub extra_ssh_options: Vec<(String, String)>,
}

impl fmt::Debug for ResolvedConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedConnection")
            .field("protocol", &self.protocol)
            .field("provider_kind", &self.provider_kind)
            .field("provider_id", &self.provider_id)
            .field("hostname", &self.hostname)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &redact_secret(&self.password))
            .field("private_key_path", &self.private_key_path)
            .field("default_remote_path", &self.default_remote_path)
            .field("proxy_jump", &self.proxy_jump)
            .field("ephemeral_session", &self.ephemeral_session)
            .field("use_login_flag", &self.use_login_flag)
            .field("skip_remote_bootstrap", &self.skip_remote_bootstrap)
            .field(
                "allow_keyboard_interactive",
                &self.allow_keyboard_interactive,
            )
            .field("display_target", &self.display_target)
            .field("extra_ssh_options", &self.extra_ssh_options)
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestConnectionOutput {
    pub ok: bool,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_gateway_reachable: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
}

pub trait BastionProvider: Send + Sync {
    fn kind(&self) -> BastionProviderKind;
    fn descriptor(&self) -> ProviderDescriptor;
    fn test_connection(
        &self,
        ctx: &ProviderContext<'_>,
    ) -> Result<TestConnectionOutput, BastionError>;
    fn sync_hosts(&self, ctx: &ProviderContext<'_>) -> Result<SyncHostsOutput, BastionError>;
    fn resolve_connection(
        &self,
        ctx: &ProviderContext<'_>,
        host: &Host,
        protocol: ConnectionProtocol,
    ) -> Result<ResolvedConnection, BastionError>;
    fn ensure_session(&self, _ctx: &ProviderContext<'_>) -> Result<(), BastionError> {
        Ok(())
    }
}

pub struct BastionProviderRegistry {
    providers: HashMap<BastionProviderKind, Box<dyn BastionProvider>>,
    order: Vec<BastionProviderKind>,
}

impl Default for BastionProviderRegistry {
    fn default() -> Self {
        Self::with_builtin_providers()
    }
}

impl BastionProviderRegistry {
    pub fn new() -> Self {
        Self {
            providers: HashMap::new(),
            order: Vec::new(),
        }
    }

    pub fn with_builtin_providers() -> Self {
        let mut reg = Self::new();
        reg.register(Box::new(jumpserver::JumpServerProvider));
        reg.register(Box::new(stubs::BoundaryProvider));
        reg.register(Box::new(stubs::TeleportProvider));
        reg.register(Box::new(stubs::CyberArkProvider));
        reg.register(Box::new(stubs::SshJumpHostProvider));
        reg
    }

    pub fn register(&mut self, provider: Box<dyn BastionProvider>) {
        let kind = provider.kind();
        if !self.order.contains(&kind) {
            self.order.push(kind);
        }
        self.providers.insert(kind, provider);
    }

    pub fn get(&self, kind: BastionProviderKind) -> Result<&dyn BastionProvider, BastionError> {
        self.providers
            .get(&kind)
            .map(|b| b.as_ref())
            .ok_or_else(|| {
                BastionError::NotFound(format!("Provider '{}' is not registered", kind.as_str()))
            })
    }

    pub fn descriptors(&self) -> Vec<ProviderDescriptor> {
        self.order
            .iter()
            .filter_map(|k| self.providers.get(k).map(|p| p.descriptor()))
            .collect()
    }

    pub fn test_connection(
        &self,
        ctx: &ProviderContext<'_>,
    ) -> Result<TestConnectionOutput, BastionError> {
        self.get(ctx.record.kind())?.test_connection(ctx)
    }

    pub fn sync_hosts(&self, ctx: &ProviderContext<'_>) -> Result<SyncHostsOutput, BastionError> {
        self.get(ctx.record.kind())?.sync_hosts(ctx)
    }

    pub fn resolve_connection(
        &self,
        ctx: &ProviderContext<'_>,
        host: &Host,
        protocol: ConnectionProtocol,
    ) -> Result<ResolvedConnection, BastionError> {
        self.get(ctx.record.kind())?
            .resolve_connection(ctx, host, protocol)
    }

    pub fn ensure_session(&self, ctx: &ProviderContext<'_>) -> Result<(), BastionError> {
        self.get(ctx.record.kind())?.ensure_session(ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::bastion::{
        ProviderCapabilities, ProviderImplementationStatus, ProviderSpecificConfig,
    };

    struct MockBoundaryProvider;

    impl BastionProvider for MockBoundaryProvider {
        fn kind(&self) -> BastionProviderKind {
            BastionProviderKind::Boundary
        }

        fn descriptor(&self) -> ProviderDescriptor {
            ProviderDescriptor {
                kind: BastionProviderKind::Boundary,
                display_name: "Boundary Mock".into(),
                short_badge: "BND".into(),
                description: "Custom mock".into(),
                status: ProviderImplementationStatus::Available,
                capabilities: ProviderCapabilities {
                    sync_hosts: true,
                    ssh: true,
                    sftp: false,
                    port_forward: true,
                    interactive_otp: false,
                    proxy_jump: false,
                    ephemeral_sessions: true,
                },
            }
        }

        fn test_connection(
            &self,
            _ctx: &ProviderContext<'_>,
        ) -> Result<TestConnectionOutput, BastionError> {
            Ok(TestConnectionOutput {
                ok: true,
                message: "mock-ok".into(),
                username: Some("boundary-user".into()),
                ssh_gateway_reachable: Some(true),
                details: vec![],
            })
        }

        fn sync_hosts(&self, _ctx: &ProviderContext<'_>) -> Result<SyncHostsOutput, BastionError> {
            Ok(SyncHostsOutput::default())
        }

        fn resolve_connection(
            &self,
            ctx: &ProviderContext<'_>,
            host: &Host,
            protocol: ConnectionProtocol,
        ) -> Result<ResolvedConnection, BastionError> {
            Ok(ResolvedConnection {
                protocol,
                provider_kind: BastionProviderKind::Boundary,
                provider_id: ctx.record.id.clone(),
                hostname: "127.0.0.1".into(),
                port: 55123,
                username: host.user.clone(),
                password: None,
                private_key_path: None,
                default_remote_path: None,
                proxy_jump: None,
                ephemeral_session: Some(EphemeralSessionMeta {
                    session_id: "bsess_1".into(),
                    expires_at: None,
                    cert_path: None,
                }),
                use_login_flag: true,
                skip_remote_bootstrap: false,
                allow_keyboard_interactive: false,
                display_target: "boundary-target".into(),
                extra_ssh_options: vec![],
            })
        }
    }

    fn boundary_record() -> BastionProviderRecord {
        BastionProviderRecord {
            id: "prov-b".into(),
            name: "Boundary Lab".into(),
            enabled: true,
            config: ProviderSpecificConfig::Boundary {
                addr: "https://boundary.example.com".into(),
                auth_method_id: None,
            },
            last_synced_at: None,
            last_sync_error: None,
            last_synced_host_count: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        }
    }

    #[test]
    fn builtin_registry_lists_jumpserver_available_and_future_planned() {
        let reg = BastionProviderRegistry::with_builtin_providers();
        let descriptors = reg.descriptors();
        assert_eq!(descriptors.len(), 5);
        assert_eq!(descriptors[0].kind, BastionProviderKind::Jumpserver);
        assert_eq!(
            descriptors[0].status,
            ProviderImplementationStatus::Available
        );

        for kind in [
            BastionProviderKind::Boundary,
            BastionProviderKind::Teleport,
            BastionProviderKind::Cyberark,
            BastionProviderKind::SshJumpHost,
        ] {
            let desc = descriptors.iter().find(|d| d.kind == kind).unwrap();
            assert_eq!(desc.status, ProviderImplementationStatus::Planned);
        }
    }

    #[test]
    fn planned_providers_return_unsupported_provider_error() {
        let reg = BastionProviderRegistry::with_builtin_providers();
        let record = boundary_record();
        let secrets = DecryptedSecrets::default();
        let ctx = ProviderContext {
            record: &record,
            secrets: &secrets,
            challenge_handler: None,
            session_cache: None,
            allow_direct_fallback: true,
        };
        let err = reg.sync_hosts(&ctx).unwrap_err();
        assert!(matches!(
            err,
            BastionError::UnsupportedProvider {
                kind: BastionProviderKind::Boundary,
                operation: "sync_hosts"
            }
        ));
    }

    #[test]
    fn custom_provider_can_be_registered_and_dispatched() {
        let mut reg = BastionProviderRegistry::with_builtin_providers();
        reg.register(Box::new(MockBoundaryProvider));
        let record = boundary_record();
        let secrets = DecryptedSecrets::default();
        let ctx = ProviderContext {
            record: &record,
            secrets: &secrets,
            challenge_handler: None,
            session_cache: None,
            allow_direct_fallback: true,
        };
        let res = reg.test_connection(&ctx).unwrap();
        assert!(res.ok);
        assert_eq!(res.message, "mock-ok");
    }

    #[test]
    fn debug_formatting_redacts_decrypted_secrets_and_resolved_password() {
        let secrets = DecryptedSecrets {
            access_key_secret: Some("secret-ak".into()),
            private_token: Some("secret-token".into()),
            password: Some("secret-pw".into()),
            ssh_password: Some("secret-ssh".into()),
            private_key_path: Some("/tmp/id_ed25519".into()),
        };
        let s_dbg = format!("{secrets:?}");
        for s in ["secret-ak", "secret-token", "secret-pw", "secret-ssh"] {
            assert!(!s_dbg.contains(s), "{s} leaked in Debug");
        }
        assert!(s_dbg.contains("<redacted>"));

        let conn = ResolvedConnection {
            protocol: ConnectionProtocol::Sftp,
            provider_kind: BastionProviderKind::Jumpserver,
            provider_id: "p1".into(),
            hostname: "jms.example.com".into(),
            port: 2222,
            username: "alice@root@10.0.0.1".into(),
            password: Some("secret-conn-pw".into()),
            private_key_path: None,
            default_remote_path: None,
            proxy_jump: None,
            ephemeral_session: None,
            use_login_flag: true,
            skip_remote_bootstrap: false,
            allow_keyboard_interactive: true,
            display_target: "root@10.0.0.1".into(),
            extra_ssh_options: vec![],
        };
        let c_dbg = format!("{conn:?}");
        assert!(!c_dbg.contains("secret-conn-pw"));
        assert!(c_dbg.contains("<redacted>"));
    }
}
