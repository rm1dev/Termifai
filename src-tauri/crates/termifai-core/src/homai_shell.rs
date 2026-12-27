//! Shell-specific Homai framing and exact file writes, independent of Tauri.
use base64::{engine::general_purpose::STANDARD, Engine};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalShell {
    Posix,
    Fish,
    PowerShell,
    Unsupported,
}

pub enum TerminalTransfer {
    Single(String),
    Staged {
        start: String,
        ready: String,
        chunks: Vec<String>,
        acknowledgement: String,
        finish: String,
    },
}

impl TerminalShell {
    pub fn transfer(self, token: &str, command: &str) -> Result<TerminalTransfer, String> {
        self.description()?;
        crate::homai_output::OutputCapture::new(token, 0)?;
        if command.trim().is_empty() || command.len() > 32_768 || command.contains('\0') {
            return Err("Invalid terminal command".into());
        }
        if self == Self::PowerShell {
            return self.payload(token, command).map(TerminalTransfer::Single);
        }
        let script = format!("printf '\\036HOMAI_{token}_READY\\037'; c=; complete=; while IFS= read -r l; do case \"$l\" in {token}:DONE) complete=1; break;; {token}:*) c=$c${{l#{token}:}};; *) exit 1;; esac; printf '\\036HOMAI_{token}_ACK\\037'; done; [ \"$complete\" = 1 ] || exit 1; s=$(printf '%b' \"$c\"; printf .); printf '\\036HOMAI_{token}_START\\037'; sh -c \"${{s%.}}\"; printf '\\036HOMAI_{token}_END:%s\\037' \"$?\"");
        let quoted = format!("sh -c '{}'", script.replace('\'', "'\\''"));
        let start = if self == Self::Fish {
            format!(
                " sh -c '{}'\r",
                quoted.replace('\\', "\\\\").replace('\'', "\\'")
            )
        } else {
            format!(" {quoted}\r")
        };
        if start.len() > 1000 {
            return Err("Terminal transfer framing exceeds the input limit".into());
        }
        let chunks = command
            .as_bytes()
            .chunks(64)
            .map(|bytes| {
                use std::fmt::Write;
                let mut line = format!("{token}:");
                for byte in bytes {
                    write!(&mut line, "\\0{byte:03o}").expect("String formatting");
                }
                line.push('\r');
                line
            })
            .collect();
        Ok(TerminalTransfer::Staged {
            start,
            ready: format!("\x1eHOMAI_{token}_READY\x1f"),
            chunks,
            acknowledgement: format!("\x1eHOMAI_{token}_ACK\x1f"),
            finish: format!("{token}:DONE\r"),
        })
    }
    pub fn from_executable(program: &str, remote: bool) -> Self {
        if remote {
            // Existing SSH startup/ready-marker contract targets a POSIX host.
            return Self::Posix;
        }
        match program
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "sh" | "bash" | "zsh" | "dash" | "ksh" | "ash" => Self::Posix,
            "fish" => Self::Fish,
            "pwsh" | "pwsh.exe" | "powershell" | "powershell.exe" => Self::PowerShell,
            _ => Self::Unsupported,
        }
    }

    pub fn description(self) -> Result<&'static str, String> {
        match self {
            Self::Posix | Self::Fish => Ok("noninteractive POSIX sh child shell"),
            Self::PowerShell => Ok("noninteractive PowerShell child process without profiles"),
            Self::Unsupported => Err("Homai actions do not yet support this terminal shell; use a POSIX shell or PowerShell".into()),
        }
    }

    pub fn payload(self, token: &str, command: &str) -> Result<String, String> {
        self.description()?;
        // Reuse validation; untrusted commands must never enter the outer shell.
        let posix = crate::homai_output::shell_payload(token, command)?;
        match self {
            Self::Posix => Ok(posix),
            Self::Fish => {
                // Fish has no `$?`; evaluate all framing/status syntax in sh.
                let script = posix
                    .trim_end_matches('\r')
                    .replace('\\', "\\\\")
                    .replace('\'', "\\'");
                Ok(format!(" sh -c '{script}'\r"))
            }
            Self::PowerShell => {
                let script = format!("$ErrorActionPreference='Stop'; $OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); $global:LASTEXITCODE=0;\n{command}\n$homai_ok=$?; if($homai_ok){{exit 0}}; if($LASTEXITCODE -ne 0){{exit $LASTEXITCODE}}; exit 1");
                let encoded = STANDARD.encode(script.as_bytes());
                if encoded.len() > 24_576 {
                    return Err("PowerShell action exceeds the encoded transport limit; split it into smaller actions".into());
                }
                // Launch the same PowerShell executable as the interactive parent.
                // Only the fixed decoder and ASCII base64 cross native argument
                // parsing; the proposed script cannot interpolate in the parent.
                Ok(format!(" [Console]::Write(('{{0}}HOMAI_{token}_START{{1}}' -f [char]30,[char]31)); $global:LASTEXITCODE=1; try {{ & ([Diagnostics.Process]::GetCurrentProcess().MainModule.FileName) -NoLogo -NoProfile -NonInteractive -Command \"&([ScriptBlock]::Create([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{encoded}'))))\" }} catch {{ [Console]::Error.WriteLine('Homai child process failed') }}; [Console]::Write(('{{0}}HOMAI_{token}_END:{{1}}{{2}}' -f [char]30,$LASTEXITCODE,[char]31))\r"))
            }
            Self::Unsupported => unreachable!(),
        }
    }

    pub fn file_write(self, path: &str, content: &str) -> Result<String, String> {
        self.description()?;
        if path.is_empty() || path.contains('\0') || content.contains('\0') {
            return Err("Invalid file path or content".into());
        }
        match self {
            Self::Posix | Self::Fish => {
                let quote = |value: &str| format!("'{}'", value.replace('\'', "'\\''"));
                Ok(format!("printf '%s' {} > {}", quote(content), quote(path)))
            }
            Self::PowerShell => {
                let decode = |value: &str| {
                    format!(
                        "[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{}'))",
                        STANDARD.encode(value)
                    )
                };
                Ok(format!("[IO.File]::WriteAllText($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath(({})), ({}), [Text.UTF8Encoding]::new($false))", decode(path), decode(content)))
            }
            Self::Unsupported => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn incomplete_transfer_never_executes_even_a_complete_received_command() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("homai-incomplete-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let file = root.join("must-not-exist");
        let command = TerminalShell::Posix
            .file_write(file.to_str().unwrap(), "partial must not execute")
            .unwrap();
        let token = "1234567890abcdef1234567890abcdef";
        let TerminalTransfer::Staged { start, chunks, .. } =
            TerminalShell::Posix.transfer(token, &command).unwrap()
        else {
            panic!("Staged POSIX transfer required")
        };
        let mut child = Command::new("sh")
            .args(["-c", start.trim_end_matches('\r')])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        for chunk in chunks {
            input
                .write_all(chunk.replace('\r', "\n").as_bytes())
                .unwrap();
        }
        drop(input);
        let output = child.wait_with_output().unwrap();
        let executed = file.exists();
        std::fs::remove_dir_all(root).unwrap();
        assert!(!output.status.success());
        assert!(!executed, "EOF before DONE must discard the entire script");
        assert!(!String::from_utf8_lossy(&output.stdout).contains("_START"));
        assert!(TerminalShell::Fish.transfer(token, "printf ready").is_ok());
    }

    #[test]
    fn shell_identity_comes_from_the_spawned_executable() {
        assert_eq!(
            TerminalShell::from_executable("/bin/zsh", false),
            TerminalShell::Posix
        );
        assert_eq!(
            TerminalShell::from_executable("/usr/bin/fish", false),
            TerminalShell::Fish
        );
        assert_eq!(
            TerminalShell::from_executable(
                "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\PowerShell.EXE",
                false
            ),
            TerminalShell::PowerShell
        );
        assert_eq!(
            TerminalShell::from_executable("ssh.exe", true),
            TerminalShell::Posix
        );
        assert_eq!(
            TerminalShell::from_executable("cmd.exe", false),
            TerminalShell::Unsupported
        );
    }

    #[test]
    fn unsupported_shells_and_invalid_commands_do_not_receive_payloads() {
        assert!(TerminalShell::Unsupported
            .payload("1234567890abcdef", "echo hi")
            .is_err());
        for shell in [
            TerminalShell::Posix,
            TerminalShell::Fish,
            TerminalShell::PowerShell,
        ] {
            assert!(shell.payload("bad", "echo hi").is_err());
            assert!(shell.payload("1234567890abcdef", "x\0y").is_err());
            assert!(shell.file_write("x\0y", "value").is_err());
        }
        assert!(TerminalShell::PowerShell
            .payload("1234567890abcdef", &"x".repeat(20_000))
            .unwrap_err()
            .contains("transport limit"));
    }
}

#[cfg(test)]
mod fish_tests {
    use super::*;
    use crate::homai_output::OutputCapture;

    #[test]
    #[ignore = "Requires official Fish and HOMAI_TEST_FISH; no model request"]
    fn real_fish_preserves_child_status_parent_and_exact_file_bytes() {
        let program =
            std::env::var_os("HOMAI_TEST_FISH").expect("Set HOMAI_TEST_FISH to a Fish executable");
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("homai-fish-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let filename = "همای 'literal' $value.txt";
        let content = "  همای '$HOME' `literal` $(touch UNEXPECTED) \\path\r\n\n";
        let first_token = "1234567890abcdef";
        let next_token = "abcdef1234567890";
        let first = TerminalShell::Fish
            .payload(first_token, "printf '%s' 'همای'; exit 9")
            .unwrap();
        let write = TerminalShell::Fish.file_write(filename, content).unwrap();
        let next = TerminalShell::Fish.payload(next_token, &write).unwrap();
        let script = format!(
            "{}\n{}\nprintf '%s' PARENT_ALIVE",
            first.trim_end_matches('\r'),
            next.trim_end_matches('\r')
        );
        let output = std::process::Command::new(program)
            .args(["--no-config", "-c", &script])
            .current_dir(&root)
            .output()
            .expect("Fish test process");
        let actual = std::fs::read(root.join(filename));
        let injected = root.join("UNEXPECTED").exists();
        std::fs::remove_dir_all(root).unwrap();
        assert!(
            output.status.success(),
            "Parent Fish must survive child exit"
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        let first_result = OutputCapture::new(first_token, 65536)
            .unwrap()
            .feed(&stdout)
            .unwrap_or_else(|| {
                panic!(
                    "First framed Fish result missing: stdout={stdout:?}, stderr={:?}",
                    String::from_utf8_lossy(&output.stderr)
                )
            });
        assert_eq!(first_result.exit_code, 9);
        assert_eq!(first_result.output, "همای");
        let next_result = OutputCapture::new(next_token, 65536)
            .unwrap()
            .feed(&stdout)
            .expect("Subsequent framed Fish result");
        assert_eq!(next_result.exit_code, 0);
        assert!(stdout.ends_with("PARENT_ALIVE"));
        assert_eq!(actual.unwrap(), content.as_bytes());
        assert!(!injected, "File content must remain literal");
    }
}

#[cfg(test)]
mod powershell_tests {
    use super::*;
    use crate::homai_output::{CommandOutput, OutputCapture};

    fn execute(command: &str, prefix: &str) -> CommandOutput {
        let program = std::env::var_os("HOMAI_TEST_PWSH")
            .expect("Set HOMAI_TEST_PWSH to a PowerShell executable");
        let token = "1234567890abcdef";
        let payload = TerminalShell::PowerShell.payload(token, command).unwrap();
        let script = format!("{prefix}\n{}", payload.trim_end_matches('\r'));
        let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let output = std::process::Command::new(program)
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-EncodedCommand",
                &STANDARD.encode(bytes),
            ])
            .output()
            .expect("PowerShell test process");
        assert!(
            output.status.success(),
            "Parent shell must survive the child action"
        );
        OutputCapture::new(token, 65536)
            .unwrap()
            .feed(&String::from_utf8(output.stdout).unwrap())
            .expect("Complete PowerShell output framing")
    }

    #[test]
    #[ignore = "Requires official PowerShell and HOMAI_TEST_PWSH; no model request"]
    fn unicode_quoting_and_explicit_child_exit_are_preserved() {
        let result = execute("Write-Output 'همای ''quoted'' $HOME `literal`'; exit 9", "");
        assert_eq!(result.exit_code, 9);
        assert_eq!(result.output.trim(), "همای 'quoted' $HOME `literal`");
        assert!(!result.truncated);
    }

    #[test]
    #[ignore = "Requires official PowerShell and HOMAI_TEST_PWSH; no model request"]
    fn native_exit_codes_and_errors_are_captured() {
        let command = if cfg!(windows) {
            "cmd.exe /d /c exit 7"
        } else {
            "/bin/sh -c 'exit 7'"
        };
        assert_eq!(execute(command, "").exit_code, 7);
        assert_eq!(execute("throw 'fixture failure'", "").exit_code, 1);
        assert_eq!(execute("Write-Output 'ready'", "").exit_code, 0);
    }

    #[test]
    #[ignore = "Requires official PowerShell and HOMAI_TEST_PWSH; no model request"]
    fn file_write_is_exact_and_inherits_the_parent_location() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("homai-ps-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let filename = "همای 'literal' $value.txt";
        let content = "  همای '$HOME' `literal` \\path\r\n\n";
        let command = TerminalShell::PowerShell
            .file_write(filename, content)
            .unwrap();
        let prefix = format!(
            "Set-Location -LiteralPath '{}'",
            root.to_string_lossy().replace('\'', "''")
        );
        let result = execute(&command, &prefix);
        let actual = std::fs::read(root.join(filename));
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(result.exit_code, 0);
        assert_eq!(actual.unwrap(), content.as_bytes());
    }
}
