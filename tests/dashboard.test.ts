import { expect, test } from "bun:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { AppTab, Host, HostGroup } from "../src/components/app/types";
import { TabIcon } from "../src/components/app/TabIcon";
import {
  filterDashboardHosts,
  openOrFocusDashboardTab,
} from "../src/features/dashboard/dashboard-utils";
import {
  DashboardStore,
  type DashboardTransport,
  type HostPollResult,
} from "../src/lib/dashboardStore";

const makeHost = (overrides: Partial<Host> = {}): Host => ({
  id: "h-1",
  name: "Web Prod",
  user: "deploy",
  hostname: "web-01.example.com",
  port: 22,
  os: "ubuntu",
  tags: ["production", "nginx"],
  groupId: "g-child",
  ...overrides,
});

const makePoll = (hostId: string, ip: string): HostPollResult => ({
  hostId,
  ok: true,
  system: {
    cpuPct: 12,
    cpuCores: [],
    memTotalKb: 1024,
    memUsedKb: 512,
    memCachedKb: 128,
    swapTotalKb: 0,
    swapUsedKb: 0,
    diskTotalKb: 1024,
    diskUsedKb: 256,
    diskReadRate: 0,
    diskWriteRate: 0,
    diskIops: 0,
    diskReadLatencyMs: 0,
    diskWriteLatencyMs: 0,
    diskDev: "sda",
    load1m: 0.1,
    load5m: 0.1,
    load15m: 0.1,
    uptimeSecs: 120,
    netRxRate: 0,
    netTxRate: 0,
    netIface: "eth0",
    cores: 4,
    ip,
  },
  containerSummary: null,
  containers: null,
  processes: null,
  error: null,
  latencyMs: 14,
});

function createMockTransport() {
  const calls: Array<{ cmd: string; args?: Record<string, unknown> }> = [];
  const handlers = new Map<string, Array<(event: { payload: unknown }) => void>>();

  const transport: DashboardTransport = {
    call: async <T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T> => {
      calls.push({ cmd, args });
      return undefined as T;
    },
    subscribe: async <T>(
      event: string,
      handler: (event: { payload: T }) => void,
    ): Promise<() => void> => {
      const list = handlers.get(event) ?? [];
      const wrapped = handler as (event: { payload: unknown }) => void;
      list.push(wrapped);
      handlers.set(event, list);
      return () => {
        const next = (handlers.get(event) ?? []).filter((fn) => fn !== wrapped);
        handlers.set(event, next);
      };
    },
  };

  const emit = (event: string, payload: unknown) => {
    for (const fn of handlers.get(event) ?? []) {
      fn({ payload });
    }
  };

  const flush = async () => {
    await Promise.resolve();
    await Promise.resolve();
  };

  return { transport, calls, emit, flush };
}

test("filterDashboardHosts returns original list on blank or whitespace queries", () => {
  const hosts = [makeHost({ id: "h-1" }), makeHost({ id: "h-2", name: "DB" })];
  expect(filterDashboardHosts(hosts, [], {}, "")).toBe(hosts);
  expect(filterDashboardHosts(hosts, [], {}, "   \t ")).toBe(hosts);
});

test("filterDashboardHosts matches name, SSH address, port, OS, tags, nested groups, and IP", () => {
  const groups: HostGroup[] = [
    { id: "g-root", name: "Cloud", parentId: null },
    { id: "g-child", name: "Europe", parentId: "g-root" },
    { id: "g-db", name: "Databases", parentId: null },
  ];
  const web = makeHost({
    id: "h-web",
    name: "Web Edge",
    user: "ubuntu",
    hostname: "edge.internal",
    port: 2222,
    os: "ubuntu",
    tags: ["edge", "public"],
    groupId: "g-child",
  });
  const db = makeHost({
    id: "h-db",
    name: "Postgres Primary",
    user: "postgres",
    hostname: "db-01.internal",
    port: 5432,
    os: "debian",
    tags: ["storage"],
    groupId: "g-db",
  });
  const hosts = [web, db];
  const stats = {
    "h-web": makePoll("h-web", "10.10.0.42"),
    "h-db": makePoll("h-db", "10.20.0.99"),
  };

  expect(filterDashboardHosts(hosts, groups, stats, "edge")).toEqual([web]);
  expect(filterDashboardHosts(hosts, groups, stats, "ubuntu@edge.internal")).toEqual([web]);
  expect(filterDashboardHosts(hosts, groups, stats, "edge.internal:2222")).toEqual([web]);
  expect(filterDashboardHosts(hosts, groups, stats, "debian")).toEqual([db]);
  expect(filterDashboardHosts(hosts, groups, stats, "storage")).toEqual([db]);
  expect(filterDashboardHosts(hosts, groups, stats, "europe")).toEqual([web]);
  expect(filterDashboardHosts(hosts, groups, stats, "cloud")).toEqual([web]);
  expect(filterDashboardHosts(hosts, groups, stats, "10.20.0.99")).toEqual([db]);
  expect(filterDashboardHosts(hosts, groups, stats, "cloud edge 10.10.0.42")).toEqual([web]);
  expect(filterDashboardHosts(hosts, groups, stats, "cloud postgres")).toEqual([]);
});

test("filterDashboardHosts guards against cyclic parentId chains in groups", () => {
  const cyclicGroups: HostGroup[] = [
    { id: "g-a", name: "Alpha", parentId: "g-b" },
    { id: "g-b", name: "Beta", parentId: "g-a" },
  ];
  const host = makeHost({ id: "h-1", groupId: "g-a" });

  expect(filterDashboardHosts([host], cyclicGroups, {}, "beta")).toEqual([host]);
  expect(filterDashboardHosts([host], cyclicGroups, {}, "nonexistent")).toEqual([]);
});

test("openOrFocusDashboardTab creates a closable dashboard tab and focuses existing ones", () => {
  const initialTabs: AppTab[] = [
    { id: "t-vaults", kind: "vaults", title: "Hosts", closable: false },
    { id: "t-ssh-1", kind: "terminal", title: "Web Prod", closable: true, hostId: "h-1" },
    { id: "t-sftp-1", kind: "sftp", title: "Web Prod", closable: true, sftpHostId: "h-1" },
  ];
  const host1 = makeHost({ id: "h-1", name: "Web Prod", user: "deploy", hostname: "web.local", port: 22 });
  const host2 = makeHost({ id: "h-2", name: "", user: "root", hostname: "db.local", port: 2222 });

  const opened1 = openOrFocusDashboardTab(initialTabs, host1, 1000);
  expect(opened1.activeTabId).toBe("t-dash-h-1-1000");
  expect(opened1.tabs).toHaveLength(4);
  expect(opened1.tabs[3]).toEqual({
    id: "t-dash-h-1-1000",
    kind: "dashboard",
    title: "Web Prod",
    closable: true,
    dashboardHostId: "h-1",
    dashboardHost: host1,
    connectionLabel: "deploy@web.local:22",
  });

  // Focusing the same host preserves tabs array reference and does not duplicate
  const refocused = openOrFocusDashboardTab(opened1.tabs, host1, 2000);
  expect(refocused.tabs).toBe(opened1.tabs);
  expect(refocused.activeTabId).toBe("t-dash-h-1-1000");

  // Opening a second host appends a second dashboard tab without touching SSH/SFTP tabs
  const opened2 = openOrFocusDashboardTab(opened1.tabs, host2, 3000);
  expect(opened2.tabs).toHaveLength(5);
  expect(opened2.activeTabId).toBe("t-dash-h-2-3000");
  expect(opened2.tabs[4].title).toBe("db.local");
  expect(opened2.tabs[4].connectionLabel).toBe("root@db.local:2222");
  expect(opened2.tabs.filter((t) => t.hostId === "h-1")).toHaveLength(1);
  expect(opened2.tabs.filter((t) => t.sftpHostId === "h-1")).toHaveLength(1);
});

test("TabIcon renders dashboard tabs with cyan icon and supports Homai indicator", () => {
  const dashTab: AppTab = {
    id: "t-dash-h-1",
    kind: "dashboard",
    title: "Web Prod",
    closable: true,
    dashboardHostId: "h-1",
  };

  const closedHtml = renderToStaticMarkup(createElement(TabIcon, { tab: dashTab, homaiOpen: false }));
  expect(closedHtml).toContain("text-[var(--color-brand-cyan)]");
  expect(closedHtml).not.toContain("data-homai-open");

  const openHtml = renderToStaticMarkup(createElement(TabIcon, { tab: dashTab, homaiOpen: true }));
  expect(openHtml).toContain("text-[var(--color-brand-cyan)]");
  expect(openHtml).toContain('data-homai-open="true"');
  expect(openHtml).toContain("homai-animated-icon");
  expect(openHtml).toContain("text-[var(--color-brand-yellow)]");
});

test("DashboardStore acquireDetail connects untracked host, polls detail, and disconnects on release", async () => {
  const { transport, calls, flush } = createMockTransport();
  const store = new DashboardStore(transport, 60_000);
  const release = store.acquireDetail("h-standalone");

  try {
    await flush();

    expect(calls).toContainEqual({
      cmd: "dashboard_connect",
      args: { hostIds: ["h-standalone"] },
    });
    expect(calls).toContainEqual({
      cmd: "dashboard_watch_containers",
      args: { hostId: "h-standalone", watch: true },
    });
    expect(calls).toContainEqual({
      cmd: "dashboard_poll",
      args: { wantProcesses: true, wantContainers: true, hostId: "h-standalone" },
    });
  } finally {
    release();
    store.reconcile([]);
  }

  expect(calls).toContainEqual({
    cmd: "dashboard_disconnect",
    args: { hostIds: ["h-standalone"] },
  });
});

test("DashboardStore reconcile does not disconnect a host held by an active detail tab", async () => {
  const { transport, calls, flush } = createMockTransport();
  const store = new DashboardStore(transport, 60_000);
  let release: (() => void) | null = null;

  try {
    store.reconcile(["h-1", "h-2"]);
    await flush();

    release = store.acquireDetail("h-2");
    calls.length = 0;

    // Overview removes h-2 (e.g. overview closed or host toggled off in overview),
    // but detail tab still holds h-2.
    store.reconcile(["h-1"]);
    await flush();

    const disconnectsBeforeRelease = calls.filter((c) => c.cmd === "dashboard_disconnect");
    expect(disconnectsBeforeRelease).toEqual([]);

    release();
    release = null;
    await flush();

    expect(calls).toContainEqual({
      cmd: "dashboard_disconnect",
      args: { hostIds: ["h-2"] },
    });
  } finally {
    release?.();
    store.reconcile([]);
  }
});

test("DashboardStore ref-counts concurrent acquireDetail holders and stops watching only after last release", async () => {
  const { transport, calls, flush } = createMockTransport();
  const store = new DashboardStore(transport, 60_000);
  let releaseA: (() => void) | null = null;
  let releaseB: (() => void) | null = null;

  try {
    store.reconcile(["h-1"]);
    await flush();
    calls.length = 0;

    releaseA = store.acquireDetail("h-1");
    releaseB = store.acquireDetail("h-1");
    await flush();

    const watchTrueCalls = calls.filter(
      (c) => c.cmd === "dashboard_watch_containers" && c.args?.watch === true,
    );
    expect(watchTrueCalls).toHaveLength(1);

    calls.length = 0;
    releaseA();
    // Releasing twice on the same handle must be a no-op
    releaseA();
    releaseA = null;
    await flush();

    expect(
      calls.filter((c) => c.cmd === "dashboard_watch_containers" && c.args?.watch === false),
    ).toHaveLength(0);

    releaseB();
    releaseB = null;
    await flush();

    expect(calls).toContainEqual({
      cmd: "dashboard_watch_containers",
      args: { hostId: "h-1", watch: false },
    });
    expect(calls.filter((c) => c.cmd === "dashboard_disconnect")).toHaveLength(0);
  } finally {
    releaseA?.();
    releaseB?.();
    store.reconcile([]);
  }
});

test("DashboardStore restarts container watch and polls when dash:status transitions to online for active detail", async () => {
  const { transport, calls, emit, flush } = createMockTransport();
  const store = new DashboardStore(transport, 60_000);
  let release: (() => void) | null = null;

  try {
    release = store.acquireDetail("h-1");
    await flush();
    calls.length = 0;

    emit("dash:status", { hostId: "h-1", phase: "reconnecting", error: null });
    emit("dash:status", { hostId: "h-1", phase: "online", error: null });
    await flush();

    expect(store.getHostStatus("h-1")?.phase).toBe("online");
    expect(calls).toContainEqual({
      cmd: "dashboard_watch_containers",
      args: { hostId: "h-1", watch: true },
    });
    expect(calls).toContainEqual({
      cmd: "dashboard_poll",
      args: { wantProcesses: true, wantContainers: true, hostId: "h-1" },
    });
  } finally {
    release?.();
    store.reconcile([]);
  }
});

test("DashboardStore reconnect invokes dashboard_reconnect and skips empty arrays", async () => {
  const { transport, calls, flush } = createMockTransport();
  const store = new DashboardStore(transport, 60_000);

  store.reconnect([]);
  await flush();
  expect(calls).toEqual([]);

  store.reconnect(["h-1", "h-2"]);
  await flush();
  expect(calls).toEqual([
    {
      cmd: "dashboard_reconnect",
      args: { hostIds: ["h-1", "h-2"] },
    },
  ]);
});
