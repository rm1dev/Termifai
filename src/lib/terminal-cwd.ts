export interface TerminalCwdHint {
  path: string;
  authoritative: boolean;
}

function normalizePosixPath(path: string): string {
  const cleaned = path.replace(/\/+$/, "");
  return cleaned.length === 0 ? "/" : cleaned;
}

function hasControlChars(value: string): boolean {
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i);
    if (code < 0x20 || code === 0x7f) return true;
  }
  return false;
}

/**
 * Parses an OSC 7 payload (`file://host/path` or `file:///path`) into a POSIX path.
 */
export function parseOsc7Path(data: string): string | null {
  const trimmed = data.trim();
  if (!trimmed.toLowerCase().startsWith("file://")) return null;
  const withoutScheme = trimmed.slice(7);
  const slashIndex = withoutScheme.indexOf("/");
  if (slashIndex === -1) return null;
  const rawPath = withoutScheme.slice(slashIndex);
  let decoded = rawPath;
  try {
    decoded = decodeURIComponent(rawPath);
  } catch {
    decoded = rawPath;
  }
  if (!decoded.startsWith("/") || hasControlChars(decoded)) return null;
  return normalizePosixPath(decoded);
}

const KNOWN_COMMAND_TITLE_PREFIXES = [
  "vim ",
  "nvim ",
  "nano ",
  "less ",
  "more ",
  "man ",
  "htop",
  "top",
  "tmux",
  "screen",
  "ssh ",
  "python",
  "node ",
];

function normalizeCandidate(candidate: string): string | null {
  const trimmed = candidate.trim();
  if (!trimmed || hasControlChars(trimmed)) return null;
  if (trimmed === "~") return "~";
  if (trimmed.startsWith("~/")) return normalizePosixPath(trimmed);
  if (trimmed.startsWith("/")) return normalizePosixPath(trimmed);
  return null;
}

/**
 * Extracts a remote POSIX path from common shell window titles (OSC 0 / OSC 2),
 * ignoring titles belonging to interactive commands like `vim` or `tmux`.
 */
export function extractRemotePathFromTitle(title: string): string | null {
  let cleaned = title.trim();
  if (!cleaned || hasControlChars(cleaned)) return null;

  const lower = cleaned.toLowerCase();
  if (KNOWN_COMMAND_TITLE_PREFIXES.some((prefix) => lower === prefix.trim() || lower.startsWith(prefix))) {
    return null;
  }

  // Strip trailing shell labels such as " — -zsh" or " - bash".
  cleaned = cleaned.replace(/\s+[—–-]\s+-?(?:ba|z|da|a|k|fi)?sh(?:\s.*)?$/i, "").trim();
  if (!cleaned) return null;

  // Match "[user@host /opt/test]" or "user@host /opt/test".
  const bracketMatch = cleaned.match(/^\[[^\s\]@]+@[^\s\]]+\s+((?:~\/|~|\/)[^\]]*)\]$/);
  if (bracketMatch) {
    return normalizeCandidate(bracketMatch[1]);
  }

  // Match "user@host: /opt/test" or "user@host:~/app".
  const colonMatch = cleaned.match(/^[^\s@:]+@[^\s:]+:\s*((?:~\/|~|\/).*)$/);
  if (colonMatch) {
    return normalizeCandidate(colonMatch[1]);
  }

  // Match standalone path titles like "/opt/test" or "~/projects/api".
  return normalizeCandidate(cleaned);
}

/**
 * Scans visible terminal lines from bottom to top for common POSIX shell prompts
 * and returns the extracted working directory candidate.
 */
export function extractRemotePathFromPromptLines(lines: string[]): string | null {
  for (let i = lines.length - 1; i >= 0; i -= 1) {
    const line = lines[i]?.trim();
    if (!line) continue;

    // Bracketed prompt: "[user@host /opt/test]$" or "[root@server ~]#"
    const bracketPrompt = line.match(/^\[[^\s\]@]+@[^\s\]]+\s+((?:~\/|~|\/)[^\]]*)\]\s*[$#%❯➜>]/);
    if (bracketPrompt) {
      const normalized = normalizeCandidate(bracketPrompt[1]);
      if (normalized) return normalized;
    }

    // Standard prompt: "user@host:/opt/test$", "host:~/app#", "root@srv /opt/test #"
    const colonPrompt = line.match(/^[^\s@:]+(?:@[^\s:]+)?:\s*((?:~\/|~|\/)[^$#%❯➜>]*?)\s*[$#%❯➜>](?:\s|$)/);
    if (colonPrompt) {
      const normalized = normalizeCandidate(colonPrompt[1]);
      if (normalized) return normalized;
    }

    // Path-only prompt: "/opt/test $" or "~/src ❯"
    const barePrompt = line.match(/^((?:~\/|~|\/)[^$#%❯➜>]*?)\s*[$#%❯➜>](?:\s|$)/);
    if (barePrompt) {
      const normalized = normalizeCandidate(barePrompt[1]);
      if (normalized) return normalized;
    }
  }
  return null;
}

/**
 * Joins a remote POSIX base directory with a child entry name without duplicate slashes.
 */
export function joinRemotePath(baseDir: string, name: string): string {
  const cleanName = name.replace(/^\/+/, "");
  if (!cleanName) return baseDir || "/";
  if (!baseDir || baseDir === "/") return `/${cleanName}`;
  return `${baseDir.replace(/\/+$/, "")}/${cleanName}`;
}

export function isLikelyShellPromptPrefix(lineBeforeCursor: string): boolean {
  const trimmed = lineBeforeCursor.trim();
  if (!trimmed || trimmed.length > 240) return false;
  if (/^(?:>>>|\.\.\.)$/.test(trimmed)) return false;
  if (
    /^(?:[a-z_]*quote|heredoc|pipe|cmdsubst|subsh|then|else|do|for|while|if|case|function|select|until|cursh|math)?\s*>$/i.test(
      trimmed,
    )
  ) {
    return false;
  }
  if (
    /^(?:mysql|mariadb(?:\s*\[[^\]]*\])?|sqlite3?|ftp|sftp|smb|telnet|redis[^>\s]*|irb[^>\s]*|pry[^>\s]*|\((?:gdb|lldb|pdb|ipdb)\)|ghci|lua|julia|scala)\s*>$/i.test(
      trimmed,
    )
  ) {
    return false;
  }
  if (/^[a-zA-Z0-9_.-]+(?:\([^)]*\))?[=-][#>]$/.test(trimmed)) return false;
  if (/[$#%❯➜λ]$/.test(trimmed)) return true;
  return (
    trimmed.endsWith(">") &&
    (/[A-Za-z]:\\/.test(trimmed) || /(?:^|[\s:[(])(?:~|\/)/.test(trimmed))
  );
}

export interface TerminalIdleCheckInput {
  isAlternateBuffer: boolean;
  isLineTrackerAtStart: boolean;
  cursorX: number;
  lineBeforeCursor: string;
  lineAfterCursor: string;
  awaitingOsc7AfterCommand?: boolean;
  msSinceLastOutput?: number;
}

export function isTerminalIdleAtPrompt(input: TerminalIdleCheckInput): boolean {
  if (input.isAlternateBuffer) return false;
  if (!input.isLineTrackerAtStart) return false;
  if (input.cursorX <= 0) return false;
  if (input.lineAfterCursor.trim().length > 0) return false;
  if (input.msSinceLastOutput !== undefined && input.msSinceLastOutput < 80) return false;
  if (input.awaitingOsc7AfterCommand) return false;
  return isLikelyShellPromptPrefix(input.lineBeforeCursor);
}
