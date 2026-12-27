import type { AppTab, Host, HostGroup } from "@/components/app/types";
import type { HostPollResult } from "@/lib/dashboardStore";

/**
 * Filters dashboard hosts across name, SSH identity, OS, tags, ancestor group names,
 * and polled IP address using whitespace-separated case-insensitive tokens.
 */
export function filterDashboardHosts(
  hosts: Host[],
  groups: HostGroup[],
  stats: Record<string, HostPollResult>,
  query: string,
): Host[] {
  const trimmed = query.trim().toLowerCase();
  if (!trimmed) return hosts;

  const tokens = trimmed.split(/\s+/).filter(Boolean);
  const groupById = new Map(groups.map((g) => [g.id, g]));

  const groupNamesFor = (groupId: string | null | undefined): string[] => {
    const names: string[] = [];
    const visited = new Set<string>();
    let curId = groupId ?? null;
    while (curId && !visited.has(curId)) {
      visited.add(curId);
      const group = groupById.get(curId);
      if (!group) break;
      names.push(group.name);
      curId = group.parentId;
    }
    return names;
  };

  return hosts.filter((h) => {
    const haystack = [
      h.name,
      h.hostname,
      h.user,
      `${h.user}@${h.hostname}`,
      `${h.hostname}:${h.port}`,
      h.os,
      ...(h.tags ?? []),
      ...groupNamesFor(h.groupId),
      stats[h.id]?.system?.ip ?? "",
    ]
      .join(" ")
      .toLowerCase();

    return tokens.every((token) => haystack.includes(token));
  });
}

/**
 * Returns a tab transition that focuses an existing dashboard tab for `host`
 * or appends a new closable dashboard tab if none is open yet.
 */
export function openOrFocusDashboardTab(
  tabs: AppTab[],
  host: Host,
  now = Date.now(),
): { tabs: AppTab[]; activeTabId: string } {
  const existing = tabs.find(
    (t) => t.kind === "dashboard" && t.dashboardHostId === host.id,
  );
  if (existing) {
    return { tabs, activeTabId: existing.id };
  }

  const id = `t-dash-${host.id}-${now}`;
  const title = host.name || host.hostname;
  const nextTab: AppTab = {
    id,
    kind: "dashboard",
    title,
    closable: true,
    dashboardHostId: host.id,
    dashboardHost: host,
    connectionLabel: `${host.user}@${host.hostname}:${host.port}`,
  };
  return { tabs: [...tabs, nextTab], activeTabId: id };
}
