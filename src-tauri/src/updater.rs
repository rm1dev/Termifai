use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;

use crate::AppState;

const GITHUB_RELEASES_API: &str = "https://api.github.com/repos/rm1dev/termifai/releases/latest";
pub const GITHUB_RELEASES_LATEST_URL: &str = "https://github.com/rm1dev/termifai/releases/latest";
const GITHUB_REPO_PREFIX: &str = "https://github.com/rm1dev/termifai/";
const RELAUNCH_SHOW_MARKER: &str = "updater_relaunch_show";

const INITIAL_CHECK_DELAY: Duration = Duration::from_secs(8);
const CHECK_INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(100);
const FALLBACK_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterSettings {
    #[serde(default = "default_true")]
    pub auto_check: bool,
    #[serde(default = "default_true")]
    pub auto_download: bool,
    #[serde(default)]
    pub skipped_version: Option<String>,
}

fn default_true() -> bool {
    true
}

impl Default for UpdaterSettings {
    fn default() -> Self {
        Self {
            auto_check: true,
            auto_download: true,
            skipped_version: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Ready,
    Installing,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
    pub release_url: String,
    pub can_auto_update: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterStatusSnapshot {
    pub phase: UpdatePhase,
    pub current_version: String,
    pub update: Option<UpdateInfo>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub last_checked_at: Option<String>,
    pub error: Option<String>,
    pub interactive: bool,
    pub skipped: bool,
}

impl Default for UpdaterStatusSnapshot {
    fn default() -> Self {
        Self {
            phase: UpdatePhase::Idle,
            current_version: current_version().to_string(),
            update: None,
            downloaded_bytes: 0,
            total_bytes: None,
            last_checked_at: None,
            error: None,
            interactive: false,
            skipped: false,
        }
    }
}

struct PendingUpdate {
    update: tauri_plugin_updater::Update,
    bytes: Option<Vec<u8>>,
    info: UpdateInfo,
}

pub struct UpdaterManager {
    status: Mutex<UpdaterStatusSnapshot>,
    op_lock: tokio::sync::Mutex<()>,
    pending: tokio::sync::Mutex<Option<PendingUpdate>>,
}

impl Default for UpdaterManager {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdaterManager {
    pub fn new() -> Self {
        Self {
            status: Mutex::new(UpdaterStatusSnapshot::default()),
            op_lock: tokio::sync::Mutex::new(()),
            pending: tokio::sync::Mutex::new(None),
        }
    }

    pub fn snapshot(&self) -> UpdaterStatusSnapshot {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    fn set_and_emit(&self, app: &AppHandle, snapshot: UpdaterStatusSnapshot) {
        {
            let mut guard = self.status.lock().unwrap_or_else(|e| e.into_inner());
            *guard = snapshot.clone();
        }
        let _ = app.emit("updater:status", snapshot);
    }
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    body: Option<String>,
    published_at: Option<String>,
    html_url: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn now_iso() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}

fn normalize_version(raw: &str) -> &str {
    raw.trim().trim_start_matches(['v', 'V'])
}

fn is_newer_version(current: &str, candidate: &str) -> bool {
    let Ok(curr) = semver::Version::parse(normalize_version(current)) else {
        return false;
    };
    let Ok(cand) = semver::Version::parse(normalize_version(candidate)) else {
        return false;
    };
    cand > curr
}

fn is_version_skipped(settings: &UpdaterSettings, version: &str) -> bool {
    settings
        .skipped_version
        .as_deref()
        .is_some_and(|skipped| normalize_version(skipped) == normalize_version(version))
}

fn validate_release_url(url: Option<&str>) -> String {
    if let Some(raw) = url {
        let trimmed = raw.trim();
        if trimmed.starts_with(GITHUB_REPO_PREFIX)
            && !trimmed
                .chars()
                .any(|c| c.is_ascii_control() || c.is_whitespace())
        {
            return trimmed.to_string();
        }
    }
    GITHUB_RELEASES_LATEST_URL.to_string()
}

fn release_tag_url(version: &str) -> String {
    let candidate = format!("{GITHUB_REPO_PREFIX}releases/tag/{}", version.trim());
    validate_release_url(Some(&candidate))
}

fn format_install_error(err: &str) -> String {
    if cfg!(target_os = "macos") {
        format!(
            "Failed to install update: {err}. Check write permissions for Termifai.app (or download from GitHub)."
        )
    } else if cfg!(target_os = "linux") {
        format!(
            "Failed to install update: {err}. Make sure administrator authentication succeeded, or download the package from GitHub."
        )
    } else {
        format!(
            "Failed to install update: {err}. You can retry or download the installer from GitHub."
        )
    }
}

fn relaunch_show_marker_path(app_data_dir: &Path) -> std::path::PathBuf {
    app_data_dir.join(RELAUNCH_SHOW_MARKER)
}

fn write_relaunch_show_marker(app: &AppHandle) {
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(relaunch_show_marker_path(&dir), b"1");
    }
}

fn remove_relaunch_show_marker(app: &AppHandle) {
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = std::fs::remove_file(relaunch_show_marker_path(&dir));
    }
}

pub fn consume_relaunch_show_marker(app_data_dir: &Path) -> bool {
    let path = relaunch_show_marker_path(app_data_dir);
    if path.exists() {
        let _ = std::fs::remove_file(&path);
        true
    } else {
        false
    }
}

pub fn load_settings(app: &AppHandle) -> UpdaterSettings {
    app.state::<AppState>()
        .updater_settings_store
        .load()
        .unwrap_or_default()
}

fn save_settings(app: &AppHandle, settings: &UpdaterSettings) -> Result<UpdaterSettings, String> {
    app.state::<AppState>()
        .updater_settings_store
        .update(|current| {
            *current = settings.clone();
        })
        .map_err(|e| e.to_string())
}

fn sync_skipped_flag(app: &AppHandle, settings: &UpdaterSettings) {
    let manager = Arc::clone(&app.state::<AppState>().updater);
    let mut snapshot = manager.snapshot();
    let skipped = snapshot
        .update
        .as_ref()
        .is_some_and(|info| is_version_skipped(settings, &info.version));
    if snapshot.skipped != skipped {
        snapshot.skipped = skipped;
        manager.set_and_emit(app, snapshot);
    }
}

fn build_update_info_from_updater(update: &tauri_plugin_updater::Update) -> UpdateInfo {
    let version = normalize_version(&update.version).to_string();
    let pub_date = update.date.and_then(|d| {
        d.format(&time::format_description::well_known::Rfc3339)
            .ok()
    });
    let notes = update
        .body
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    UpdateInfo {
        release_url: release_tag_url(&update.version),
        version,
        current_version: current_version().to_string(),
        notes,
        pub_date,
        can_auto_update: true,
    }
}

async fn check_github_releases_fallback() -> Result<Option<UpdateInfo>, String> {
    let client = reqwest::Client::builder()
        .timeout(FALLBACK_TIMEOUT)
        .user_agent(format!("Termifai/{}", current_version()))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let response = client
        .get(GITHUB_RELEASES_API)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Network error while checking releases: {e}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "GitHub release check returned HTTP {}",
            response.status()
        ));
    }

    let release: GitHubRelease = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse GitHub release metadata: {e}"))?;

    if release.draft || release.prerelease {
        return Ok(None);
    }

    let curr = current_version();
    if !is_newer_version(curr, &release.tag_name) {
        return Ok(None);
    }

    let notes = release
        .body
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    Ok(Some(UpdateInfo {
        version: normalize_version(&release.tag_name).to_string(),
        current_version: curr.to_string(),
        notes,
        pub_date: release.published_at,
        release_url: validate_release_url(release.html_url.as_deref()),
        can_auto_update: false,
    }))
}

async fn download_pending_locked(app: &AppHandle) -> Result<UpdaterStatusSnapshot, String> {
    let state = app.state::<AppState>();
    let manager = Arc::clone(&state.updater);

    let (update, info) = {
        let guard = manager.pending.lock().await;
        let Some(pending) = guard.as_ref() else {
            return Err("No auto-updatable release is currently available.".to_string());
        };
        if pending.bytes.is_some() {
            let settings = load_settings(app);
            let mut snapshot = manager.snapshot();
            snapshot.phase = UpdatePhase::Ready;
            snapshot.update = Some(pending.info.clone());
            snapshot.skipped = is_version_skipped(&settings, &pending.info.version);
            snapshot.error = None;
            manager.set_and_emit(app, snapshot.clone());
            return Ok(snapshot);
        }
        (pending.update.clone(), pending.info.clone())
    };

    let settings = load_settings(app);
    let skipped = is_version_skipped(&settings, &info.version);
    let prev = manager.snapshot();
    manager.set_and_emit(
        app,
        UpdaterStatusSnapshot {
            phase: UpdatePhase::Downloading,
            current_version: current_version().to_string(),
            update: Some(info.clone()),
            downloaded_bytes: 0,
            total_bytes: None,
            last_checked_at: prev.last_checked_at.clone(),
            error: None,
            interactive: prev.interactive,
            skipped,
        },
    );

    let downloaded = Arc::new(AtomicU64::new(0));
    let last_emit = Arc::new(Mutex::new(Instant::now()));

    let app_chunk = app.clone();
    let manager_chunk = Arc::clone(&manager);
    let info_chunk = info.clone();
    let downloaded_chunk = Arc::clone(&downloaded);
    let last_emit_chunk = Arc::clone(&last_emit);
    let last_checked_chunk = prev.last_checked_at.clone();
    let interactive_chunk = prev.interactive;

    let app_finish = app.clone();
    let manager_finish = Arc::clone(&manager);
    let info_finish = info.clone();
    let downloaded_finish = Arc::clone(&downloaded);
    let last_checked_finish = prev.last_checked_at.clone();
    let interactive_finish = prev.interactive;

    let result = update
        .download(
            move |chunk_length, content_length| {
                // chunk_length is incremental, not cumulative.
                let total_so_far = downloaded_chunk
                    .fetch_add(chunk_length as u64, Ordering::Relaxed)
                    + chunk_length as u64;
                let should_emit = {
                    let mut guard = last_emit_chunk.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.elapsed() >= PROGRESS_EMIT_INTERVAL {
                        *guard = Instant::now();
                        true
                    } else {
                        false
                    }
                };
                if should_emit {
                    manager_chunk.set_and_emit(
                        &app_chunk,
                        UpdaterStatusSnapshot {
                            phase: UpdatePhase::Downloading,
                            current_version: current_version().to_string(),
                            update: Some(info_chunk.clone()),
                            downloaded_bytes: total_so_far,
                            total_bytes: content_length,
                            last_checked_at: last_checked_chunk.clone(),
                            error: None,
                            interactive: interactive_chunk,
                            skipped,
                        },
                    );
                }
            },
            move || {
                let total = downloaded_finish.load(Ordering::Relaxed);
                manager_finish.set_and_emit(
                    &app_finish,
                    UpdaterStatusSnapshot {
                        phase: UpdatePhase::Downloading,
                        current_version: current_version().to_string(),
                        update: Some(info_finish),
                        downloaded_bytes: total,
                        total_bytes: if total > 0 { Some(total) } else { None },
                        last_checked_at: last_checked_finish,
                        error: None,
                        interactive: interactive_finish,
                        skipped,
                    },
                );
            },
        )
        .await;

    match result {
        Ok(bytes) => {
            let size = bytes.len() as u64;
            {
                let mut guard = manager.pending.lock().await;
                if let Some(pending) = guard.as_mut() {
                    pending.bytes = Some(bytes);
                }
            }
            let current_settings = load_settings(app);
            let ready = UpdaterStatusSnapshot {
                phase: UpdatePhase::Ready,
                current_version: current_version().to_string(),
                update: Some(info.clone()),
                downloaded_bytes: size,
                total_bytes: Some(size),
                last_checked_at: prev.last_checked_at,
                error: None,
                interactive: prev.interactive,
                skipped: is_version_skipped(&current_settings, &info.version),
            };
            manager.set_and_emit(app, ready.clone());
            Ok(ready)
        }
        Err(err) => {
            let message = format!("Failed to download update: {err}");
            let current_settings = load_settings(app);
            manager.set_and_emit(
                app,
                UpdaterStatusSnapshot {
                    phase: UpdatePhase::Error,
                    current_version: current_version().to_string(),
                    update: Some(info.clone()),
                    downloaded_bytes: 0,
                    total_bytes: None,
                    last_checked_at: prev.last_checked_at,
                    error: Some(message.clone()),
                    interactive: prev.interactive,
                    skipped: is_version_skipped(&current_settings, &info.version),
                },
            );
            Err(message)
        }
    }
}

pub async fn check_for_updates(app: AppHandle, interactive: bool) -> UpdaterStatusSnapshot {
    let manager = Arc::clone(&app.state::<AppState>().updater);

    let _op_guard = if interactive {
        manager.op_lock.lock().await
    } else {
        match manager.op_lock.try_lock() {
            Ok(guard) => guard,
            Err(_) => return manager.snapshot(),
        }
    };

    let previous = manager.snapshot();
    if matches!(
        previous.phase,
        UpdatePhase::Downloading | UpdatePhase::Installing
    ) {
        return previous;
    }
    if previous.phase == UpdatePhase::Ready {
        if interactive {
            let mut surfaced = previous.clone();
            surfaced.interactive = true;
            manager.set_and_emit(&app, surfaced.clone());
            return surfaced;
        }
        return previous;
    }

    manager.set_and_emit(
        &app,
        UpdaterStatusSnapshot {
            phase: UpdatePhase::Checking,
            current_version: current_version().to_string(),
            update: previous.update.clone(),
            downloaded_bytes: 0,
            total_bytes: None,
            last_checked_at: previous.last_checked_at.clone(),
            error: None,
            interactive,
            skipped: previous.skipped,
        },
    );

    let app_exit = app.clone();
    let updater_check = async {
        let updater = app
            .updater_builder()
            .on_before_exit(move || {
                crate::prepare_for_update_exit(&app_exit);
                app_exit.cleanup_before_exit();
            })
            .build()
            .map_err(|e| e.to_string())?;
        updater.check().await.map_err(|e| e.to_string())
    }
    .await;

    let checked_at = now_iso();
    let settings = load_settings(&app);

    match updater_check {
        Ok(Some(update)) => {
            let info = build_update_info_from_updater(&update);
            let skipped = is_version_skipped(&settings, &info.version);
            {
                let mut guard = manager.pending.lock().await;
                let keep_bytes = guard
                    .as_ref()
                    .filter(|p| p.info.version == info.version)
                    .and_then(|p| p.bytes.clone());
                *guard = Some(PendingUpdate {
                    update,
                    bytes: keep_bytes,
                    info: info.clone(),
                });
            }
            let available = UpdaterStatusSnapshot {
                phase: UpdatePhase::Available,
                current_version: current_version().to_string(),
                update: Some(info),
                downloaded_bytes: 0,
                total_bytes: None,
                last_checked_at: Some(checked_at),
                error: None,
                interactive,
                skipped,
            };
            manager.set_and_emit(&app, available.clone());

            if !skipped && settings.auto_download {
                match download_pending_locked(&app).await {
                    Ok(ready) => return ready,
                    Err(_) => return manager.snapshot(),
                }
            }
            available
        }
        Ok(None) => {
            *manager.pending.lock().await = None;
            let up_to_date = UpdaterStatusSnapshot {
                phase: UpdatePhase::UpToDate,
                current_version: current_version().to_string(),
                update: None,
                downloaded_bytes: 0,
                total_bytes: None,
                last_checked_at: Some(checked_at),
                error: None,
                interactive,
                skipped: false,
            };
            manager.set_and_emit(&app, up_to_date.clone());
            up_to_date
        }
        Err(updater_err) => {
            log::warn!("updater manifest check failed, falling back to GitHub API: {updater_err}");
            match check_github_releases_fallback().await {
                Ok(Some(info)) => {
                    *manager.pending.lock().await = None;
                    let skipped = is_version_skipped(&settings, &info.version);
                    let available = UpdaterStatusSnapshot {
                        phase: UpdatePhase::Available,
                        current_version: current_version().to_string(),
                        update: Some(info),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        last_checked_at: Some(checked_at),
                        error: None,
                        interactive,
                        skipped,
                    };
                    manager.set_and_emit(&app, available.clone());
                    available
                }
                Ok(None) => {
                    *manager.pending.lock().await = None;
                    let up_to_date = UpdaterStatusSnapshot {
                        phase: UpdatePhase::UpToDate,
                        current_version: current_version().to_string(),
                        update: None,
                        downloaded_bytes: 0,
                        total_bytes: None,
                        last_checked_at: Some(checked_at),
                        error: None,
                        interactive,
                        skipped: false,
                    };
                    manager.set_and_emit(&app, up_to_date.clone());
                    up_to_date
                }
                Err(fallback_err) => {
                    log::warn!("GitHub release fallback failed: {fallback_err}");
                    if interactive {
                        let snapshot = UpdaterStatusSnapshot {
                            phase: UpdatePhase::Error,
                            current_version: current_version().to_string(),
                            update: previous.update,
                            downloaded_bytes: 0,
                            total_bytes: None,
                            last_checked_at: Some(checked_at),
                            error: Some(format!("Could not check for updates: {fallback_err}")),
                            interactive: true,
                            skipped: previous.skipped,
                        };
                        manager.set_and_emit(&app, snapshot.clone());
                        snapshot
                    } else {
                        let restored = UpdaterStatusSnapshot {
                            phase: if matches!(previous.phase, UpdatePhase::Error) {
                                UpdatePhase::Idle
                            } else {
                                previous.phase
                            },
                            current_version: current_version().to_string(),
                            update: previous.update,
                            downloaded_bytes: previous.downloaded_bytes,
                            total_bytes: previous.total_bytes,
                            last_checked_at: previous.last_checked_at,
                            error: None,
                            interactive: false,
                            skipped: previous.skipped,
                        };
                        manager.set_and_emit(&app, restored.clone());
                        restored
                    }
                }
            }
        }
    }
}

pub async fn download_update(app: AppHandle) -> Result<UpdaterStatusSnapshot, String> {
    let manager = Arc::clone(&app.state::<AppState>().updater);
    let _op_guard = manager.op_lock.lock().await;
    download_pending_locked(&app).await
}

pub async fn install_and_restart(app: AppHandle) -> Result<(), String> {
    let manager = Arc::clone(&app.state::<AppState>().updater);
    let _op_guard = manager.op_lock.lock().await;

    let needs_download = {
        let guard = manager.pending.lock().await;
        match guard.as_ref() {
            Some(pending) => pending.bytes.is_none(),
            None => return Err("No update package is ready to install.".to_string()),
        }
    };

    if needs_download {
        download_pending_locked(&app).await?;
    }

    let (update, bytes, info) = {
        let mut guard = manager.pending.lock().await;
        let Some(pending) = guard.as_mut() else {
            return Err("No update package is ready to install.".to_string());
        };
        let Some(bytes) = pending.bytes.take() else {
            return Err("Update download did not complete.".to_string());
        };
        (pending.update.clone(), bytes, pending.info.clone())
    };

    let prev = manager.snapshot();
    manager.set_and_emit(
        &app,
        UpdaterStatusSnapshot {
            phase: UpdatePhase::Installing,
            current_version: current_version().to_string(),
            update: Some(info.clone()),
            downloaded_bytes: bytes.len() as u64,
            total_bytes: Some(bytes.len() as u64),
            last_checked_at: prev.last_checked_at.clone(),
            error: None,
            interactive: true,
            skipped: false,
        },
    );

    write_relaunch_show_marker(&app);

    let update_for_install = update.clone();
    let install_result =
        tokio::task::spawn_blocking(move || (update_for_install.install(&bytes), bytes))
            .await
            .map_err(|e| format!("Update installer task failed: {e}"));

    match install_result {
        Ok((Ok(()), _)) => {
            crate::prepare_for_update_exit(&app);
            app.request_restart();
            Ok(())
        }
        Ok((Err(err), bytes)) => {
            remove_relaunch_show_marker(&app);
            {
                let mut guard = manager.pending.lock().await;
                *guard = Some(PendingUpdate {
                    update,
                    bytes: Some(bytes),
                    info: info.clone(),
                });
            }
            let message = format_install_error(&err.to_string());
            manager.set_and_emit(
                &app,
                UpdaterStatusSnapshot {
                    phase: UpdatePhase::Error,
                    current_version: current_version().to_string(),
                    update: Some(info),
                    downloaded_bytes: prev.downloaded_bytes,
                    total_bytes: prev.total_bytes,
                    last_checked_at: prev.last_checked_at,
                    error: Some(message.clone()),
                    interactive: true,
                    skipped: false,
                },
            );
            Err(message)
        }
        Err(err) => {
            remove_relaunch_show_marker(&app);
            let message = format_install_error(&err);
            manager.set_and_emit(
                &app,
                UpdaterStatusSnapshot {
                    phase: UpdatePhase::Error,
                    current_version: current_version().to_string(),
                    update: Some(info),
                    downloaded_bytes: 0,
                    total_bytes: None,
                    last_checked_at: prev.last_checked_at,
                    error: Some(message.clone()),
                    interactive: true,
                    skipped: false,
                },
            );
            Err(message)
        }
    }
}

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(INITIAL_CHECK_DELAY).await;
        loop {
            if load_settings(&app).auto_check {
                let _ = check_for_updates(app.clone(), false).await;
            }
            tokio::time::sleep(CHECK_INTERVAL).await;
        }
    });
}

#[tauri::command]
pub fn updater_get_status(app: AppHandle) -> UpdaterStatusSnapshot {
    app.state::<AppState>().updater.snapshot()
}

#[tauri::command]
pub fn updater_get_settings(app: AppHandle) -> UpdaterSettings {
    load_settings(&app)
}

#[tauri::command]
pub fn updater_set_settings(
    app: AppHandle,
    settings: UpdaterSettings,
) -> Result<UpdaterSettings, String> {
    let saved = save_settings(&app, &settings)?;
    sync_skipped_flag(&app, &saved);
    Ok(saved)
}

#[tauri::command]
pub async fn updater_check(
    app: AppHandle,
    interactive: Option<bool>,
) -> Result<UpdaterStatusSnapshot, String> {
    Ok(check_for_updates(app, interactive.unwrap_or(true)).await)
}

#[tauri::command]
pub async fn updater_download(app: AppHandle) -> Result<UpdaterStatusSnapshot, String> {
    download_update(app).await
}

#[tauri::command]
pub async fn updater_install_and_restart(app: AppHandle) -> Result<(), String> {
    install_and_restart(app).await
}

#[tauri::command]
pub fn updater_skip_version(
    app: AppHandle,
    version: Option<String>,
) -> Result<UpdaterSettings, String> {
    let mut settings = load_settings(&app);
    settings.skipped_version = version
        .as_deref()
        .map(normalize_version)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let saved = save_settings(&app, &settings)?;
    sync_skipped_flag(&app, &saved);
    Ok(saved)
}

#[tauri::command]
pub fn updater_open_release_page(url: Option<String>) -> Result<(), String> {
    let safe_url = validate_release_url(url.as_deref());
    crate::open_external_url(&safe_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_prereleases() {
        assert!(is_newer_version("1.2.1", "v1.3.4"));
        assert!(is_newer_version("v1.2.1", "1.2.2"));
        assert!(!is_newer_version("1.2.1", "1.2.1"));
        assert!(!is_newer_version("1.2.1", "v1.2.0"));
        assert!(is_newer_version("1.3.0-beta.1", "1.3.0"));
        assert!(!is_newer_version("1.3.0", "1.3.0-beta.1"));
        assert!(!is_newer_version("1.2.1", "not-a-version"));
    }

    #[test]
    fn validate_release_url_allows_only_termifai_github() {
        assert_eq!(
            validate_release_url(Some(
                "https://github.com/rm1dev/termifai/releases/tag/1.3.4"
            )),
            "https://github.com/rm1dev/termifai/releases/tag/1.3.4"
        );
        assert_eq!(
            validate_release_url(Some("https://evil.example.com/payload")),
            GITHUB_RELEASES_LATEST_URL
        );
        assert_eq!(
            validate_release_url(Some("javascript:alert(1)")),
            GITHUB_RELEASES_LATEST_URL
        );
        assert_eq!(
            validate_release_url(Some(
                "https://github.com/rm1dev/termifai/releases/tag/1.3.4\nrm -rf /"
            )),
            GITHUB_RELEASES_LATEST_URL
        );
        assert_eq!(validate_release_url(None), GITHUB_RELEASES_LATEST_URL);
    }

    #[test]
    fn settings_default_and_camel_case_roundtrip() {
        let defaults = UpdaterSettings::default();
        assert!(defaults.auto_check);
        assert!(defaults.auto_download);
        assert_eq!(defaults.skipped_version, None);

        let json = serde_json::to_string(&UpdaterSettings {
            auto_check: false,
            auto_download: true,
            skipped_version: Some("1.4.0".to_string()),
        })
        .unwrap();
        assert!(json.contains("\"autoCheck\":false"));
        assert!(json.contains("\"autoDownload\":true"));
        assert!(json.contains("\"skippedVersion\":\"1.4.0\""));

        let parsed: UpdaterSettings = serde_json::from_str(&json).unwrap();
        assert!(!parsed.auto_check);
        assert!(parsed.auto_download);
        assert_eq!(parsed.skipped_version.as_deref(), Some("1.4.0"));
    }

    #[test]
    fn skipped_version_matches_with_or_without_prefix() {
        let settings = UpdaterSettings {
            auto_check: true,
            auto_download: true,
            skipped_version: Some("v1.3.4".to_string()),
        };
        assert!(is_version_skipped(&settings, "1.3.4"));
        assert!(is_version_skipped(&settings, "v1.3.4"));
        assert!(!is_version_skipped(&settings, "1.3.5"));
    }

    #[test]
    fn relaunch_marker_is_consumed_once() {
        let dir =
            std::env::temp_dir().join(format!("termifai-updater-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!consume_relaunch_show_marker(&dir));
        std::fs::write(relaunch_show_marker_path(&dir), b"1").unwrap();
        assert!(consume_relaunch_show_marker(&dir));
        assert!(!consume_relaunch_show_marker(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
