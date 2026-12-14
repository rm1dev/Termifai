use crate::bastion::{
    BastionError, BastionProvider, ConnectionProtocol, ProviderContext, ResolvedConnection,
    SyncHostsOutput, TestConnectionOutput,
};
use crate::model::bastion::{
    BastionProviderKind, ProviderCapabilities, ProviderDescriptor, ProviderImplementationStatus,
};
use crate::model::hosts::Host;

macro_rules! planned_provider {
    ($struct_name:ident, $kind:expr, $name:expr, $badge:expr, $desc:expr, $caps:expr) => {
        pub struct $struct_name;

        impl BastionProvider for $struct_name {
            fn kind(&self) -> BastionProviderKind {
                $kind
            }

            fn descriptor(&self) -> ProviderDescriptor {
                ProviderDescriptor {
                    kind: $kind,
                    display_name: $name.to_string(),
                    short_badge: $badge.to_string(),
                    description: $desc.to_string(),
                    status: ProviderImplementationStatus::Planned,
                    capabilities: $caps,
                }
            }

            fn test_connection(
                &self,
                _ctx: &ProviderContext<'_>,
            ) -> Result<TestConnectionOutput, BastionError> {
                Err(BastionError::UnsupportedProvider {
                    kind: $kind,
                    operation: "test_connection",
                })
            }

            fn sync_hosts(
                &self,
                _ctx: &ProviderContext<'_>,
            ) -> Result<SyncHostsOutput, BastionError> {
                Err(BastionError::UnsupportedProvider {
                    kind: $kind,
                    operation: "sync_hosts",
                })
            }

            fn resolve_connection(
                &self,
                _ctx: &ProviderContext<'_>,
                _host: &Host,
                _protocol: ConnectionProtocol,
            ) -> Result<ResolvedConnection, BastionError> {
                Err(BastionError::UnsupportedProvider {
                    kind: $kind,
                    operation: "resolve_connection",
                })
            }
        }
    };
}

planned_provider!(
    BoundaryProvider,
    BastionProviderKind::Boundary,
    "HashiCorp Boundary",
    "BND",
    "Ephemeral session targets and dynamic worker proxies via Boundary Controller API.",
    ProviderCapabilities {
        sync_hosts: true,
        ssh: true,
        sftp: false,
        port_forward: true,
        interactive_otp: false,
        proxy_jump: false,
        ephemeral_sessions: true,
    }
);

planned_provider!(
    TeleportProvider,
    BastionProviderKind::Teleport,
    "Teleport",
    "TLP",
    "Short-lived SSH certificates and ALPN proxy routing via Teleport tsh/Proxy.",
    ProviderCapabilities {
        sync_hosts: true,
        ssh: true,
        sftp: true,
        port_forward: true,
        interactive_otp: true,
        proxy_jump: false,
        ephemeral_sessions: true,
    }
);

planned_provider!(
    CyberArkProvider,
    BastionProviderKind::Cyberark,
    "CyberArk PAM",
    "CYB",
    "Enterprise vault account discovery and PSM for SSH bastion sessions.",
    ProviderCapabilities {
        sync_hosts: true,
        ssh: true,
        sftp: true,
        port_forward: false,
        interactive_otp: true,
        proxy_jump: false,
        ephemeral_sessions: false,
    }
);

planned_provider!(
    SshJumpHostProvider,
    BastionProviderKind::SshJumpHost,
    "SSH Jump Host",
    "JMP",
    "Standard OpenSSH ProxyJump multi-hop routing through an existing Termifai host.",
    ProviderCapabilities {
        sync_hosts: false,
        ssh: true,
        sftp: true,
        port_forward: true,
        interactive_otp: true,
        proxy_jump: true,
        ephemeral_sessions: false,
    }
);
