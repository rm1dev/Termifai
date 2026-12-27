use crate::bastion::{BastionError, ConnectionProtocol};
use crate::model::bastion::{HostBastionMeta, JumpServerProviderConfig, KokoUsernameFormat};
use crate::model::hosts::Host;

pub fn validate_koko_segment(label: &str, value: &str) -> Result<(), BastionError> {
    if value.is_empty() {
        return Err(BastionError::Config(format!("{label} cannot be empty")));
    }
    if value.starts_with('-') {
        return Err(BastionError::Config(format!(
            "{label} must not start with '-'"
        )));
    }
    if value
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control() || ch == '\0')
    {
        return Err(BastionError::Config(format!(
            "{label} contains invalid whitespace or control characters"
        )));
    }
    Ok(())
}

/// Format a JumpServer KoKo direct-login SSH username.
///
/// Formats:
/// - `@` format: `<jms_user>@<target_account>@<asset_target>` (or `<jms_user>@<asset_target>`)
/// - `#` format: `<jms_user>#ssh#<target_account>#<asset_target>` (or `<jms_user>#ssh#<asset_target>`)
///
/// In `Auto` mode, `@` is used unless any segment contains `@` (e.g. email username or UPN account)
/// or `asset_target` contains `:` (IPv6), in which case `#` format is chosen automatically.
pub fn format_koko_username(
    jms_username: &str,
    target_account: Option<&str>,
    asset_target: &str,
    format: KokoUsernameFormat,
) -> Result<String, BastionError> {
    let jms_user = jms_username.trim();
    let target = asset_target.trim();
    let account = target_account.map(str::trim).filter(|s| !s.is_empty());

    validate_koko_segment("JumpServer username", jms_user)?;
    validate_koko_segment("Asset target", target)?;
    if let Some(acc) = account {
        validate_koko_segment("Target account", acc)?;
    }

    let effective_format = match format {
        KokoUsernameFormat::Auto => {
            let needs_hash = jms_user.contains('@')
                || account.is_some_and(|a| a.contains('@'))
                || target.contains('@')
                || target.contains(':');
            if needs_hash {
                KokoUsernameFormat::Hash
            } else {
                KokoUsernameFormat::At
            }
        }
        other => other,
    };

    match effective_format {
        KokoUsernameFormat::At => {
            if jms_user.contains('@')
                || account.is_some_and(|a| a.contains('@'))
                || target.contains('@')
            {
                return Err(BastionError::Config(
                    "KoKo '@' format cannot be used when username, account, or target contains '@'; switch KoKo format to Auto or '#'"
                        .into(),
                ));
            }
            Ok(match account {
                Some(acc) => format!("{jms_user}@{acc}@{target}"),
                None => format!("{jms_user}@{target}"),
            })
        }
        KokoUsernameFormat::Hash => {
            if jms_user.contains('#')
                || account.is_some_and(|a| a.contains('#'))
                || target.contains('#')
            {
                return Err(BastionError::Config(
                    "KoKo '#' format cannot be used when username, account, or target contains '#'"
                        .into(),
                ));
            }
            Ok(match account {
                Some(acc) => format!("{jms_user}#ssh#{acc}#{target}"),
                None => format!("{jms_user}#ssh#{target}"),
            })
        }
        KokoUsernameFormat::Auto => unreachable!(),
    }
}

pub fn select_asset_target(host: &Host, meta: &HostBastionMeta, force_asset_id: bool) -> String {
    if force_asset_id || meta.disambiguate_by_id || host.hostname.trim().is_empty() {
        return meta.external_asset_id.clone();
    }
    if let Some(hint) = meta
        .remote_target_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return hint.to_string();
    }
    host.hostname.trim().to_string()
}

pub fn effective_ssh_host(cfg: &JumpServerProviderConfig) -> Result<String, BastionError> {
    if let Some(explicit) = cfg
        .ssh_host
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        validate_koko_segment("JumpServer SSH host", explicit)?;
        return Ok(explicit.to_string());
    }
    let url = reqwest::Url::parse(cfg.base_url.trim())
        .map_err(|_| BastionError::Config("Invalid JumpServer Base URL".into()))?;
    let host = url
        .host_str()
        .ok_or_else(|| BastionError::Config("JumpServer Base URL has no hostname".into()))?;
    validate_koko_segment("JumpServer SSH host", host)?;
    Ok(host.to_string())
}

pub fn classify_jumpserver_acl_error(
    protocol: ConnectionProtocol,
    raw_err: &str,
) -> Option<String> {
    let lower = raw_err.to_ascii_lowercase();
    match protocol {
        ConnectionProtocol::Sftp => {
            if lower.contains("administratively prohibited")
                || lower.contains("forbidden")
                || lower.contains("not allowed")
                || lower.contains("not permitted")
                || lower.contains("acl")
                || lower.contains("subsystem request failed")
            {
                Some(
                    "SFTP session was blocked by JumpServer ACL policy or disabled for this asset. Verify that file upload/download permissions are enabled in JumpServer."
                        .to_string(),
                )
            } else {
                None
            }
        }
        ConnectionProtocol::PortForward => {
            if lower.contains("administratively prohibited")
                || lower.contains("forwarding")
                || lower.contains("channel open")
                || lower.contains("open failed")
                || lower.contains("forbidden")
                || lower.contains("not allowed")
                || lower.contains("not permitted")
                || lower.contains("acl")
            {
                Some(
                    "Port forwarding was blocked by JumpServer ACL policy. JumpServer restricts SSH port forwarding unless explicitly permitted."
                        .to_string(),
                )
            } else {
                None
            }
        }
        ConnectionProtocol::Ssh => None,
    }
}

/// Stricter ACL classification used only during the initial SFTP subsystem probe
/// right after connect, where JumpServer may reject SFTP via generic channel
/// startup failures rather than an explicit ACL message.
pub fn classify_jumpserver_sftp_connect_error(raw_err: &str) -> Option<String> {
    if let Some(msg) = classify_jumpserver_acl_error(ConnectionProtocol::Sftp, raw_err) {
        return Some(msg);
    }
    let lower = raw_err.to_ascii_lowercase();
    let looks_like_transport_drop = lower.contains("socket")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("broken pipe")
        || lower.contains("connection reset")
        || lower.contains("eof")
        || lower.contains("disconnected");
    if !looks_like_transport_drop
        && (lower.contains("unable to startup channel") || lower.contains("channel open"))
    {
        Some(
            "SFTP session was blocked by JumpServer ACL policy or disabled for this asset. Verify that file upload/download permissions are enabled in JumpServer."
                .to_string(),
        )
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::bastion::{BastionProviderKind, HostSyncState, JumpServerAuthMethod};
    use crate::model::hosts::OsKind;

    #[test]
    fn koko_username_at_and_hash_formats() {
        assert_eq!(
            format_koko_username("alice", Some("root"), "10.0.1.5", KokoUsernameFormat::At)
                .unwrap(),
            "alice@root@10.0.1.5"
        );
        assert_eq!(
            format_koko_username("alice", None, "10.0.1.5", KokoUsernameFormat::At).unwrap(),
            "alice@10.0.1.5"
        );
        assert_eq!(
            format_koko_username("alice", Some("root"), "10.0.1.5", KokoUsernameFormat::Hash)
                .unwrap(),
            "alice#ssh#root#10.0.1.5"
        );
        assert_eq!(
            format_koko_username("alice", None, "10.0.1.5", KokoUsernameFormat::Hash).unwrap(),
            "alice#ssh#10.0.1.5"
        );
    }

    #[test]
    fn koko_auto_falls_back_to_hash_for_email_upn_or_ipv6() {
        assert_eq!(
            format_koko_username(
                "alice@corp.com",
                Some("root"),
                "10.0.1.5",
                KokoUsernameFormat::Auto
            )
            .unwrap(),
            "alice@corp.com#ssh#root#10.0.1.5"
        );
        assert_eq!(
            format_koko_username(
                "alice",
                Some("admin@ad.local"),
                "10.0.1.5",
                KokoUsernameFormat::Auto
            )
            .unwrap(),
            "alice#ssh#admin@ad.local#10.0.1.5"
        );
        assert_eq!(
            format_koko_username(
                "alice",
                Some("root"),
                "2001:db8::1",
                KokoUsernameFormat::Auto
            )
            .unwrap(),
            "alice#ssh#root#2001:db8::1"
        );
        assert_eq!(
            format_koko_username("alice", Some("root"), "10.0.1.5", KokoUsernameFormat::Auto)
                .unwrap(),
            "alice@root@10.0.1.5"
        );
    }

    #[test]
    fn koko_rejects_injection_and_invalid_segments() {
        assert!(format_koko_username(
            "-oProxyCommand=evil",
            Some("root"),
            "10.0.0.1",
            KokoUsernameFormat::Auto
        )
        .is_err());
        assert!(
            format_koko_username("alice", Some("-evil"), "10.0.0.1", KokoUsernameFormat::Auto)
                .is_err()
        );
        assert!(
            format_koko_username("alice", Some("root"), "-10.0.0.1", KokoUsernameFormat::Auto)
                .is_err()
        );
        assert!(format_koko_username(
            "alice bob",
            Some("root"),
            "10.0.0.1",
            KokoUsernameFormat::Auto
        )
        .is_err());
        assert!(
            format_koko_username("", Some("root"), "10.0.0.1", KokoUsernameFormat::Auto).is_err()
        );
        assert!(format_koko_username(
            "alice@corp.com",
            Some("root"),
            "10.0.0.1",
            KokoUsernameFormat::At
        )
        .is_err());
        assert!(format_koko_username(
            "alice#1",
            Some("root"),
            "10.0.0.1",
            KokoUsernameFormat::Hash
        )
        .is_err());
    }

    #[test]
    fn select_asset_target_prefers_id_when_disambiguating() {
        let host = Host {
            id: "h1".into(),
            name: "dup-web".into(),
            user: "ops".into(),
            hostname: "10.0.0.10".into(),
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
            default_sftp_path: None,
            updated_at: None,
            sync_server: None,
            resilient_session: None,
            bastion: None,
        };
        let meta = HostBastionMeta {
            provider_kind: BastionProviderKind::Jumpserver,
            provider_id: "p1".into(),
            external_asset_id: "uuid-999".into(),
            remote_target_hint: Some("10.0.0.10".into()),
            account_name: Some("ops".into()),
            account_alias: None,
            org_id: None,
            org_name: None,
            protocols: vec!["ssh/22".into()],
            sftp_allowed: Some(true),
            port_forward_allowed: None,
            disambiguate_by_id: false,
            sync_state: HostSyncState::Synced,
            last_synced_at: None,
            local_name_override: None,
            local_group_override: None,
            synced_tags: vec![],
        };
        assert_eq!(select_asset_target(&host, &meta, false), "10.0.0.10");
        assert_eq!(select_asset_target(&host, &meta, true), "uuid-999");

        let mut dup_meta = meta;
        dup_meta.disambiguate_by_id = true;
        assert_eq!(select_asset_target(&host, &dup_meta, false), "uuid-999");
    }

    #[test]
    fn effective_ssh_host_falls_back_to_base_url_host() {
        let cfg = JumpServerProviderConfig {
            base_url: "https://bastion.internal:8443/api".into(),
            ssh_host: None,
            ssh_port: 2222,
            username: "alice".into(),
            auth_method: JumpServerAuthMethod::AccessKey,
            access_key_id: None,
            access_key_secret: None,
            private_token: None,
            password: None,
            ssh_password: None,
            ssh_key_id: None,
            insecure_skip_tls_verify: false,
            org_id: None,
            koko_format: KokoUsernameFormat::Auto,
            use_asset_id_for_login: false,
        };
        assert_eq!(effective_ssh_host(&cfg).unwrap(), "bastion.internal");
    }

    #[test]
    fn classifies_sftp_and_port_forward_acl_errors_only() {
        assert!(classify_jumpserver_acl_error(
            ConnectionProtocol::Sftp,
            "SFTP subsystem: [Session(-21)] Administratively prohibited"
        )
        .is_some());
        assert!(classify_jumpserver_acl_error(
            ConnectionProtocol::Sftp,
            "TCP connect failed: Connection refused"
        )
        .is_none());
        assert!(classify_jumpserver_acl_error(
            ConnectionProtocol::Sftp,
            "SFTP subsystem: Broken pipe"
        )
        .is_none());
        assert!(classify_jumpserver_acl_error(
            ConnectionProtocol::Sftp,
            "SFTP subsystem: Socket disconnected"
        )
        .is_none());
        assert!(classify_jumpserver_acl_error(
            ConnectionProtocol::Sftp,
            "SFTP subsystem: Timed out waiting on socket"
        )
        .is_none());
        assert!(classify_jumpserver_acl_error(
            ConnectionProtocol::Sftp,
            "SFTP subsystem: [Session(-7)] Unable to exchange encryption keys"
        )
        .is_none());
        assert!(classify_jumpserver_sftp_connect_error(
            "SFTP subsystem: [Session(-7)] Unable to startup channel"
        )
        .is_some());
        assert!(classify_jumpserver_sftp_connect_error(
            "SFTP subsystem: Socket disconnected while waiting on channel open"
        )
        .is_none());
        assert!(classify_jumpserver_acl_error(
            ConnectionProtocol::PortForward,
            "channel 2: open failed: administratively prohibited: open failed"
        )
        .is_some());
    }
}
