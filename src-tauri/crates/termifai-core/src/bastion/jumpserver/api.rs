use crate::bastion::{
    BastionError, BastionSessionCache, CachedJumpServerAuth, ConnectionProtocol, DecryptedSecrets,
    InteractiveChallenge, InteractiveChallengeHandler, InteractiveChallengeKind, SyncHostsOutput,
    SyncedGroup, SyncedHost,
};
use crate::model::bastion::{BastionProviderKind, JumpServerAuthMethod, JumpServerProviderConfig};
use crate::model::hosts::OsKind;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hmac::{Hmac, Mac};
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE, COOKIE, DATE};
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt;
use std::time::{Duration, SystemTime};
use zeroize::Zeroize;

type HmacSha256 = Hmac<Sha256>;

const MAX_SYNC_PAGES: usize = 50;
const ASSET_PAGE_LIMIT: usize = 100;
const MAX_DETAIL_ACCOUNT_LOOKUPS: usize = 50;

pub fn format_http_date_gmt(dt: time::OffsetDateTime) -> String {
    let utc = dt.to_offset(time::UtcOffset::UTC);
    let weekday = match utc.weekday() {
        time::Weekday::Monday => "Mon",
        time::Weekday::Tuesday => "Tue",
        time::Weekday::Wednesday => "Wed",
        time::Weekday::Thursday => "Thu",
        time::Weekday::Friday => "Fri",
        time::Weekday::Saturday => "Sat",
        time::Weekday::Sunday => "Sun",
    };
    let month = match utc.month() {
        time::Month::January => "Jan",
        time::Month::February => "Feb",
        time::Month::March => "Mar",
        time::Month::April => "Apr",
        time::Month::May => "May",
        time::Month::June => "Jun",
        time::Month::July => "Jul",
        time::Month::August => "Aug",
        time::Month::September => "Sep",
        time::Month::October => "Oct",
        time::Month::November => "Nov",
        time::Month::December => "Dec",
    };
    format!(
        "{weekday}, {:02} {month} {:04} {:02}:{:02}:{:02} GMT",
        utc.day(),
        utc.year(),
        utc.hour(),
        utc.minute(),
        utc.second()
    )
}

pub fn build_http_signature_header(
    key_id: &str,
    secret: &str,
    method: &str,
    request_target: &str,
    accept: &str,
    date_gmt: &str,
) -> Result<String, BastionError> {
    if key_id.trim().is_empty() || secret.trim().is_empty() {
        return Err(BastionError::Config(
            "JumpServer Access Key ID and Secret are required".into(),
        ));
    }
    let method_lower = method.to_ascii_lowercase();
    let signing_string = format!(
        "(request-target): {method_lower} {request_target}\naccept: {accept}\ndate: {date_gmt}"
    );
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| BastionError::Config("Invalid Access Key Secret".into()))?;
    mac.update(signing_string.as_bytes());
    let sig_b64 = B64.encode(mac.finalize().into_bytes());
    Ok(format!(
        "Signature keyId=\"{key_id}\",algorithm=\"hmac-sha256\",headers=\"(request-target) accept date\",signature=\"{sig_b64}\""
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagedResponse<T> {
    pub items: Vec<T>,
    pub total_count: Option<usize>,
    pub next: Option<String>,
}

pub fn parse_paginated_or_list<T: DeserializeOwned>(
    body: &str,
) -> Result<PagedResponse<T>, BastionError> {
    let val: serde_json::Value = serde_json::from_str(body).map_err(|e| BastionError::Api {
        status: 200,
        message: format!("Invalid JSON response from JumpServer: {e}"),
    })?;

    match val {
        serde_json::Value::Array(arr) => {
            let items: Vec<T> =
                serde_json::from_value(serde_json::Value::Array(arr)).map_err(|e| {
                    BastionError::Api {
                        status: 200,
                        message: format!("Failed to decode JumpServer list items: {e}"),
                    }
                })?;
            let total_count = Some(items.len());
            Ok(PagedResponse {
                items,
                total_count,
                next: None,
            })
        }
        serde_json::Value::Object(mut obj) => {
            if let Some(results) = obj.remove("results") {
                if !results.is_array() {
                    return Err(BastionError::Api {
                        status: 200,
                        message: "JumpServer 'results' field is not an array".into(),
                    });
                }
                let items: Vec<T> =
                    serde_json::from_value(results).map_err(|e| BastionError::Api {
                        status: 200,
                        message: format!("Failed to decode JumpServer paginated results: {e}"),
                    })?;
                let total_count = obj
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as usize);
                let next = obj
                    .get("next")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                Ok(PagedResponse {
                    items,
                    total_count,
                    next,
                })
            } else {
                Err(BastionError::Api {
                    status: 200,
                    message:
                        "Unexpected JumpServer JSON object (expected array or paginated 'results')"
                            .into(),
                })
            }
        }
        _ => Err(BastionError::Api {
            status: 200,
            message: "Unexpected JumpServer JSON payload type".into(),
        }),
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawJumpServerNode {
    pub id: String,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub full_value: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum RawPlatform {
    Name(String),
    Object {
        #[serde(default)]
        name: Option<String>,
    },
}

impl RawPlatform {
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Name(s) => Some(s.as_str()),
            Self::Object { name } => name.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum RawProtocol {
    Text(String),
    Object {
        name: String,
        #[serde(default)]
        port: Option<u16>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum RawNodeRef {
    Id(String),
    Object {
        id: String,
        #[serde(default)]
        name: Option<String>,
    },
}

impl RawNodeRef {
    fn id(&self) -> &str {
        match self {
            Self::Id(s) => s.as_str(),
            Self::Object { id, .. } => id.as_str(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum RawAction {
    Name(String),
    Object {
        #[serde(default)]
        value: Option<String>,
        #[serde(default)]
        label: Option<String>,
    },
}

impl RawAction {
    fn label(&self) -> Option<&str> {
        match self {
            Self::Name(s) => Some(s.as_str()),
            Self::Object { value, label } => value.as_deref().or(label.as_deref()),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawJumpServerAccount {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub actions: Option<Vec<RawAction>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawJumpServerAsset {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub hostname: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub ip: Option<String>,
    #[serde(default)]
    pub platform: Option<RawPlatform>,
    #[serde(default)]
    pub protocols: Option<Vec<RawProtocol>>,
    #[serde(default)]
    pub nodes: Option<Vec<RawNodeRef>>,
    #[serde(default)]
    pub permed_accounts: Option<Vec<RawJumpServerAccount>>,
    #[serde(default)]
    pub accounts: Option<Vec<RawJumpServerAccount>>,
    #[serde(default)]
    pub system_users: Option<Vec<RawJumpServerAccount>>,
    #[serde(default)]
    pub actions: Option<Vec<RawAction>>,
    #[serde(default)]
    pub is_active: Option<bool>,
    #[serde(default)]
    pub org_id: Option<String>,
    #[serde(default)]
    pub org_name: Option<String>,
    #[serde(default)]
    pub labels: Option<Vec<serde_json::Value>>,
}

impl RawJumpServerAsset {
    fn has_accounts_field(&self) -> bool {
        self.permed_accounts.is_some() || self.accounts.is_some() || self.system_users.is_some()
    }

    fn resolved_accounts(&self) -> &[RawJumpServerAccount] {
        if let Some(ref a) = self.permed_accounts {
            return a;
        }
        if let Some(ref a) = self.accounts {
            return a;
        }
        if let Some(ref a) = self.system_users {
            return a;
        }
        &[]
    }
}

pub fn map_platform_to_os(platform: Option<&str>) -> OsKind {
    let Some(p) = platform.map(|s| s.to_ascii_lowercase()) else {
        return OsKind::Other;
    };
    if p.contains("ubuntu") {
        OsKind::Ubuntu
    } else if p.contains("debian") {
        OsKind::Debian
    } else if p.contains("centos")
        || p.contains("rhel")
        || p.contains("redhat")
        || p.contains("rocky")
        || p.contains("alma")
    {
        OsKind::Centos
    } else if p.contains("alpine") {
        OsKind::Alpine
    } else if p.contains("mac") || p.contains("darwin") {
        OsKind::Macos
    } else if p.contains("win") {
        OsKind::Windows
    } else {
        OsKind::Other
    }
}

fn parse_protocols(raw: Option<&[RawProtocol]>) -> (Vec<String>, Option<u16>, Option<bool>, bool) {
    let Some(list) = raw else {
        return (vec![], None, None, true);
    };
    if list.is_empty() {
        return (vec![], None, None, true);
    }

    let mut formatted = Vec::new();
    let mut ssh_port: Option<u16> = None;
    let mut has_ssh_or_sftp = false;
    let mut has_sftp_proto = false;

    for p in list {
        match p {
            RawProtocol::Text(s) => {
                let lower = s.trim().to_ascii_lowercase();
                if !lower.is_empty() {
                    formatted.push(s.trim().to_string());
                }
                if let Some((proto, port_str)) = lower.split_once('/') {
                    let parsed_port = port_str.parse::<u16>().ok().filter(|p| *p > 0);
                    if proto == "ssh" {
                        has_ssh_or_sftp = true;
                        if ssh_port.is_none() {
                            ssh_port = parsed_port;
                        }
                    } else if proto == "sftp" {
                        has_ssh_or_sftp = true;
                        has_sftp_proto = true;
                    }
                } else if lower == "ssh" {
                    has_ssh_or_sftp = true;
                } else if lower == "sftp" {
                    has_ssh_or_sftp = true;
                    has_sftp_proto = true;
                }
            }
            RawProtocol::Object { name, port } => {
                let lower = name.trim().to_ascii_lowercase();
                if let Some(p_num) = port {
                    formatted.push(format!("{lower}/{p_num}"));
                } else if !lower.is_empty() {
                    formatted.push(lower.clone());
                }
                if lower == "ssh" {
                    has_ssh_or_sftp = true;
                    if ssh_port.is_none() {
                        ssh_port = port.filter(|p| *p > 0);
                    }
                } else if lower == "sftp" {
                    has_ssh_or_sftp = true;
                    has_sftp_proto = true;
                }
            }
        }
    }

    let sftp_allowed = if has_sftp_proto { Some(true) } else { None };
    (formatted, ssh_port, sftp_allowed, has_ssh_or_sftp)
}

fn infer_sftp_from_actions(
    proto_sftp: Option<bool>,
    asset_actions: Option<&[RawAction]>,
    account_actions: Option<&[RawAction]>,
) -> Option<bool> {
    let actions = account_actions.or(asset_actions);
    if let Some(list) = actions {
        if !list.is_empty() {
            let labels: Vec<String> = list
                .iter()
                .filter_map(|a| a.label())
                .map(|s| s.to_ascii_lowercase())
                .collect();
            let allows_transfer = labels.iter().any(|l| {
                l == "all"
                    || l == "upload"
                    || l == "download"
                    || l == "sftp"
                    || l.contains("upload")
                    || l.contains("download")
            });
            return Some(allows_transfer);
        }
    }
    proto_sftp
}

fn extract_labels(raw: Option<&[serde_json::Value]>) -> Vec<String> {
    let Some(items) = raw else {
        return Vec::new();
    };
    let mut tags = Vec::new();
    for item in items {
        match item {
            serde_json::Value::String(s) => {
                let t = s.trim();
                if !t.is_empty() {
                    tags.push(t.to_string());
                }
            }
            serde_json::Value::Object(map) => {
                let name = map.get("name").and_then(|v| v.as_str()).map(str::trim);
                let val = map.get("value").and_then(|v| v.as_str()).map(str::trim);
                match (name, val) {
                    (Some(n), Some(v)) if !n.is_empty() && !v.is_empty() => {
                        tags.push(format!("{n}:{v}"));
                    }
                    (Some(n), _) if !n.is_empty() => tags.push(n.to_string()),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    tags
}

pub fn normalize_jumpserver_sync(
    nodes: Vec<RawJumpServerNode>,
    assets: Vec<RawJumpServerAsset>,
) -> SyncHostsOutput {
    let mut key_to_id: HashMap<String, String> = HashMap::new();
    for n in &nodes {
        if let Some(ref k) = n.key {
            key_to_id.insert(k.clone(), n.id.clone());
        }
    }

    let groups: Vec<SyncedGroup> = nodes
        .iter()
        .map(|n| {
            let parent_external_id = n.key.as_deref().and_then(|k| {
                k.rsplit_once(':')
                    .and_then(|(parent_key, _)| key_to_id.get(parent_key).cloned())
            });
            let name = n
                .value
                .as_deref()
                .or(n.name.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Node")
                .to_string();
            SyncedGroup {
                external_id: n.id.clone(),
                external_key: n.key.clone(),
                name,
                parent_external_id,
            }
        })
        .collect();

    // Pre-filter active SSH-capable assets and count addresses for duplicate-IP disambiguation.
    let mut active_assets: Vec<&RawJumpServerAsset> = Vec::new();
    let mut address_counts: HashMap<String, usize> = HashMap::new();
    let mut warnings = Vec::new();

    for asset in &assets {
        if asset.is_active == Some(false) {
            continue;
        }
        let (_, _, _, is_ssh) = parse_protocols(asset.protocols.as_deref());
        if !is_ssh {
            continue;
        }
        let addr = asset
            .address
            .as_deref()
            .or(asset.ip.as_deref())
            .map(str::trim)
            .unwrap_or("");
        if addr.is_empty() {
            warnings.push(format!(
                "Skipped asset '{}' ({}) because it has no IP or address",
                asset.name.as_deref().unwrap_or(&asset.id),
                asset.id
            ));
            continue;
        }
        *address_counts.entry(addr.to_string()).or_insert(0) += 1;
        active_assets.push(asset);
    }

    let mut hosts = Vec::new();
    for asset in active_assets {
        let addr = asset
            .address
            .as_deref()
            .or(asset.ip.as_deref())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let base_name = asset
            .name
            .as_deref()
            .or(asset.hostname.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&addr)
            .to_string();
        let (protocols, parsed_port, proto_sftp, _) = parse_protocols(asset.protocols.as_deref());
        let port = parsed_port.unwrap_or(22);
        let os = map_platform_to_os(asset.platform.as_ref().and_then(RawPlatform::as_str));
        let group_external_id = asset
            .nodes
            .as_deref()
            .and_then(|n| n.first())
            .map(|n| n.id().to_string());
        let disambiguate_by_id = address_counts.get(&addr).copied().unwrap_or(0) > 1;
        let tags = extract_labels(asset.labels.as_deref());

        let accounts = asset.resolved_accounts();
        // Filter accounts with a concrete username (skip empty/anonymous entries if real ones exist).
        let named_accounts: Vec<&RawJumpServerAccount> = accounts
            .iter()
            .filter(|a| {
                a.username
                    .as_deref()
                    .or(a.name.as_deref())
                    .map(str::trim)
                    .is_some_and(|s| !s.is_empty())
            })
            .collect();

        if named_accounts.is_empty() {
            hosts.push(SyncedHost {
                external_asset_id: asset.id.clone(),
                name: base_name,
                address: addr.clone(),
                port,
                os,
                account_name: None,
                account_alias: None,
                group_external_id,
                remote_target_hint: Some(addr),
                org_id: asset.org_id.clone(),
                org_name: asset.org_name.clone(),
                protocols,
                sftp_allowed: infer_sftp_from_actions(proto_sftp, asset.actions.as_deref(), None),
                port_forward_allowed: None,
                disambiguate_by_id,
                tags,
            });
        } else {
            let multi = named_accounts.len() > 1;
            for acc in named_accounts {
                let acc_user = acc
                    .username
                    .as_deref()
                    .or(acc.name.as_deref())
                    .map(str::trim)
                    .unwrap_or("root")
                    .to_string();
                let acc_alias = acc
                    .alias
                    .as_deref()
                    .or(acc.name.as_deref())
                    .or(acc.username.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let display_name = if multi {
                    format!("{base_name} ({acc_user})")
                } else {
                    base_name.clone()
                };
                hosts.push(SyncedHost {
                    external_asset_id: asset.id.clone(),
                    name: display_name,
                    address: addr.clone(),
                    port,
                    os: os.clone(),
                    account_name: Some(acc_user),
                    account_alias: acc_alias,
                    group_external_id: group_external_id.clone(),
                    remote_target_hint: Some(addr.clone()),
                    org_id: asset.org_id.clone(),
                    org_name: asset.org_name.clone(),
                    protocols: protocols.clone(),
                    sftp_allowed: infer_sftp_from_actions(
                        proto_sftp,
                        asset.actions.as_deref(),
                        acc.actions.as_deref(),
                    ),
                    port_forward_allowed: None,
                    disambiguate_by_id,
                    tags: tags.clone(),
                });
            }
        }
    }

    SyncHostsOutput {
        groups,
        hosts,
        warnings,
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct JumpServerProfile {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct JumpServerConnectionToken {
    pub id: String,
    pub value: String,
    pub is_active: bool,
    pub date_expired: Option<String>,
    pub acl_requirements: Vec<String>,
}

impl Drop for JumpServerConnectionToken {
    fn drop(&mut self) {
        self.value.zeroize();
    }
}

impl fmt::Debug for JumpServerConnectionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JumpServerConnectionToken")
            .field("id", &self.id)
            .field(
                "value",
                &if self.value.is_empty() {
                    "<none>"
                } else {
                    "<redacted>"
                },
            )
            .field("is_active", &self.is_active)
            .field("date_expired", &self.date_expired)
            .field("acl_requirements", &self.acl_requirements)
            .finish()
    }
}

#[derive(Debug)]
pub enum CreateTokenOutcome {
    Created(JumpServerConnectionToken),
    AccountInvalid(String),
    MethodOrProtocolRejected(String),
    UnsupportedEndpoint,
}

pub fn compute_config_fingerprint(
    cfg: &JumpServerProviderConfig,
    secrets: &DecryptedSecrets,
) -> String {
    let mut hasher = Sha256::new();
    let method = match cfg.auth_method {
        JumpServerAuthMethod::AccessKey => "access_key",
        JumpServerAuthMethod::PrivateToken => "private_token",
        JumpServerAuthMethod::Password => "password",
    };
    let parts = [
        cfg.base_url.trim(),
        cfg.username.trim(),
        method,
        cfg.org_id.as_deref().unwrap_or("").trim(),
        if cfg.insecure_skip_tls_verify {
            "1"
        } else {
            "0"
        },
        cfg.access_key_id.as_deref().unwrap_or("").trim(),
        match cfg.auth_method {
            JumpServerAuthMethod::AccessKey => secrets.access_key_secret.as_deref().unwrap_or(""),
            JumpServerAuthMethod::PrivateToken => secrets.private_token.as_deref().unwrap_or(""),
            JumpServerAuthMethod::Password => secrets.password.as_deref().unwrap_or(""),
        },
    ];
    for (idx, part) in parts.iter().enumerate() {
        if idx > 0 {
            hasher.update([0u8]);
        }
        hasher.update(part.as_bytes());
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{:02x}", b));
    }
    hex
}

enum AuthState {
    AccessKey { key_id: String, secret: String },
    PrivateToken { token: String },
    Cached(CachedJumpServerAuth),
}

pub struct JumpServerApiClient<'a> {
    provider_id: &'a str,
    provider_name: &'a str,
    username: &'a str,
    auth_method: JumpServerAuthMethod,
    password: Option<&'a str>,
    fingerprint: String,
    base_url: reqwest::Url,
    org_id: Option<String>,
    http: Client,
    auth: AuthState,
    auth_generation: Option<u64>,
    session_cache: Option<&'a BastionSessionCache>,
    challenge_handler: Option<&'a dyn InteractiveChallengeHandler>,
}

impl<'a> JumpServerApiClient<'a> {
    pub fn connect(
        provider_id: &'a str,
        provider_name: &'a str,
        cfg: &'a JumpServerProviderConfig,
        secrets: &'a DecryptedSecrets,
        challenge_handler: Option<&'a dyn InteractiveChallengeHandler>,
        session_cache: Option<&'a BastionSessionCache>,
    ) -> Result<Self, BastionError> {
        let base_url = validate_base_url(&cfg.base_url)?;
        let http = Client::builder()
            .timeout(Duration::from_secs(20))
            .danger_accept_invalid_certs(cfg.insecure_skip_tls_verify)
            .build()
            .map_err(|e| BastionError::Network(format!("Failed to initialize HTTP client: {e}")))?;

        let org_id = cfg
            .org_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let fingerprint = compute_config_fingerprint(cfg, secrets);

        let (auth, auth_generation) = match cfg.auth_method {
            JumpServerAuthMethod::AccessKey => {
                let key_id = cfg
                    .access_key_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        BastionError::Config("JumpServer Access Key ID is required".into())
                    })?
                    .to_string();
                let secret = secrets
                    .access_key_secret
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        BastionError::Config("JumpServer Access Key Secret is required".into())
                    })?
                    .to_string();
                (AuthState::AccessKey { key_id, secret }, None)
            }
            JumpServerAuthMethod::PrivateToken => {
                let token = secrets
                    .private_token
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        BastionError::Config("JumpServer Private Token is required".into())
                    })?
                    .to_string();
                (AuthState::PrivateToken { token }, None)
            }
            JumpServerAuthMethod::Password => {
                let password = secrets
                    .password
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        BastionError::Config("JumpServer password is required".into())
                    })?;
                if let Some(cache) = session_cache {
                    let (cached, generation) =
                        cache.get_or_authenticate(provider_id, &fingerprint, || {
                            authenticate_with_password_and_mfa(
                                &http,
                                &base_url,
                                org_id.as_deref(),
                                provider_name,
                                cfg.username.trim(),
                                password,
                                challenge_handler,
                            )
                        })?;
                    (AuthState::Cached(cached), Some(generation))
                } else {
                    let (fresh, _) = authenticate_with_password_and_mfa(
                        &http,
                        &base_url,
                        org_id.as_deref(),
                        provider_name,
                        cfg.username.trim(),
                        password,
                        challenge_handler,
                    )?;
                    (AuthState::Cached(fresh), None)
                }
            }
        };

        Ok(Self {
            provider_id,
            provider_name,
            username: cfg.username.trim(),
            auth_method: cfg.auth_method,
            password: secrets.password.as_deref().filter(|s| !s.is_empty()),
            fingerprint,
            base_url,
            org_id,
            http,
            auth,
            auth_generation,
            session_cache,
            challenge_handler,
        })
    }

    pub fn verify_profile(&mut self) -> Result<JumpServerProfile, BastionError> {
        let body = self.get_text("/api/v1/users/profile/")?;
        serde_json::from_str(&body).map_err(|e| BastionError::Api {
            status: 200,
            message: format!("Failed to parse JumpServer profile: {e}"),
        })
    }

    pub fn fetch_nodes(&mut self) -> Result<Vec<RawJumpServerNode>, BastionError> {
        let body = match self.get_text("/api/v1/perms/users/self/nodes/") {
            Ok(text) => text,
            Err(BastionError::Api { status: 404, .. }) => {
                self.get_text("/api/v1/perms/users/nodes/")?
            }
            Err(e) => return Err(e),
        };
        let parsed: PagedResponse<RawJumpServerNode> = parse_paginated_or_list(&body)?;
        Ok(parsed.items)
    }

    pub fn fetch_assets(&mut self) -> Result<Vec<RawJumpServerAsset>, BastionError> {
        let mut base_path = "/api/v1/perms/users/self/assets/";
        let mut offset = 0usize;
        let mut all = Vec::new();
        let mut next_override: Option<String> = None;

        for page in 0..MAX_SYNC_PAGES {
            let target = if let Some(next) = next_override.take() {
                normalize_next_target(&self.base_url, &next)?
            } else {
                format!("{base_path}?limit={ASSET_PAGE_LIMIT}&offset={offset}")
            };

            let body = match self.get_text(&target) {
                Ok(text) => text,
                Err(BastionError::Api { status: 404, .. }) if page == 0 => {
                    base_path = "/api/v1/perms/users/assets/";
                    self.get_text(&format!("{base_path}?limit={ASSET_PAGE_LIMIT}&offset=0"))?
                }
                Err(e) => return Err(e),
            };

            let parsed: PagedResponse<RawJumpServerAsset> = parse_paginated_or_list(&body)?;
            let count_this_page = parsed.items.len();
            all.extend(parsed.items);

            if let Some(next_url) = parsed.next {
                next_override = Some(next_url);
                continue;
            }
            if let Some(total) = parsed.total_count {
                if all.len() >= total || count_this_page == 0 {
                    break;
                }
                offset += count_this_page;
            } else {
                break;
            }
        }

        // Some JumpServer deployments omit permed_accounts from the list endpoint and
        // expose them on the per-asset detail endpoint. Probe opportunistically.
        let mut detail_lookups = 0usize;
        let mut detail_supported = true;
        for asset in &mut all {
            if !detail_supported || detail_lookups >= MAX_DETAIL_ACCOUNT_LOOKUPS {
                break;
            }
            if asset.has_accounts_field() {
                continue;
            }
            detail_lookups += 1;
            let detail_path = format!("{base_path}{}/", asset.id);
            match self.get_text(&detail_path) {
                Ok(text) => {
                    if let Ok(detail) = serde_json::from_str::<RawJumpServerAsset>(&text) {
                        if detail.has_accounts_field() {
                            asset.permed_accounts = detail.permed_accounts;
                            asset.accounts = detail.accounts;
                            asset.system_users = detail.system_users;
                        } else if detail_lookups == 1 {
                            detail_supported = false;
                        }
                    }
                }
                Err(BastionError::Api { status: 404, .. }) => {
                    detail_supported = false;
                }
                Err(_) => {}
            }
        }

        Ok(all)
    }

    pub fn create_connection_token(
        &mut self,
        asset_id: &str,
        account: &str,
        protocol: &str,
        connect_method: &str,
        org_override: Option<&str>,
    ) -> Result<CreateTokenOutcome, BastionError> {
        let body = serde_json::json!({
            "asset": asset_id,
            "account": account,
            "protocol": protocol,
            "connect_method": connect_method,
        });
        let (status, text) = self.send_authed(
            Method::POST,
            "/api/v1/authentication/connection-token/",
            org_override,
            Some(&body),
        )?;

        if (200..300).contains(&status) {
            return parse_connection_token_response(&text).map(CreateTokenOutcome::Created);
        }
        if status == 404 || status == 405 {
            return Ok(CreateTokenOutcome::UnsupportedEndpoint);
        }

        let (code, msg) = extract_api_code_and_message(&text, status);
        let code_low = code.as_deref().unwrap_or("").to_ascii_lowercase();
        let msg_low = msg.to_ascii_lowercase();

        if status == 400 || status == 403 {
            if code_low == "perm_account_invalid" || msg_low.contains("account not found") {
                return Ok(CreateTokenOutcome::AccountInvalid(msg));
            }
            if code_low == "connect_method_rejected"
                || msg_low.contains("connect method")
                || (msg_low.contains("protocol")
                    && (msg_low.contains("not support")
                        || msg_low.contains("invalid")
                        || msg_low.contains("disabled")))
            {
                return Ok(CreateTokenOutcome::MethodOrProtocolRejected(msg));
            }
            if code_low == "acl_reject" || code_low == "perm_expired" {
                let conn_proto = if protocol.eq_ignore_ascii_case("sftp") {
                    ConnectionProtocol::Sftp
                } else {
                    ConnectionProtocol::Ssh
                };
                return Err(BastionError::AclDenied {
                    protocol: conn_proto,
                    reason: msg,
                });
            }
        }

        if status == 401 || status == 403 {
            Err(BastionError::Auth(msg))
        } else {
            Err(BastionError::Api {
                status,
                message: msg,
            })
        }
    }

    pub fn fetch_asset_account_alias(
        &mut self,
        asset_id: &str,
        org_override: Option<&str>,
        target_account: &str,
    ) -> Result<Option<String>, BastionError> {
        let primary = format!("/api/v1/perms/users/self/assets/{asset_id}/");
        let (status, text) = self.send_authed(Method::GET, &primary, org_override, None)?;
        let text = if status == 404 {
            let fallback = format!("/api/v1/perms/users/assets/{asset_id}/");
            let (fb_status, fb_text) =
                self.send_authed(Method::GET, &fallback, org_override, None)?;
            if !(200..300).contains(&fb_status) {
                return if fb_status == 401 || fb_status == 403 {
                    Err(BastionError::Auth(extract_api_error_message(
                        &fb_text, fb_status,
                    )))
                } else {
                    Err(BastionError::Api {
                        status: fb_status,
                        message: extract_api_error_message(&fb_text, fb_status),
                    })
                };
            }
            fb_text
        } else if (200..300).contains(&status) {
            text
        } else if status == 401 || status == 403 {
            return Err(BastionError::Auth(extract_api_error_message(&text, status)));
        } else {
            return Err(BastionError::Api {
                status,
                message: extract_api_error_message(&text, status),
            });
        };

        let detail: RawJumpServerAsset =
            serde_json::from_str(&text).map_err(|e| BastionError::Api {
                status: 200,
                message: format!("Failed to parse JumpServer asset detail: {e}"),
            })?;
        let target = target_account.trim();
        let accounts = detail.resolved_accounts();
        let matched = accounts
            .iter()
            .find(|a| a.alias.as_deref().map(str::trim) == Some(target))
            .or_else(|| {
                accounts
                    .iter()
                    .find(|a| a.username.as_deref().map(str::trim) == Some(target))
            })
            .or_else(|| {
                accounts
                    .iter()
                    .find(|a| a.name.as_deref().map(str::trim) == Some(target))
            });
        Ok(matched.and_then(|acc| {
            acc.alias
                .as_deref()
                .or(acc.name.as_deref())
                .or(acc.username.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        }))
    }

    fn get_text(&mut self, request_target: &str) -> Result<String, BastionError> {
        let (status, text) = self.send_authed(Method::GET, request_target, None, None)?;
        if (200..300).contains(&status) {
            Ok(text)
        } else if status == 401 || status == 403 {
            Err(BastionError::Auth(extract_api_error_message(&text, status)))
        } else {
            Err(BastionError::Api {
                status,
                message: extract_api_error_message(&text, status),
            })
        }
    }

    fn send_authed(
        &mut self,
        method: Method,
        request_target: &str,
        org_override: Option<&str>,
        json_body: Option<&serde_json::Value>,
    ) -> Result<(u16, String), BastionError> {
        let mut did_refresh = false;
        loop {
            let mut url = self.base_url.clone();
            let (path, query) = match request_target.split_once('?') {
                Some((p, q)) => (p, Some(q)),
                None => (request_target, None),
            };
            let base_prefix = self.base_url.path().trim_end_matches('/');
            let full_path = if path.starts_with('/') {
                format!("{base_prefix}{path}")
            } else {
                format!("{base_prefix}/{path}")
            };
            url.set_path(&full_path);
            url.set_query(query);

            let signing_target = match url.query() {
                Some(q) => format!("{}?{}", url.path(), q),
                None => url.path().to_string(),
            };

            let mut headers = HeaderMap::new();
            headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
            if json_body.is_some() {
                headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
            }
            let effective_org = org_override
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(self.org_id.as_deref());
            if let Some(org) = effective_org {
                if let Ok(val) = HeaderValue::from_str(org) {
                    headers.insert("X-JMS-ORG", val);
                }
            }

            let method_lower = method.as_str().to_ascii_lowercase();
            match &self.auth {
                AuthState::AccessKey { key_id, secret } => {
                    let date_gmt = format_http_date_gmt(time::OffsetDateTime::now_utc());
                    let sig = build_http_signature_header(
                        key_id,
                        secret,
                        &method_lower,
                        &signing_target,
                        "application/json",
                        &date_gmt,
                    )?;
                    headers.insert(
                        DATE,
                        HeaderValue::from_str(&date_gmt).map_err(|e| {
                            BastionError::Config(format!("Invalid Date header: {e}"))
                        })?,
                    );
                    headers.insert(
                        AUTHORIZATION,
                        HeaderValue::from_str(&sig).map_err(|e| {
                            BastionError::Config(format!("Invalid signature header: {e}"))
                        })?,
                    );
                }
                AuthState::PrivateToken { token } => {
                    let val = HeaderValue::from_str(&format!("Token {token}")).map_err(|_| {
                        BastionError::Config("Invalid Private Token characters".into())
                    })?;
                    headers.insert(AUTHORIZATION, val);
                }
                AuthState::Cached(CachedJumpServerAuth::BearerToken {
                    keyword,
                    token,
                    cookies,
                }) => {
                    let val =
                        HeaderValue::from_str(&format!("{keyword} {token}")).map_err(|_| {
                            BastionError::Auth("Invalid auth token returned by server".into())
                        })?;
                    headers.insert(AUTHORIZATION, val);
                    attach_cookies(&mut headers, cookies);
                }
                AuthState::Cached(CachedJumpServerAuth::CookieSession { cookies }) => {
                    attach_cookies(&mut headers, cookies);
                    if method == Method::POST {
                        if let Some(csrf) = extract_cookie_value(cookies, "csrftoken") {
                            if let Ok(val) = HeaderValue::from_str(csrf) {
                                headers.insert("X-CSRFToken", val);
                            }
                        }
                    }
                }
            }

            let mut req_builder = self.http.request(method.clone(), url).headers(headers);
            if let Some(body) = json_body {
                req_builder = req_builder.json(body);
            }

            let resp = req_builder.send().map_err(|e| {
                BastionError::Network(format!("JumpServer HTTP request failed: {e}"))
            })?;

            let status = resp.status().as_u16();
            let text = resp.text().map_err(|e| {
                BastionError::Network(format!("Failed reading JumpServer response: {e}"))
            })?;

            if status == 401 && !did_refresh && self.auth_method == JumpServerAuthMethod::Password {
                if let (Some(cache), Some(password)) = (self.session_cache, self.password) {
                    did_refresh = true;
                    if let Some(gen) = self.auth_generation {
                        cache.invalidate_if_generation(self.provider_id, gen);
                    }
                    let (fresh_auth, new_gen) =
                        cache.get_or_authenticate(self.provider_id, &self.fingerprint, || {
                            authenticate_with_password_and_mfa(
                                &self.http,
                                &self.base_url,
                                self.org_id.as_deref(),
                                self.provider_name,
                                self.username,
                                password,
                                self.challenge_handler,
                            )
                        })?;
                    self.auth = AuthState::Cached(fresh_auth);
                    self.auth_generation = Some(new_gen);
                    continue;
                }
            }

            return Ok((status, text));
        }
    }
}

pub fn validate_base_url(raw: &str) -> Result<reqwest::Url, BastionError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BastionError::Config(
            "JumpServer Base URL is required".into(),
        ));
    }
    let url = reqwest::Url::parse(trimmed)
        .map_err(|_| BastionError::Config("Invalid JumpServer Base URL".into()))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(BastionError::Config(
            "JumpServer Base URL must use http:// or https://".into(),
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(BastionError::Config(
            "JumpServer Base URL must not contain embedded credentials".into(),
        ));
    }
    Ok(url)
}

fn normalize_next_target(base_url: &reqwest::Url, next: &str) -> Result<String, BastionError> {
    if next.starts_with("http://") || next.starts_with("https://") {
        let parsed = reqwest::Url::parse(next).map_err(|_| BastionError::Api {
            status: 200,
            message: "Invalid pagination 'next' URL from JumpServer".into(),
        })?;
        let base_prefix = base_url.path().trim_end_matches('/');
        let rel_path = parsed
            .path()
            .strip_prefix(base_prefix)
            .unwrap_or_else(|| parsed.path());
        Ok(match parsed.query() {
            Some(q) => format!("{rel_path}?{q}"),
            None => rel_path.to_string(),
        })
    } else {
        Ok(next.to_string())
    }
}

fn attach_cookies(headers: &mut HeaderMap, cookies: &[String]) {
    if cookies.is_empty() {
        return;
    }
    if let Ok(val) = HeaderValue::from_str(&cookies.join("; ")) {
        headers.insert(COOKIE, val);
    }
}

fn collect_set_cookies(headers: &HeaderMap, existing: &mut Vec<String>) {
    for val in headers.get_all(reqwest::header::SET_COOKIE) {
        if let Ok(raw) = val.to_str() {
            if let Some((nv, _)) = raw.split_once(';').or(Some((raw, ""))) {
                let kv = nv.trim().to_string();
                if let Some((name, _)) = kv.split_once('=') {
                    existing.retain(|c| !c.starts_with(&format!("{name}=")));
                }
                if !kv.is_empty() {
                    existing.push(kv);
                }
            }
        }
    }
}

fn extract_cookie_value<'a>(cookies: &'a [String], name: &str) -> Option<&'a str> {
    let prefix = format!("{name}=");
    for cookie in cookies {
        if let Some(val) = cookie.strip_prefix(&prefix) {
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    None
}

fn extract_api_code_and_message(body: &str, status: u16) -> (Option<String>, String) {
    let code = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|val| {
            val.get("code")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });
    (code, extract_api_error_message(body, status))
}

fn parse_connection_token_response(body: &str) -> Result<JumpServerConnectionToken, BastionError> {
    let val: serde_json::Value = serde_json::from_str(body).map_err(|e| BastionError::Api {
        status: 200,
        message: format!("Invalid connection-token JSON from JumpServer: {e}"),
    })?;
    let id = val
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| BastionError::Api {
            status: 200,
            message: "JumpServer connection-token response is missing 'id'".into(),
        })?
        .to_string();
    let value = val
        .get("value")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| BastionError::Api {
            status: 200,
            message: "JumpServer connection-token response is missing 'value'".into(),
        })?
        .to_string();
    let has_ticket = val.get("from_ticket").is_some_and(|v| match v {
        serde_json::Value::Null => false,
        serde_json::Value::String(s) => !s.trim().is_empty(),
        _ => true,
    });
    let is_active = val
        .get("is_active")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
        && !has_ticket;
    let date_expired = val
        .get("date_expired")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let mut acl_requirements = Vec::new();
    if let Some(reqs) = val
        .get("acl")
        .and_then(|a| a.get("requirements"))
        .and_then(|r| r.as_object())
    {
        for (k, v) in reqs {
            if v.as_str() != Some("passed") {
                acl_requirements.push(k.clone());
            }
        }
    }
    Ok(JumpServerConnectionToken {
        id,
        value,
        is_active,
        date_expired,
        acl_requirements,
    })
}

fn extract_api_error_message(body: &str, status: u16) -> String {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(body) {
        for key in ["detail", "msg", "message", "error_description", "error"] {
            if let Some(s) = val.get(key).and_then(|v| v.as_str()).map(str::trim) {
                if !s.is_empty() {
                    return s.to_string();
                }
            }
        }
    }
    let snippet = body.trim();
    if snippet.is_empty() {
        format!("HTTP {status}")
    } else {
        snippet.chars().take(240).collect()
    }
}

fn response_requires_mfa(status: u16, body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(body) {
        if val.get("mfa_choices").is_some()
            || val.get("choices").is_some()
            || val
                .get("data")
                .is_some_and(|d| d.get("choices").is_some() || d.get("mfa_choices").is_some())
        {
            return true;
        }
        for key in ["code", "error", "msg", "detail"] {
            if let Some(s) = val.get(key).and_then(|v| v.as_str()) {
                let s_low = s.to_ascii_lowercase();
                if s_low.contains("mfa") || s_low.contains("otp") || s_low.contains("multi-factor")
                {
                    return true;
                }
            }
        }
    }
    (status == 400 || status == 401 || status == 200)
        && (lower.contains("mfa_required") || lower.contains("mfa") && lower.contains("otp"))
}

fn authenticate_with_password_and_mfa(
    http: &Client,
    base_url: &reqwest::Url,
    org_id: Option<&str>,
    provider_name: &str,
    username: &str,
    password: &str,
    challenge_handler: Option<&dyn InteractiveChallengeHandler>,
) -> Result<(CachedJumpServerAuth, Option<SystemTime>), BastionError> {
    if username.is_empty() {
        return Err(BastionError::Config(
            "JumpServer username is required".into(),
        ));
    }
    let auth_url = build_endpoint_url(base_url, "/api/v1/authentication/auth/")?;
    let mut cookies = Vec::new();

    let (status, resp_headers, text) = post_json(
        http,
        &auth_url,
        org_id,
        &cookies,
        serde_json::json!({
            "username": username,
            "password": password,
        }),
    )?;
    collect_set_cookies(&resp_headers, &mut cookies);

    if (200..300).contains(&status) {
        if let Some(auth) = parse_token_auth(&text, &cookies) {
            return Ok(auth);
        }
        if !response_requires_mfa(status, &text) && !cookies.is_empty() {
            return Ok((CachedJumpServerAuth::CookieSession { cookies }, None));
        }
    }

    if !response_requires_mfa(status, &text) {
        return Err(BastionError::Auth(extract_api_error_message(&text, status)));
    }

    let handler = challenge_handler.ok_or_else(|| BastionError::MfaRequired {
        prompt: "Enter your JumpServer MFA / OTP verification code".into(),
    })?;

    let otp = handler.prompt(&InteractiveChallenge {
        challenge_id: format!("jms-api-{}", uuid_like()),
        provider_kind: BastionProviderKind::Jumpserver,
        provider_name: provider_name.to_string(),
        title: format!("{provider_name} MFA Verification"),
        prompt: "Enter the 6-digit OTP code from your authenticator to complete JumpServer login."
            .into(),
        hint: Some(format!("Account: {username}")),
        echo: false,
        kind: InteractiveChallengeKind::Otp,
        session_id: None,
    })?;

    // Try JumpServer's dedicated MFA challenge endpoint first (preserves session cookies).
    let mfa_url = build_endpoint_url(base_url, "/api/v1/authentication/mfa/challenge/")?;
    let (mfa_status, mfa_headers, mfa_text) = post_json(
        http,
        &mfa_url,
        org_id,
        &cookies,
        serde_json::json!({
            "type": "otp",
            "code": otp,
        }),
    )?;
    collect_set_cookies(&mfa_headers, &mut cookies);

    if (200..300).contains(&mfa_status) {
        if let Some(auth) = parse_token_auth(&mfa_text, &cookies) {
            return Ok(auth);
        }
        // Some JumpServer versions confirm MFA via cookie, then issue JWT on /auth/ or profile directly.
        let (re_status, re_headers, re_text) = post_json(
            http,
            &auth_url,
            org_id,
            &cookies,
            serde_json::json!({
                "username": username,
                "password": password,
            }),
        )?;
        collect_set_cookies(&re_headers, &mut cookies);
        if (200..300).contains(&re_status) {
            if let Some(auth) = parse_token_auth(&re_text, &cookies) {
                return Ok(auth);
            }
        }
        if !cookies.is_empty() {
            return Ok((CachedJumpServerAuth::CookieSession { cookies }, None));
        }
    }

    // Fallback for JumpServer variants that accept `code` + `mfa_type` directly in `/auth/`.
    let (retry_status, retry_headers, retry_text) = post_json(
        http,
        &auth_url,
        org_id,
        &cookies,
        serde_json::json!({
            "username": username,
            "password": password,
            "mfa_type": "otp",
            "code": otp,
        }),
    )?;
    collect_set_cookies(&retry_headers, &mut cookies);
    if (200..300).contains(&retry_status) {
        if let Some(auth) = parse_token_auth(&retry_text, &cookies) {
            return Ok(auth);
        }
        if !cookies.is_empty() {
            return Ok((CachedJumpServerAuth::CookieSession { cookies }, None));
        }
    }

    Err(BastionError::Auth(extract_api_error_message(
        if !mfa_text.is_empty() && mfa_status != 404 {
            &mfa_text
        } else {
            &retry_text
        },
        retry_status,
    )))
}

fn parse_token_auth(
    body: &str,
    cookies: &[String],
) -> Option<(CachedJumpServerAuth, Option<SystemTime>)> {
    let val: serde_json::Value = serde_json::from_str(body).ok()?;
    let token = val.get("token").and_then(|v| v.as_str()).map(str::trim)?;
    if token.is_empty() {
        return None;
    }
    let keyword = val
        .get("keyword")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Bearer")
        .to_string();
    let expires_at = val
        .get("date_expired")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| {
            time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
                .ok()
                .map(SystemTime::from)
        });
    Some((
        CachedJumpServerAuth::BearerToken {
            keyword,
            token: token.to_string(),
            cookies: cookies.to_vec(),
        },
        expires_at,
    ))
}

fn build_endpoint_url(base_url: &reqwest::Url, path: &str) -> Result<reqwest::Url, BastionError> {
    let mut url = base_url.clone();
    let prefix = base_url.path().trim_end_matches('/');
    url.set_path(&format!("{prefix}{path}"));
    url.set_query(None);
    Ok(url)
}

fn post_json(
    http: &Client,
    url: &reqwest::Url,
    org_id: Option<&str>,
    cookies: &[String],
    body: serde_json::Value,
) -> Result<(u16, HeaderMap, String), BastionError> {
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    if let Some(org) = org_id {
        if let Ok(val) = HeaderValue::from_str(org) {
            headers.insert("X-JMS-ORG", val);
        }
    }
    attach_cookies(&mut headers, cookies);

    let resp = http
        .post(url.clone())
        .headers(headers)
        .json(&body)
        .send()
        .map_err(|e| BastionError::Network(format!("JumpServer auth request failed: {e}")))?;

    let status = resp.status().as_u16();
    let resp_headers = resp.headers().clone();
    let text = resp
        .text()
        .map_err(|e| BastionError::Network(format!("Failed reading JumpServer response: {e}")))?;
    Ok((status, resp_headers, text))
}

fn uuid_like() -> u128 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_date_gmt_formats_rfc7231() {
        let dt = time::OffsetDateTime::from_unix_timestamp(1700000000).unwrap();
        assert_eq!(format_http_date_gmt(dt), "Tue, 14 Nov 2023 22:13:20 GMT");
    }

    #[test]
    fn http_signature_header_is_deterministic_hmac_sha256() {
        let sig = build_http_signature_header(
            "my-key-id",
            "my-secret",
            "GET",
            "/api/v1/users/profile/",
            "application/json",
            "Tue, 14 Nov 2023 22:13:20 GMT",
        )
        .unwrap();
        assert!(sig.starts_with(
            "Signature keyId=\"my-key-id\",algorithm=\"hmac-sha256\",headers=\"(request-target) accept date\",signature=\""
        ));
        // Deterministic for identical inputs
        let sig2 = build_http_signature_header(
            "my-key-id",
            "my-secret",
            "get",
            "/api/v1/users/profile/",
            "application/json",
            "Tue, 14 Nov 2023 22:13:20 GMT",
        )
        .unwrap();
        assert_eq!(sig, sig2);
    }

    #[test]
    fn parses_paginated_and_non_paginated_asset_responses() {
        let paginated = r#"{
            "count": 2,
            "next": "https://jms.example.com/api/v1/perms/users/self/assets/?limit=100&offset=100",
            "results": [
                {
                    "id": "asset-1",
                    "name": "web-01",
                    "address": "10.0.1.10",
                    "platform": { "name": "Ubuntu 22.04" },
                    "protocols": [{ "name": "ssh", "port": 2222 }, { "name": "sftp", "port": 2222 }],
                    "nodes": [{ "id": "node-1", "name": "Prod" }],
                    "permed_accounts": [
                        { "id": "acc-1", "name": "ops", "username": "ops", "actions": ["connect", "upload", "download"] }
                    ]
                }
            ]
        }"#;
        let p: PagedResponse<RawJumpServerAsset> = parse_paginated_or_list(paginated).unwrap();
        assert_eq!(p.total_count, Some(2));
        assert!(p.next.is_some());
        assert_eq!(p.items.len(), 1);
        assert_eq!(p.items[0].id, "asset-1");

        let list = r#"[
            {
                "id": "asset-2",
                "hostname": "db-01",
                "ip": "10.0.1.20",
                "platform": "CentOS 7",
                "protocols": ["ssh/22"],
                "nodes": ["node-1"],
                "system_users": [{ "name": "dba", "username": "postgres" }]
            }
        ]"#;
        let l: PagedResponse<RawJumpServerAsset> = parse_paginated_or_list(list).unwrap();
        assert_eq!(l.total_count, Some(1));
        assert!(l.next.is_none());
        assert_eq!(l.items[0].id, "asset-2");
    }

    #[test]
    fn normalizes_nodes_multi_accounts_acls_and_duplicate_ip_disambiguation() {
        let nodes = vec![
            RawJumpServerNode {
                id: "n-root".into(),
                key: Some("1".into()),
                value: Some("Default".into()),
                name: None,
                full_value: None,
            },
            RawJumpServerNode {
                id: "n-prod".into(),
                key: Some("1:2".into()),
                value: Some("Production".into()),
                name: None,
                full_value: None,
            },
        ];
        let assets: Vec<RawJumpServerAsset> = serde_json::from_str(
            r#"[
                {
                    "id": "a-1",
                    "name": "app-01",
                    "address": "10.0.0.5",
                    "platform": { "name": "Debian" },
                    "protocols": [{ "name": "ssh", "port": 2200 }, { "name": "sftp", "port": 2200 }],
                    "nodes": [{ "id": "n-prod" }],
                    "permed_accounts": [
                        { "username": "deploy", "actions": ["connect", "upload"] },
                        { "username": "readonly", "actions": ["connect"] }
                    ],
                    "labels": [{ "name": "env", "value": "prod" }]
                },
                {
                    "id": "a-2",
                    "name": "app-02-same-ip",
                    "address": "10.0.0.5",
                    "platform": "Alpine Linux",
                    "protocols": ["ssh/22"],
                    "nodes": ["n-prod"],
                    "permed_accounts": [{ "username": "root" }]
                },
                {
                    "id": "a-rdp",
                    "name": "win-rdp-only",
                    "address": "10.0.0.99",
                    "platform": "Windows",
                    "protocols": ["rdp/3389"],
                    "is_active": true
                },
                {
                    "id": "a-off",
                    "name": "inactive-ssh",
                    "address": "10.0.0.100",
                    "platform": "Ubuntu",
                    "protocols": ["ssh/22"],
                    "is_active": false
                }
            ]"#,
        )
        .unwrap();

        let out = normalize_jumpserver_sync(nodes, assets);
        assert_eq!(out.groups.len(), 2);
        assert_eq!(out.groups[1].parent_external_id.as_deref(), Some("n-root"));

        // RDP-only and inactive assets are excluded; a-1 expands to 2 accounts + a-2 = 3 entries.
        assert_eq!(out.hosts.len(), 3);
        let deploy = &out.hosts[0];
        assert_eq!(deploy.name, "app-01 (deploy)");
        assert_eq!(deploy.port, 2200);
        assert_eq!(deploy.os, OsKind::Debian);
        assert_eq!(deploy.sftp_allowed, Some(true));
        assert!(deploy.disambiguate_by_id);
        assert_eq!(deploy.tags, vec!["env:prod"]);

        let readonly = &out.hosts[1];
        assert_eq!(readonly.name, "app-01 (readonly)");
        assert_eq!(readonly.sftp_allowed, Some(false));

        let second = &out.hosts[2];
        assert_eq!(second.name, "app-02-same-ip");
        assert_eq!(second.os, OsKind::Alpine);
        assert!(second.disambiguate_by_id);
    }
}
