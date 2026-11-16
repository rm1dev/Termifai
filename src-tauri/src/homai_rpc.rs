//! Bounded JSON-line protocol transport. No request is approved implicitly.
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

pub struct RpcProcess {
    child: tokio::process::Child,
    input: tokio::process::ChildStdin,
    output: BufReader<tokio::process::ChildStdout>,
    received: usize,
}
impl RpcProcess {
    pub fn spawn(mut command: tokio::process::Command) -> Result<Self, String> {
        let mut child = command
            .kill_on_drop(true)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|_| "Cannot start CLI protocol; check the installation")?;
        let input = child.stdin.take().ok_or("CLI input unavailable")?;
        let output = BufReader::new(child.stdout.take().ok_or("CLI output unavailable")?);
        Ok(Self {
            child,
            input,
            output,
            received: 0,
        })
    }
    pub async fn send(&mut self, value: Value) -> Result<(), String> {
        self.input
            .write_all(format!("{value}\n").as_bytes())
            .await
            .map_err(|_| "Cannot write CLI protocol".to_string())
    }
    pub async fn next(&mut self) -> Result<Value, String> {
        let mut line = Vec::new();
        let count = (&mut self.output)
            .take(2 * 1024 * 1024)
            .read_until(b'\n', &mut line)
            .await
            .map_err(|_| "Cannot read CLI protocol")?;
        self.received += count;
        if count == 0 {
            return Err("CLI disconnected before completing the request".into());
        }
        if count >= 2 * 1024 * 1024 || self.received > 8 * 1024 * 1024 {
            return Err("CLI protocol output exceeds size limit".into());
        }
        serde_json::from_slice(&line).map_err(|_| "Invalid CLI protocol message".into())
    }
    pub async fn stop(&mut self) {
        let _ = self.child.kill().await;
    }
}

pub struct Workspace(pub std::path::PathBuf);
impl Workspace {
    pub async fn new() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!("termifai-homai-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir(&path)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Self(path))
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let path = self.0.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _ = std::fs::remove_dir_all(path);
        });
    }
}
