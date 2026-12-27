import { call, subscribe, type UnlistenFn } from "./transport";

export type UpdatePhase =
  | "idle"
  | "checking"
  | "upToDate"
  | "available"
  | "downloading"
  | "ready"
  | "installing"
  | "error";

export interface UpdateInfo {
  version: string;
  currentVersion: string;
  notes: string | null;
  pubDate: string | null;
  releaseUrl: string;
  canAutoUpdate: boolean;
}

export interface UpdaterStatusSnapshot {
  phase: UpdatePhase;
  currentVersion: string;
  update: UpdateInfo | null;
  downloadedBytes: number;
  totalBytes: number | null;
  lastCheckedAt: string | null;
  error: string | null;
  interactive: boolean;
  skipped: boolean;
}

export interface UpdaterSettings {
  autoCheck: boolean;
  autoDownload: boolean;
  skippedVersion: string | null;
}

export function updaterGetStatus(): Promise<UpdaterStatusSnapshot> {
  return call<UpdaterStatusSnapshot>("updater_get_status");
}

export function updaterGetSettings(): Promise<UpdaterSettings> {
  return call<UpdaterSettings>("updater_get_settings");
}

export function updaterSetSettings(settings: UpdaterSettings): Promise<UpdaterSettings> {
  return call<UpdaterSettings>("updater_set_settings", { settings });
}

export function updaterCheck(interactive = true): Promise<UpdaterStatusSnapshot> {
  return call<UpdaterStatusSnapshot>("updater_check", { interactive });
}

export function updaterDownload(): Promise<UpdaterStatusSnapshot> {
  return call<UpdaterStatusSnapshot>("updater_download");
}

export function updaterInstallAndRestart(): Promise<void> {
  return call<void>("updater_install_and_restart");
}

export function updaterSkipVersion(version: string | null): Promise<UpdaterSettings> {
  return call<UpdaterSettings>("updater_skip_version", { version });
}

export function updaterOpenReleasePage(url?: string | null): Promise<void> {
  return call<void>("updater_open_release_page", { url: url ?? null });
}

export function onUpdaterStatus(
  handler: (status: UpdaterStatusSnapshot) => void,
): Promise<UnlistenFn> {
  return subscribe<UpdaterStatusSnapshot>("updater:status", (event) => handler(event.payload));
}

export function onUpdaterOpenDialog(handler: () => void): Promise<UnlistenFn> {
  return subscribe<void>("updater:open-dialog", () => handler());
}
