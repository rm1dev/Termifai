pub mod api;
pub mod koko;

use crate::bastion::{
    BastionError, BastionProvider, ConnectionProtocol, EphemeralSessionMeta, ProviderContext,
    ResolvedConnection, SyncHostsOutput, TestConnectionOutput,
};
use crate::model::bastion::{
    BastionProviderKind, JumpServerAuthMethod, JumpServerProviderConfig, ProviderCapabilities,
    ProviderDescriptor, ProviderImplementationStatus, ProviderSpecificConfig,
    DEFAULT_JUMPSYNC_SSH_PORT,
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
        let mut client = api::JumpServerApiClient::connect(
            &ctx.record.id,
            &ctx.record.name,
            cfg,
            ctx.secrets,
            ctx.challenge_handler,
            ctx.session_cache,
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
        let mut client = api::JumpServerApiClient::connect(
            &ctx.record.id,
            &ctx.record.name,
            cfg,
            ctx.secrets,
            ctx.challenge_handler,
            ctx.session_cache,
        )?;
        let nodes = client.fetch_nodes()?;
        let assets = client.fetch_assets()?;
        Ok(api::normalize_jumpserver_sync(nodes, assets))
    }

    fn ensure_session(&self, ctx: &ProviderContext<'_>) -> Result<(), BastionError> {
        let cfg = extract_config(ctx)?;
        if cfg.auth_method == JumpServerAuthMethod::Password {
            let _ = api::JumpServerApiClient::connect(
                &ctx.record.id,
                &ctx.record.name,
                cfg,
                ctx.secrets,
                ctx.challenge_handler,
                ctx.session_cache,
            )?;
        }
        Ok(())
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
        let ssh_host = koko::effective_ssh_host(cfg)?;
        let ssh_port = if cfg.ssh_port == 0 {
            DEFAULT_JUMPSYNC_SSH_PORT
        } else {
            cfg.ssh_port
        };
        let account_label = target_account.unwrap_or("asset");
        let display_target = format!("{account_label}@{} via {}", host.hostname, ctx.record.name);

        let resolve_direct_koko = || -> Result<ResolvedConnection, BastionError> {
            let asset_target = koko::select_asset_target(host, meta, cfg.use_asset_id_for_login);
            let koko_user = koko::format_koko_username(
                &cfg.username,
                target_account,
                &asset_target,
                cfg.koko_format,
            )?;
            let password = ctx
                .secrets
                .ssh_password
                .clone()
                .filter(|s| !s.is_empty())
                .or_else(|| ctx.secrets.password.clone().filter(|s| !s.is_empty()));

            Ok(ResolvedConnection {
                protocol,
                provider_kind: BastionProviderKind::Jumpserver,
                provider_id: ctx.record.id.clone(),
                hostname: ssh_host.clone(),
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
                display_target: display_target.clone(),
                extra_ssh_options: Vec::new(),
            })
        };

        let asset_id = meta.external_asset_id.trim();
        let initial_account = meta
            .account_alias
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                ctx.session_cache.and_then(|cache| {
                    target_account
                        .and_then(|acc| cache.get_account_alias(&ctx.record.id, asset_id, acc))
                })
            })
            .or_else(|| target_account.map(str::to_string));

        let Some(mut account_candidate) = initial_account
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("@INPUT"))
            .filter(|_| !asset_id.is_empty())
        else {
            return resolve_direct_koko();
        };

        let has_explicit_non_interactive_ssh = ctx
            .secrets
            .ssh_password
            .as_deref()
            .is_some_and(|s| !s.is_empty())
            || ctx
                .secrets
                .private_key_path
                .as_deref()
                .is_some_and(|s| !s.is_empty());

        let mut client = match api::JumpServerApiClient::connect(
            &ctx.record.id,
            &ctx.record.name,
            cfg,
            ctx.secrets,
            ctx.challenge_handler,
            ctx.session_cache,
        ) {
            Ok(c) => c,
            Err(err @ BastionError::OtpCancelled) => return Err(err),
            Err(err @ BastionError::AclDenied { .. }) => return Err(err),
            Err(err @ BastionError::MfaRequired { .. }) if ctx.challenge_handler.is_none() => {
                return Err(err);
            }
            Err(err) => {
                if ctx.allow_direct_fallback {
                    return resolve_direct_koko();
                }
                return Err(err);
            }
        };

        let org_override = meta
            .org_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let attempts: &[(&str, &str)] = match protocol {
            ConnectionProtocol::Ssh | ConnectionProtocol::PortForward => &[("ssh", "ssh_client")],
            ConnectionProtocol::Sftp => {
                let has_sftp_proto = meta
                    .protocols
                    .iter()
                    .any(|p| p.trim().to_ascii_lowercase().starts_with("sftp"));
                if has_sftp_proto {
                    &[("sftp", "sftp_client"), ("ssh", "ssh_client")]
                } else {
                    &[("ssh", "ssh_client"), ("sftp", "sftp_client")]
                }
            }
        };

        let mut alias_looked_up = false;
        let mut saw_unsupported_endpoint = false;
        let mut last_rejection_msg: Option<String> = None;

        for &(proto, method) in attempts {
            loop {
                match client.create_connection_token(
                    asset_id,
                    &account_candidate,
                    proto,
                    method,
                    org_override,
                ) {
                    Ok(api::CreateTokenOutcome::Created(token)) => {
                        if token.is_active && token.acl_requirements.is_empty() {
                            return Ok(ResolvedConnection {
                                protocol,
                                provider_kind: BastionProviderKind::Jumpserver,
                                provider_id: ctx.record.id.clone(),
                                hostname: ssh_host,
                                port: ssh_port,
                                username: format!("JMS-{}", token.id),
                                password: Some(token.value.clone()),
                                private_key_path: None,
                                default_remote_path: host.default_sftp_path.clone(),
                                proxy_jump: None,
                                ephemeral_session: Some(EphemeralSessionMeta {
                                    session_id: token.id.clone(),
                                    expires_at: token.date_expired.clone(),
                                    cert_path: None,
                                }),
                                use_login_flag: true,
                                skip_remote_bootstrap: protocol == ConnectionProtocol::Ssh,
                                allow_keyboard_interactive: true,
                                display_target,
                                extra_ssh_options: vec![
                                    ("PubkeyAuthentication".into(), "no".into()),
                                    (
                                        "PreferredAuthentications".into(),
                                        "password,keyboard-interactive".into(),
                                    ),
                                ],
                            });
                        }
                        if ctx.allow_direct_fallback {
                            return resolve_direct_koko();
                        }
                        let reqs = if token.acl_requirements.is_empty() {
                            "ticket/approval".to_string()
                        } else {
                            token.acl_requirements.join(", ")
                        };
                        return Err(BastionError::AclDenied {
                            protocol,
                            reason: format!(
                                "JumpServer asset requires interactive verification ({reqs}) and cannot connect automatically"
                            ),
                        });
                    }
                    Ok(api::CreateTokenOutcome::AccountInvalid(msg)) => {
                        if !alias_looked_up {
                            alias_looked_up = true;
                            let lookup_target = target_account.unwrap_or(&account_candidate);
                            match client.fetch_asset_account_alias(
                                asset_id,
                                org_override,
                                lookup_target,
                            ) {
                                Ok(Some(resolved_alias)) if resolved_alias != account_candidate => {
                                    if let Some(cache) = ctx.session_cache {
                                        cache.put_account_alias(
                                            &ctx.record.id,
                                            asset_id,
                                            lookup_target,
                                            &resolved_alias,
                                        );
                                    }
                                    account_candidate = resolved_alias;
                                    continue;
                                }
                                Err(err @ BastionError::OtpCancelled) => return Err(err),
                                Err(err @ BastionError::MfaRequired { .. })
                                    if ctx.challenge_handler.is_none() =>
                                {
                                    return Err(err);
                                }
                                _ => {}
                            }
                        }
                        last_rejection_msg = Some(msg);
                        break;
                    }
                    Ok(api::CreateTokenOutcome::MethodOrProtocolRejected(msg)) => {
                        last_rejection_msg = Some(msg);
                        break;
                    }
                    Ok(api::CreateTokenOutcome::UnsupportedEndpoint) => {
                        saw_unsupported_endpoint = true;
                        break;
                    }
                    Err(err @ BastionError::OtpCancelled) => return Err(err),
                    Err(err @ BastionError::AclDenied { .. }) => return Err(err),
                    Err(err @ BastionError::MfaRequired { .. })
                        if ctx.challenge_handler.is_none() =>
                    {
                        return Err(err);
                    }
                    Err(err) => {
                        if ctx.allow_direct_fallback {
                            return resolve_direct_koko();
                        }
                        return Err(err);
                    }
                }
            }
            if saw_unsupported_endpoint {
                break;
            }
        }

        if ctx.allow_direct_fallback
            || (saw_unsupported_endpoint && has_explicit_non_interactive_ssh)
        {
            return resolve_direct_koko();
        }

        Err(BastionError::Config(last_rejection_msg.unwrap_or_else(
            || "JumpServer connection token endpoint is not available on this server".into(),
        )))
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
                account_alias: None,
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
            session_cache: None,
            allow_direct_fallback: true,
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

    use crate::bastion::{BastionSessionCache, InteractiveChallenge, InteractiveChallengeHandler};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;

    struct CapturedRequest {
        method: String,
        target: String,
        headers: Vec<(String, String)>,
        body: String,
    }

    impl CapturedRequest {
        fn header(&self, name: &str) -> Option<&str> {
            let lower = name.to_ascii_lowercase();
            self.headers
                .iter()
                .find(|(k, _)| k.to_ascii_lowercase() == lower)
                .map(|(_, v)| v.as_str())
        }
    }

    fn read_http_request(stream: &mut std::net::TcpStream) -> Option<CapturedRequest> {
        stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        let header_end;
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => return None,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = pos + 4;
                        break;
                    }
                }
                Err(_) => return None,
            }
        }
        let header_str = String::from_utf8_lossy(&buf[..header_end]).to_string();
        let mut lines = header_str.lines();
        let req_line = lines.next()?;
        let mut req_parts = req_line.split_whitespace();
        let method = req_parts.next()?.to_string();
        let target = req_parts.next()?.to_string();
        let mut headers = Vec::new();
        let mut content_length = 0usize;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim().to_string();
                let val = v.trim().to_string();
                if key.eq_ignore_ascii_case("content-length") {
                    content_length = val.parse().unwrap_or(0);
                }
                headers.push((key, val));
            }
        }
        while buf.len() < header_end + content_length {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(_) => break,
            }
        }
        let body =
            String::from_utf8_lossy(&buf[header_end..buf.len().min(header_end + content_length)])
                .to_string();
        Some(CapturedRequest {
            method,
            target,
            headers,
            body,
        })
    }

    fn spawn_mock_server<F>(handler: F) -> (String, Arc<AtomicBool>, thread::JoinHandle<()>)
    where
        F: Fn(&CapturedRequest) -> (u16, Vec<(String, String)>, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handler = Arc::new(handler);
        let handle = thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let handler = Arc::clone(&handler);
                        thread::spawn(move || {
                            if let Some(req) = read_http_request(&mut stream) {
                                let (status, extra_headers, body) = handler(&req);
                                let reason = match status {
                                    200 => "OK",
                                    201 => "Created",
                                    400 => "Bad Request",
                                    401 => "Unauthorized",
                                    403 => "Forbidden",
                                    404 => "Not Found",
                                    _ => "Error",
                                };
                                let mut resp = format!(
                                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                                    body.len()
                                );
                                for (k, v) in extra_headers {
                                    resp.push_str(&format!("{k}: {v}\r\n"));
                                }
                                resp.push_str("\r\n");
                                resp.push_str(&body);
                                let _ = stream.write_all(resp.as_bytes());
                            }
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        (format!("http://{addr}"), stop, handle)
    }

    struct CountingOtpHandler {
        calls: AtomicUsize,
        cancel: AtomicBool,
        delay: Duration,
    }

    impl InteractiveChallengeHandler for CountingOtpHandler {
        fn prompt(&self, _challenge: &InteractiveChallenge) -> Result<String, BastionError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if !self.delay.is_zero() {
                thread::sleep(self.delay);
            }
            if self.cancel.load(Ordering::SeqCst) {
                Err(BastionError::OtpCancelled)
            } else {
                Ok("123456".into())
            }
        }
    }

    fn record_for_url(base_url: &str, auth_method: JumpServerAuthMethod) -> BastionProviderRecord {
        BastionProviderRecord {
            id: "jms-mock".into(),
            name: "Mock JumpServer".into(),
            enabled: true,
            config: ProviderSpecificConfig::Jumpserver(JumpServerProviderConfig {
                base_url: base_url.into(),
                ssh_host: Some("koko.mock.local".into()),
                ssh_port: 2222,
                username: "alice".into(),
                auth_method,
                access_key_id: if auth_method == JumpServerAuthMethod::AccessKey {
                    Some("ak-1".into())
                } else {
                    None
                },
                access_key_secret: None,
                private_token: None,
                password: None,
                ssh_password: None,
                ssh_key_id: None,
                insecure_skip_tls_verify: false,
                org_id: Some("org-default".into()),
                koko_format: KokoUsernameFormat::Auto,
                use_asset_id_for_login: false,
            }),
            last_synced_at: None,
            last_sync_error: None,
            last_synced_host_count: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        }
    }

    fn mock_host(id: &str, asset_id: &str, org_id: Option<&str>) -> Host {
        let mut h = sample_host(Some(true));
        h.id = id.into();
        h.name = format!("host-{id}");
        let meta = h.bastion.as_mut().unwrap();
        meta.provider_id = "jms-mock".into();
        meta.external_asset_id = asset_id.into();
        meta.org_id = org_id.map(str::to_string);
        h
    }

    #[test]
    fn access_key_mints_connection_token_with_post_signature_and_org_header() {
        let captured = Arc::new(Mutex::new(Vec::<(
            String,
            String,
            Option<String>,
            Option<String>,
            String,
        )>::new()));
        let captured_bg = Arc::clone(&captured);
        let (base_url, stop, handle) = spawn_mock_server(move |req| {
            captured_bg.lock().unwrap().push((
                req.method.clone(),
                req.target.clone(),
                req.header("Authorization").map(str::to_string),
                req.header("X-JMS-ORG").map(str::to_string),
                req.body.clone(),
            ));
            let expected_sig = api::build_http_signature_header(
                "ak-1",
                "ak-secret",
                "post",
                &req.target,
                "application/json",
                req.header("Date").unwrap(),
            )
            .unwrap();
            assert_eq!(req.header("Authorization"), Some(expected_sig.as_str()));
            (
                201,
                vec![],
                r#"{"id":"tok-id-99","value":"tok-val-secret","is_active":true,"date_expired":"2099-01-01T00:00:00Z"}"#.into(),
            )
        });

        let rec = record_for_url(&base_url, JumpServerAuthMethod::AccessKey);
        let secrets = DecryptedSecrets {
            access_key_secret: Some("ak-secret".into()),
            private_key_path: Some("/tmp/should-not-be-used".into()),
            ..Default::default()
        };
        let cache = BastionSessionCache::new();
        let host = mock_host("h1", "asset-99", Some("org-override"));
        let ctx = ProviderContext {
            record: &rec,
            secrets: &secrets,
            challenge_handler: None,
            session_cache: Some(&cache),
            allow_direct_fallback: false,
        };
        let conn = JumpServerProvider
            .resolve_connection(&ctx, &host, ConnectionProtocol::Ssh)
            .unwrap();

        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();

        assert_eq!(conn.username, "JMS-tok-id-99");
        assert_eq!(conn.password.as_deref(), Some("tok-val-secret"));
        assert_eq!(conn.private_key_path, None);
        assert!(conn
            .extra_ssh_options
            .contains(&("PubkeyAuthentication".into(), "no".into())));
        assert!(conn.extra_ssh_options.contains(&(
            "PreferredAuthentications".into(),
            "password,keyboard-interactive".into()
        )));
        let reqs = captured.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].0, "POST");
        assert_eq!(reqs[0].1, "/api/v1/authentication/connection-token/");
        assert_eq!(reqs[0].3.as_deref(), Some("org-override"));
    }

    #[test]
    fn password_mfa_caches_session_across_hosts_and_single_flights_concurrent_callers() {
        let token_seq = Arc::new(AtomicUsize::new(0));
        let auth_calls = Arc::new(AtomicUsize::new(0));
        let auth_calls_bg = Arc::clone(&auth_calls);
        let token_seq_bg = Arc::clone(&token_seq);

        let (base_url, stop, handle) = spawn_mock_server(move |req| {
            match req.target.as_str() {
            "/api/v1/authentication/auth/" => {
                auth_calls_bg.fetch_add(1, Ordering::SeqCst);
                (
                    200,
                    vec![("Set-Cookie".into(), "sessionid=abc; Path=/".into())],
                    r#"{"data":{"choices":["otp"]},"error":"mfa_required"}"#.into(),
                )
            }
            "/api/v1/authentication/mfa/challenge/" => (
                200,
                vec![],
                r#"{"token":"bearer-tok-1","keyword":"Bearer","date_expired":"2099-01-01T00:00:00Z"}"#.into(),
            ),
            "/api/v1/authentication/connection-token/" => {
                assert_eq!(req.header("Authorization"), Some("Bearer bearer-tok-1"));
                let n = token_seq_bg.fetch_add(1, Ordering::SeqCst) + 1;
                (
                    201,
                    vec![],
                    format!(r#"{{"id":"tid-{n}","value":"tval-{n}","is_active":true}}"#),
                )
            }
            _ => (404, vec![], "{}".into()),
        }
        });

        let rec = Arc::new(record_for_url(&base_url, JumpServerAuthMethod::Password));
        let secrets = Arc::new(DecryptedSecrets {
            password: Some("jms-pw".into()),
            ..Default::default()
        });
        let cache = Arc::new(BastionSessionCache::new());
        let otp = Arc::new(CountingOtpHandler {
            calls: AtomicUsize::new(0),
            cancel: AtomicBool::new(false),
            delay: Duration::from_millis(60),
        });

        // 4 concurrent callers hit the provider simultaneously: only ONE OTP prompt should fire.
        let mut threads = Vec::new();
        for i in 0..4 {
            let rec = Arc::clone(&rec);
            let secrets = Arc::clone(&secrets);
            let cache = Arc::clone(&cache);
            let otp = Arc::clone(&otp);
            threads.push(thread::spawn(move || {
                let host = mock_host(&format!("h{i}"), &format!("asset-{i}"), None);
                let ctx = ProviderContext {
                    record: &rec,
                    secrets: &secrets,
                    challenge_handler: Some(otp.as_ref()),
                    session_cache: Some(&cache),
                    allow_direct_fallback: false,
                };
                JumpServerProvider
                    .resolve_connection(&ctx, &host, ConnectionProtocol::Ssh)
                    .unwrap()
            }));
        }
        for t in threads {
            let conn = t.join().unwrap();
            assert!(conn.username.starts_with("JMS-tid-"));
        }

        // Subsequent reconnect / duplicate / different host reuses cached BearerToken with 0 OTP prompts.
        let host_extra = mock_host("h-extra", "asset-extra", None);
        let ctx_extra = ProviderContext {
            record: &rec,
            secrets: &secrets,
            challenge_handler: Some(otp.as_ref()),
            session_cache: Some(&cache),
            allow_direct_fallback: false,
        };
        let extra_conn = JumpServerProvider
            .resolve_connection(&ctx_extra, &host_extra, ConnectionProtocol::Ssh)
            .unwrap();
        assert!(extra_conn.username.starts_with("JMS-tid-"));

        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();

        assert_eq!(otp.calls.load(Ordering::SeqCst), 1);
        assert_eq!(auth_calls.load(Ordering::SeqCst), 1);
        assert_eq!(token_seq.load(Ordering::SeqCst), 5);
    }

    #[test]
    fn cancelled_otp_suppresses_concurrent_wave_without_fallback_then_allows_retry() {
        let (base_url, stop, handle) = spawn_mock_server(move |req| match req.target.as_str() {
            "/api/v1/authentication/auth/" => (
                200,
                vec![],
                r#"{"choices":["otp"],"code":"mfa_required"}"#.into(),
            ),
            "/api/v1/authentication/mfa/challenge/" => (
                200,
                vec![],
                r#"{"token":"bearer-after-retry","keyword":"Bearer"}"#.into(),
            ),
            "/api/v1/authentication/connection-token/" => (
                201,
                vec![],
                r#"{"id":"after-id","value":"after-val","is_active":true}"#.into(),
            ),
            _ => (404, vec![], "{}".into()),
        });

        let rec = Arc::new(record_for_url(&base_url, JumpServerAuthMethod::Password));
        let secrets = Arc::new(DecryptedSecrets {
            password: Some("pw".into()),
            ..Default::default()
        });
        let cache = Arc::new(BastionSessionCache::new());
        let otp = Arc::new(CountingOtpHandler {
            calls: AtomicUsize::new(0),
            cancel: AtomicBool::new(true),
            delay: Duration::from_millis(60),
        });

        let mut threads = Vec::new();
        for i in 0..3 {
            let rec = Arc::clone(&rec);
            let secrets = Arc::clone(&secrets);
            let cache = Arc::clone(&cache);
            let otp = Arc::clone(&otp);
            threads.push(thread::spawn(move || {
                let host = mock_host(&format!("c{i}"), &format!("a{i}"), None);
                let ctx = ProviderContext {
                    record: &rec,
                    secrets: &secrets,
                    challenge_handler: Some(otp.as_ref()),
                    session_cache: Some(&cache),
                    allow_direct_fallback: true, // must NOT fall back on OtpCancelled
                };
                JumpServerProvider.resolve_connection(&ctx, &host, ConnectionProtocol::Ssh)
            }));
        }
        for t in threads {
            assert_eq!(t.join().unwrap().unwrap_err(), BastionError::OtpCancelled);
        }
        assert_eq!(otp.calls.load(Ordering::SeqCst), 1);

        // New attempt after cancel succeeds
        otp.cancel.store(false, Ordering::SeqCst);
        let host = mock_host("c-retry", "a-retry", None);
        let ctx = ProviderContext {
            record: &rec,
            secrets: &secrets,
            challenge_handler: Some(otp.as_ref()),
            session_cache: Some(&cache),
            allow_direct_fallback: false,
        };
        let conn = JumpServerProvider
            .resolve_connection(&ctx, &host, ConnectionProtocol::Ssh)
            .unwrap();

        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();

        assert_eq!(conn.username, "JMS-after-id");
        assert_eq!(otp.calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn stale_bearer_token_refreshes_once_on_401() {
        let auth_seq = Arc::new(AtomicUsize::new(0));
        let auth_seq_bg = Arc::clone(&auth_seq);
        let (base_url, stop, handle) = spawn_mock_server(move |req| match req.target.as_str() {
            "/api/v1/authentication/auth/" => {
                let n = auth_seq_bg.fetch_add(1, Ordering::SeqCst) + 1;
                (
                    200,
                    vec![],
                    format!(r#"{{"token":"tok-gen-{n}","keyword":"Bearer"}}"#),
                )
            }
            "/api/v1/authentication/connection-token/" => {
                if req.header("Authorization") == Some("Bearer tok-gen-1") {
                    (401, vec![], r#"{"detail":"Token expired"}"#.into())
                } else {
                    assert_eq!(req.header("Authorization"), Some("Bearer tok-gen-2"));
                    (
                        201,
                        vec![],
                        r#"{"id":"refreshed","value":"secret-v2","is_active":true}"#.into(),
                    )
                }
            }
            _ => (404, vec![], "{}".into()),
        });

        let rec = record_for_url(&base_url, JumpServerAuthMethod::Password);
        let secrets = DecryptedSecrets {
            password: Some("pw".into()),
            ..Default::default()
        };
        let cache = BastionSessionCache::new();
        let host = mock_host("h1", "a1", None);
        let ctx = ProviderContext {
            record: &rec,
            secrets: &secrets,
            challenge_handler: None,
            session_cache: Some(&cache),
            allow_direct_fallback: false,
        };
        let conn = JumpServerProvider
            .resolve_connection(&ctx, &host, ConnectionProtocol::Ssh)
            .unwrap();

        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();

        assert_eq!(conn.username, "JMS-refreshed");
        assert_eq!(conn.password.as_deref(), Some("secret-v2"));
        assert_eq!(auth_seq.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn resolves_and_caches_account_alias_on_perm_account_invalid() {
        let detail_lookups = Arc::new(AtomicUsize::new(0));
        let detail_lookups_bg = Arc::clone(&detail_lookups);
        let (base_url, stop, handle) = spawn_mock_server(move |req| match req.target.as_str() {
            "/api/v1/authentication/connection-token/" => {
                let parsed: serde_json::Value = serde_json::from_str(&req.body).unwrap();
                if parsed["account"] == "deploy-alias" {
                    (
                        201,
                        vec![],
                        r#"{"id":"alias-ok","value":"alias-pw","is_active":true}"#.into(),
                    )
                } else {
                    (
                        400,
                        vec![],
                        r#"{"code":"perm_account_invalid","detail":"Account not found"}"#.into(),
                    )
                }
            }
            "/api/v1/perms/users/self/assets/asset-alias/" => {
                detail_lookups_bg.fetch_add(1, Ordering::SeqCst);
                (
                    200,
                    vec![],
                    r#"{"id":"asset-alias","permed_accounts":[{"username":"deploy","name":"Deploy","alias":"deploy-alias"}]}"#.into(),
                )
            }
            _ => (404, vec![], "{}".into()),
        });

        let rec = record_for_url(&base_url, JumpServerAuthMethod::PrivateToken);
        let secrets = DecryptedSecrets {
            private_token: Some("pt-1".into()),
            ..Default::default()
        };
        let cache = BastionSessionCache::new();
        let host = mock_host("h1", "asset-alias", None);
        let ctx = ProviderContext {
            record: &rec,
            secrets: &secrets,
            challenge_handler: None,
            session_cache: Some(&cache),
            allow_direct_fallback: false,
        };
        let conn1 = JumpServerProvider
            .resolve_connection(&ctx, &host, ConnectionProtocol::Ssh)
            .unwrap();
        let conn2 = JumpServerProvider
            .resolve_connection(&ctx, &host, ConnectionProtocol::Ssh)
            .unwrap();

        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();

        assert_eq!(conn1.username, "JMS-alias-ok");
        assert_eq!(conn2.username, "JMS-alias-ok");
        assert_eq!(detail_lookups.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn sftp_falls_back_from_sftp_to_ssh_and_pending_acl_honors_allow_direct_fallback() {
        let sftp_attempts = Arc::new(Mutex::new(Vec::<String>::new()));
        let sftp_attempts_bg = Arc::clone(&sftp_attempts);
        let (base_url, stop, handle) = spawn_mock_server(move |req| {
            let parsed: serde_json::Value = serde_json::from_str(&req.body).unwrap();
            let asset = parsed["asset"].as_str().unwrap_or("");
            if asset == "asset-sftp-fb" {
                let proto = parsed["protocol"].as_str().unwrap_or("").to_string();
                sftp_attempts_bg.lock().unwrap().push(proto.clone());
                if proto == "sftp" {
                    return (
                        400,
                        vec![],
                        r#"{"code":"connect_method_rejected","detail":"Connect method not allowed"}"#.into(),
                    );
                }
                return (
                    201,
                    vec![],
                    r#"{"id":"sftp-via-ssh","value":"sftp-pw","is_active":true}"#.into(),
                );
            }
            (
                201,
                vec![],
                r#"{"id":"pending","value":"pending-pw","is_active":false,"acl":{"requirements":{"review":"pending"}}}"#.into(),
            )
        });

        let rec = record_for_url(&base_url, JumpServerAuthMethod::PrivateToken);
        let secrets = DecryptedSecrets {
            private_token: Some("pt-1".into()),
            ..Default::default()
        };
        let mut sftp_host = mock_host("hs", "asset-sftp-fb", None);
        sftp_host.bastion.as_mut().unwrap().protocols = vec!["sftp/22".into(), "ssh/22".into()];
        let ctx_sftp = ProviderContext {
            record: &rec,
            secrets: &secrets,
            challenge_handler: None,
            session_cache: None,
            allow_direct_fallback: false,
        };
        let sftp_conn = JumpServerProvider
            .resolve_connection(&ctx_sftp, &sftp_host, ConnectionProtocol::Sftp)
            .unwrap();
        assert_eq!(sftp_conn.username, "JMS-sftp-via-ssh");
        assert_eq!(
            *sftp_attempts.lock().unwrap(),
            vec!["sftp".to_string(), "ssh".to_string()]
        );

        let acl_host = mock_host("ha", "asset-acl", None);
        let ctx_no_fb = ProviderContext {
            record: &rec,
            secrets: &secrets,
            challenge_handler: None,
            session_cache: None,
            allow_direct_fallback: false,
        };
        let err = JumpServerProvider
            .resolve_connection(&ctx_no_fb, &acl_host, ConnectionProtocol::Ssh)
            .unwrap_err();
        assert!(matches!(err, BastionError::AclDenied { .. }));

        let ctx_fb = ProviderContext {
            record: &rec,
            secrets: &secrets,
            challenge_handler: None,
            session_cache: None,
            allow_direct_fallback: true,
        };
        let fb_conn = JumpServerProvider
            .resolve_connection(&ctx_fb, &acl_host, ConnectionProtocol::Ssh)
            .unwrap();
        assert_eq!(fb_conn.username, "alice@deploy@10.10.2.30");

        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();
    }
}
