//! One-shot approvals addressed to the originating window and request.
use crate::AppState;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalPrompt {
    pub action_id: String,
    pub request_id: String,
    pub session_id: String,
    pub host_id: Option<String>,
    pub kind: String,
    pub command: Option<String>,
    pub path: Option<String>,
    pub content: Option<String>,
    pub explanation: Option<String>,
    pub risk: Option<String>,
}

struct PendingGuard {
    app: AppHandle,
    key: (String, String),
}
impl Drop for PendingGuard {
    fn drop(&mut self) {
        if let Ok(mut pending) = self.app.state::<AppState>().homai_approvals.lock() {
            pending.remove(&self.key);
        }
    }
}

pub async fn request(app: AppHandle, window: &str, prompt: ApprovalPrompt) -> Result<bool, String> {
    let target = app
        .get_webview_window(window)
        .ok_or("Originating window closed")?;
    let key = (window.to_string(), prompt.action_id.clone());
    let (sender, receiver) = tokio::sync::oneshot::channel();
    {
        let state = app.state::<AppState>();
        let mut pending = state.homai_approvals.lock().map_err(|e| e.to_string())?;
        if pending.contains_key(&key) {
            return Err("Approval already pending".into());
        }
        pending.insert(key.clone(), sender);
    }
    let _guard = PendingGuard { app, key };
    target
        .emit("homai:approval", prompt)
        .map_err(|e| e.to_string())?;
    tokio::time::timeout(std::time::Duration::from_secs(600), receiver)
        .await
        .map_err(|_| "Approval request expired".to_string())?
        .map_err(|_| "Approval request cancelled".to_string())
}

pub fn resolve(
    app: &AppHandle,
    window: &str,
    action_id: String,
    approved: bool,
) -> Result<(), String> {
    let sender = app
        .state::<AppState>()
        .homai_approvals
        .lock()
        .map_err(|e| e.to_string())?
        .remove(&(window.to_string(), action_id))
        .ok_or("Approval no longer pending")?;
    sender
        .send(approved)
        .map_err(|_| "Approval request cancelled".to_string())
}
