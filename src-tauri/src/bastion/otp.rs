use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use termifai_core::bastion::{BastionError, InteractiveChallenge, InteractiveChallengeHandler};

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtpChallengeEvent {
    pub challenge_id: String,
    pub provider_kind: termifai_core::model::bastion::BastionProviderKind,
    pub provider_name: String,
    pub title: String,
    pub prompt: String,
    pub hint: Option<String>,
    pub echo: bool,
    pub kind: termifai_core::bastion::InteractiveChallengeKind,
    pub session_id: Option<String>,
}

impl From<InteractiveChallenge> for OtpChallengeEvent {
    fn from(c: InteractiveChallenge) -> Self {
        Self {
            challenge_id: c.challenge_id,
            provider_kind: c.provider_kind,
            provider_name: c.provider_name,
            title: c.title,
            prompt: c.prompt,
            hint: c.hint,
            echo: c.echo,
            kind: c.kind,
            session_id: c.session_id,
        }
    }
}

struct PendingChallenge {
    token: u64,
    session_id: Option<String>,
    tx: mpsc::Sender<Result<String, String>>,
}

pub struct OtpBroker {
    pending: Mutex<HashMap<String, PendingChallenge>>,
    next_token: AtomicU64,
}

impl Default for OtpBroker {
    fn default() -> Self {
        Self::new()
    }
}

impl OtpBroker {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            next_token: AtomicU64::new(0),
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn register_waiter(
        &self,
        challenge_id: &str,
    ) -> mpsc::Receiver<Result<String, String>> {
        self.register_waiter_for_session(challenge_id, None)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn register_waiter_for_session(
        &self,
        challenge_id: &str,
        session_id: Option<&str>,
    ) -> mpsc::Receiver<Result<String, String>> {
        self.register_waiter_tokenized(challenge_id, session_id).1
    }

    pub(crate) fn register_waiter_tokenized(
        &self,
        challenge_id: &str,
        session_id: Option<&str>,
    ) -> (u64, mpsc::Receiver<Result<String, String>>) {
        let token = self.next_token.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = mpsc::channel();
        self.pending
            .lock()
            .expect("otp broker mutex poisoned")
            .insert(
                challenge_id.to_string(),
                PendingChallenge {
                    token,
                    session_id: session_id.map(str::to_string),
                    tx,
                },
            );
        (token, rx)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn await_waiter(
        &self,
        challenge_id: &str,
        rx: mpsc::Receiver<Result<String, String>>,
        timeout: Duration,
    ) -> Result<String, BastionError> {
        let result = match rx.recv_timeout(timeout) {
            Ok(Ok(code)) => Ok(code),
            Ok(Err(_)) => Err(BastionError::OtpCancelled),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                Err(BastionError::Auth("OTP verification timed out".into()))
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(BastionError::OtpCancelled),
        };
        if let Ok(mut map) = self.pending.lock() {
            map.remove(challenge_id);
        }
        result
    }

    pub(crate) fn await_waiter_tokenized(
        &self,
        challenge_id: &str,
        token: u64,
        rx: mpsc::Receiver<Result<String, String>>,
        timeout: Duration,
    ) -> Result<String, BastionError> {
        let result = match rx.recv_timeout(timeout) {
            Ok(Ok(code)) => Ok(code),
            Ok(Err(_)) => Err(BastionError::OtpCancelled),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                Err(BastionError::Auth("OTP verification timed out".into()))
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(BastionError::OtpCancelled),
        };
        if let Ok(mut map) = self.pending.lock() {
            if map.get(challenge_id).is_some_and(|e| e.token == token) {
                map.remove(challenge_id);
            }
        }
        result
    }

    pub fn request_challenge(
        &self,
        app: &AppHandle,
        challenge: InteractiveChallenge,
        timeout: Duration,
    ) -> Result<String, BastionError> {
        let challenge_id = challenge.challenge_id.clone();
        let (token, rx) =
            self.register_waiter_tokenized(&challenge_id, challenge.session_id.as_deref());
        let event: OtpChallengeEvent = challenge.into();
        if let Err(e) = app.emit("bastion:otp-challenge", event) {
            if let Ok(mut map) = self.pending.lock() {
                if map.get(&challenge_id).is_some_and(|e| e.token == token) {
                    map.remove(&challenge_id);
                }
            }
            return Err(BastionError::Auth(format!(
                "Failed to display OTP prompt: {e}"
            )));
        }
        let result = self.await_waiter_tokenized(&challenge_id, token, rx, timeout);
        let replaced_by_newer = self
            .pending
            .lock()
            .ok()
            .is_some_and(|map| map.get(&challenge_id).is_some_and(|e| e.token != token));
        if !replaced_by_newer {
            let _ = app.emit("bastion:otp-resolved", &challenge_id);
        }
        result
    }

    pub fn submit_response(
        &self,
        challenge_id: &str,
        code: Option<String>,
        cancelled: bool,
    ) -> Result<(), String> {
        if cancelled {
            let entry = self
                .pending
                .lock()
                .map_err(|_| "OTP broker lock failed".to_string())?
                .remove(challenge_id)
                .ok_or_else(|| "OTP challenge expired or not found".to_string())?;
            let _ = entry.tx.send(Err("cancelled".to_string()));
            return Ok(());
        }

        let trimmed = code.unwrap_or_default().trim().to_string();
        if trimmed.is_empty() {
            return Err("Verification code cannot be empty".to_string());
        }

        let entry = self
            .pending
            .lock()
            .map_err(|_| "OTP broker lock failed".to_string())?
            .remove(challenge_id)
            .ok_or_else(|| "OTP challenge expired or not found".to_string())?;
        let _ = entry.tx.send(Ok(trimmed));
        Ok(())
    }

    pub(crate) fn cancel_challenge_inner(&self, challenge_id: &str) -> bool {
        if let Ok(mut map) = self.pending.lock() {
            if let Some(entry) = map.remove(challenge_id) {
                let _ = entry.tx.send(Err("cancelled".to_string()));
                return true;
            }
        }
        false
    }

    pub fn cancel_challenge(&self, app: &AppHandle, challenge_id: &str) {
        if self.cancel_challenge_inner(challenge_id) {
            let _ = app.emit("bastion:otp-resolved", challenge_id);
        }
    }

    pub(crate) fn cancel_for_session_inner(&self, session_id: &str) -> Vec<String> {
        let mut cancelled_ids = Vec::new();
        if let Ok(mut map) = self.pending.lock() {
            let ids: Vec<String> = map
                .iter()
                .filter_map(|(id, entry)| {
                    if entry.session_id.as_deref() == Some(session_id) {
                        Some(id.clone())
                    } else {
                        None
                    }
                })
                .collect();
            for id in ids {
                if let Some(entry) = map.remove(&id) {
                    let _ = entry.tx.send(Err("cancelled".to_string()));
                    cancelled_ids.push(id);
                }
            }
        }
        cancelled_ids
    }

    pub fn cancel_for_session(&self, app: &AppHandle, session_id: &str) {
        for cid in self.cancel_for_session_inner(session_id) {
            let _ = app.emit("bastion:otp-resolved", &cid);
        }
    }

    pub fn cancel_all(&self) {
        if let Ok(mut map) = self.pending.lock() {
            for (_, entry) in map.drain() {
                let _ = entry.tx.send(Err("cancelled".to_string()));
            }
        }
    }
}

pub struct TauriChallengeHandler {
    pub app: AppHandle,
    pub broker: Arc<OtpBroker>,
}

impl InteractiveChallengeHandler for TauriChallengeHandler {
    fn prompt(&self, challenge: &InteractiveChallenge) -> Result<String, BastionError> {
        self.broker
            .request_challenge(&self.app, challenge.clone(), Duration::from_secs(120))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broker_submit_delivers_trimmed_code() {
        let broker = Arc::new(OtpBroker::new());
        let rx = broker.register_waiter("c-1");

        let b = Arc::clone(&broker);
        let handle = std::thread::spawn(move || {
            b.submit_response("c-1", Some(" 123456 ".into()), false)
                .unwrap();
        });

        let code = broker
            .await_waiter("c-1", rx, Duration::from_secs(2))
            .unwrap();
        assert_eq!(code, "123456");
        handle.join().unwrap();
    }

    #[test]
    fn broker_empty_code_errors_without_dropping_waiter() {
        let broker = OtpBroker::new();
        let rx = broker.register_waiter("c-2");
        let err = broker
            .submit_response("c-2", Some("   ".into()), false)
            .unwrap_err();
        assert!(err.contains("cannot be empty"));
        // Waiter must still be alive to receive valid code or cancel.
        broker
            .submit_response("c-2", Some("654321".into()), false)
            .unwrap();
        let code = broker
            .await_waiter("c-2", rx, Duration::from_secs(1))
            .unwrap();
        assert_eq!(code, "654321");
    }

    #[test]
    fn broker_cancel_returns_otp_cancelled() {
        let broker = OtpBroker::new();
        let rx = broker.register_waiter("c-3");
        broker.submit_response("c-3", None, true).unwrap();
        let err = broker
            .await_waiter("c-3", rx, Duration::from_secs(1))
            .unwrap_err();
        assert_eq!(err, BastionError::OtpCancelled);
    }

    #[test]
    fn broker_timeout_cleans_up_pending_entry() {
        let broker = OtpBroker::new();
        let rx = broker.register_waiter("c-timeout");
        let err = broker
            .await_waiter("c-timeout", rx, Duration::from_millis(20))
            .unwrap_err();
        assert!(matches!(err, BastionError::Auth(_)));
        assert!(broker
            .submit_response("c-timeout", Some("111111".into()), false)
            .is_err());
    }

    #[test]
    fn broker_cancel_all_unblocks_waiters() {
        let broker = OtpBroker::new();
        let rx1 = broker.register_waiter("c-a");
        let rx2 = broker.register_waiter("c-b");
        broker.cancel_all();
        assert_eq!(
            broker
                .await_waiter("c-a", rx1, Duration::from_secs(1))
                .unwrap_err(),
            BastionError::OtpCancelled
        );
        assert_eq!(
            broker
                .await_waiter("c-b", rx2, Duration::from_secs(1))
                .unwrap_err(),
            BastionError::OtpCancelled
        );
    }

    #[test]
    fn broker_cancel_challenge_unblocks_only_target_waiter() {
        let broker = OtpBroker::new();
        let rx_target = broker.register_waiter("c-target");
        let rx_other = broker.register_waiter("c-other");

        assert!(broker.cancel_challenge_inner("c-target"));
        assert!(!broker.cancel_challenge_inner("c-target"));
        assert_eq!(
            broker
                .await_waiter("c-target", rx_target, Duration::from_secs(1))
                .unwrap_err(),
            BastionError::OtpCancelled
        );

        broker
            .submit_response("c-other", Some("998877".into()), false)
            .unwrap();
        assert_eq!(
            broker
                .await_waiter("c-other", rx_other, Duration::from_secs(1))
                .unwrap(),
            "998877"
        );
    }

    #[test]
    fn broker_cancel_for_session_unblocks_matching_session_waiters_only() {
        let broker = OtpBroker::new();
        let rx_s1_a = broker.register_waiter_for_session("c-s1-a", Some("sess-1"));
        let rx_s1_b = broker.register_waiter_for_session("c-s1-b", Some("sess-1"));
        let rx_s2 = broker.register_waiter_for_session("c-s2", Some("sess-2"));

        let mut cancelled = broker.cancel_for_session_inner("sess-1");
        cancelled.sort();
        assert_eq!(cancelled, vec!["c-s1-a".to_string(), "c-s1-b".to_string()]);
        assert_eq!(
            broker
                .await_waiter("c-s1-a", rx_s1_a, Duration::from_secs(1))
                .unwrap_err(),
            BastionError::OtpCancelled
        );
        assert_eq!(
            broker
                .await_waiter("c-s1-b", rx_s1_b, Duration::from_secs(1))
                .unwrap_err(),
            BastionError::OtpCancelled
        );

        broker
            .submit_response("c-s2", Some("112233".into()), false)
            .unwrap();
        assert_eq!(
            broker
                .await_waiter("c-s2", rx_s2, Duration::from_secs(1))
                .unwrap(),
            "112233"
        );
    }

    #[test]
    fn broker_replacing_same_id_does_not_drop_new_waiter_on_old_cleanup() {
        let broker = OtpBroker::new();
        let (tok1, rx1) = broker.register_waiter_tokenized("same-id", Some("sftp-1"));
        let (tok2, rx2) = broker.register_waiter_tokenized("same-id", Some("sftp-1"));
        assert_ne!(tok1, tok2);

        // First waiter was displaced (sender dropped), so its cleanup sees token != tok2
        // and must leave the second waiter registered in pending.
        let err1 = broker
            .await_waiter_tokenized("same-id", tok1, rx1, Duration::from_secs(1))
            .unwrap_err();
        assert_eq!(err1, BastionError::OtpCancelled);

        broker
            .submit_response("same-id", Some("778899".into()), false)
            .unwrap();
        let code2 = broker
            .await_waiter_tokenized("same-id", tok2, rx2, Duration::from_secs(1))
            .unwrap();
        assert_eq!(code2, "778899");
    }
}
