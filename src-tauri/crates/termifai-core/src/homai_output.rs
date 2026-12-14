//! Bounded output framing for Homai terminal actions. Markers provide framing,
//! not authentication: terminal output remains untrusted model context.
#[derive(Debug, PartialEq, Eq)]
pub struct CommandOutput {
    pub output: String,
    pub exit_code: i32,
    pub truncated: bool,
}

pub struct OutputCapture {
    start: String,
    end: String,
    pending: String,
    output: String,
    limit: usize,
    started: bool,
    finished: bool,
    truncated: bool,
}

impl OutputCapture {
    pub fn new(token: &str, limit: usize) -> Result<Self, String> {
        if token.len() < 16 || !token.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Err(
                "Output token must contain at least 16 ASCII alphanumeric characters".into(),
            );
        }
        Ok(Self {
            start: format!("\x1eHOMAI_{token}_START\x1f"),
            end: format!("\x1eHOMAI_{token}_END:"),
            pending: String::new(),
            output: String::new(),
            limit,
            started: false,
            finished: false,
            truncated: false,
        })
    }

    fn append(&mut self, text: &str) {
        let remaining = self.limit.saturating_sub(self.output.len());
        let mut count = remaining.min(text.len());
        while !text.is_char_boundary(count) {
            count -= 1;
        }
        self.output.push_str(&text[..count]);
        self.truncated |= count < text.len();
    }

    /// Handles markers split at arbitrary decoded UTF-8 chunk boundaries.
    pub fn feed(&mut self, text: &str) -> Option<CommandOutput> {
        if self.finished {
            return None;
        }
        self.pending.push_str(text);
        if !self.started {
            if let Some(index) = self.pending.find(&self.start) {
                self.pending.drain(..index + self.start.len());
                self.started = true;
            } else {
                self.retain_tail(self.start.len());
                return None;
            }
        }
        if let Some(index) = self.pending.find(&self.end) {
            let status_start = index + self.end.len();
            if let Some(status_end) = self.pending[status_start..].find('\x1f') {
                let status_text = &self.pending[status_start..status_start + status_end];
                if let Ok(exit_code) = status_text.parse::<i32>() {
                    let output = self.pending[..index].to_string();
                    self.append(&output);
                    self.finished = true;
                    self.pending.clear();
                    return Some(CommandOutput {
                        output: std::mem::take(&mut self.output),
                        exit_code,
                        truncated: self.truncated,
                    });
                }
            }
            // A valid shell exit code needs at most 11 bytes. Malformed markers
            // are ordinary output and must not grow the pending buffer forever.
            if self.pending.len() <= status_start + 12 {
                return None;
            }
        }
        let keep = self.end.len() + 12;
        if self.pending.len() > keep {
            let mut split = self.pending.len() - keep;
            while !self.pending.is_char_boundary(split) {
                split -= 1;
            }
            let prefix = self.pending[..split].to_string();
            self.append(&prefix);
            self.pending.drain(..split);
        }
        None
    }

    fn retain_tail(&mut self, limit: usize) {
        if self.pending.len() > limit {
            let mut start = self.pending.len() - limit;
            while !self.pending.is_char_boundary(start) {
                start += 1;
            }
            self.pending.drain(..start);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TOKEN: &str = "1234567890abcdef";
    #[test]
    fn markers_can_be_split_at_every_character() {
        let text = format!(
            "ignored\x1eHOMAI_{TOKEN}_START\x1fسلام\r\nLinux\x1eHOMAI_{TOKEN}_END:0\x1fignored"
        );
        let mut capture = OutputCapture::new(TOKEN, 1024).unwrap();
        let mut result = None;
        for character in text.chars() {
            if let Some(output) = capture.feed(&character.to_string()) {
                result = Some(output);
            }
        }
        assert_eq!(
            result.unwrap(),
            CommandOutput {
                output: "سلام\r\nLinux".into(),
                exit_code: 0,
                truncated: false
            }
        );
    }
    #[test]
    fn bounded_output_preserves_unicode_and_exit_status() {
        let mut capture = OutputCapture::new(TOKEN, 3).unwrap();
        let result = capture
            .feed(&format!(
                "\x1eHOMAI_{TOKEN}_START\x1fسلام\x1eHOMAI_{TOKEN}_END:127\x1f"
            ))
            .unwrap();
        assert_eq!(result.output, "س");
        assert_eq!(result.exit_code, 127);
        assert!(result.truncated);
        assert!(capture.feed("late").is_none());
    }
    #[test]
    fn preamble_is_not_included() {
        let mut capture = OutputCapture::new(TOKEN, 20).unwrap();
        for _ in 0..100 {
            assert!(capture.feed("irrelevant prompt output").is_none());
        }
        let result = capture
            .feed(&format!(
                "\x1eHOMAI_{TOKEN}_START\x1fok\x1eHOMAI_{TOKEN}_END:1\x1f"
            ))
            .unwrap();
        assert_eq!(result.output, "ok");
        assert_eq!(result.exit_code, 1);
    }
}

/// Build a POSIX-shell action without expanding the command in its parent.
/// The parent prints the exit marker even if the child command exits nonzero.
pub fn shell_payload(token: &str, command: &str) -> Result<String, String> {
    OutputCapture::new(token, 0)?;
    if command.trim().is_empty() || command.len() > 32_768 || command.contains('\0') {
        return Err("Invalid terminal command".into());
    }
    let quoted = command.replace('\'', "'\\''");
    Ok(format!(" printf '\\036HOMAI_{token}_START\\037'; sh -c '{quoted}'; printf '\\036HOMAI_{token}_END:%s\\037' \"$?\"\r"))
}

#[cfg(all(test, unix))]
mod shell_tests {
    use super::*;
    use std::io::Write;
    use std::process::{Command, Stdio};

    fn execute(command: &str) -> CommandOutput {
        let token = "abcdef1234567890";
        let payload = shell_payload(token, command).unwrap().replace('\r', "\n");
        let mut child = Command::new("sh")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        OutputCapture::new(token, 65536)
            .unwrap()
            .feed(std::str::from_utf8(&output.stdout).unwrap())
            .unwrap()
    }

    #[test]
    fn real_shell_preserves_quotes_and_unicode() {
        let output = execute("printf '%s' \"سلام 'quoted' \\\"double\\\"\"");
        assert_eq!(output.output, "سلام 'quoted' \"double\"");
        assert_eq!(output.exit_code, 0);
    }

    #[test]
    fn child_exit_does_not_prevent_completion_marker() {
        let output = execute("printf before-exit; exit 23");
        assert_eq!(output.output, "before-exit");
        assert_eq!(output.exit_code, 23);
    }

    #[test]
    fn command_substitution_occurs_only_inside_child() {
        let output = execute("printf '%s' '$(printf should-stay-literal)' 'a;b'");
        assert_eq!(output.output, "$(printf should-stay-literal)a;b");
    }
}
