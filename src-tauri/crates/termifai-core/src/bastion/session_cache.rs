use crate::bastion::BastionError;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use zeroize::Zeroize;

const EXPIRY_SKEW: Duration = Duration::from_secs(30);

#[derive(Clone, PartialEq, Eq)]
pub enum CachedJumpServerAuth {
    BearerToken {
        keyword: String,
        token: String,
        cookies: Vec<String>,
    },
    CookieSession {
        cookies: Vec<String>,
    },
}

impl Zeroize for CachedJumpServerAuth {
    fn zeroize(&mut self) {
        match self {
            Self::BearerToken {
                keyword,
                token,
                cookies,
            } => {
                keyword.zeroize();
                token.zeroize();
                cookies.zeroize();
            }
            Self::CookieSession { cookies } => {
                cookies.zeroize();
            }
        }
    }
}

impl Drop for CachedJumpServerAuth {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl fmt::Debug for CachedJumpServerAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BearerToken {
                keyword,
                token,
                cookies,
            } => f
                .debug_struct("BearerToken")
                .field("keyword", keyword)
                .field(
                    "token",
                    &if token.is_empty() {
                        "<none>"
                    } else {
                        "<redacted>"
                    },
                )
                .field("cookie_count", &cookies.len())
                .finish(),
            Self::CookieSession { cookies } => f
                .debug_struct("CookieSession")
                .field("cookie_count", &cookies.len())
                .finish(),
        }
    }
}

struct CachedSessionEntry {
    config_fingerprint: String,
    auth: CachedJumpServerAuth,
    expires_at: Option<SystemTime>,
    generation: u64,
}

impl CachedSessionEntry {
    fn is_valid_for(&self, fingerprint: &str, now: SystemTime) -> bool {
        if self.config_fingerprint != fingerprint {
            return false;
        }
        match self.expires_at {
            Some(exp) => match now.checked_add(EXPIRY_SKEW) {
                Some(cutoff) => cutoff < exp,
                None => false,
            },
            None => true,
        }
    }
}

#[derive(Default)]
struct CacheInner {
    sessions: HashMap<String, CachedSessionEntry>,
    provider_locks: HashMap<String, Arc<Mutex<()>>>,
    last_cancel_at: HashMap<String, Instant>,
    account_aliases: HashMap<(String, String, String), String>,
    next_generation: u64,
}

#[derive(Default)]
pub struct BastionSessionCache {
    inner: Mutex<CacheInner>,
}

impl BastionSessionCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_or_authenticate<F>(
        &self,
        provider_id: &str,
        fingerprint: &str,
        authenticate: F,
    ) -> Result<(CachedJumpServerAuth, u64), BastionError>
    where
        F: FnOnce() -> Result<(CachedJumpServerAuth, Option<SystemTime>), BastionError>,
    {
        let call_started_at = Instant::now();

        let provider_lock = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let now = SystemTime::now();
            if let Some(entry) = inner.sessions.get(provider_id) {
                if entry.is_valid_for(fingerprint, now) {
                    return Ok((entry.auth.clone(), entry.generation));
                }
            }
            inner
                .provider_locks
                .entry(provider_id.to_string())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };

        let _auth_guard = provider_lock.lock().unwrap_or_else(|e| e.into_inner());

        {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let now = SystemTime::now();
            if let Some(entry) = inner.sessions.get(provider_id) {
                if entry.is_valid_for(fingerprint, now) {
                    return Ok((entry.auth.clone(), entry.generation));
                }
            }
            if let Some(&cancel_at) = inner.last_cancel_at.get(provider_id) {
                if cancel_at >= call_started_at {
                    return Err(BastionError::OtpCancelled);
                }
            }
        }

        match authenticate() {
            Ok((auth, expires_at)) => {
                let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                inner.next_generation = inner.next_generation.wrapping_add(1).max(1);
                let generation = inner.next_generation;
                inner.last_cancel_at.remove(provider_id);
                inner.sessions.insert(
                    provider_id.to_string(),
                    CachedSessionEntry {
                        config_fingerprint: fingerprint.to_string(),
                        auth: auth.clone(),
                        expires_at,
                        generation,
                    },
                );
                Ok((auth, generation))
            }
            Err(BastionError::OtpCancelled) => {
                let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                inner
                    .last_cancel_at
                    .insert(provider_id.to_string(), Instant::now());
                Err(BastionError::OtpCancelled)
            }
            Err(err) => Err(err),
        }
    }

    pub fn invalidate_if_generation(&self, provider_id: &str, generation: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner
            .sessions
            .get(provider_id)
            .is_some_and(|entry| entry.generation == generation)
        {
            inner.sessions.remove(provider_id);
        }
    }

    pub fn invalidate_provider(&self, provider_id: &str) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.sessions.remove(provider_id);
        inner.last_cancel_at.remove(provider_id);
        inner
            .account_aliases
            .retain(|(pid, _, _), _| pid != provider_id);
    }

    pub fn clear_all(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.sessions.clear();
        inner.last_cancel_at.clear();
        inner.account_aliases.clear();
    }

    pub fn get_account_alias(
        &self,
        provider_id: &str,
        asset_id: &str,
        account_name: &str,
    ) -> Option<String> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .account_aliases
            .get(&(
                provider_id.to_string(),
                asset_id.to_string(),
                account_name.to_string(),
            ))
            .cloned()
    }

    pub fn put_account_alias(
        &self,
        provider_id: &str,
        asset_id: &str,
        account_name: &str,
        alias: &str,
    ) {
        let trimmed = alias.trim();
        if trimmed.is_empty() {
            return;
        }
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.account_aliases.insert(
            (
                provider_id.to_string(),
                asset_id.to_string(),
                account_name.to_string(),
            ),
            trimmed.to_string(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    #[test]
    fn cached_auth_debug_redacts_secrets_and_zeroizes() {
        let mut auth = CachedJumpServerAuth::BearerToken {
            keyword: "Bearer".into(),
            token: "super-secret-bearer".into(),
            cookies: vec!["sessionid=secret-cookie".into()],
        };
        let dbg = format!("{auth:?}");
        assert!(!dbg.contains("super-secret-bearer"));
        assert!(!dbg.contains("secret-cookie"));
        assert!(dbg.contains("<redacted>"));
        assert!(dbg.contains("cookie_count: 1"));

        auth.zeroize();
        match &auth {
            CachedJumpServerAuth::BearerToken {
                keyword,
                token,
                cookies,
            } => {
                assert!(keyword.is_empty());
                assert!(token.is_empty());
                assert!(cookies.is_empty());
            }
            _ => panic!("unexpected variant"),
        }
    }

    #[test]
    fn single_flight_authenticates_only_once_across_concurrent_callers() {
        let cache = Arc::new(BastionSessionCache::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let mut handles = Vec::new();

        for _ in 0..4 {
            let cache = Arc::clone(&cache);
            let calls = Arc::clone(&calls);
            handles.push(thread::spawn(move || {
                cache.get_or_authenticate("prov-1", "fp-1", || {
                    calls.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(60));
                    Ok((
                        CachedJumpServerAuth::BearerToken {
                            keyword: "Bearer".into(),
                            token: "tok-1".into(),
                            cookies: vec![],
                        },
                        Some(SystemTime::now() + Duration::from_secs(600)),
                    ))
                })
            }));
        }

        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        for res in results {
            let (auth, gen) = res.unwrap();
            assert_eq!(gen, 1);
            assert!(matches!(
                auth,
                CachedJumpServerAuth::BearerToken { ref token, .. } if token == "tok-1"
            ));
        }
    }

    #[test]
    fn cancellation_suppresses_concurrent_waiters_only_not_future_calls() {
        let cache = Arc::new(BastionSessionCache::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let mut handles = Vec::new();

        for _ in 0..3 {
            let cache = Arc::clone(&cache);
            let calls = Arc::clone(&calls);
            handles.push(thread::spawn(move || {
                cache.get_or_authenticate("prov-cancel", "fp-1", || {
                    calls.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(60));
                    Err(BastionError::OtpCancelled)
                })
            }));
        }

        for h in handles {
            assert_eq!(h.join().unwrap().unwrap_err(), BastionError::OtpCancelled);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // A new call starting after cancellation must be allowed to prompt again.
        let (auth, gen) = cache
            .get_or_authenticate("prov-cancel", "fp-1", || {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok((
                    CachedJumpServerAuth::CookieSession {
                        cookies: vec!["sid=ok".into()],
                    },
                    None,
                ))
            })
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(gen, 1);
        assert!(matches!(auth, CachedJumpServerAuth::CookieSession { .. }));
    }

    #[test]
    fn invalidation_respects_generation_and_clears_aliases() {
        let cache = BastionSessionCache::new();
        let (_, g1) = cache
            .get_or_authenticate("prov-1", "fp-1", || {
                Ok((
                    CachedJumpServerAuth::BearerToken {
                        keyword: "Bearer".into(),
                        token: "tok-1".into(),
                        cookies: vec![],
                    },
                    None,
                ))
            })
            .unwrap();
        cache.put_account_alias("prov-1", "asset-1", "root", "alias-root");
        assert_eq!(
            cache
                .get_account_alias("prov-1", "asset-1", "root")
                .as_deref(),
            Some("alias-root")
        );

        // Wrong generation does not evict g1
        cache.invalidate_if_generation("prov-1", g1 + 99);
        let calls = AtomicUsize::new(0);
        let (_, g_same) = cache
            .get_or_authenticate("prov-1", "fp-1", || {
                calls.fetch_add(1, Ordering::SeqCst);
                panic!("should hit cache");
            })
            .unwrap();
        assert_eq!(g_same, g1);
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        // Matching generation evicts session
        cache.invalidate_if_generation("prov-1", g1);
        let (_, g2) = cache
            .get_or_authenticate("prov-1", "fp-1", || {
                Ok((
                    CachedJumpServerAuth::BearerToken {
                        keyword: "Bearer".into(),
                        token: "tok-2".into(),
                        cookies: vec![],
                    },
                    None,
                ))
            })
            .unwrap();
        assert!(g2 > g1);

        // invalidate_provider removes both session and aliases
        cache.invalidate_provider("prov-1");
        assert_eq!(cache.get_account_alias("prov-1", "asset-1", "root"), None);

        // Expired entry is refreshed automatically
        cache
            .get_or_authenticate("prov-exp", "fp-1", || {
                Ok((
                    CachedJumpServerAuth::BearerToken {
                        keyword: "Bearer".into(),
                        token: "old".into(),
                        cookies: vec![],
                    },
                    Some(SystemTime::now() + Duration::from_secs(10)), // within 30s skew
                ))
            })
            .unwrap();
        let (fresh, _) = cache
            .get_or_authenticate("prov-exp", "fp-1", || {
                Ok((
                    CachedJumpServerAuth::BearerToken {
                        keyword: "Bearer".into(),
                        token: "fresh".into(),
                        cookies: vec![],
                    },
                    Some(SystemTime::now() + Duration::from_secs(600)),
                ))
            })
            .unwrap();
        assert!(matches!(
            fresh,
            CachedJumpServerAuth::BearerToken { ref token, .. } if token == "fresh"
        ));

        cache.clear_all();
    }
}
