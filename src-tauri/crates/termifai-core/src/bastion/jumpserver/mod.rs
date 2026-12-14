pub mod api;
pub mod koko;

use crate::bastion::{
    BastionError, BastionProvider, ConnectionProtocol, ProviderContext, ResolvedConnection,
    SyncHostsOutput, TestConnectionOutput,
};
use crate::model::bastion::{
    BastionProviderKind, JumpServerProviderConfig, ProviderCapabilities, ProviderDescriptor,
    ProviderImplementationStatus, ProviderSpecificConfig, DEFAULT_JUMPSYNC_SSH_PORT,
};
use crate::model::hosts::Host;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub struct JumpServerProvider;

fn extract_config<'a>(
    ctx: &'a ProviderContext<'a>,
) -> Result<&'a JumpServerProviderConfig, BastionError> {
    match &ctx.record.config {
        ProviderSpecificConfig::Jumpserver(cfg) => Ok(cfg),
        other => Err(BastionError::Config(format!(
            "Expected JumpServer config, got '{}'",
            other.kind().as_str()
        ))),
    }
}

fn check_tcp_reachable(hostname: &str, port: u16) -> Result<(), String> {
    let addr = format!("{hostname}:{port}");
    let addrs: Vec<std::net::SocketAddr> = addr
        .as_str()
        .to_socket_addrs()
        .map_err(|e| format!("DNS resolution failed for {addr}: {e}"))?
        .collect();
    let mut last_err = None;
    for sock in addrs {
        match TcpStream::connect_timeout(&sock, Duration::from_secs(3)) {
            Ok(_) => return Ok(()),
            Err(e) => last_err = Some(e.to_string()),
        }
    }
    Err(last_err.unwrap_or_else(|| format!("Unable to reach {addr}")))
}

impl BastionProvider for JumpServerProvider {
    fn kind(&self) -> BastionProviderKind {
        BastionProviderKind::Jumpserver
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            kind: BastionProviderKind::Jumpserver,
            display_name: "JumpServer".into(),
            short_badge: "JMS".into(),
            description: "Sync authorized assets & nodes via Core REST API and connect through KoKo SSH/SFTP.".into(),
            status: ProviderImplementationStatus::Available,
            capabilities: ProviderCapabilities {
                sync_hosts: true,
                ssh: true,
                sftp: true,
                port_forward: true,
                interactive_otp: true,
                proxy_jump: false,
                ephemeral_sessions: false,
            },
        }
    }

    fn test_connection(
        &self,
        ctx: &ProviderContext<'_>,
    ) -> Result<TestConnectionOutput, BastionError> {
        let cfg = extract_config(ctx)?;
        let client = api::JumpServerApiClient::connect(
            &ctx.record.name,
            cfg,
            ctx.secrets,
            ctx.challenge_handler,
        )?;
        let profile = client.verify_profile()?;
        let ssh_host = koko::effective_ssh_host(cfg)?;
        let ssh_port = if cfg.ssh_port == 0 {
            DEFAULT_JUMPSYNC_SSH_PORT
        } else {
            cfg.ssh_port
        };

        let mut details = Vec::new();
        let resolved_user = profile
            .username
            .clone()
            .or_else(|| Some(cfg.username.clone()));
        if let Some(ref u) = resolved_user {
            details.push(format!("API authenticated as {u}"));
        }

        let ssh_gateway_reachable = match check_tcp_reachable(&ssh_host, ssh_port) {
            Ok(()) => {
                details.push(format!(
                    "KoKo SSH gateway reachable at {ssh_host}:{ssh_port}"
                ));
                Some(true)
            }
            Err(err) => {
                details.push(format!(
                    "KoKo SSH gateway check failed ({ssh_host}:{ssh_port}): {err}"
                ));
                Some(false)
            }
        };

        Ok(TestConnectionOutput {
            ok: true,
            message: if ssh_gateway_reachable == Some(true) {
                "JumpServer API authentication and KoKo SSH gateway check succeeded".into()
            } else {
                "JumpServer API authenticated, but KoKo SSH gateway TCP check failed".into()
            },
            username: resolved_user,
            ssh_gateway_reachable,
            details,
        })
    }

    fn sync_hosts(&self, ctx: &ProviderContext<'_>) -> Result<SyncHostsOutput, BastionError> {
        let cfg = extract_config(ctx)?;
        let client = api::JumpServerApiClient::connect(
            &ctx.record.name,
            cfg,
            ctx.secrets,
            ctx.challenge_handler,
        )?;
        let nodes = client.fetch_nodes()?;
        let assets = client.fetch_assets()?;
        Ok(api::normalize_jumpserver_sync(nodes, assets))
    }

    fn resolve_connection(
        &self,
        ctx: &ProviderContext<'_>,
        host: &Host,
        protocol: ConnectionProtocol,
    ) -> Result<ResolvedConnection, BastionError> {
        let cfg = extract_config(ctx)?;
        let meta = host.bastion.as_ref().ok_or_else(|| {
            BastionError::Config(format!("Host '{}' has no bastion metadata", host.name))
        })?;

        if meta.provider_id != ctx.record.id {
            return Err(BastionError::Config(format!(
                "Host '{}' belongs to provider '{}', not '{}'",
                host.name, meta.provider_id, ctx.record.id
            )));
        }

        if protocol == ConnectionProtocol::Sftp && meta.sftp_allowed == Some(false) {
            return Err(BastionError::AclDenied {
                protocol,
                reason: "SFTP/file transfer is disabled by JumpServer ACL policy for this asset/account.".into(),
            });
        }
        if protocol == ConnectionProtocol::PortForward && meta.port_forward_allowed == Some(false) {
            return Err(BastionError::AclDenied {
                protocol,
                reason: "SSH port forwarding is disabled by JumpServer ACL policy for this asset/account.".into(),
            });
        }

        let target_account = meta
            .account_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let u = host.user.trim();
                if u.is_empty() {
                    None
                } else {
                    Some(u)
                }
            });
        let asset_target = koko::select_asset_target(host, meta, cfg.use_asset_id_for_login);
        let koko_user = koko::format_koko_username(
            &cfg.username,
            target_account,
            &asset_target,
            cfg.koko_format,
        )?;
        let ssh_host = koko::effective_ssh_host(cfg)?;
        let ssh_port = if cfg.ssh_port == 0 {
            DEFAULT_JUMPSYNC_SSH_PORT
        } else {
            cfg.ssh_port
        };

        let password = ctx
            .secrets
            .ssh_password
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| ctx.secrets.password.clone().filter(|s| !s.is_empty()));

        let account_label = target_account.unwrap_or("asset");
        let display_target = format!("{account_label}@{} via {}", host.hostname, ctx.record.name);

        Ok(ResolvedConnection {
            protocol,
            provider_kind: BastionProviderKind::Jumpserver,
            provider_id: ctx.record.id.clone(),
            hostname: ssh_host,
            port: ssh_port,
            username: koko_user,
            password,
            private_key_path: ctx.secrets.private_key_path.clone(),
            default_remote_path: host.default_sftp_path.clone(),
            proxy_jump: None,
            ephemeral_session: None,
            use_login_flag: true,
            skip_remote_bootstrap: protocol == ConnectionProtocol::Ssh,
            allow_keyboard_interactive: true,
            display_target,
            extra_ssh_options: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bastion::{BastionProviderRegistry, DecryptedSecrets};
    use crate::model::bastion::{
        BastionProviderRecord, HostBastionMeta, HostSyncState, JumpServerAuthMethod,
        KokoUsernameFormat,
    };
    use crate::model::hosts::OsKind;

    fn sample_record(format: KokoUsernameFormat) -> BastionProviderRecord {
        BastionProviderRecord {
            id: "jms-1".into(),
            name: "Corp JumpServer".into(),
            enabled: true,
            config: ProviderSpecificConfig::Jumpserver(JumpServerProviderConfig {
                base_url: "https://jms.corp.local".into(),
                ssh_host: Some("koko.corp.local".into()),
                ssh_port: 2222,
                username: "alice".into(),
                auth_method: JumpServerAuthMethod::AccessKey,
                access_key_id: Some("ak-1".into()),
                access_key_secret: None,
                private_token: None,
                password: None,
                ssh_password: None,
                ssh_key_id: None,
                insecure_skip_tls_verify: false,
                org_id: None,
                koko_format: format,
                use_asset_id_for_login: false,
            }),
            last_synced_at: None,
            last_sync_error: None,
            last_synced_host_count: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        }
    }

    fn sample_host(sftp_allowed: Option<bool>) -> Host {
        Host {
            id: "bh-1".into(),
            name: "prod-api".into(),
            user: "deploy".into(),
            hostname: "10.10.2.30".into(),
            port: 22,
            os: OsKind::Ubuntu,
            tags: vec![],
            last_used: None,
            group_id: None,
            auth_method: None,
            password: None,
            ssh_key_id: None,
            show_status_in_dashboard: None,
            working_directory: None,
            default_sftp_path: Some("/var/www".into()),
            updated_at: None,
            sync_server: None,
            resilient_session: None,
            bastion: Some(HostBastionMeta {
                provider_kind: BastionProviderKind::Jumpserver,
                provider_id: "jms-1".into(),
                external_asset_id: "asset-uuid-1".into(),
                remote_target_hint: Some("10.10.2.30".into()),
                account_name: Some("deploy".into()),
                org_id: None,
                org_name: None,
                protocols: vec!["ssh/22".into()],
                sftp_allowed,
                port_forward_allowed: Some(false),
                disambiguate_by_id: false,
                sync_state: HostSyncState::Synced,
                last_synced_at: None,
                local_name_override: None,
                local_group_override: None,
                synced_tags: vec![],
            }),
        }
    }

    #[test]
    fn resolves_ssh_and_sftp_via_koko_and_enforces_acl() {
        let reg = BastionProviderRegistry::with_builtin_providers();
        let rec = sample_record(KokoUsernameFormat::Auto);
        let secrets = DecryptedSecrets {
            ssh_password: Some("koko-ssh-pw".into()),
            ..Default::default()
        };
        let ctx = ProviderContext {
            record: &rec,
            secrets: &secrets,
            challenge_handler: None,
        };

        let host_ok = sample_host(Some(true));
        let ssh_conn = reg
            .resolve_connection(&ctx, &host_ok, ConnectionProtocol::Ssh)
            .unwrap();
        assert_eq!(ssh_conn.hostname, "koko.corp.local");
        assert_eq!(ssh_conn.port, 2222);
        assert_eq!(ssh_conn.username, "alice@deploy@10.10.2.30");
        assert!(ssh_conn.skip_remote_bootstrap);
        assert!(ssh_conn.use_login_flag);
        assert_eq!(ssh_conn.password.as_deref(), Some("koko-ssh-pw"));

        let sftp_conn = reg
            .resolve_connection(&ctx, &host_ok, ConnectionProtocol::Sftp)
            .unwrap();
        assert_eq!(sftp_conn.username, "alice@deploy@10.10.2.30");
        assert_eq!(sftp_conn.default_remote_path.as_deref(), Some("/var/www"));
        assert!(!sftp_conn.skip_remote_bootstrap);

        let host_no_sftp = sample_host(Some(false));
        let err = reg
            .resolve_connection(&ctx, &host_no_sftp, ConnectionProtocol::Sftp)
            .unwrap_err();
        assert!(matches!(
            err,
            BastionError::AclDenied {
                protocol: ConnectionProtocol::Sftp,
                ..
            }
        ));

        let pf_err = reg
            .resolve_connection(&ctx, &host_ok, ConnectionProtocol::PortForward)
            .unwrap_err();
        assert!(matches!(
            pf_err,
            BastionError::AclDenied {
                protocol: ConnectionProtocol::PortForward,
                ..
            }
        ));
    }
}
