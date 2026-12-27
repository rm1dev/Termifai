import { describe, expect, test } from "bun:test";
import type { AppTab } from "../src/components/app/types";
import {
  canDuplicateTab,
  canOpenTabDashboard,
  canOpenTabSftp,
  getTabHostId,
  resolveDuplicateTabAction,
  resolveTabDashboardAction,
  resolveTabSettingsAction,
  resolveTabSftpAction,
} from "../src/components/app/tab-actions";
import {
  defaultShortcuts,
  isShortcutMatch,
  shortcutDefinitions,
  type ShortcutBinding,
} from "../src/lib/shortcuts";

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

describe("duplicate-tab shortcut", () => {
  test("is registered in shortcutDefinitions and defaultShortcuts with Shift+D", () => {
    const def = shortcutDefinitions.find((item) => item.id === "duplicate-tab");
    expect(def).toBeDefined();
    expect(def?.defaultBinding).toEqual(defaultShortcuts["duplicate-tab"]);

    const binding = defaultShortcuts["duplicate-tab"];
    expect(binding.key).toBe("d");
    expect(binding.code).toBe("KeyD");
    expect(binding.shiftKey).toBe(true);
    expect(binding.altKey).toBe(false);
    expect(binding.metaKey !== binding.ctrlKey).toBe(true);
  });

  test("matches the default Shift+D binding and rejects plain Ctrl/Cmd+D", () => {
    const binding = defaultShortcuts["duplicate-tab"];
    expect(isShortcutMatch(makeKeyEvent(binding), binding)).toBe(true);
    expect(
      isShortcutMatch(
        makeKeyEvent({ ...binding, key: "D" }),
        binding,
      ),
    ).toBe(true);
    expect(
      isShortcutMatch(
        makeKeyEvent({ ...binding, shiftKey: false }),
        binding,
      ),
    ).toBe(false);
  });
});

describe("tab context menu action resolvers", () => {
  const sshTab: AppTab = {
    id: "t-ssh-1",
    kind: "terminal",
    title: "Prod API",
    closable: true,
    hostId: "h-prod",
  };

  const pamSshTab: AppTab = {
    id: "t-ssh-pam",
    kind: "terminal",
    title: "JumpServer Asset",
    closable: true,
    hostId: "h-pam",
    isBastion: true,
  };

  const localTab: AppTab = {
    id: "t-local",
    kind: "terminal",
    title: "Local Terminal",
    closable: true,
  };

  const localFolderTab: AppTab = {
    id: "t-folder",
    kind: "terminal",
    title: "repo",
    closable: true,
    cwd: "/tmp/repo",
  };

  const hostSftpTab: AppTab = {
    id: "t-sftp-host",
    kind: "sftp",
    title: "Prod SFTP",
    closable: true,
    sftpHostId: "h-prod",
  };

  const genericSftpTab: AppTab = {
    id: "t-sftp-generic",
    kind: "sftp",
    title: "SFTP",
    closable: true,
  };

  const hostDashboardTab: AppTab = {
    id: "t-dash-host",
    kind: "dashboard",
    title: "Prod Dashboard",
    closable: true,
    dashboardHostId: "h-prod",
  };

  const pinnedHostsTab: AppTab = {
    id: "t-vaults",
    kind: "vaults",
    title: "Hosts",
    closable: false,
  };

  test("getTabHostId extracts associated host ID across terminal, SFTP, and dashboard tabs", () => {
    expect(getTabHostId(sshTab)).toBe("h-prod");
    expect(getTabHostId(pamSshTab)).toBe("h-pam");
    expect(getTabHostId(hostSftpTab)).toBe("h-prod");
    expect(getTabHostId(hostDashboardTab)).toBe("h-prod");
    expect(getTabHostId(localTab)).toBeUndefined();
    expect(getTabHostId(genericSftpTab)).toBeUndefined();
    expect(getTabHostId(pinnedHostsTab)).toBeUndefined();
  });

  test("resolveDuplicateTabAction handles all tab kinds accurately", () => {
    expect(canDuplicateTab(sshTab)).toBe(true);
    expect(resolveDuplicateTabAction(sshTab)).toEqual({ kind: "ssh", hostId: "h-prod" });

    expect(canDuplicateTab(pamSshTab)).toBe(true);
    expect(resolveDuplicateTabAction(pamSshTab)).toEqual({ kind: "ssh", hostId: "h-pam" });

    expect(canDuplicateTab(localTab)).toBe(true);
    expect(resolveDuplicateTabAction(localTab)).toEqual({
      kind: "local-terminal",
      cwd: undefined,
    });

    expect(canDuplicateTab(localFolderTab)).toBe(true);
    expect(resolveDuplicateTabAction(localFolderTab)).toEqual({
      kind: "local-terminal",
      cwd: "/tmp/repo",
    });

    expect(canDuplicateTab(hostSftpTab)).toBe(true);
    expect(resolveDuplicateTabAction(hostSftpTab)).toEqual({ kind: "sftp", hostId: "h-prod" });

    expect(canDuplicateTab(genericSftpTab)).toBe(true);
    expect(resolveDuplicateTabAction(genericSftpTab)).toEqual({ kind: "sftp", hostId: undefined });

    expect(canDuplicateTab(hostDashboardTab)).toBe(false);
    expect(resolveDuplicateTabAction(hostDashboardTab)).toEqual({ kind: "none" });

    expect(canDuplicateTab(pinnedHostsTab)).toBe(false);
    expect(resolveDuplicateTabAction(pinnedHostsTab)).toEqual({ kind: "none" });
  });

  test("resolveTabSftpAction opens SFTP for host-associated non-SFTP tabs only", () => {
    expect(canOpenTabSftp(sshTab)).toBe(true);
    expect(resolveTabSftpAction(sshTab)).toEqual({ kind: "host-sftp", hostId: "h-prod" });

    expect(canOpenTabSftp(pamSshTab)).toBe(true);
    expect(resolveTabSftpAction(pamSshTab)).toEqual({ kind: "host-sftp", hostId: "h-pam" });

    expect(canOpenTabSftp(hostDashboardTab)).toBe(true);
    expect(resolveTabSftpAction(hostDashboardTab)).toEqual({
      kind: "host-sftp",
      hostId: "h-prod",
    });

    expect(canOpenTabSftp(hostSftpTab)).toBe(false);
    expect(resolveTabSftpAction(hostSftpTab)).toEqual({ kind: "none" });

    expect(canOpenTabSftp(genericSftpTab)).toBe(false);
    expect(resolveTabSftpAction(genericSftpTab)).toEqual({ kind: "none" });

    expect(canOpenTabSftp(localTab)).toBe(false);
    expect(resolveTabSftpAction(localTab)).toEqual({ kind: "none" });

    expect(canOpenTabSftp(localFolderTab)).toBe(false);
    expect(resolveTabSftpAction(localFolderTab)).toEqual({ kind: "none" });

    expect(canOpenTabSftp(pinnedHostsTab)).toBe(false);
    expect(resolveTabSftpAction(pinnedHostsTab)).toEqual({ kind: "none" });
  });

  test("resolveTabDashboardAction opens host dashboard or overview dashboard appropriately", () => {
    expect(canOpenTabDashboard(sshTab)).toBe(true);
    expect(resolveTabDashboardAction(sshTab)).toEqual({ kind: "host-dashboard", hostId: "h-prod" });

    expect(canOpenTabDashboard(hostSftpTab)).toBe(true);
    expect(resolveTabDashboardAction(hostSftpTab)).toEqual({
      kind: "host-dashboard",
      hostId: "h-prod",
    });

    expect(canOpenTabDashboard(localTab)).toBe(true);
    expect(resolveTabDashboardAction(localTab)).toEqual({ kind: "overview-dashboard" });

    expect(canOpenTabDashboard(genericSftpTab)).toBe(true);
    expect(resolveTabDashboardAction(genericSftpTab)).toEqual({ kind: "overview-dashboard" });

    expect(canOpenTabDashboard(pinnedHostsTab)).toBe(true);
    expect(resolveTabDashboardAction(pinnedHostsTab)).toEqual({ kind: "overview-dashboard" });

    expect(canOpenTabDashboard(hostDashboardTab)).toBe(false);
    expect(resolveTabDashboardAction(hostDashboardTab)).toEqual({ kind: "none" });
  });

  test("resolveTabSettingsAction opens host settings for host tabs and app settings otherwise", () => {
    expect(resolveTabSettingsAction(sshTab)).toEqual({ kind: "host-settings", hostId: "h-prod" });
    expect(resolveTabSettingsAction(pamSshTab)).toEqual({ kind: "host-settings", hostId: "h-pam" });
    expect(resolveTabSettingsAction(hostSftpTab)).toEqual({
      kind: "host-settings",
      hostId: "h-prod",
    });
    expect(resolveTabSettingsAction(hostDashboardTab)).toEqual({
      kind: "host-settings",
      hostId: "h-prod",
    });

    expect(resolveTabSettingsAction(localTab)).toEqual({ kind: "app-settings" });
    expect(resolveTabSettingsAction(localFolderTab)).toEqual({ kind: "app-settings" });
    expect(resolveTabSettingsAction(genericSftpTab)).toEqual({ kind: "app-settings" });
    expect(resolveTabSettingsAction(pinnedHostsTab)).toEqual({ kind: "app-settings" });
  });
});
