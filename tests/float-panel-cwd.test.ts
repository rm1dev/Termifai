import { describe, expect, test } from "bun:test";
import type { Host } from "../src/components/app/types";
import {
  defaultShortcuts,
  isShortcutMatch,
  shortcutDefinitions,
  type ShortcutBinding,
} from "../src/lib/shortcuts";
import {
  extractRemotePathFromPromptLines,
  extractRemotePathFromTitle,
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
  test("open-terminal-here and open-sftp-here are registered with Shift+T and Shift+E", () => {
    const termDef = shortcutDefinitions.find((d) => d.id === "open-terminal-here");
    const sftpDef = shortcutDefinitions.find((d) => d.id === "open-sftp-here");
    expect(termDef).toBeDefined();
    expect(sftpDef).toBeDefined();
    expect(termDef?.label).toBe("Open terminal here");
    expect(sftpDef?.label).toBe("Open SFTP here");
    expect(defaultShortcuts["open-terminal-here"].code).toBe("KeyT");
    expect(defaultShortcuts["open-terminal-here"].shiftKey).toBe(true);
    expect(defaultShortcuts["open-sftp-here"].code).toBe("KeyE");
    expect(defaultShortcuts["open-sftp-here"].shiftKey).toBe(true);
  });

  test("matches bindings across English and Persian keyboard layouts via event.code", () => {
    const termBinding = defaultShortcuts["open-terminal-here"];
    const sftpBinding = defaultShortcuts["open-sftp-here"];

    expect(isShortcutMatch(makeKeyEvent({ ...termBinding, key: "ف", code: "KeyT" }), termBinding)).toBe(true);
    expect(isShortcutMatch(makeKeyEvent({ ...sftpBinding, key: "ث", code: "KeyE" }), sftpBinding)).toBe(true);
    expect(isShortcutMatch(makeKeyEvent({ ...termBinding, shiftKey: false }), termBinding)).toBe(false);
    expect(isShortcutMatch(makeKeyEvent({ ...sftpBinding, shiftKey: false }), sftpBinding)).toBe(false);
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
