import type { AppTab } from "./types";

export type DuplicateTabAction =
  | { kind: "ssh"; hostId: string }
  | { kind: "local-terminal"; cwd?: string }
  | { kind: "sftp"; hostId?: string }
  | { kind: "none" };

export type TabSftpAction =
  | { kind: "host-sftp"; hostId: string }
  | { kind: "none" };

export type TabDashboardAction =
  | { kind: "host-dashboard"; hostId: string }
  | { kind: "overview-dashboard" }
  | { kind: "none" };

export type TabSettingsAction =
  | { kind: "host-settings"; hostId: string }
  | { kind: "app-settings" };

/**
 * Returns the Vault host ID associated with a tab, regardless of whether it is
 * an SSH terminal, host-scoped SFTP browser, or host dashboard tab.
 */
export function getTabHostId(tab: AppTab): string | undefined {
  return tab.hostId ?? tab.sftpHostId ?? tab.dashboardHostId;
}

/**
 * Returns whether the given tab supports opening a duplicate session/tab.
 */
export function canDuplicateTab(tab: AppTab): boolean {
  return tab.kind === "terminal" || tab.kind === "sftp";
}

/**
 * Returns whether opening an SFTP tab from the given tab is meaningful.
 */
export function canOpenTabSftp(tab: AppTab): boolean {
  return tab.kind !== "sftp" && Boolean(getTabHostId(tab));
}

/**
 * Returns whether opening a dashboard from the given tab is meaningful.
 */
export function canOpenTabDashboard(tab: AppTab): boolean {
  return tab.kind !== "dashboard";
}

/**
 * Maps a tab to the duplication action to run when duplicating it.
 */
export function resolveDuplicateTabAction(tab: AppTab): DuplicateTabAction {
  if (tab.kind === "terminal") {
    if (tab.hostId) return { kind: "ssh", hostId: tab.hostId };
    return { kind: "local-terminal", cwd: tab.cwd };
  }
  if (tab.kind === "sftp") {
    return { kind: "sftp", hostId: tab.sftpHostId };
  }
  return { kind: "none" };
}

/**
 * Maps a host-associated non-SFTP tab to an SFTP open action for that host.
 */
export function resolveTabSftpAction(tab: AppTab): TabSftpAction {
  if (tab.kind === "sftp") return { kind: "none" };
  const hostId = getTabHostId(tab);
  if (hostId) return { kind: "host-sftp", hostId };
  return { kind: "none" };
}

/**
 * Maps a tab to either its host-specific dashboard or the overview dashboard.
 */
export function resolveTabDashboardAction(tab: AppTab): TabDashboardAction {
  if (tab.kind === "dashboard") return { kind: "none" };
  const hostId = getTabHostId(tab);
  if (hostId) return { kind: "host-dashboard", hostId };
  return { kind: "overview-dashboard" };
}

/**
 * Maps a tab to host settings when tied to a host, or app settings otherwise.
 */
export function resolveTabSettingsAction(tab: AppTab): TabSettingsAction {
  const hostId = getTabHostId(tab);
  if (hostId) return { kind: "host-settings", hostId };
  return { kind: "app-settings" };
}
