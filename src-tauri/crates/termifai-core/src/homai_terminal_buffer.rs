//! RAM-only live VT100 terminal buffer with scrollback archiving and redaction-before-search.
//! Terminal contents are never persisted to disk and are zeroized on eviction or drop.

use crate::homai_redact::{redact_text, RedactionOptions};
use regex::RegexBuilder;
use serde::Serialize;
use std::collections::VecDeque;
use zeroize::{Zeroize, Zeroizing};

pub const VT_SCROLLBACK_ROWS: usize = 512;
pub const MAX_ARCHIVE_LINES: usize = 20_000;
pub const MAX_ARCHIVE_BYTES: usize = 2 * 1024 * 1024;
pub const DEFAULT_SNAPSHOT_MAX_LINES: usize = 150;
pub const DEFAULT_SNAPSHOT_MAX_BYTES: usize = 16_384;
pub const TOOL_OUTPUT_MAX_BYTES: usize = 48_000;
const MAX_SESSION_SECRETS: usize = 16;
const MAX_SUBCHUNK_NEWLINES: usize = 256;
const MAX_SUBCHUNK_BYTES: usize = 4_096;
const MAX_PENDING_ESC_BYTES: usize = 16;
const OMITTED_STEP_MARKER: &str = "[Interactive credential step — output omitted for security]";

struct ArchivedRow {
    text: String,
    wrapped: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSnapshot {
    pub content: String,
    pub start_line: usize,
    pub end_line: usize,
    pub total_lines: usize,
    pub dropped_lines: usize,
    pub redacted_count: usize,
    pub truncated: bool,
    pub alternate_screen: bool,
    pub cols: u16,
    pub rows: u16,
    pub live_revision: u64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TerminalReadResult {
    pub content: String,
    pub start_line: usize,
    pub end_line: usize,
    pub total_lines: usize,
    pub dropped_lines: usize,
    pub redacted_count: usize,
    pub truncated: bool,
    pub alternate_screen: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSearchResult {
    pub output: String,
    pub match_count: usize,
    pub total_lines: usize,
    pub redacted_count: usize,
    pub truncated: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TerminalBufferStats {
    pub total_lines: usize,
    pub dropped_lines: usize,
    pub alternate_screen: bool,
    pub cols: u16,
    pub rows: u16,
    pub live_revision: u64,
}

pub struct TerminalBuffer {
    parser: vt100::Parser,
    archive: VecDeque<ArchivedRow>,
    archive_bytes: usize,
    dropped_lines: usize,
    has_vt_scrollback: bool,
    pending_esc: Vec<u8>,
    suppressed_depth: usize,
    session_secrets: Vec<Zeroizing<String>>,
    live_revision: u64,
}

impl Drop for TerminalBuffer {
    fn drop(&mut self) {
        self.clear_archive_internal();
        self.pending_esc.zeroize();
        self.parser = vt100::Parser::new(1, 1, 0);
    }
}

impl TerminalBuffer {
    pub fn new(rows: u16, cols: u16) -> Self {
        let rows = rows.max(1);
        let cols = cols.max(1);
        Self {
            parser: vt100::Parser::new(rows, cols, VT_SCROLLBACK_ROWS),
            archive: VecDeque::new(),
            archive_bytes: 0,
            dropped_lines: 0,
            has_vt_scrollback: false,
            pending_esc: Vec::new(),
            suppressed_depth: 0,
            session_secrets: Vec::new(),
            live_revision: 0,
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        self.parser.screen_mut().set_size(rows.max(1), cols.max(1));
        self.live_revision = self.live_revision.wrapping_add(1);
    }

    pub fn set_suppressed(&mut self, suppressed: bool) {
        if suppressed {
            self.suppressed_depth = self.suppressed_depth.saturating_add(1);
        } else if self.suppressed_depth > 0 {
            self.suppressed_depth -= 1;
            if self.suppressed_depth == 0 {
                self.push_archive_row(OMITTED_STEP_MARKER.to_string(), false);
                self.live_revision = self.live_revision.wrapping_add(1);
            }
        }
    }

    pub fn register_session_secret(&mut self, secret: &str) {
        if secret.len() < 4 {
            return;
        }
        if self.session_secrets.iter().any(|s| s.as_str() == secret) {
            return;
        }
        if self.session_secrets.len() >= MAX_SESSION_SECRETS {
            self.session_secrets.remove(0);
        }
        self.session_secrets
            .push(Zeroizing::new(secret.to_string()));
    }

    pub fn session_secrets(&self) -> Vec<&str> {
        self.session_secrets.iter().map(|s| s.as_str()).collect()
    }

    pub fn feed(&mut self, data: &str) {
        if self.suppressed_depth > 0 || data.is_empty() {
            return;
        }
        let mut combined = Vec::with_capacity(self.pending_esc.len() + data.len());
        combined.extend_from_slice(&self.pending_esc);
        self.pending_esc.zeroize();
        self.pending_esc.clear();
        combined.extend_from_slice(data.as_bytes());

        let split = split_incomplete_escape(&combined);
        let ready = &combined[..split];
        if split < combined.len() {
            self.pending_esc.extend_from_slice(&combined[split..]);
        }

        for chunk in split_safe_subchunks(ready) {
            if chunk == b"\x1b[3J" {
                self.clear_archive_internal();
                self.dropped_lines = 0;
                continue;
            }
            let was_alt = self.parser.screen().alternate_screen();
            if !was_alt && self.has_vt_scrollback {
                self.parser.screen_mut().set_scrollback(1);
            }
            self.parser.process(chunk);
            let now_alt = self.parser.screen().alternate_screen();
            if !was_alt && !now_alt {
                if self.has_vt_scrollback {
                    let off = self.parser.screen().scrollback();
                    if off > 1 {
                        self.harvest_scrollback(off - 1);
                    } else if off == 0 {
                        // Full terminal reset (RIS) cleared VT scrollback.
                        self.clear_archive_internal();
                        self.has_vt_scrollback = false;
                    }
                } else {
                    self.parser.screen_mut().set_scrollback(usize::MAX);
                    let total = self.parser.screen().scrollback();
                    if total > 0 {
                        self.harvest_scrollback(total);
                        self.has_vt_scrollback = true;
                    }
                }
                self.parser.screen_mut().set_scrollback(0);
            }
        }
        self.live_revision = self.live_revision.wrapping_add(1);
    }

    pub fn stats(&mut self) -> TerminalBufferStats {
        let (lines, alternate_screen, (rows, cols)) = self.all_logical_lines();
        TerminalBufferStats {
            total_lines: lines.len(),
            dropped_lines: self.dropped_lines,
            alternate_screen,
            cols,
            rows,
            live_revision: self.live_revision,
        }
    }

    pub fn snapshot(
        &mut self,
        max_lines: usize,
        max_bytes: usize,
        options: RedactionOptions,
    ) -> TerminalSnapshot {
        let (lines, alternate_screen, (rows, cols)) = self.all_logical_lines();
        let total_lines = lines.len();
        if total_lines == 0 {
            return TerminalSnapshot {
                content: String::new(),
                start_line: 0,
                end_line: 0,
                total_lines: 0,
                dropped_lines: self.dropped_lines,
                redacted_count: 0,
                truncated: false,
                alternate_screen,
                cols,
                rows,
                live_revision: self.live_revision,
            };
        }

        let (redacted_lines, per_line_counts) = self.redact_all_lines(&lines, options);
        let max_lines = max_lines.max(1);
        let max_bytes = max_bytes.max(128);
        let first_candidate = total_lines.saturating_sub(max_lines);

        let mut selected_start = total_lines;
        let mut used_bytes = 0usize;
        let mut truncated = first_candidate > 0;
        let mut total_redacted_in_window = 0usize;

        for idx in (first_candidate..total_lines).rev() {
            let formatted = format!("{:>5} | {}", idx + 1, redacted_lines[idx]);
            let extra = formatted.len() + usize::from(selected_start < total_lines);
            if selected_start < total_lines && used_bytes + extra > max_bytes {
                truncated = true;
                break;
            }
            if selected_start == total_lines && formatted.len() > max_bytes {
                truncated = true;
                selected_start = idx;
                total_redacted_in_window += per_line_counts[idx];
                break;
            }
            used_bytes += extra;
            selected_start = idx;
            total_redacted_in_window += per_line_counts[idx];
        }

        let mut content = format_numbered_lines(&redacted_lines[selected_start..], selected_start);
        if content.len() > max_bytes {
            content = truncate_utf8(&content, max_bytes).to_string();
            truncated = true;
        }

        TerminalSnapshot {
            content,
            start_line: selected_start + 1,
            end_line: total_lines,
            total_lines,
            dropped_lines: self.dropped_lines,
            redacted_count: total_redacted_in_window,
            truncated,
            alternate_screen,
            cols,
            rows,
            live_revision: self.live_revision,
        }
    }

    pub fn read_range(
        &mut self,
        start_line: Option<usize>,
        end_line: Option<usize>,
        tail_lines: Option<usize>,
        max_bytes: usize,
        options: RedactionOptions,
    ) -> TerminalReadResult {
        let (lines, alternate_screen, _) = self.all_logical_lines();
        let total_lines = lines.len();
        if total_lines == 0 {
            return TerminalReadResult {
                content: String::new(),
                start_line: 0,
                end_line: 0,
                total_lines: 0,
                dropped_lines: self.dropped_lines,
                redacted_count: 0,
                truncated: false,
                alternate_screen,
            };
        }

        let (start_idx, end_idx_excl) = if start_line.is_some() || end_line.is_some() {
            let start = start_line.unwrap_or(1).max(1);
            let max_span = tail_lines.unwrap_or(400).clamp(1, 1000);
            let end = end_line
                .unwrap_or_else(|| start.saturating_add(max_span - 1))
                .max(start)
                .min(total_lines);
            let start_idx = start.saturating_sub(1).min(total_lines);
            let end_idx = end.min(total_lines).max(start_idx);
            (start_idx, end_idx)
        } else {
            let count = tail_lines.unwrap_or(200).clamp(1, 1000);
            (total_lines.saturating_sub(count), total_lines)
        };

        if start_idx >= end_idx_excl {
            return TerminalReadResult {
                content: String::new(),
                start_line: 0,
                end_line: 0,
                total_lines,
                dropped_lines: self.dropped_lines,
                redacted_count: 0,
                truncated: false,
                alternate_screen,
            };
        }

        let (redacted_lines, counts) = self.redact_all_lines(&lines, options);
        let max_bytes = max_bytes.max(128);
        let mut out = String::new();
        let mut truncated = false;
        let mut last_idx_incl = start_idx;
        let mut redacted_count = 0usize;

        for (offset, line) in redacted_lines[start_idx..end_idx_excl].iter().enumerate() {
            let idx = start_idx + offset;
            let formatted = format!("{:>5} | {}", idx + 1, line);
            let sep = if out.is_empty() { 0 } else { 1 };
            if !out.is_empty() && out.len() + sep + formatted.len() > max_bytes {
                truncated = true;
                break;
            }
            if sep > 0 {
                out.push('\n');
            }
            if out.is_empty() && formatted.len() > max_bytes {
                out.push_str(truncate_utf8(&formatted, max_bytes));
                truncated = true;
                last_idx_incl = idx;
                redacted_count += counts[idx];
                break;
            }
            out.push_str(&formatted);
            last_idx_incl = idx;
            redacted_count += counts[idx];
        }

        TerminalReadResult {
            content: out,
            start_line: start_idx + 1,
            end_line: last_idx_incl + 1,
            total_lines,
            dropped_lines: self.dropped_lines,
            redacted_count,
            truncated,
            alternate_screen,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn search(
        &mut self,
        pattern: &str,
        is_regex: bool,
        ignore_case: bool,
        context_lines: usize,
        max_matches: usize,
        max_bytes: usize,
        options: RedactionOptions,
    ) -> Result<TerminalSearchResult, String> {
        if pattern.is_empty() || pattern.len() > 1024 {
            return Err("Search pattern must be between 1 and 1024 bytes".into());
        }
        let compiled = if is_regex {
            pattern.to_string()
        } else {
            regex::escape(pattern)
        };
        let re = RegexBuilder::new(&compiled)
            .case_insensitive(ignore_case)
            .size_limit(1 << 20)
            .dfa_size_limit(1 << 20)
            .build()
            .map_err(|_| "Invalid search pattern".to_string())?;

        // CRITICAL: redact BEFORE matching to prevent oracle attacks on secrets.
        let (lines, _, _) = self.all_logical_lines();
        let total_lines = lines.len();
        let (redacted_lines, counts) = self.redact_all_lines(&lines, options);
        let redacted_count: usize = counts.iter().sum();

        let context = context_lines.min(10);
        let max_matches = max_matches.clamp(1, 500);
        let max_bytes = max_bytes.max(128);

        let mut matched_indices = Vec::new();
        let mut truncated = false;
        for (idx, line) in redacted_lines.iter().enumerate() {
            if re.is_match(line) {
                if matched_indices.len() >= max_matches {
                    truncated = true;
                    break;
                }
                matched_indices.push(idx);
            }
        }

        if matched_indices.is_empty() {
            return Ok(TerminalSearchResult {
                output: String::new(),
                match_count: 0,
                total_lines,
                redacted_count,
                truncated: false,
            });
        }

        let mut ranges: Vec<(usize, usize)> = Vec::new();
        for idx in &matched_indices {
            let start = idx.saturating_sub(context);
            let end = (*idx + context).min(total_lines - 1);
            if let Some(last) = ranges.last_mut() {
                if start <= last.1 + 1 {
                    last.1 = last.1.max(end);
                    continue;
                }
            }
            ranges.push((start, end));
        }

        let mut out = String::new();
        for (r_idx, (start, end)) in ranges.into_iter().enumerate() {
            if r_idx > 0 {
                if out.len() + 4 > max_bytes {
                    truncated = true;
                    break;
                }
                out.push_str("\n--");
            }
            for (idx, line) in redacted_lines.iter().enumerate().take(end + 1).skip(start) {
                let marker = if matched_indices.binary_search(&idx).is_ok() {
                    ':'
                } else {
                    '-'
                };
                let formatted = format!("{:>5}{marker} {}", idx + 1, line);
                let sep = usize::from(!out.is_empty());
                if !out.is_empty() && out.len() + sep + formatted.len() > max_bytes {
                    truncated = true;
                    break;
                }
                if sep > 0 {
                    out.push('\n');
                }
                out.push_str(&formatted);
            }
            if truncated {
                break;
            }
        }

        Ok(TerminalSearchResult {
            output: out,
            match_count: matched_indices.len(),
            total_lines,
            redacted_count,
            truncated,
        })
    }

    fn clear_archive_internal(&mut self) {
        for mut row in self.archive.drain(..) {
            row.text.zeroize();
        }
        self.archive_bytes = 0;
    }

    fn push_archive_row(&mut self, text: String, wrapped: bool) {
        self.archive_bytes = self.archive_bytes.saturating_add(text.len());
        self.archive.push_back(ArchivedRow { text, wrapped });
        while self.archive.len() > MAX_ARCHIVE_LINES || self.archive_bytes > MAX_ARCHIVE_BYTES {
            if let Some(mut evicted) = self.archive.pop_front() {
                self.archive_bytes = self.archive_bytes.saturating_sub(evicted.text.len());
                evicted.text.zeroize();
                self.dropped_lines = self.dropped_lines.saturating_add(1);
            } else {
                break;
            }
        }
    }

    fn harvest_scrollback(&mut self, new_rows: usize) {
        let (_, cols) = self.parser.screen().size();
        for offset in (1..=new_rows).rev() {
            self.parser.screen_mut().set_scrollback(offset);
            let screen = self.parser.screen();
            let text = screen.rows(0, cols).next().unwrap_or_default();
            let wrapped = screen.row_wrapped(0);
            self.push_archive_row(text, wrapped);
        }
    }

    fn all_logical_lines(&mut self) -> (Vec<String>, bool, (u16, u16)) {
        self.parser.screen_mut().set_scrollback(0);
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        let alternate_screen = screen.alternate_screen();
        let (cursor_row, _) = screen.cursor_position();

        let visible_rows: Vec<(String, bool)> = screen
            .rows(0, cols)
            .enumerate()
            .map(|(idx, text)| (text, screen.row_wrapped(idx as u16)))
            .collect();

        let last_non_empty = visible_rows
            .iter()
            .rposition(|(text, _)| !text.trim_end().is_empty());
        let keep_visible = match last_non_empty {
            Some(pos) => pos.max(usize::from(cursor_row)).saturating_add(1),
            None => 0,
        }
        .min(visible_rows.len());

        if alternate_screen {
            let mut out = join_physical_rows(self.archive.iter().map(|r| (r.text.as_str(), r.wrapped)));
            if !out.is_empty() && keep_visible > 0 {
                out.push("--- [Alternate screen active] ---".to_string());
            }
            let alt_lines = join_physical_rows(
                visible_rows[..keep_visible]
                    .iter()
                    .map(|(t, w)| (t.as_str(), *w)),
            );
            out.extend(alt_lines);
            (out, true, (rows, cols))
        } else {
            let combined = self
                .archive
                .iter()
                .map(|r| (r.text.as_str(), r.wrapped))
                .chain(
                    visible_rows[..keep_visible]
                        .iter()
                        .map(|(t, w)| (t.as_str(), *w)),
                );
            (join_physical_rows(combined), false, (rows, cols))
        }
    }

    fn redact_all_lines(
        &self,
        lines: &[String],
        options: RedactionOptions,
    ) -> (Vec<String>, Vec<usize>) {
        let secrets = self.session_secrets();
        let mut out = Vec::with_capacity(lines.len());
        let mut counts = Vec::with_capacity(lines.len());
        let mut in_private_key = false;

        for line in lines {
            if in_private_key {
                if contains_private_key_end(line) {
                    in_private_key = false;
                }
                out.push("[REDACTED:PRIVATE_KEY]".to_string());
                counts.push(1);
                continue;
            }
            if contains_private_key_begin(line) {
                if !contains_private_key_end(line) {
                    in_private_key = true;
                }
                let report = redact_text(line, options, &secrets);
                if report.text.contains("[REDACTED:PRIVATE_KEY]") {
                    out.push(report.text);
                    counts.push(report.redacted_count.max(1));
                } else {
                    out.push("[REDACTED:PRIVATE_KEY]".to_string());
                    counts.push(1);
                }
                continue;
            }
            let report = redact_text(line, options, &secrets);
            out.push(report.text);
            counts.push(report.redacted_count);
        }

        (out, counts)
    }
}

fn contains_private_key_begin(line: &str) -> bool {
    let upper = line.to_ascii_uppercase();
    upper.contains("-----BEGIN ")
        && (upper.contains("PRIVATE KEY-----")
            || upper.contains("PGP PRIVATE KEY BLOCK-----")
            || upper.contains("SSH2 ENCRYPTED PRIVATE KEY-----"))
}

fn contains_private_key_end(line: &str) -> bool {
    let upper = line.to_ascii_uppercase();
    upper.contains("-----END ")
        && (upper.contains("PRIVATE KEY-----")
            || upper.contains("PGP PRIVATE KEY BLOCK-----")
            || upper.contains("SSH2 ENCRYPTED PRIVATE KEY-----"))
}

fn join_physical_rows<'a>(rows: impl Iterator<Item = (&'a str, bool)>) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut has_pending = false;

    for (text, wrapped) in rows {
        has_pending = true;
        if wrapped {
            current.push_str(text);
        } else {
            current.push_str(text);
            let trimmed_len = current.trim_end().len();
            current.truncate(trimmed_len);
            lines.push(std::mem::take(&mut current));
            has_pending = false;
        }
    }

    if has_pending {
        let trimmed_len = current.trim_end().len();
        current.truncate(trimmed_len);
        lines.push(current);
    }

    lines
}

fn format_numbered_lines(lines: &[String], start_idx: usize) -> String {
    let mut out = String::new();
    for (offset, line) in lines.iter().enumerate() {
        if offset > 0 {
            out.push('\n');
        }
        use std::fmt::Write;
        let _ = write!(&mut out, "{:>5} | {line}", start_idx + offset + 1);
    }
    out
}

fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    let mut end = max_bytes.min(s.len());
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn split_incomplete_escape(bytes: &[u8]) -> usize {
    let start = bytes.len().saturating_sub(MAX_PENDING_ESC_BYTES);
    let Some(rel_esc) = bytes[start..].iter().rposition(|&b| b == 0x1b) else {
        return bytes.len();
    };
    let esc_pos = start + rel_esc;
    let tail = &bytes[esc_pos + 1..];
    if tail.is_empty() {
        return esc_pos;
    }
    if tail[0] == b'[' {
        let complete = tail[1..].iter().any(|&b| (0x40..=0x7e).contains(&b));
        if !complete {
            return esc_pos;
        }
    }
    bytes.len()
}

fn split_safe_subchunks(bytes: &[u8]) -> Vec<&[u8]> {
    const SPECIALS: &[&[u8]] = &[
        b"\x1b[?1049h",
        b"\x1b[?1049l",
        b"\x1b[?1047h",
        b"\x1b[?1047l",
        b"\x1b[?47h",
        b"\x1b[?47l",
        b"\x1b[3J",
        b"\x1bc",
    ];
    let mut chunks = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut newlines = 0usize;

    while i < bytes.len() {
        if bytes[i] == 0x1b {
            if let Some(seq) = SPECIALS.iter().find(|s| bytes[i..].starts_with(s)) {
                if i > start {
                    chunks.push(&bytes[start..i]);
                }
                chunks.push(&bytes[i..i + seq.len()]);
                i += seq.len();
                start = i;
                newlines = 0;
                continue;
            }
        }
        if bytes[i] == b'\n' {
            newlines += 1;
            if newlines >= MAX_SUBCHUNK_NEWLINES {
                chunks.push(&bytes[start..=i]);
                i += 1;
                start = i;
                newlines = 0;
                continue;
            }
        }
        if i - start + 1 >= MAX_SUBCHUNK_BYTES {
            chunks.push(&bytes[start..=i]);
            i += 1;
            start = i;
            newlines = 0;
            continue;
        }
        i += 1;
    }

    if start < bytes.len() {
        chunks.push(&bytes[start..]);
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_ansi_handles_cr_overwrite_backspace_and_unicode() {
        let mut buf = TerminalBuffer::new(24, 80);
        buf.feed("\x1b[32mسلام همای\x1b[0m\r\n");
        buf.feed("progress 10%\rprogress 100%\r\n");
        buf.feed("abx\x08c\r\n");
        let snap = buf.snapshot(50, 8192, RedactionOptions::default());
        assert!(snap.content.contains("سلام همای"));
        assert!(snap.content.contains("progress 100%"));
        assert!(!snap.content.contains("progress 10%"));
        assert!(snap.content.contains("abc"));
        assert!(!snap.content.contains("\x1b[32m"));
    }

    #[test]
    fn archives_beyond_vt_scrollback_without_gaps_or_duplication() {
        let mut buf = TerminalBuffer::new(24, 80);
        let total = 1_200usize;
        for i in 1..=total {
            buf.feed(&format!("LINE-{i:04}\r\n"));
        }
        let stats = buf.stats();
        assert!(stats.total_lines >= total);
        let first = buf.read_range(Some(1), Some(3), None, 4096, RedactionOptions::default());
        assert!(first.content.contains("LINE-0001"));
        assert!(first.content.contains("LINE-0003"));

        let last = buf.read_range(None, None, Some(5), 4096, RedactionOptions::default());
        assert!(last.content.contains("LINE-1200"));

        let search = buf
            .search("LINE-0600", false, false, 0, 10, 4096, RedactionOptions::default())
            .unwrap();
        assert_eq!(search.match_count, 1);
        assert!(search.output.contains("LINE-0600"));
    }

    #[test]
    fn joins_wrapped_long_lines_into_single_logical_lines() {
        let mut buf = TerminalBuffer::new(10, 20);
        let long = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
        buf.feed(&format!("{long}\r\nnext\r\n"));
        let res = buf.read_range(Some(1), Some(5), None, 4096, RedactionOptions::default());
        assert!(res.content.contains(long), "got: {}", res.content);
        assert!(res.content.contains("next"));
    }

    #[test]
    fn preserves_normal_scrollback_across_alternate_screen() {
        let mut buf = TerminalBuffer::new(10, 40);
        for i in 1..=20 {
            buf.feed(&format!("before-{i:02}\r\n"));
        }
        buf.feed("\x1b[?1049hVIM SCREEN\r\n");
        let during = buf.snapshot(50, 8192, RedactionOptions::default());
        assert!(during.alternate_screen);
        assert!(during.content.contains("VIM SCREEN"));
        assert!(during.content.contains("before-01"));

        buf.feed("\x1b[?1049l");
        let after = buf.snapshot(50, 8192, RedactionOptions::default());
        assert!(!after.alternate_screen);
        assert!(after.content.contains("before-01"));
        assert!(after.content.contains("before-20"));
        assert!(!after.content.contains("VIM SCREEN"));
    }

    #[test]
    fn handles_split_escape_sequences_one_byte_at_a_time() {
        let mut buf = TerminalBuffer::new(10, 40);
        let text = "\x1b[31mERROR\x1b[0m\r\n\x1b[?1049hALT\x1b[?1049lDONE\r\n";
        for b in text.bytes() {
            let s = std::str::from_utf8(std::slice::from_ref(&b)).unwrap();
            buf.feed(s);
        }
        let snap = buf.snapshot(20, 4096, RedactionOptions::default());
        assert!(!snap.alternate_screen);
        assert!(snap.content.contains("ERROR"));
        assert!(snap.content.contains("DONE"));
        assert!(!snap.content.contains("ALT"));
    }

    #[test]
    fn clear_scrollback_escape_empties_archive() {
        let mut buf = TerminalBuffer::new(10, 40);
        for i in 1..=40 {
            buf.feed(&format!("OLD-{i}\r\n"));
        }
        buf.feed("\x1b[3J\x1b[2J\x1b[HFRESH\r\n");
        let snap = buf.snapshot(100, 8192, RedactionOptions::default());
        assert!(!snap.content.contains("OLD-1\n"));
        assert!(snap.content.contains("FRESH"));
    }

    #[test]
    fn suppression_omits_sensitive_interactive_steps() {
        let mut buf = TerminalBuffer::new(10, 40);
        buf.feed("before\r\n");
        buf.set_suppressed(true);
        buf.feed("super-secret-typed-input\r\n");
        buf.set_suppressed(false);
        buf.feed("after\r\n");
        let snap = buf.snapshot(50, 4096, RedactionOptions::default());
        assert!(snap.content.contains("before"));
        assert!(snap.content.contains("after"));
        assert!(!snap.content.contains("super-secret-typed-input"));
        assert!(snap.content.contains("omitted for security"));
    }

    #[test]
    fn search_redacts_before_matching_to_prevent_secret_oracle() {
        let mut buf = TerminalBuffer::new(10, 80);
        buf.feed("API_KEY=sk-1234567890abcdefghijklmnop\r\n");
        let oracle = buf
            .search("sk-1234", false, false, 0, 10, 4096, RedactionOptions::default())
            .unwrap();
        assert_eq!(oracle.match_count, 0);
        assert!(oracle.output.is_empty());

        let safe = buf
            .search("API_KEY", false, false, 0, 10, 4096, RedactionOptions::default())
            .unwrap();
        assert_eq!(safe.match_count, 1);
        assert!(safe.output.contains("[REDACTED:"));
        assert!(!safe.output.contains("sk-1234567890"));
    }

    #[test]
    fn session_secret_is_redacted_across_snapshot_read_and_search() {
        let mut buf = TerminalBuffer::new(10, 80);
        buf.register_session_secret("MyVaultPass99");
        buf.feed("line with MyVaultPass99 inside\r\n");

        let snap = buf.snapshot(20, 4096, RedactionOptions::default());
        assert!(!snap.content.contains("MyVaultPass99"));
        assert!(snap.content.contains("[REDACTED:SESSION_SECRET]"));

        let range = buf.read_range(Some(1), Some(5), None, 4096, RedactionOptions::default());
        assert!(!range.content.contains("MyVaultPass99"));
        assert!(range.content.contains("[REDACTED:SESSION_SECRET]"));

        let search = buf
            .search("MyVaultPass", false, false, 0, 10, 4096, RedactionOptions::default())
            .unwrap();
        assert_eq!(search.match_count, 0);
    }

    #[test]
    fn multiline_private_key_is_redacted_even_when_reading_middle_lines() {
        let mut buf = TerminalBuffer::new(20, 80);
        buf.feed("header\r\n");
        buf.feed("-----BEGIN OPENSSH PRIVATE KEY-----\r\n");
        buf.feed("b3BlbnNzaC1rZXktdjEAAAA\r\n");
        buf.feed("secret-body-line\r\n");
        buf.feed("-----END OPENSSH PRIVATE KEY-----\r\n");
        buf.feed("footer\r\n");

        let mid = buf.read_range(Some(3), Some(4), None, 4096, RedactionOptions::default());
        assert!(!mid.content.contains("b3BlbnNzaC1rZXktdjEAAAA"));
        assert!(!mid.content.contains("secret-body-line"));
        assert!(mid.content.contains("[REDACTED:PRIVATE_KEY]"));

        let oracle = buf
            .search("secret-body", false, false, 0, 10, 4096, RedactionOptions::default())
            .unwrap();
        assert_eq!(oracle.match_count, 0);
    }
}
