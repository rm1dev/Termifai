import { describe, expect, test } from "bun:test";
import type { Host } from "../src/components/app/types";
import {
  defaultShortcuts,
  formatShortcutLabel,
  isShortcutMatch,
  shortcutDefinitions,
  type ShortcutBinding,
} from "../src/lib/shortcuts";
import {
  extractRemotePathFromPromptLines,
  extractRemotePathFromTitle,
  isLikelyShellPromptPrefix,
  isTerminalIdleAtPrompt,
  joinRemotePath,
  parseOsc7Path,
} from "../src/lib/terminal-cwd";
import { prepareSshTerminalLaunch } from "../src/lib/ssh-launch";

function makeKeyEvent(overrides: Partial<ShortcutBinding>): KeyboardEvent {
  return {
    key: overrides.key ?? "",
    code: overrides.code ?? "",
    metaKey: overrides.metaKey ?? false,
    ctrlKey: overrides.ctrlKey ?? false,
    altKey: overrides.altKey ?? false,
    shiftKey: overrides.shiftKey ?? false,
  } as KeyboardEvent;
}

describe("floating panel shortcuts", () => {
  test("toggle-floating-panel replaces open-terminal-here and open-sftp-here with Ctrl+`", () => {
    const toggleDef = shortcutDefinitions.find((d) => d.id === "toggle-floating-panel");
    const ids = shortcutDefinitions.map((d) => d.id as string);
    expect(toggleDef).toBeDefined();
    expect(ids).not.toContain("open-terminal-here");
    expect(ids).not.toContain("open-sftp-here");
    expect(toggleDef?.label).toBe("Toggle floating panel");
    const binding = defaultShortcuts["toggle-floating-panel"];
    expect(binding.key).toBe("`");
    expect(binding.code).toBe("Backquote");
    expect(binding.ctrlKey).toBe(true);
    expect(binding.metaKey).toBe(false);
    expect(binding.altKey).toBe(false);
    expect(binding.shiftKey).toBe(false);
    expect(formatShortcutLabel(binding)).toBe("Ctrl+`");
  });

  test("matches Ctrl+` across English ANSI, Persian, and ISO layouts and rejects Ctrl+Shift+`", () => {
    const toggleBinding = defaultShortcuts["toggle-floating-panel"];

    expect(isShortcutMatch(makeKeyEvent({ ...toggleBinding, key: "`", code: "Backquote" }), toggleBinding)).toBe(true);
    expect(isShortcutMatch(makeKeyEvent({ ...toggleBinding, key: "پ", code: "Backquote" }), toggleBinding)).toBe(true);
    expect(isShortcutMatch(makeKeyEvent({ ...toggleBinding, key: "`", code: "IntlBackslash" }), toggleBinding)).toBe(true);
    expect(isShortcutMatch(makeKeyEvent({ ...toggleBinding, shiftKey: true }), toggleBinding)).toBe(false);
  });

  test("default shortcuts have no colliding bindings", () => {
    const seen = new Map<string, string>();
    for (const def of shortcutDefinitions) {
      const b = def.defaultBinding;
      const sig = `${b.metaKey ? "M" : ""}${b.ctrlKey ? "C" : ""}${b.altKey ? "A" : ""}${b.shiftKey ? "S" : ""}:${b.code ?? b.key}`;
      expect(seen.get(sig)).toBeUndefined();
      seen.set(sig, def.id);
    }
  });
});

describe("terminal CWD parsers", () => {
  test("parseOsc7Path handles host URIs, percent decoding, root, and rejects invalid payloads", () => {
    expect(parseOsc7Path("file://localhost/opt/test/")).toBe("/opt/test");
    expect(parseOsc7Path("file:///var/www/my%20app")).toBe("/var/www/my app");
    expect(parseOsc7Path("file://server01/")).toBe("/");
    expect(parseOsc7Path("http://example.com/opt/test")).toBeNull();
    expect(parseOsc7Path("file://host/bad\npath")).toBeNull();
    expect(parseOsc7Path("file://host")).toBeNull();
  });

  test("extractRemotePathFromTitle parses common shell titles and ignores command titles", () => {
    expect(extractRemotePathFromTitle("root@prod: /opt/test")).toBe("/opt/test");
    expect(extractRemotePathFromTitle("alice@web:~/services/api/")).toBe("~/services/api");
    expect(extractRemotePathFromTitle("[deploy@node1 /srv/app]")).toBe("/srv/app");
    expect(extractRemotePathFromTitle("/opt/test — -zsh")).toBe("/opt/test");
    expect(extractRemotePathFromTitle("vim /etc/nginx/nginx.conf")).toBeNull();
    expect(extractRemotePathFromTitle("tmux")).toBeNull();
  });

  test("extractRemotePathFromPromptLines reads bottom-most valid shell prompt", () => {
    expect(
      extractRemotePathFromPromptLines([
        "root@prod:/var/log# ls",
        "syslog auth.log",
        "root@prod:/opt/test# ",
      ]),
    ).toBe("/opt/test");
    expect(extractRemotePathFromPromptLines(["[ops@srv ~/deploy]$ "])).toBe("~/deploy");
    expect(extractRemotePathFromPromptLines(["/etc/nginx $"])).toBe("/etc/nginx");
    expect(extractRemotePathFromPromptLines(["plain command output"])).toBeNull();
  });

  test("joinRemotePath avoids duplicate slashes", () => {
    expect(joinRemotePath("/", "opt")).toBe("/opt");
    expect(joinRemotePath("/opt/test/", "config.yaml")).toBe("/opt/test/config.yaml");
    expect(joinRemotePath("/opt/test", "/logs")).toBe("/opt/test/logs");
  });

  test("isLikelyShellPromptPrefix accepts shell prompts and rejects REPL/continuation/password prompts", () => {
    for (const prompt of [
      "root@devbox:/opt/containerd# ",
      "alice@prod:~/app$ ",
      "ops@srv % ",
      "➜  termifai git:(develop) ❯ ",
      "λ ",
      "PS C:\\Users\\admin> ",
      "C:\\dev\\termifai> ",
      "user@host /opt> ",
    ]) {
      expect(isLikelyShellPromptPrefix(prompt)).toBe(true);
    }

    for (const nonPrompt of [
      "",
      "64 bytes from 8.8.8.8: icmp_seq=10 ttl=115 time=62.5 ms",
      ">>> ",
      "... ",
      "> ",
      "dquote> ",
      "pipe> ",
      "heredoc> ",
      "mysql> ",
      "MariaDB [app]> ",
      "sqlite> ",
      "postgres=# ",
      "mydb=> ",
      "(gdb) ",
      "Password: ",
    ]) {
      expect(isLikelyShellPromptPrefix(nonPrompt)).toBe(false);
    }
  });

  test("isTerminalIdleAtPrompt blocks busy commands, alternate buffer, active input, and recent output", () => {
    const idleBase = {
      isAlternateBuffer: false,
      isLineTrackerAtStart: true,
      cursorX: 25,
      lineBeforeCursor: "root@devbox:/opt/test# ",
      lineAfterCursor: "",
      awaitingOsc7AfterCommand: false,
      msSinceLastOutput: 500,
    };

    expect(isTerminalIdleAtPrompt(idleBase)).toBe(true);
    // Running ping / sleep / tail -f
    expect(isTerminalIdleAtPrompt({ ...idleBase, cursorX: 0, lineBeforeCursor: "" })).toBe(false);
    expect(
      isTerminalIdleAtPrompt({
        ...idleBase,
        lineBeforeCursor: "64 bytes from 8.8.8.8: icmp_seq=10 ttl=115 time=62.5 ms",
      }),
    ).toBe(false);
    expect(isTerminalIdleAtPrompt({ ...idleBase, awaitingOsc7AfterCommand: true })).toBe(false);
    expect(isTerminalIdleAtPrompt({ ...idleBase, msSinceLastOutput: 20 })).toBe(false);
    expect(isTerminalIdleAtPrompt({ ...idleBase, isAlternateBuffer: true })).toBe(false);
    expect(isTerminalIdleAtPrompt({ ...idleBase, isLineTrackerAtStart: false })).toBe(false);
    expect(isTerminalIdleAtPrompt({ ...idleBase, lineAfterCursor: "ls" })).toBe(false);
    expect(isTerminalIdleAtPrompt({ ...idleBase, lineBeforeCursor: "mysql> " })).toBe(false);
    expect(isTerminalIdleAtPrompt({ ...idleBase, lineBeforeCursor: ">>> " })).toBe(false);
    expect(isTerminalIdleAtPrompt({ ...idleBase, lineBeforeCursor: "dquote> " })).toBe(false);
    expect(isTerminalIdleAtPrompt({ ...idleBase, lineBeforeCursor: "Password: " })).toBe(false);
  });
});

describe("prepareSshTerminalLaunch", () => {
  const baseHost: Host = {
    id: "host-1",
    name: "Prod",
    user: "deploy",
    hostname: "10.0.0.10",
    port: 2222,
    os: "ubuntu",
    resilientSession: true,
    workingDirectory: "/home/deploy",
  };

  test("injects TERMIFAI_SID, OSC 7 PROMPT_COMMAND, quoted workingDirectoryOverride, and tmux session", async () => {
    const launch = await prepareSshTerminalLaunch(baseHost, {
      tabId: "t-ssh-host-1",
      workingDirectoryOverride: "/opt/my app's dir",
    });

    expect(launch.isBastion).toBe(false);
    expect(launch.remoteShellSid).toMatch(/^tf_/);
    expect(launch.tmuxSession).toBe("t-ssh-host-1");
    expect(launch.command).toContain(`export TERMIFAI_SID=${launch.remoteShellSid}`);
    expect(launch.command).toContain("PROMPT_COMMAND=");
    expect(launch.command).toContain("]7;file://localhost");
    expect(launch.command).toContain("/opt/my app");
    expect(launch.command).toContain(">/dev/null 2>&1; printf '");
    expect(launch.command).toContain("tmux -L termifai");
    expect(launch.command).toContain("-p 2222");
  });

  test("skips tmux when disableTmux is true for ephemeral floating terminals", async () => {
    const launch = await prepareSshTerminalLaunch(baseHost, {
      tabId: "ft-sftp-1",
      workingDirectoryOverride: "/opt/test",
      disableTmux: true,
    });

    expect(launch.tmuxSession).toBeUndefined();
    expect(launch.command).not.toContain("tmux -L termifai");
    expect(launch.command).toContain("export TERMIFAI_SID=");
    expect(launch.command).toContain("/opt/test");
  });
});
