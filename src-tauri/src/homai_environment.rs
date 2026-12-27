//! Read Termifai's existing session/profile data, without PTY writes or remote I/O.
use crate::{pty_manager::SessionMetadata, AppState};
use tauri::{AppHandle, Manager};
use termifai_core::homai_environment::EnvironmentState;

pub async fn snapshot(
    app: AppHandle,
    session_id: Option<String>,
) -> Result<EnvironmentState, String> {
    tokio::task::spawn_blocking(move || {
        let Some(id) = session_id else {
            return Ok(EnvironmentState::supplied(None, None, None, None, None));
        };
        let state = app.state::<AppState>();
        let SessionMetadata {
            host_id,
            shell,
            initial_directory,
        } = state
            .pty_manager
            .lock()
            .map_err(|e| e.to_string())?
            .session_metadata(&id)?;
        // Only explicitly selected, non-secret fields enter the model context.
        let vault = if host_id.is_some() {
            state
                .hosts_store
                .load_with_migration(termifai_core::model::hosts::migrate_hosts_vault)
                .ok()
        } else {
            None
        };
        let host = vault.as_ref().and_then(|vault| {
            vault
                .hosts
                .iter()
                .find(|host| Some(&host.id) == host_id.as_ref())
        });
        Ok(EnvironmentState::supplied(
            Some(id),
            host_id.clone(),
            shell.description().ok(),
            initial_directory,
            host,
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}
