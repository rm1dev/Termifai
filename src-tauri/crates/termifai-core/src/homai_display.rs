//! Presentation-only filtering. Raw PTY bytes remain available to output capture.
//! Never changes shell echo settings and never filters ordinary terminal sessions.
pub struct ActionDisplay {
    token: String,
    start: String,
    end: String,
    pending: String,
    label: String,
    started: bool,
    finished: bool,
}
impl ActionDisplay {
    pub fn new(token: &str, command: &str) -> Result<Self, String> {
        super::homai_output::OutputCapture::new(token, 0)?;
        let label: String = command
            .chars()
            .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
            .take(1024)
            .collect();
        let suffix = if command.chars().count() > 1024 {
            "…"
        } else {
            ""
        };
        Ok(Self {
            token: token.to_string(),
            start: format!("\x1eHOMAI_{token}_START\x1f"),
            end: format!("\x1eHOMAI_{token}_END:"),
            pending: String::new(),
            label: format!("[Homai] {label}{suffix}\r\n"),
            started: false,
            finished: false,
        })
    }
    pub fn finished(&self) -> bool {
        self.finished
    }
    /// After cancellation, stop suppressing the preamble: user output must
    /// remain visible even if the shell never prints a completion marker.
    pub fn cancel(&mut self) {
        if !self.started && self.pending.contains(&self.token) {
            self.pending.clear();
        }
        self.started = true;
        self.label.clear();
    }
    fn visible_preamble(&self, text: &str) -> String {
        text.split_inclusive('\n')
            .filter(|line| !line.contains(&self.token))
            .collect()
    }
    pub fn feed(&mut self, text: &str) -> String {
        if self.finished {
            return text.into();
        }
        self.pending.push_str(text);
        let mut visible = String::new();
        if !self.started {
            if let Some(index) = self.pending.find(&self.start) {
                visible.push_str(&self.visible_preamble(&self.pending[..index]));
                self.pending.drain(..index + self.start.len());
                self.started = true;
                visible.push_str(&self.label);
                self.label.clear();
            } else {
                // Preserve complete unrelated log lines while suppressing the
                // echoed transport line, identified by this action's nonce.
                if let Some(end) = self.pending.rfind('\n') {
                    visible.push_str(&self.visible_preamble(&self.pending[..=end]));
                    self.pending.drain(..=end);
                }
                if self.pending.len() > 262_144 {
                    let keep = prefix_tail(&self.pending, &self.start);
                    let remove = self.pending.len() - keep;
                    visible.push_str(&self.visible_preamble(&self.pending[..remove]));
                    self.pending.drain(..remove);
                }
                return visible;
            }
        }
        loop {
            if let Some(index) = self.pending.find(&self.end) {
                visible.push_str(&self.pending[..index]);
                self.pending.drain(..index);
                let status = &self.pending[self.end.len()..];
                if let Some(end) = status.find('\x1f') {
                    if status[..end].parse::<i32>().is_ok() {
                        self.pending.drain(..self.end.len() + end + 1);
                        visible.push_str(&self.pending);
                        self.pending.clear();
                        self.finished = true;
                        return visible;
                    }
                } else if status.len() <= 12 {
                    return visible;
                }
                // Malformed frames are output, not an unbounded wait.
                let first = self.pending.remove(0);
                visible.push(first);
                continue;
            }
            let keep = prefix_tail(&self.pending, &self.end);
            let split = self.pending.len() - keep;
            visible.push_str(&self.pending[..split]);
            self.pending.drain(..split);
            return visible;
        }
    }
}
fn prefix_tail(text: &str, marker: &str) -> usize {
    (1..=text.len().min(marker.len()))
        .rev()
        .find(|length| {
            text.is_char_boundary(text.len() - length) && text.ends_with(&marker[..*length])
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    const TOKEN: &str = "1234567890abcdef";
    #[test]
    fn hides_echo_and_frames_but_preserves_output_and_following_prompt() {
        let raw = format!("background log\r\nwrapper HOMAI_{TOKEN}\r\n\x1eHOMAI_{TOKEN}_START\x1fسلام\r\n\x1b[32mOK\x1b[0m\x1eHOMAI_{TOKEN}_END:7\x1fuser$ ");
        let expected = "background log\r\n[Homai] printf result\r\nسلام\r\n\x1b[32mOK\x1b[0muser$ ";
        for split in raw
            .char_indices()
            .map(|(index, _)| index)
            .chain([raw.len()])
        {
            let mut display = ActionDisplay::new(TOKEN, "printf result").unwrap();
            assert_eq!(
                display.feed(&raw[..split]) + &display.feed(&raw[split..]),
                expected
            );
            assert!(display.finished());
        }
    }
    #[test]
    fn cancellation_without_start_does_not_hide_future_terminal_output() {
        let mut display = ActionDisplay::new(TOKEN, "sleep 30").unwrap();
        assert_eq!(display.feed("partial echo"), "");
        display.cancel();
        assert_eq!(display.feed("^C\r\nuser$ "), "partial echo^C\r\nuser$ ");
    }
    #[test]
    fn malformed_or_other_action_markers_are_not_discarded() {
        let mut display = ActionDisplay::new(TOKEN, "echo").unwrap();
        let output = format!("\x1eHOMAI_{TOKEN}_END:invalid\x1f\x1eHOMAI_other_END:0\x1f");
        assert_eq!(
            display.feed(&format!("\x1eHOMAI_{TOKEN}_START\x1f{output}")),
            format!("[Homai] echo\r\n{output}")
        );
    }
    #[test]
    fn output_streams_without_waiting_for_exit() {
        let mut display = ActionDisplay::new(TOKEN, "run").unwrap();
        assert_eq!(
            display.feed(&format!("\x1eHOMAI_{TOKEN}_START\x1fprogress")),
            "[Homai] run\r\nprogress"
        );
        assert!(!display.finished());
    }
}
