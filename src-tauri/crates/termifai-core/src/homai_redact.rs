//! Local secret redaction, privacy shield, and sensitive path policy for Homai.
//! Runs entirely in-process before any terminal output or file content leaves Termifai.

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionOptions {
    #[serde(default)]
    pub strict_privacy: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RedactionReport {
    pub text: String,
    pub redacted_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensitivePathPolicy {
    Allow,
    MaskEnvValues,
    Deny(&'static str),
}

fn compiled(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid static redaction regex"))
}

fn replace_counted<'a>(
    input: &'a str,
    regex: &Regex,
    total: &mut usize,
    mut replacer: impl FnMut(&Captures<'_>) -> Option<String>,
) -> Cow<'a, str> {
    let mut count = 0usize;
    let out = regex.replace_all(input, |caps: &Captures<'_>| {
        if let Some(replacement) = replacer(caps) {
            count += 1;
            replacement
        } else {
            caps.get(0)
                .map(|m| m.as_str().to_string())
                .unwrap_or_default()
        }
    });
    *total += count;
    out
}

fn is_redacted_marker(value: &str) -> bool {
    value.trim().starts_with("[REDACTED:")
}

fn is_placeholder_or_safe_value(raw: &str) -> bool {
    let trimmed = raw
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .trim_end_matches([',', ';']);
    if trimmed.is_empty() || is_redacted_marker(trimmed) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "none" | "undefined"
    ) {
        return true;
    }
    if (trimmed.starts_with("${") && trimmed.ends_with('}'))
        || (trimmed.starts_with("{{") && trimmed.ends_with("}}"))
    {
        return true;
    }
    if let Some(var) = trimmed.strip_prefix('$') {
        if !var.is_empty()
            && var
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'{' || b == b'}')
        {
            return true;
        }
    }
    false
}

fn split_key_segments(key: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = key.chars().collect();
    for i in 0..chars.len() {
        let ch = chars[i];
        if matches!(ch, '_' | '-' | '.' | '/' | ' ') {
            if !current.is_empty() {
                segments.push(std::mem::take(&mut current).to_ascii_lowercase());
            }
            continue;
        }
        if ch.is_ascii_uppercase() && !current.is_empty() {
            let prev = chars[i - 1];
            let next_is_lower = chars.get(i + 1).is_some_and(|c| c.is_ascii_lowercase());
            if prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next_is_lower)
            {
                segments.push(std::mem::take(&mut current).to_ascii_lowercase());
            }
        }
        current.push(ch);
    }
    if !current.is_empty() {
        segments.push(current.to_ascii_lowercase());
    }
    segments
}

/// Determines whether a config/env/JSON/YAML key name likely holds a secret.
pub fn is_secret_key_name(key: &str) -> bool {
    let normalized = key
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .to_ascii_lowercase()
        .replace('-', "_");
    if normalized.is_empty() {
        return false;
    }
    if matches!(
        normalized.as_str(),
        "pwd"
            | "oldpwd"
            | "ssh_auth_sock"
            | "ssh_tty"
            | "ssh_client"
            | "ssh_connection"
            | "gpg_tty"
            | "dbus_session_bus_address"
            | "term_session_id"
            | "max_tokens"
            | "token_count"
            | "prompt_tokens"
            | "completion_tokens"
            | "total_tokens"
            | "public_key"
            | "ssh_public_key"
            | "key_file"
            | "password_file"
            | "secret_file"
            | "token_file"
            | "token_type"
            | "auth_method"
            | "auth_type"
            | "password_min_length"
            | "password_policy"
            | "permit_root_login"
            | "password_authentication"
            | "pubkey_authentication"
            | "use_pam"
    ) || normalized.starts_with("xdg_session_")
    {
        return false;
    }

    let segments = split_key_segments(key);
    if segments.is_empty() {
        return false;
    }
    let has = |word: &str| segments.iter().any(|s| s == word);
    let has_any = |words: &[&str]| words.iter().any(|w| has(w));

    // Skip sshd/config policy keys even in camelCase.
    let joined = segments.join("_");
    if matches!(
        joined.as_str(),
        "pwd"
            | "oldpwd"
            | "ssh_auth_sock"
            | "ssh_tty"
            | "ssh_client"
            | "ssh_connection"
            | "gpg_tty"
            | "dbus_session_bus_address"
            | "term_session_id"
            | "max_tokens"
            | "token_count"
            | "prompt_tokens"
            | "completion_tokens"
            | "total_tokens"
            | "public_key"
            | "ssh_public_key"
            | "key_file"
            | "password_file"
            | "secret_file"
            | "token_file"
            | "token_type"
            | "auth_method"
            | "auth_type"
            | "password_min_length"
            | "password_policy"
            | "permit_root_login"
            | "password_authentication"
            | "pubkey_authentication"
            | "use_pam"
    ) || joined.starts_with("xdg_session_")
    {
        return false;
    }

    if has_any(&[
        "password",
        "passwd",
        "passphrase",
        "secret",
        "apikey",
        "credential",
        "credentials",
        "bearer",
        "jwt",
        "oauth",
        "cookie",
        "cookies",
        "htpasswd",
        "netrc",
        "pgpass",
        "totp",
        "otp",
    ]) {
        return true;
    }

    if has("pass") {
        return true;
    }

    // `pwd` alone is the current working directory; only match when paired (e.g. MYSQL_PWD, DB_PWD).
    if has("pwd") && segments.len() > 1 {
        return true;
    }

    if has("token") {
        let non_secret_token_qualifiers = [
            "count",
            "limit",
            "max",
            "type",
            "ttl",
            "expiry",
            "expires",
            "header",
            "name",
            "field",
            "prefix",
            "path",
            "file",
            "url",
            "endpoint",
            "issuer",
            "audience",
            "alg",
            "algorithm",
            "length",
        ];
        if !has_any(&non_secret_token_qualifiers) {
            return true;
        }
    }

    if has("key") {
        let secret_key_qualifiers = [
            "api",
            "private",
            "priv",
            "secret",
            "access",
            "auth",
            "sign",
            "signing",
            "encrypt",
            "encryption",
            "decrypt",
            "master",
            "session",
            "client",
            "app",
            "webhook",
            "hmac",
            "aes",
            "rsa",
            "ec",
            "ssh",
            "tls",
            "ssl",
            "jwt",
            "vapid",
            "stripe",
            "openai",
            "anthropic",
            "aws",
            "gcp",
            "azure",
            "cloudflare",
            "github",
            "gitlab",
            "sentry",
            "datadog",
            "license",
            "service",
            "consumer",
            "merchant",
            "wallet",
            "seed",
            "recovery",
            "backup",
        ];
        let safe_key_qualifiers = [
            "public",
            "pub",
            "path",
            "file",
            "dir",
            "id",
            "name",
            "type",
            "size",
            "bits",
            "alg",
            "length",
            "fingerprint",
        ];
        if has_any(&secret_key_qualifiers) && !has_any(&safe_key_qualifiers) {
            return true;
        }
    }

    false
}

fn redact_cookie_header_values(header_value: &str, count: &mut usize) -> String {
    let mut parts = Vec::new();
    for segment in header_value.split(';') {
        if let Some((raw_name, raw_val)) = segment.split_once('=') {
            let trimmed_name = raw_name.trim();
            let lower = trimmed_name.to_ascii_lowercase();
            let is_attr = matches!(
                lower.as_str(),
                "path" | "domain" | "expires" | "max-age" | "samesite"
            );
            if is_attr || trimmed_name.is_empty() || is_redacted_marker(raw_val) {
                parts.push(segment.to_string());
            } else {
                *count += 1;
                let leading_ws_len = raw_name.len() - raw_name.trim_start().len();
                let prefix = &raw_name[..leading_ws_len];
                parts.push(format!("{prefix}{trimmed_name}=[REDACTED:COOKIE]"));
            }
        } else {
            parts.push(segment.to_string());
        }
    }
    parts.join(";")
}

fn redact_kv_value(raw_val: &str, marker: &str, count: &mut usize) -> Option<String> {
    if is_placeholder_or_safe_value(raw_val) {
        return None;
    }
    *count += 1;
    if raw_val.starts_with('"') && raw_val.ends_with('"') && raw_val.len() >= 2 {
        Some(format!("\"{marker}\""))
    } else if raw_val.starts_with('\'') && raw_val.ends_with('\'') && raw_val.len() >= 2 {
        Some(format!("'{marker}'"))
    } else {
        Some(marker.to_string())
    }
}

/// Redacts credentials, tokens, keys, auth headers, cookies, and optional PII from text.
pub fn redact_text(
    input: &str,
    options: RedactionOptions,
    session_secrets: &[&str],
) -> RedactionReport {
    if input.is_empty() {
        return RedactionReport::default();
    }
    let mut text = input.to_string();
    let mut redacted_count = 0usize;

    // 1. Session-known exact secrets (longest first so substrings don't leave fragments).
    let mut sorted_secrets: Vec<&str> = session_secrets
        .iter()
        .copied()
        .filter(|s| s.len() >= 4)
        .collect();
    sorted_secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
    for secret in sorted_secrets {
        if text.contains(secret) {
            let matches = text.matches(secret).count();
            text = text.replace(secret, "[REDACTED:SESSION_SECRET]");
            redacted_count += matches;
        }
    }

    // 2. Multi-line private key blocks (complete then truncated).
    static PEM_FULL: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &PEM_FULL,
        r"(?s)-----BEGIN [A-Z0-9 ]*(?:PRIVATE KEY|PGP PRIVATE KEY BLOCK|SSH2 ENCRYPTED PRIVATE KEY)-----.*?-----END [A-Z0-9 ]*(?:PRIVATE KEY|PGP PRIVATE KEY BLOCK|SSH2 ENCRYPTED PRIVATE KEY)-----",
    );
    text = replace_counted(&text, re, &mut redacted_count, |_| {
        Some("[REDACTED:PRIVATE_KEY]".to_string())
    })
    .into_owned();

    static PEM_TRUNC: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &PEM_TRUNC,
        r"(?s)-----BEGIN [A-Z0-9 ]*(?:PRIVATE KEY|PGP PRIVATE KEY BLOCK|SSH2 ENCRYPTED PRIVATE KEY)-----.*$",
    );
    text = replace_counted(&text, re, &mut redacted_count, |_| {
        Some("[REDACTED:PRIVATE_KEY]".to_string())
    })
    .into_owned();

    // 3. Connection URIs with embedded passwords.
    static URI_PASS: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &URI_PASS,
        r#"(?i)\b((?:postgres(?:ql)?|mysql|mariadb|mongodb(?:\+srv)?|rediss?|amqps?|https?|ftps?|sftp|mssql|sqlserver|clickhouse|nats|kafka|ldaps?)://[^/\s:@"'`]*):([^/\s@"'`]+)@"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |caps| {
        let pass = caps.get(2)?.as_str();
        if is_redacted_marker(pass) {
            return None;
        }
        Some(format!("{}:[REDACTED:URI_PASSWORD]@", &caps[1]))
    })
    .into_owned();

    // 4. HTTP Authorization, API key, and Cookie headers.
    static AUTH_HDR: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &AUTH_HDR,
        r#"(?i)\b((?:Proxy-)?Authorization\s*:\s*(?:Bearer|Basic|Token|Digest|ApiKey|API-Key|AWS4-HMAC-SHA256|OAuth)\s+)([^\r\n"';]+)"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |caps| {
        let val = caps.get(2)?.as_str();
        if is_redacted_marker(val) {
            return None;
        }
        Some(format!("{}[REDACTED:AUTH_HEADER]", &caps[1]))
    })
    .into_owned();

    static API_HDR: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &API_HDR,
        r#"(?i)\b((?:X-Api-Key|X-Auth-Token|X-Access-Token|X-Secret-Key|X-Session-Token|X-CSRF-Token|Api-Key)\s*:\s*)([^\s\r\n"';,]+)"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |caps| {
        let val = caps.get(2)?.as_str();
        if is_redacted_marker(val) {
            return None;
        }
        Some(format!("{}[REDACTED:API_KEY]", &caps[1]))
    })
    .into_owned();

    static COOKIE_HDR: OnceLock<Regex> = OnceLock::new();
    let re = compiled(&COOKIE_HDR, r"(?i)\b((?:Set-)?Cookie\s*:\s*)([^\r\n]+)");
    text = re
        .replace_all(&text, |caps: &Captures<'_>| {
            let prefix = &caps[1];
            let body = &caps[2];
            let redacted = redact_cookie_header_values(body, &mut redacted_count);
            format!("{prefix}{redacted}")
        })
        .into_owned();

    // 5. High-precision known token/key formats.
    static JWT_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &JWT_RE,
        r"\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b",
    );
    text = replace_counted(&text, re, &mut redacted_count, |_| {
        Some("[REDACTED:JWT]".to_string())
    })
    .into_owned();

    static PROVIDER_KEY_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &PROVIDER_KEY_RE,
        r"\b(?:sk-(?:proj-|ant-|or-v1-|svcacct-)?[A-Za-z0-9_-]{20,}|sk_(?:live|test)_[A-Za-z0-9]{16,}|rk_(?:live|test)_[A-Za-z0-9]{16,}|whsec_[A-Za-z0-9]{16,}|gsk_[A-Za-z0-9]{20,}|xai-[A-Za-z0-9]{20,})\b",
    );
    text = replace_counted(&text, re, &mut redacted_count, |_| {
        Some("[REDACTED:API_KEY]".to_string())
    })
    .into_owned();

    static PLATFORM_TOKEN_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &PLATFORM_TOKEN_RE,
        r"\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|gl(?:pat|dt|rt|oas)-[A-Za-z0-9_-]{20,}|xox[baprs]-[A-Za-z0-9-]{10,}|npm_[A-Za-z0-9]{20,}|pypi-[A-Za-z0-9_-]{20,}|hf_[A-Za-z0-9]{20,}|do[por]_v1_[a-f0-9]{32,}|hvs\.[A-Za-z0-9_-]{20,}|SG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}|sbp_[a-f0-9]{32,}|ya29\.[0-9A-Za-z_-]{20,}|AIza[0-9A-Za-z_-]{35}|\d{8,10}:[A-Za-z0-9_-]{35})\b",
    );
    text = replace_counted(&text, re, &mut redacted_count, |_| {
        Some("[REDACTED:TOKEN]".to_string())
    })
    .into_owned();

    static AWS_KEY_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(&AWS_KEY_RE, r"\b(?:AKIA|ASIA|AROA|AIDA)[0-9A-Z]{16}\b");
    text = replace_counted(&text, re, &mut redacted_count, |_| {
        Some("[REDACTED:AWS_KEY]".to_string())
    })
    .into_owned();

    static HASH_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &HASH_RE,
        r#"\$(?:1|5|6|2[aby]|y|argon2(?:i|d|id))\$[^\s:"'`,;]{16,}"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |_| {
        Some("[REDACTED:PASSWORD_HASH]".to_string())
    })
    .into_owned();

    // 6. CLI flags & pipes carrying credentials.
    static LONG_FLAG_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &LONG_FLAG_RE,
        r#"(?i)(--(?:password|passwd|passphrase|secret|token|api-key|apikey|access-token|auth-token|refresh-token|client-secret|private-key|master-key|vault-token|bearer-token|db-pass|db-password|redis-pass|redis-password)(?:=|\s+))("(?:\\.|[^"\\])*"|'[^']*'|[^\s;|&]+)"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |caps| {
        let val = caps.get(2)?.as_str();
        let mut inner = 0usize;
        let masked = redact_kv_value(val, "[REDACTED:SECRET]", &mut inner)?;
        Some(format!("{}{masked}", &caps[1]))
    })
    .into_owned();

    static SSHPASS_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &SSHPASS_RE,
        r#"(\bsshpass\s+-p\s*)("(?:\\.|[^"\\])*"|'[^']*'|[^\s;|&]+)"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |caps| {
        let val = caps.get(2)?.as_str();
        if is_placeholder_or_safe_value(val) {
            return None;
        }
        Some(format!("{}[REDACTED:PASSWORD]", &caps[1]))
    })
    .into_owned();

    static CURL_USER_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &CURL_USER_RE,
        r#"(\bcurl\b[^\r\n;|&]*?(?:-u|--user)(?:=|\s+)(?:["'])?[^:\s"']+:)(?:([^"'\s;|&]+))"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |caps| {
        let pass = caps.get(2)?.as_str();
        if is_redacted_marker(pass) {
            return None;
        }
        Some(format!("{}[REDACTED:PASSWORD]", &caps[1]))
    })
    .into_owned();

    static MYSQL_PASS_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &MYSQL_PASS_RE,
        r#"(\b(?:mysql|mariadb|mysqldump)\b[^\r\n;|&]*?\s-p)("(?:\\.|[^"\\])*"|'[^']*'|[^\s;|&]+)"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |caps| {
        let val = caps.get(2)?.as_str();
        if is_placeholder_or_safe_value(val) {
            return None;
        }
        Some(format!("{}[REDACTED:PASSWORD]", &caps[1]))
    })
    .into_owned();

    static PIPE_PASS_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &PIPE_PASS_RE,
        r#"(\b(?:echo|printf)\s+(?:-[neE]+\s+)*)("(?:\\.|[^"\\])*"|'[^']*'|[^\s|]+)(\s*\|\s*(?:sudo\b[^\r\n|]*-S\b|chpasswd\b|passwd\b|docker\s+login\b[^\r\n|]*--password-stdin\b))"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |caps| {
        let val = caps.get(2)?.as_str();
        if is_redacted_marker(val.trim_matches(|c| c == '"' || c == '\'')) {
            return None;
        }
        Some(format!("{}[REDACTED:PASSWORD]{}", &caps[1], &caps[3]))
    })
    .into_owned();

    // 7. Key-value secret assignments: JSON, ENV/shell/Docker Env, YAML.
    static JSON_KV_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &JSON_KV_RE,
        r#"("([A-Za-z_][A-Za-z0-9_.-]{0,80})"\s*:\s*)("(?:\\.|[^"\\])*")"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |caps| {
        let key = caps.get(2)?.as_str();
        let val = caps.get(3)?.as_str();
        if !is_secret_key_name(key) {
            return None;
        }
        let mut inner = 0usize;
        let masked = redact_kv_value(val, "[REDACTED:SECRET]", &mut inner)?;
        Some(format!("{}{masked}", &caps[1]))
    })
    .into_owned();

    static ENV_KV_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &ENV_KV_RE,
        r#"((?:^|[\s"'`{\[,;])(?:export\s+)?)([A-Za-z_][A-Za-z0-9_.-]{0,80})(=)("(?:\\.|[^"\\])*"|'[^']*'|[^\s"'`,;&|)]+)"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |caps| {
        let key = caps.get(2)?.as_str();
        let val = caps.get(4)?.as_str();
        if !is_secret_key_name(key) {
            return None;
        }
        let mut inner = 0usize;
        let masked = redact_kv_value(val, "[REDACTED:SECRET]", &mut inner)?;
        Some(format!("{}{}{}{masked}", &caps[1], key, &caps[3]))
    })
    .into_owned();

    static YAML_KV_RE: OnceLock<Regex> = OnceLock::new();
    let re = compiled(
        &YAML_KV_RE,
        r#"(?m)^([ \t]*(?:-\s+)?([A-Za-z_][A-Za-z0-9_.-]{0,80})\s*:\s*)("(?:\\.|[^"\\])*"|'[^']*'|[^\r\n#]+)"#,
    );
    text = replace_counted(&text, re, &mut redacted_count, |caps| {
        let key = caps.get(2)?.as_str();
        let val = caps.get(3)?.as_str();
        if !is_secret_key_name(key) {
            return None;
        }
        if matches!(key.to_ascii_lowercase().as_str(), "cookie" | "set-cookie")
            && val.contains("[REDACTED:COOKIE]")
        {
            return None;
        }
        let trimmed = val.trim_end();
        let suffix = &val[trimmed.len()..];
        let mut inner = 0usize;
        let masked = redact_kv_value(trimmed, "[REDACTED:SECRET]", &mut inner)?;
        Some(format!("{}{masked}{suffix}", &caps[1]))
    })
    .into_owned();

    // 8. Optional strict privacy mode (emails and non-loopback IPv4 addresses).
    if options.strict_privacy {
        static EMAIL_RE: OnceLock<Regex> = OnceLock::new();
        let re = compiled(
            &EMAIL_RE,
            r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b",
        );
        text = replace_counted(&text, re, &mut redacted_count, |_| {
            Some("[REDACTED:EMAIL]".to_string())
        })
        .into_owned();

        static IPV4_RE: OnceLock<Regex> = OnceLock::new();
        let re = compiled(
            &IPV4_RE,
            r"\b(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)\b",
        );
        text = replace_counted(&text, re, &mut redacted_count, |caps| {
            let ip = caps.get(0)?.as_str();
            if matches!(ip, "0.0.0.0" | "127.0.0.1" | "255.255.255.255") {
                return None;
            }
            Some("[REDACTED:IP]".to_string())
        })
        .into_owned();
    }

    RedactionReport {
        text,
        redacted_count,
    }
}

/// Classifies a filesystem path for read-only inspection tools.
pub fn classify_path(path: &str) -> SensitivePathPolicy {
    let normalized = path.trim().replace('\\', "/").to_ascii_lowercase();
    let basename = normalized
        .rsplit('/')
        .next()
        .unwrap_or(normalized.as_str());

    if matches!(
        normalized.as_str(),
        "/etc/shadow" | "/etc/gshadow" | "/etc/master.passwd" | "/etc/security/opasswd"
    ) || normalized.ends_with("/etc/shadow")
        || normalized.ends_with("/etc/gshadow")
        || normalized.ends_with("/etc/master.passwd")
        || normalized.ends_with("/etc/security/opasswd")
    {
        return SensitivePathPolicy::Deny("System password databases cannot be read by Homai.");
    }

    if (normalized.contains("/.ssh/") || normalized.starts_with(".ssh/"))
        && !basename.ends_with(".pub")
    {
        let is_priv = basename.starts_with("id_")
            || basename == "identity"
            || basename.ends_with("_rsa")
            || basename.ends_with("_ed25519")
            || basename.ends_with("_ecdsa")
            || basename.ends_with("_dsa");
        if is_priv {
            return SensitivePathPolicy::Deny("SSH private keys cannot be read by Homai.");
        }
    }

    let key_exts = [
        ".key",
        ".p12",
        ".pfx",
        ".jks",
        ".keystore",
        ".kdbx",
        ".ppk",
    ];
    if key_exts.iter().any(|ext| basename.ends_with(ext)) {
        return SensitivePathPolicy::Deny(
            "Private key or keystore files cannot be read by Homai.",
        );
    }

    if basename.ends_with(".pem") {
        let sensitive_pem_name = basename.contains("privkey")
            || basename.contains("private")
            || basename.starts_with("id_");
        let sensitive_pem_dir = normalized.contains("/.ssh/")
            || normalized.contains("/ssl/")
            || normalized.contains("/certs/")
            || normalized.contains("/private/")
            || normalized.contains("/secrets/")
            || normalized.starts_with(".ssh/")
            || normalized.starts_with("ssl/")
            || normalized.starts_with("certs/")
            || normalized.starts_with("private/")
            || normalized.starts_with("secrets/");
        if sensitive_pem_name || sensitive_pem_dir {
            return SensitivePathPolicy::Deny(
                "Sensitive PEM key/certificate files cannot be read by Homai.",
            );
        }
    }

    let cloud_credential_suffixes = [
        "/.aws/credentials",
        "/.kube/config",
        "/.docker/config.json",
        "/.netrc",
        "/.pgpass",
        "/.my.cnf",
        "/.git-credentials",
        "/.npmrc",
        "/.pypirc",
        "/.gem/credentials",
        "/.cargo/credentials",
        "/.cargo/credentials.toml",
        "/.vault-token",
        "/.gnupg/secring.gpg",
        "/.config/gh/hosts.yml",
        "/.config/gcloud/credentials.db",
        "/.config/gcloud/access_tokens.db",
        "/.azure/accesstokens.json",
    ];
    if normalized.contains("/.gnupg/private-keys-v1.d")
        || normalized.starts_with(".gnupg/private-keys-v1.d")
        || cloud_credential_suffixes.iter().any(|suffix| {
            normalized.ends_with(suffix) || normalized == suffix.trim_start_matches('/')
        })
    {
        return SensitivePathPolicy::Deny(
            "Cloud or CLI credential files cannot be read by Homai.",
        );
    }

    let is_template = basename.contains("example")
        || basename.contains("sample")
        || basename.contains("template");
    if !is_template
        && basename.ends_with(".json")
        && ((basename.contains("service") && basename.contains("account"))
            || basename.contains("credentials"))
    {
        return SensitivePathPolicy::Deny(
            "Service account or credential JSON files cannot be read by Homai.",
        );
    }

    if (normalized.contains("termifai") || normalized.contains(".termifai"))
        && matches!(
            basename,
            "hosts.json"
                | "vault.json"
                | "ssh_keys.json"
                | "homai-api.json"
                | "bastion-providers.json"
        )
    {
        return SensitivePathPolicy::Deny(
            "Termifai vault and secret stores cannot be read by Homai.",
        );
    }

    let env_allowlist = [
        ".env.example",
        ".env.sample",
        ".env.template",
        ".env.dist",
        ".env.schema",
    ];
    if (basename == ".env" || basename.starts_with(".env.")) && !env_allowlist.contains(&basename) {
        return SensitivePathPolicy::MaskEnvValues;
    }

    SensitivePathPolicy::Allow
}

fn is_safe_env_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "NODE_ENV"
            | "APP_ENV"
            | "ENV"
            | "RAILS_ENV"
            | "FLASK_ENV"
            | "DJANGO_ENV"
            | "PORT"
            | "HOST"
            | "HOSTNAME"
            | "BIND_HOST"
            | "TZ"
            | "LANG"
            | "LC_ALL"
            | "LOG_LEVEL"
            | "DEBUG"
            | "VERBOSE"
            | "CI"
            | "MODE"
            | "STAGE"
            | "ENVIRONMENT"
            | "COMPOSE_PROJECT_NAME"
            | "DOCKER_BUILDKIT"
    ) {
        return true;
    }
    [
        "_PORT",
        "_HOST",
        "_ENV",
        "_MODE",
        "_DEBUG",
        "_LOG_LEVEL",
        "_TIMEOUT",
        "_WORKERS",
        "_REPLICAS",
        "_ENABLED",
        "_DISABLE",
        "_DISABLED",
        "_VERSION",
        "_TAG",
    ]
    .iter()
    .any(|suffix| upper.ends_with(suffix))
}

/// Masks non-allowlisted values in `.env`-style files while preserving line numbers,
/// diff markers, comments, and key names so structure stays inspectable safely.
pub fn mask_env_file_content(input: &str, options: RedactionOptions) -> RedactionReport {
    static LINE_RE: OnceLock<Regex> = OnceLock::new();
    let line_re = compiled(
        &LINE_RE,
        r"^((?:\s*\d+\s{2})?(?:[+-]|[ ])?[ \t]*(?:export[ \t]+)?)([A-Za-z_][A-Za-z0-9_.-]*)(=)(.*)$",
    );

    let mut masked_count = 0usize;
    let mut out = String::with_capacity(input.len());

    for segment in input.split_inclusive('\n') {
        let (line, newline) = match segment.strip_suffix('\n') {
            Some(stripped) => (stripped, "\n"),
            None => (segment, ""),
        };
        let (line, cr) = match line.strip_suffix('\r') {
            Some(stripped) => (stripped, "\r"),
            None => (line, ""),
        };

        if let Some(caps) = line_re.captures(line) {
            let prefix = &caps[1];
            let key = &caps[2];
            let eq = &caps[3];
            let raw_val = &caps[4];
            let trimmed_val = raw_val.trim();
            let unquoted = trimmed_val.trim_matches(|c| c == '"' || c == '\'');
            let safe = is_safe_env_key(key)
                && !unquoted.contains("://")
                && unquoted.len() <= 64
                && !is_secret_key_name(key);
            if safe || trimmed_val.is_empty() || is_redacted_marker(trimmed_val) {
                out.push_str(line);
            } else {
                masked_count += 1;
                out.push_str(prefix);
                out.push_str(key);
                out.push_str(eq);
                out.push_str("[REDACTED:ENV_VALUE]");
            }
        } else {
            out.push_str(line);
        }
        out.push_str(cr);
        out.push_str(newline);
    }

    let mut report = redact_text(&out, options, &[]);
    report.redacted_count += masked_count;
    report
}

/// Searches already-masked text with bounded regex compilation so callers cannot
/// probe unmasked `.env` values through a remote grep oracle.
pub fn search_masked_lines<'a>(
    masked_text: &'a str,
    pattern: &str,
    is_regex: bool,
    ignore_case: bool,
    max_matches: usize,
) -> Result<Vec<&'a str>, String> {
    let compiled = if is_regex {
        pattern.to_string()
    } else {
        regex::escape(pattern)
    };
    let re = regex::RegexBuilder::new(&compiled)
        .case_insensitive(ignore_case)
        .size_limit(1 << 20)
        .dfa_size_limit(1 << 20)
        .build()
        .map_err(|_| "Invalid search pattern".to_string())?;
    Ok(masked_text
        .lines()
        .filter(|line| re.is_match(line))
        .take(max_matches)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_all_major_secret_categories() {
        let pem_full = "key:\n-----BEGIN OPENSSH PRIVATE KEY-----\nabc\ndef\n-----END OPENSSH PRIVATE KEY-----\nafter";
        let r = redact_text(pem_full, RedactionOptions::default(), &[]);
        assert!(r.text.contains("[REDACTED:PRIVATE_KEY]"));
        assert!(!r.text.contains("abc"));
        assert!(r.text.contains("after"));
        assert_eq!(r.redacted_count, 1);

        let pem_trunc = "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA1234";
        let r = redact_text(pem_trunc, RedactionOptions::default(), &[]);
        assert_eq!(r.text, "[REDACTED:PRIVATE_KEY]");
        assert_eq!(r.redacted_count, 1);

        let samples = [
            ("postgres://admin:SuperSecret@db.local:5432/app", "SuperSecret", "[REDACTED:URI_PASSWORD]"),
            ("redis://:RedisPass99@cache:6379/0", "RedisPass99", "[REDACTED:URI_PASSWORD]"),
            ("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.abcdef123456.sig", "abcdef123456", "[REDACTED:AUTH_HEADER]"),
            ("X-Api-Key: custom-secret-key-999", "custom-secret-key-999", "[REDACTED:API_KEY]"),
            ("Set-Cookie: session=abc123; Path=/; HttpOnly; SameSite=Lax", "abc123", "[REDACTED:COOKIE]"),
            ("jwt=eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U", "dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U", "[REDACTED:JWT]"),
            ("sk-proj-abcdefghijklmnopqrstuvwxyz123456", "abcdefghijklmnopqrstuvwxyz123456", "[REDACTED:API_KEY]"),
            ("ghp_1234567890abcdefghijklmnopqrstuvwx", "1234567890abcdefghijklmnopqrstuvwx", "[REDACTED:TOKEN]"),
            ("AKIAIOSFODNN7EXAMPLE", "AKIAIOSFODNN7EXAMPLE", "[REDACTED:AWS_KEY]"),
            ("root:$6$rounds=5000$saltsalt$hashedpasswordvaluehere123456:19000:0:99999:7:::", "hashedpasswordvaluehere123456", "[REDACTED:PASSWORD_HASH]"),
            ("sshpass -p 'MySshPass!' ssh user@host", "MySshPass!", "[REDACTED:PASSWORD]"),
            ("curl -u alice:BobSecret https://api.example.com", "BobSecret", "[REDACTED:PASSWORD]"),
            ("mysql -u root -pDbSecret123 mydb", "DbSecret123", "[REDACTED:PASSWORD]"),
            ("echo 'SudoPass42' | sudo -S systemctl status nginx", "SudoPass42", "[REDACTED:PASSWORD]"),
            ("docker run --password=ContainerPass app", "ContainerPass", "[REDACTED:SECRET]"),
            ("export OPENAI_API_KEY=\"my-secret-value\"", "my-secret-value", "[REDACTED:SECRET]"),
            ("{\"clientSecret\": \"top-secret-val\"}", "top-secret-val", "[REDACTED:SECRET]"),
            ("db_password: yaml_secret_val\n", "yaml_secret_val", "[REDACTED:SECRET]"),
            ("[\"DB_PASSWORD=dockerenvsecret\", \"NODE_ENV=production\"]", "dockerenvsecret", "[REDACTED:SECRET]"),
            ("bot token 123456789:ABCDEFGHIJKLMNOPQRSTUVWXYZ123456789", "ABCDEFGHIJKLMNOPQRSTUVWXYZ123456789", "[REDACTED:TOKEN]"),
        ];

        for (input, secret, marker) in samples {
            let report = redact_text(input, RedactionOptions::default(), &[]);
            assert!(
                !report.text.contains(secret),
                "secret leaked in {input:?} -> {:?}",
                report.text
            );
            assert!(
                report.text.contains(marker),
                "expected {marker} in {input:?} -> {:?}",
                report.text
            );
            assert!(report.redacted_count >= 1, "expected count >= 1 for {input:?}");
        }

        // Cookie attributes preserved.
        let cookie = redact_text(
            "Set-Cookie: sid=xyz; Path=/; HttpOnly; Secure; SameSite=Strict",
            RedactionOptions::default(),
            &[],
        );
        assert!(cookie.text.contains("sid=[REDACTED:COOKIE]"));
        assert!(cookie.text.contains("Path=/"));
        assert!(cookie.text.contains("HttpOnly"));
        assert!(cookie.text.contains("SameSite=Strict"));

        // Session-known secret redaction.
        let session = redact_text(
            "typed MyVaultPass99 accidentally",
            RedactionOptions::default(),
            &["MyVaultPass99"],
        );
        assert_eq!(session.text, "typed [REDACTED:SESSION_SECRET] accidentally");
        assert_eq!(session.redacted_count, 1);
    }

    #[test]
    fn avoids_false_positives_on_devops_output() {
        let safe_lines = [
            "PWD=/opt/game",
            "OLDPWD=/root",
            "PasswordAuthentication yes",
            "docker run -p 5174:5174 oven/bun:latest",
            "ssh -p 2222 deploy@app",
            "bunx --bun vite --host 0.0.0.0 --port 5174",
            "752c4805f3b1 sikaap-admin-dev Exited (1) 6 minutes ago /opt/game",
            "bun install v1.4.2 (744846f84)",
            "compose=/opt/game/docker-compose.yml",
            "mysql -u root -p 3306",
            "NODE_ENV=production",
            "SSH_AUTH_SOCK=/tmp/ssh-123/agent.456",
            "max_tokens: 4096",
        ];
        for line in safe_lines {
            let report = redact_text(line, RedactionOptions::default(), &[]);
            assert_eq!(report.text, line, "unexpected redaction on {line:?}");
            assert_eq!(report.redacted_count, 0, "unexpected count on {line:?}");
        }
    }

    #[test]
    fn strict_privacy_redacts_emails_and_public_ips_only() {
        let input = "root@server admin@example.com 10.20.30.40 127.0.0.1 0.0.0.0 255.255.255.255 v1.4.2";
        let normal = redact_text(input, RedactionOptions { strict_privacy: false }, &[]);
        assert_eq!(normal.text, input);

        let strict = redact_text(input, RedactionOptions { strict_privacy: true }, &[]);
        assert!(strict.text.contains("root@server"));
        assert!(strict.text.contains("[REDACTED:EMAIL]"));
        assert!(!strict.text.contains("admin@example.com"));
        assert!(strict.text.contains("[REDACTED:IP]"));
        assert!(!strict.text.contains("10.20.30.40"));
        assert!(strict.text.contains("127.0.0.1"));
        assert!(strict.text.contains("0.0.0.0"));
        assert!(strict.text.contains("255.255.255.255"));
        assert!(strict.text.contains("v1.4.2"));
    }

    #[test]
    fn classifies_sensitive_paths_accurately() {
        for denied in [
            "/etc/shadow",
            "/etc/gshadow",
            "~/.ssh/id_rsa",
            "/root/.ssh/id_ed25519",
            "~/.aws/credentials",
            "/home/user/.kube/config",
            "/root/.docker/config.json",
            "/etc/ssl/private/site.key",
            "/etc/letsencrypt/live/app/privkey.pem",
            "/home/user/.termifai/hosts.json",
            "/opt/app/firebase-service-account.json",
        ] {
            assert!(
                matches!(classify_path(denied), SensitivePathPolicy::Deny(_)),
                "expected Deny for {denied}"
            );
        }

        for masked in [".env", "/opt/game/.env.production", "/srv/app/.env.local"] {
            assert_eq!(
                classify_path(masked),
                SensitivePathPolicy::MaskEnvValues,
                "expected MaskEnvValues for {masked}"
            );
        }

        for allowed in [
            "/root/.ssh/authorized_keys",
            "/root/.ssh/id_ed25519.pub",
            "/etc/ssh/sshd_config",
            "/opt/game/docker-compose.yml",
            "/opt/game/.env.example",
            "/opt/game/.env.sample",
        ] {
            assert_eq!(
                classify_path(allowed),
                SensitivePathPolicy::Allow,
                "expected Allow for {allowed}"
            );
        }
    }

    #[test]
    fn masks_env_file_values_while_preserving_structure_and_line_numbers() {
        let content = "     1  # App config\n     2  NODE_ENV=development\n     3  PORT=5174\n     4  CUSTOM_MERCHANT_CODE=xyz987\n     5  DATABASE_URL=postgres://user:pass@db:5432/app\n";
        let report = mask_env_file_content(content, RedactionOptions::default());
        assert!(report.text.contains("     1  # App config"));
        assert!(report.text.contains("     2  NODE_ENV=development"));
        assert!(report.text.contains("     3  PORT=5174"));
        assert!(report
            .text
            .contains("     4  CUSTOM_MERCHANT_CODE=[REDACTED:ENV_VALUE]"));
        assert!(!report.text.contains("xyz987"));
        assert!(report
            .text
            .contains("     5  DATABASE_URL=[REDACTED:ENV_VALUE]"));
        assert!(!report.text.contains("postgres://user:pass"));
        assert!(report.redacted_count >= 2);
    }

    #[test]
    fn redact_text_is_idempotent() {
        let input = "OPENAI_API_KEY=sk-proj-abcdefghijklmnopqrstuvwxyz123456\npostgres://u:secret@db/app\nemail=admin@example.com ip=8.8.8.8\nSet-Cookie: sid=abc; Path=/";
        let options = RedactionOptions {
            strict_privacy: true,
        };
        let first = redact_text(input, options, &["secret"]);
        let second = redact_text(&first.text, options, &["secret"]);
        assert_eq!(first.text, second.text);
        assert_eq!(second.redacted_count, 0);
    }
}
