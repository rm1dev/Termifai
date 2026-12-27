import { describe, expect, test } from "bun:test";
import type { UpdaterStatusSnapshot } from "../src/lib/api/updater";
import {
  computeDownloadPercent,
  formatBytes,
  formatUpdateDate,
  shouldNotifyUpdate,
} from "../src/lib/updater-utils";

function makeSnapshot(overrides: Partial<UpdaterStatusSnapshot> = {}): UpdaterStatusSnapshot {
  return {
    phase: "available",
    currentVersion: "1.2.1",
    update: {
      version: "1.3.4",
      currentVersion: "1.2.1",
      notes: "Release notes",
      pubDate: "2026-12-26T20:00:00Z",
      releaseUrl: "https://github.com/rm1dev/termifai/releases/tag/1.3.4",
      canAutoUpdate: true,
    },
    downloadedBytes: 0,
    totalBytes: null,
    lastCheckedAt: "2026-12-27T08:00:00Z",
    error: null,
    interactive: false,
    skipped: false,
    ...overrides,
  };
}

describe("formatBytes", () => {
  test("formats byte ranges cleanly", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(-5)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024)).toBe("1.00 KB");
    expect(formatBytes(15 * 1024 * 1024)).toBe("15.0 MB");
    expect(formatBytes(120 * 1024 * 1024)).toBe("120 MB");
  });
});

describe("computeDownloadPercent", () => {
  test("handles missing totals and clamps bounds", () => {
    expect(computeDownloadPercent(1024, null)).toBeNull();
    expect(computeDownloadPercent(1024, 0)).toBeNull();
    expect(computeDownloadPercent(0, 100)).toBe(0);
    expect(computeDownloadPercent(50, 200)).toBe(25);
    expect(computeDownloadPercent(250, 200)).toBe(100);
  });
});

describe("shouldNotifyUpdate", () => {
  test("waits for ready when autoDownload is enabled in background", () => {
    const available = makeSnapshot({ phase: "available", interactive: false });
    expect(shouldNotifyUpdate(available, true, null)).toEqual({
      notify: false,
      key: null,
      kind: null,
    });

    const ready = makeSnapshot({ phase: "ready", interactive: false });
    expect(shouldNotifyUpdate(ready, true, null)).toEqual({
      notify: true,
      key: "1.3.4:ready",
      kind: "ready",
    });
  });

  test("notifies on available when autoDownload is disabled or fallback is manual", () => {
    const available = makeSnapshot({ phase: "available", interactive: false });
    expect(shouldNotifyUpdate(available, false, null)).toEqual({
      notify: true,
      key: "1.3.4:available",
      kind: "available",
    });

    const manual = makeSnapshot({
      phase: "available",
      interactive: false,
      update: { ...makeSnapshot().update!, canAutoUpdate: false },
    });
    expect(shouldNotifyUpdate(manual, true, null)).toEqual({
      notify: true,
      key: "1.3.4:available",
      kind: "available",
    });
  });

  test("suppresses skipped versions and deduplicates repeated events", () => {
    const skipped = makeSnapshot({ phase: "ready", skipped: true });
    expect(shouldNotifyUpdate(skipped, true, null)).toEqual({
      notify: false,
      key: null,
      kind: null,
    });

    const ready = makeSnapshot({ phase: "ready" });
    expect(shouldNotifyUpdate(ready, true, "1.3.4:ready")).toEqual({
      notify: false,
      key: "1.3.4:ready",
      kind: "ready",
    });
  });
});

describe("formatUpdateDate", () => {
  test("formats valid ISO dates and ignores invalid values", () => {
    expect(formatUpdateDate(null)).toBeNull();
    expect(formatUpdateDate("not-a-date")).toBeNull();
    const formatted = formatUpdateDate("2026-12-26T20:00:00Z");
    expect(formatted).not.toBeNull();
    expect(formatted).toContain("2026");
  });
});
