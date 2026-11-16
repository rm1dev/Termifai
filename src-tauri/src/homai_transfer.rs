//! PTY flow control: never send another encoded line before the child read it.
use std::future::Future;
use termifai_core::{
    homai_output::{CommandOutput, OutputCapture},
    homai_shell::TerminalTransfer,
};
use tokio::sync::broadcast::{self, error::RecvError};

type Output = broadcast::Receiver<Option<String>>;

async fn next(output: &mut Output) -> Result<String, String> {
    match output.recv().await {
        Ok(Some(text)) => Ok(text),
        Ok(None) | Err(RecvError::Closed) => {
            Err("Terminal disconnected before command completed".into())
        }
        Err(RecvError::Lagged(_)) => {
            Err("Terminal output was lost; command result is incomplete".into())
        }
    }
}

async fn marker(output: &mut Output, marker: &str) -> Result<(), String> {
    let mut pending = String::new();
    loop {
        pending.push_str(&next(output).await?);
        if pending.contains(marker) {
            return Ok(());
        }
        // Only an ASCII framing suffix is needed; transport echo is not output.
        if pending.len() > marker.len() * 2 {
            let mut start = pending.len() - marker.len();
            while !pending.is_char_boundary(start) {
                start += 1;
            }
            pending.drain(..start);
        }
    }
}

pub async fn run<W, F>(
    transfer: TerminalTransfer,
    token: &str,
    output: Output,
    write: W,
) -> Result<CommandOutput, String>
where
    W: FnMut(String) -> F,
    F: Future<Output = Result<(), String>>,
{
    run_with_limit(transfer, token, output, write, 65_536).await
}

pub async fn run_with_limit<W, F>(
    transfer: TerminalTransfer,
    token: &str,
    mut output: Output,
    mut write: W,
    limit: usize,
) -> Result<CommandOutput, String>
where
    W: FnMut(String) -> F,
    F: Future<Output = Result<(), String>>,
{
    let finish = match transfer {
        TerminalTransfer::Single(payload) => payload,
        TerminalTransfer::Staged {
            start,
            ready,
            chunks,
            acknowledgement,
            finish,
        } => {
            tokio::try_join!(write(start), marker(&mut output, &ready))?;
            for chunk in chunks {
                tokio::try_join!(write(chunk), marker(&mut output, &acknowledgement))?;
            }
            finish
        }
    };
    let reading = async {
        let mut capture = OutputCapture::new(token, limit)?;
        loop {
            if let Some(result) = capture.feed(&next(&mut output).await?) {
                return Ok(result);
            }
        }
    };
    let (_, result) = tokio::try_join!(write(finish), reading)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[tokio::test]
    async fn real_pty_human_handoff_waits_for_input_without_returning_it() {
        use portable_pty::{native_pty_system, CommandBuilder, PtySize};
        use std::{
            io::{Read, Write},
            sync::{Arc, Mutex},
        };
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 24,
                cols: 120,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let mut command = CommandBuilder::new("sh");
        command.arg("/dev/stdin");
        command.env("ENV", "/dev/null");
        let mut child = pair.slave.spawn_command(command).unwrap();
        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer = Arc::new(Mutex::new(pair.master.take_writer().unwrap()));
        let human_writer = writer.clone();
        let token = "abcdef1234567890abcdef1234567890";
        let (sender, receiver) = broadcast::channel(64);
        let thread = std::thread::spawn(move || {
            let mut bytes = [0; 4096];
            let mut pending = String::new();
            let mut entered = false;
            while let Ok(count) = reader.read(&mut bytes) {
                if count == 0 {
                    break;
                }
                let text = String::from_utf8_lossy(&bytes[..count]).to_string();
                pending.push_str(&text);
                let _ = sender.send(Some(text));
                if !entered
                    && pending.contains(&format!("\x1eHOMAI_{token}_START\x1f"))
                    && pending.contains("Password: ")
                {
                    human_writer
                        .lock()
                        .unwrap()
                        .write_all(b"synthetic-human-secret\n")
                        .unwrap();
                    entered = true;
                }
                if pending.len() > 8192 {
                    let end = pending.split_off(pending.len() - 1024);
                    pending = end;
                }
            }
        });
        let script="stty -echo; printf '%s%s' Password ': '; IFS= read -r value; stty echo; [ ${#value} -eq 22 ]";
        let payload = termifai_core::homai_shell::TerminalShell::Posix
            .payload(token, script)
            .unwrap();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            run_with_limit(
                TerminalTransfer::Single(payload),
                token,
                receiver,
                move |payload| {
                    let writer = writer.clone();
                    async move {
                        tokio::task::spawn_blocking(move || {
                            writer
                                .lock()
                                .unwrap()
                                .write_all(payload.as_bytes())
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    }
                },
                0,
            ),
        )
        .await;
        child.kill().unwrap();
        drop(pair);
        thread.join().unwrap();
        let result = result
            .expect("Human handoff must complete after synthetic input")
            .unwrap();
        assert_eq!(result.exit_code, 0);
        assert!(result.output.is_empty());
    }

    #[tokio::test]
    async fn human_output_is_discarded_but_exit_and_completion_are_observed() {
        let token = "1234567890abcdef1234567890abcdef";
        let (sender, receiver) = broadcast::channel(8);
        let result = run_with_limit(TerminalTransfer::Single("fixed credential command".into()), token, receiver, |payload| {
            let sender = sender.clone();
            async move {
                assert_eq!(payload, "fixed credential command");
                sender.send(Some(format!("\x1eHOMAI_{token}_START\x1fPassword: NEVER_SEND_THIS_TO_MODEL\n\x1eHOMAI_{token}_END:1\x1f"))).unwrap();
                Ok(())
            }
        }, 0).await.unwrap();
        assert_eq!(result.output, "");
        assert_eq!(result.exit_code, 1);
    }
}
