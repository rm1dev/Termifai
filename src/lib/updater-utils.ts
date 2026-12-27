import type { UpdaterStatusSnapshot } from "./api/updater";

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }
  const decimals = unitIndex === 0 ? 0 : value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(decimals)} ${units[unitIndex]}`;
}

export function computeDownloadPercent(downloaded: number, total: number | null): number | null {
  if (total === null || !Number.isFinite(total) || total <= 0) return null;
  if (!Number.isFinite(downloaded) || downloaded <= 0) return 0;
  return Math.min(100, Math.max(0, Math.round((downloaded / total) * 100)));
}

export interface UpdateNotificationDecision {
  notify: boolean;
  key: string | null;
  kind: "ready" | "available" | null;
}

export function shouldNotifyUpdate(
  status: UpdaterStatusSnapshot,
  autoDownload: boolean,
  notifiedKey: string | null,
): UpdateNotificationDecision {
  const update = status.update;
  if (!update || status.skipped) {
    return { notify: false, key: null, kind: null };
  }

  let kind: "ready" | "available" | null = null;
  if (status.phase === "ready") {
    kind = "ready";
  } else if (status.phase === "available") {
    const waitingForBackgroundDownload =
      autoDownload && update.canAutoUpdate && !status.interactive;
    if (!waitingForBackgroundDownload) {
      kind = "available";
    }
  }

  if (!kind) {
    return { notify: false, key: null, kind: null };
  }

  const key = `${update.version}:${kind}`;
  if (key === notifiedKey) {
    return { notify: false, key, kind };
  }

  return { notify: true, key, kind };
}

export function formatUpdateDate(iso: string | null | undefined): string | null {
  if (!iso) return null;
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return null;
  return date.toLocaleDateString(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}
