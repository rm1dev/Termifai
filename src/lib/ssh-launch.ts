import type { Host } from "@/components/app/types";
import { prepareBastionSshLaunch } from "@/lib/api/bastion";
import { listSshKeys } from "@/lib/api/ssh-keys";
import { posixShellQuote } from "@/lib/shell-quote";

export interface PrepareSshLaunchOptions {
  tabId: string;
  workingDirectoryOverride?: string;
  disableTmux?: boolean;
}

export interface PreparedSshTerminalLaunch {
  command: string;
  readyMarker: string;
  connectionLabel: string;
  connectionTitle: string;
  isBastion: boolean;
  remoteShellSid?: string;
  tmuxSession?: string;
  initialPostConnectCd?: string;
}

/**
 * Builds the SSH command and metadata for opening a terminal tab or floating panel
 * connected to `host`. Non-bastion launches export `TERMIFAI_SID` and prepend an
 * OSC 7 `PROMPT_COMMAND` so SFTP can accurately follow the shell's working directory.
 */
export async function prepareSshTerminalLaunch(
  host: Host,
  options: PrepareSshLaunchOptions,
): Promise<PreparedSshTerminalLaunch> {
  const suffix = Math.random().toString(36).slice(2, 6);
  const readyMarker = `__TERMIFAI_CONNECTED_${Date.now()}_${suffix}__`;
  const effectiveWorkingDir =
    options.workingDirectoryOverride?.trim() || host.workingDirectory?.trim() || "";

  if (host.bastion) {
    const prepared = await prepareBastionSshLaunch(host.id, readyMarker);
    return {
      command: prepared.command,
      readyMarker,
      connectionLabel: prepared.connectionLabel,
      connectionTitle: prepared.connectionTitle || host.name || host.hostname,
      isBastion: true,
      initialPostConnectCd: effectiveWorkingDir || undefined,
    };
  }

  let keyArg = "";
  if (host.sshKeyId) {
    try {
      const keys = await listSshKeys();
      const key = keys.find((item) => item.id === host.sshKeyId);
      if (key?.privateKeyPath) keyArg = ` -i ${posixShellQuote(key.privateKeyPath)}`;
    } catch {
      /* SSH can still use agent/default keys. */
    }
  }

  const remoteShellSid = `tf_${options.tabId.replace(/[^a-zA-Z0-9]/g, "").slice(-24)}_${suffix}`;
  const portArg = host.port && host.port !== 22 ? ` -p ${host.port}` : "";
  const cdPart = effectiveWorkingDir
    ? `cd ${posixShellQuote(effectiveWorkingDir)} >/dev/null 2>&1; `
    : "";
  const osc7PromptCmd =
    `export TERMIFAI_SID=${remoteShellSid}; ` +
    `export PROMPT_COMMAND='printf "\\033]7;file://localhost%s\\007" "$PWD"'"\${PROMPT_COMMAND:+;\$PROMPT_COMMAND}"; `;

  const useTmux = Boolean(host.resilientSession && !options.disableTmux);
  const tmuxSession = useTmux ? options.tabId.replace(/[^a-zA-Z0-9_-]/g, "_") : undefined;
  const plainShell = "${SHELL:-/bin/sh} -i";
  const tmuxAttach = tmuxSession
    ? `tmux -L termifai set-option -g terminal-overrides ",xterm-256color:smcup@:rmcup@"` +
      ` \\; new-session -AD -s ${tmuxSession}` +
      ` \\; set-option status off`
    : "";
  const remoteBootstrap = useTmux
    ? `${osc7PromptCmd}${cdPart}printf '${readyMarker}\\n'; ` +
      `if command -v tmux >/dev/null 2>&1; then exec ${tmuxAttach}; else exec ${plainShell}; fi`
    : `${osc7PromptCmd}${cdPart}printf '${readyMarker}\\n'; exec ${plainShell}`;

  const command = `ssh -v -tt -o StrictHostKeyChecking=accept-new -o ServerAliveInterval=5 -o ServerAliveCountMax=3${keyArg}${portArg} ${posixShellQuote(`${host.user}@${host.hostname}`)} ${posixShellQuote(remoteBootstrap)}`;

  return {
    command,
    readyMarker,
    connectionLabel: `${host.user}@${host.hostname}:${host.port}`,
    connectionTitle: host.name || host.hostname,
    isBastion: false,
    remoteShellSid,
    tmuxSession,
  };
}
