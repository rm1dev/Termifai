import { memo, useEffect, useId, useMemo, useRef, useState } from "react";
import { listHosts } from "@/lib/api/hosts";
import { HOSTS_CHANGED_EVENT } from "@/lib/api/bastion";
import {
  Activity,
  ArrowDownToLine,
  ArrowLeft,
  ArrowUpFromLine,
  ChevronRight,
  Clock,
  Container,
  Cpu,
  Download,
  ExternalLink,
  Folder,
  HardDrive,
  List,
  Network,
  Search,
  Server,
  Upload,
  X,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { CardHeader, CardTitle } from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import {
  Area,
  AreaChart,
  CartesianGrid,
  Cell,
  Pie,
  PieChart,
  PolarAngleAxis,
  RadialBar,
  RadialBarChart,
  ResponsiveContainer,
  Tooltip as RTooltip,
  XAxis,
  YAxis,
} from "recharts";
import type { Host, HostGroup } from "@/components/app/types";
import { useDashboard, useHostDetail, fmtBytes, fmtUptime, type HostStatusEntry, type HostPhase, type ContainerSummary, type CoreMetrics } from "@/lib/dashboard";
import { filterDashboardHosts } from "./dashboard-utils";

function CircularGauge({ value, label }: { value: number; label: string }) {
  const r = 24;
  const c = 2 * Math.PI * r;
  const offset = c - (value / 100) * c;
  const baseColor = label === "RAM" ? "var(--color-brand-yellow)" : "var(--color-brand-cyan)";
  const strokeColor = value >= 90 ? "var(--color-brand-red)" : value >= 80 ? "var(--color-brand-orange)" : baseColor;
  return (
    <div className="flex w-16 flex-col items-center gap-1">
      <span className="text-[9px] font-semibold uppercase tracking-wider text-muted-foreground">{label}</span>
      <div className="relative flex h-14 w-14 items-center justify-center">
        <svg width="56" height="56" viewBox="0 0 56 56" className="absolute inset-0 -rotate-90">
        <circle cx="28" cy="28" r={r} stroke="var(--color-border)" strokeWidth="5" fill="none" />
        <circle
          cx="28"
          cy="28"
          r={r}
          stroke={strokeColor}
          strokeWidth="5"
          fill="none"
          strokeLinecap="round"
          strokeDasharray={c}
          strokeDashoffset={offset}
          style={{ transition: "stroke-dashoffset 0.5s ease" }}
        />
      </svg>
        <span className="relative z-10 text-sm font-bold leading-none text-foreground">{value}%</span>
      </div>
    </div>
  );
}

function ringGaugeColor(pct: number): { from: string; to: string } {
  // cyan(210°) → yellow(85°) → orange(42°) → red #ff5f57
  const bands = [
    { at: 45,  from: "oklch(0.78 0.14 210)", to: "oklch(0.58 0.14 210)" },
    { at: 70,  from: "oklch(0.92 0.16 85)",  to: "oklch(0.72 0.16 85)"  },
    { at: 85,  from: "oklch(0.64 0.18 42)",  to: "oklch(0.48 0.18 42)"  },
    { at: 100, from: "#ff5f57",               to: "#c0120a"               },
  ];
  const band = bands.find((b) => pct <= b.at) ?? bands[bands.length - 1];
  return { from: band.from, to: band.to };
}

function RingGauge({
  value,
  label,
  gradientId,
  from,
  to,
  size = 56,
  stroke = 6,
}: {
  value: number;
  label: string;
  gradientId: string;
  from?: string;
  to?: string;
  size?: number;
  stroke?: number;
}) {
  const r = (size - stroke) / 2;
  const c = 2 * Math.PI * r;
  const pct = Math.max(0, Math.min(100, value));
  const offset = c - (pct / 100) * c;
  const colors = ringGaugeColor(pct);
  const colorFrom = from ?? colors.from;
  const colorTo = to ?? colors.to;
  return (
    <div className="flex flex-col items-center gap-1">
      <span className="text-[9px] font-bold uppercase tracking-[0.12em] text-muted-foreground">
        {label}
      </span>
      <div className="relative" style={{ width: size, height: size }}>
        <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} className="-rotate-90">
          <defs>
            <linearGradient id={gradientId} x1="0%" y1="0%" x2="100%" y2="100%">
              <stop offset="0%" stopColor={colorFrom} />
              <stop offset="100%" stopColor={colorTo} />
            </linearGradient>
          </defs>
          <circle
            cx={size / 2}
            cy={size / 2}
            r={r}
            stroke="color-mix(in oklab, var(--color-border) 70%, transparent)"
            strokeWidth={stroke}
            fill="none"
          />
          <circle
            cx={size / 2}
            cy={size / 2}
            r={r}
            stroke={`url(#${gradientId})`}
            strokeWidth={stroke}
            fill="none"
            strokeLinecap="round"
            strokeDasharray={c}
            strokeDashoffset={offset}
            style={{ transition: "stroke-dashoffset 0.6s ease" }}
          />
        </svg>
        <div className="absolute inset-0 flex items-center justify-center">
          <span className="font-mono text-[13px] font-bold tabular-nums text-foreground">
            {Math.round(pct)}
            <span className="text-[9px] text-muted-foreground">%</span>
          </span>
        </div>
      </div>
    </div>
  );
}

function IoStat({
  label,
  rows,
}: {
  label: string;
  rows: { icon: React.ComponentType<{ className?: string }>; value: string; unit: string; letter?: string }[];
}) {
  // The outer div claims an equal share of the row (flex-1) while the inner block is
  // content-sized and centered inside it — leftover space splits evenly on both sides
  // instead of piling up to the right of left-aligned text.
  return (
    <div className="flex min-w-0 flex-1 justify-center">
      <div className="flex min-w-0 flex-col gap-1">
        <span className="text-[9px] font-bold uppercase tracking-[0.12em] text-muted-foreground">
          {label}
        </span>
        <div className="flex min-w-0 flex-col gap-0.5">
        {rows.map((r, i) => {
          const Icon = r.icon;
          return (
            <div key={i} className="flex min-w-0 items-center gap-1 font-mono tabular-nums">
              {r.letter ? (
                <span className="flex h-3 w-3 shrink-0 items-center justify-center rounded-full border border-border text-[7px] font-bold text-muted-foreground">
                  {r.letter}
                </span>
              ) : (
                <Icon className="h-2.5 w-2.5 shrink-0 text-muted-foreground" />
              )}
              <span className="truncate text-[10px] font-bold text-foreground">{r.value}</span>
              <span className="shrink-0 text-[9px] text-muted-foreground">{r.unit}</span>
            </div>
          );
        })}
        </div>
      </div>
    </div>
  );
}





function statusDotClass(phase: HostPhase): string {
  switch (phase) {
    case "online":
      return "bg-[oklch(0.65_0.18_145)]";
    case "offline":
      return "bg-[oklch(0.65_0.2_25)]";
    case "reconnecting":
      return "bg-[var(--color-brand-orange)] animate-pulse";
    default:
      return "bg-muted-foreground/40 animate-pulse"; // connecting
  }
}

function latencyColor(ms: number): string {
  if (ms < 100) return "text-[oklch(0.65_0.18_145)]";
  if (ms < 300) return "text-[var(--color-brand-yellow)]";
  return "text-[var(--color-brand-orange)]";
}

function statusLabel(phase: HostPhase, hostStatus?: HostStatusEntry): string {
  switch (phase) {
    case "online":
      return hostStatus?.latencyMs != null ? `${Math.round(hostStatus.latencyMs)} ms` : "Online";
    case "offline":
      return "Offline";
    case "reconnecting":
      return "Reconnecting…";
    default:
      return "Connecting…";
  }
}

/** Running/stopped container counts on the overview card — container health is often more
 *  urgent than host-level CPU/RAM, so it's surfaced here instead of only in detail view. */
function ContainerSummaryBadge({ summary }: { summary: ContainerSummary }) {
  const hasStopped = summary.stopped > 0;
  return (
    <span
      className={`flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] font-bold tabular-nums ${
        hasStopped
          ? "bg-[color-mix(in_oklab,var(--color-brand-orange)_16%,transparent)] text-[var(--color-brand-orange)]"
          : "bg-[color-mix(in_oklab,var(--color-brand-green)_14%,transparent)] text-[var(--color-brand-green)]"
      }`}
      title={`${summary.running} running, ${summary.stopped} stopped`}
    >
      <Container className="h-3 w-3" />
      {summary.running}
      {hasStopped && <span className="opacity-70">/{summary.stopped}↓</span>}
    </span>
  );
}

export function DashboardView({
  onOpenHostTab,
}: {
  onOpenHostTab?: (host: Host) => void;
} = {}) {
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [hosts, setHosts] = useState<Host[]>([]);
  const [groups, setGroups] = useState<HostGroup[]>([]);
  const [hostsLoaded, setHostsLoaded] = useState(false);

  // Load hosts that have showStatusInDashboard enabled
  useEffect(() => {
    let cancelled = false;
    const loadHosts = () => {
      listHosts()
        .then((v) => {
          if (cancelled) return;
          setHosts(v.hosts.filter((h) => h.showStatusInDashboard !== false));
          setGroups(v.groups || []);
          setHostsLoaded(true);
        })
        .catch(console.error);
    };
    loadHosts();
    window.addEventListener(HOSTS_CHANGED_EVENT, loadHosts);
    return () => {
      cancelled = true;
      window.removeEventListener(HOSTS_CHANGED_EVENT, loadHosts);
    };
  }, []);

  const hostIds = hosts.map((h) => h.id);
  // Pass null until the host list has actually loaded — an empty array during that
  // window would otherwise look like "all hosts were removed" to the store.
  const { stats, status, reconnect } = useDashboard(hostsLoaded ? hostIds : null);

  const filteredHosts = useMemo(
    () => filterDashboardHosts(hosts, groups, stats, searchQuery),
    [hosts, groups, stats, searchQuery],
  );
  const normalizedQuery = searchQuery.trim();

  if (selectedId) {
    const selectedHost = hosts.find((h) => h.id === selectedId);
    if (selectedHost) {
      return (
        <HostDashboardView
          key={selectedHost.id}
          host={selectedHost}
          hostStatus={status[selectedId]}
          onBack={() => setSelectedId(null)}
          onOpenInNewTab={
            onOpenHostTab
              ? () => {
                  onOpenHostTab(selectedHost);
                  setSelectedId(null);
                }
              : undefined
          }
        />
      );
    }
  }

  const renderHostCard = (host: Host) => {
    const poll = stats[host.id];
    const hostStatus = status[host.id];
    const phase: HostPhase = hostStatus?.phase ?? "connecting";
    const sys = poll?.system ?? null;
    const containerSummary = poll?.containerSummary ?? null;

    return (
      <div
        key={host.id}
        role="button"
        tabIndex={0}
        onClick={(e) => {
          if ((e.metaKey || e.ctrlKey) && onOpenHostTab) {
            e.preventDefault();
            onOpenHostTab(host);
            return;
          }
          setSelectedId(host.id);
        }}
        onMouseDown={(e) => {
          if (e.button === 1 && onOpenHostTab) {
            e.preventDefault();
          }
        }}
        onAuxClick={(e) => {
          if (e.button === 1 && onOpenHostTab) {
            e.preventDefault();
            onOpenHostTab(host);
          }
        }}
        onKeyDown={(e) => {
          if (e.target !== e.currentTarget) return;
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            if ((e.metaKey || e.ctrlKey) && onOpenHostTab) {
              onOpenHostTab(host);
            } else {
              setSelectedId(host.id);
            }
          }
        }}
        title={phase === "offline" ? (hostStatus?.error ?? undefined) : undefined}
        className="cursor-pointer rounded-xl border border-border bg-[var(--color-surface)] p-4 text-left transition hover:border-primary/60 hover:bg-[var(--color-surface)]/80 focus:outline-none focus:ring-2 focus:ring-primary/40"
      >
        {/* Header */}
        <div className="flex items-center justify-between gap-2">
          <div className="flex min-w-0 items-center gap-2">
            <span className="truncate text-sm font-semibold text-foreground">{host.name}</span>
            {containerSummary && <ContainerSummaryBadge summary={containerSummary} />}
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <span className={`h-2 w-2 rounded-full ${statusDotClass(phase)}`} />
            <span
              className={`text-xs font-mono tabular-nums ${
                phase === "online" && hostStatus?.latencyMs != null
                  ? latencyColor(hostStatus.latencyMs)
                  : "text-muted-foreground"
              }`}
            >
              {statusLabel(phase, hostStatus)}
            </span>
            {onOpenHostTab && (
              <button
                type="button"
                title="Open dashboard in new tab"
                aria-label={`Open ${host.name} dashboard in new tab`}
                onClick={(e) => {
                  e.stopPropagation();
                  onOpenHostTab(host);
                }}
                className="ml-0.5 flex h-6 w-6 items-center justify-center rounded-md text-muted-foreground/70 transition-colors hover:bg-[var(--color-surface-2)] hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
              >
                <ExternalLink className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
        </div>

        {/* Specs from real system data — zeroed placeholders before the first poll */}
        <div className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-[11px] text-muted-foreground">
          <span className="flex items-center gap-1"><Cpu className="h-3 w-3" /> {sys?.cores ?? 0} Cores</span>
          <span className="flex items-center gap-1"><Activity className="h-3 w-3" /> {fmtBytes((sys?.memTotalKb ?? 0) * 1024)}</span>
          <span className="flex items-center gap-1"><HardDrive className="h-3 w-3" /> {fmtBytes((sys?.diskTotalKb ?? 0) * 1024)}</span>
          <span className="flex items-center gap-1"><Clock className="h-3 w-3" /> {sys ? fmtUptime(sys.uptimeSecs) : "0m"}</span>
        </div>

        {/* Gauges — always rendered at full structure, zeroed until the first poll lands */}
        <div className="mt-4 flex items-start gap-3">
          <RingGauge value={sys?.cpuPct ?? 0} label="CPU" gradientId={`g-dash-cpu-${host.id}`} size={48} />
          <RingGauge
            value={sys && sys.memTotalKb > 0 ? (sys.memUsedKb / sys.memTotalKb) * 100 : 0}
            label="RAM"
            gradientId={`g-dash-ram-${host.id}`}
            size={48}
          />
          <RingGauge
            value={sys && sys.diskTotalKb > 0 ? (sys.diskUsedKb / sys.diskTotalKb) * 100 : 0}
            label="Disk"
            gradientId={`g-dash-disk-${host.id}`}
            size={48}
          />
          <IoStat
            label="Network"
            rows={[
              { icon: ArrowDownToLine, value: fmtBytes(sys?.netRxRate ?? 0), unit: "/s" },
              { icon: ArrowUpFromLine, value: fmtBytes(sys?.netTxRate ?? 0), unit: "/s" },
            ]}
          />
          <IoStat
            label="Disk I/O"
            rows={[
              { letter: "R", icon: ArrowDownToLine, value: fmtBytes(sys?.diskReadRate ?? 0), unit: "/s" },
              { letter: "W", icon: ArrowUpFromLine, value: fmtBytes(sys?.diskWriteRate ?? 0), unit: "/s" },
            ]}
          />
        </div>
      </div>
    );
  };

  const hasHostsInGroup = (gId: string): boolean => {
    if (filteredHosts.some(h => h.groupId === gId)) return true;
    const subs = groups.filter(g => g.parentId === gId);
    return subs.some(sub => hasHostsInGroup(sub.id));
  };

  const renderGroupDashboard = (groupId: string | null, depth: number): React.ReactNode => {
    const subGroups = groups.filter(g => g.parentId === groupId);
    const groupHosts = filteredHosts.filter(h => groupId ? h.groupId === groupId : !h.groupId);

    const hasSubgroupContent = subGroups.some(sg => hasHostsInGroup(sg.id));
    const hasDirectHosts = groupHosts.length > 0;

    if (!hasSubgroupContent && !hasDirectHosts) return null;

    return (
      <div key={groupId || "root"} className={groupId ? "mb-6" : ""}>
        {groupId && (
          <div 
            className="flex items-center gap-1.5 mb-2.5 mt-4 text-[10px] font-bold tracking-wider text-muted-foreground/80 uppercase"
            style={{ marginLeft: `${Math.max(0, depth - 1) * 8}px` }}
          >
            <Folder className="h-3.5 w-3.5 text-[oklch(0.7_0.13_230)] shrink-0" />
            <span>{groups.find(g => g.id === groupId)?.name}</span>
          </div>
        )}

        {hasDirectHosts && (
          <div 
            className="grid gap-4 [grid-template-columns:repeat(auto-fill,minmax(min(340px,100%),1fr))]"
            style={{ marginLeft: `${depth * 8}px` }}
          >
            {groupHosts.map(host => renderHostCard(host))}
          </div>
        )}

        {subGroups.map(sg => renderGroupDashboard(sg.id, depth + 1))}
      </div>
    );
  };

  const total = hosts.length;
  const online = hosts.filter((h) => status[h.id]?.phase === "online").length;
  const offlineHosts = hosts.filter((h) => status[h.id]?.phase === "offline");
  const offline = offlineHosts.length;

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col">
      {/* Search bar */}
      <div className="flex items-center gap-2 border-b border-border px-4 py-3">
        <div className="flex h-9 flex-1 items-center gap-2 rounded-md border border-border bg-[var(--color-surface)] px-3 focus-within:ring-2 focus-within:ring-ring/40">
          <Search className="h-4 w-4 shrink-0 text-muted-foreground" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape" && searchQuery) {
                e.stopPropagation();
                setSearchQuery("");
              }
            }}
            placeholder="Search hosts by name, hostname, user, IP, tag, or group…"
            aria-label="Search dashboard hosts"
            className="h-full min-w-0 flex-1 bg-transparent text-sm text-foreground placeholder:text-muted-foreground focus:outline-none"
          />
          {normalizedQuery && (
            <span className="shrink-0 font-mono text-xs tabular-nums text-muted-foreground">
              {filteredHosts.length}/{hosts.length}
            </span>
          )}
          {searchQuery && (
            <button
              type="button"
              onClick={() => setSearchQuery("")}
              aria-label="Clear search"
              className="flex h-5 w-5 shrink-0 items-center justify-center rounded text-muted-foreground hover:bg-[var(--color-surface-2)] hover:text-foreground"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      </div>

      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto p-5">
        {/* Summary stats */}
        <div className="mb-5 grid grid-cols-3 gap-2 sm:gap-4">
          <div className="rounded-xl border border-border bg-[var(--color-surface)] p-4">
            <div className="text-xs text-muted-foreground">Total Servers</div>
            <div className="mt-1 flex items-center gap-2">
              <span className="h-2.5 w-2.5 rounded-full bg-[oklch(0.65_0.15_230)]" />
              <span className="text-xl font-bold text-foreground">{total}</span>
            </div>
          </div>
          <div className="rounded-xl border border-border bg-[var(--color-surface)] p-4">
            <div className="text-xs text-muted-foreground">Online Servers</div>
            <div className="mt-1 flex items-center gap-2">
              <span className="h-2.5 w-2.5 rounded-full bg-[oklch(0.65_0.18_145)]" />
              <span className="text-xl font-bold text-foreground">{online}</span>
            </div>
          </div>
          <div className="rounded-xl border border-border bg-[var(--color-surface)] p-4">
            <div className="text-xs text-muted-foreground">Offline Servers</div>
            <div className="mt-1 flex items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <span className="h-2.5 w-2.5 rounded-full bg-[oklch(0.65_0.2_25)]" />
                <span className="text-xl font-bold text-foreground">{offline}</span>
              </div>
              {offline > 0 && (
                <Button
                  variant="outline"
                  size="sm"
                  className="h-7 px-2.5 text-xs"
                  onClick={() => reconnect(offlineHosts.map((h) => h.id))}
                >
                  Reconnect
                </Button>
              )}
            </div>
          </div>
        </div>

        {hostsLoaded && hosts.length === 0 ? (
          <div className="flex flex-1 items-center justify-center text-center text-sm text-muted-foreground">
            No hosts configured for dashboard display.
            <br />
            Enable "Show in Dashboard" in host settings.
          </div>
        ) : hostsLoaded && filteredHosts.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-3 rounded-xl border border-dashed border-border p-10 text-center text-sm text-muted-foreground">
            <span>No hosts match "{normalizedQuery}"</span>
            <Button variant="outline" size="sm" onClick={() => setSearchQuery("")}>
              Clear search
            </Button>
          </div>
        ) : (
          /* Server cards */
          renderGroupDashboard(null, 0)
        )}
      </div>
    </div>
  );
}

/* ---------------- Host detail dashboard ---------------- */

function thresholdColor(value: number, base: string) {
  if (value >= 90) return "var(--color-brand-red)";
  if (value >= 80) return "var(--color-brand-orange)";
  return base;
}

function RadialGauge({
  value,
  label,
  color,
  size = 84,
}: {
  value: number;
  label: string;
  color: string;
  size?: number;
}) {
  const displayValue = Math.round(value);
  const fill = thresholdColor(value, color);
  const data = [{ name: label, value: displayValue, fill }];
  return (
    <div className="flex flex-col items-center gap-1">
      <div className="relative" style={{ width: size, height: size }}>
        <ResponsiveContainer width="100%" height="100%">
          <RadialBarChart
            innerRadius="72%"
            outerRadius="100%"
            barSize={8}
            data={data}
            startAngle={90}
            endAngle={-270}
          >
            <PolarAngleAxis type="number" domain={[0, 100]} tick={false} />
            <RadialBar background={{ fill: "hsl(var(--muted) / 0.4)" }} dataKey="value" cornerRadius={8} />
          </RadialBarChart>
        </ResponsiveContainer>
        <div className="absolute inset-0 flex items-center justify-center">
          <span className="text-sm font-bold tabular-nums text-foreground">{displayValue}%</span>
        </div>
      </div>
      <span className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
        {label}
      </span>
    </div>
  );
}

type CpuCategory = "user" | "system" | "nice" | "iowait" | "steal";
type CpuThread = Record<CpuCategory, number>;

const CPU_CATEGORIES: { key: CpuCategory; label: string; color: string }[] = [
  { key: "user", label: "User", color: "var(--color-brand-cyan)" },
  { key: "system", label: "System", color: "var(--color-brand-red)" },
  { key: "nice", label: "Nice", color: "var(--color-brand-green)" },
  { key: "iowait", label: "IOWait", color: "var(--color-primary)" },
  { key: "steal", label: "Steal", color: "var(--color-brand-orange)" },
];

function buildCpuData(cpuPct: number, cores: number, coreMetrics?: CoreMetrics[]) {
  // Use real per-core breakdown when available (second poll onwards)
  const threads: CpuThread[] = (coreMetrics && coreMetrics.length > 0)
    ? coreMetrics.map((c) => ({
        user:   Math.max(0, c.user),
        system: Math.max(0, c.system),
        nice:   Math.max(0, c.nice),
        iowait: Math.max(0, c.iowait),
        steal:  Math.max(0, c.steal),
      }))
    : Array.from({ length: cores }, () => {
        // Fallback: first poll has no per-core data yet — show aggregate evenly
        const total = Math.max(0, Math.min(100, cpuPct));
        const system = total > 0 ? Math.min(total, Math.round(total * 0.05)) : 0;
        const user = Math.max(0, total - system);
        return { user, system, nice: 0, iowait: 0, steal: 0 };
      });
  const sum = (k: CpuCategory) => threads.reduce((a, t) => a + t[k], 0) / Math.max(threads.length, 1);
  const breakdown: Record<CpuCategory, number> = {
    user: sum("user"),
    system: sum("system"),
    nice: sum("nice"),
    iowait: sum("iowait"),
    steal: sum("steal"),
  };
  const total = breakdown.user + breakdown.system + breakdown.nice + breakdown.iowait + breakdown.steal;
  return { threads, breakdown, total };
}

/* Each usage bar is a SINGLE div: a hard-stop linear-gradient paints the per-category
   segments and a repeating-gradient mask carves the 6px-block/1px-gap pattern. The old
   implementation rendered one <span> per block — ~175 spans per bar × 33 bars ≈ 5,700 DOM
   nodes rebuilt on every 5s poll (and every keystroke in the process filter), plus a
   ResizeObserver re-render loop to recount columns. Gradients are percentage-based, so
   they also resize for free. */

const CPU_BAR_MASK: React.CSSProperties = {
  maskImage: "repeating-linear-gradient(90deg, #000 0 6px, transparent 6px 7px)",
  WebkitMaskImage: "repeating-linear-gradient(90deg, #000 0 6px, transparent 6px 7px)",
};

function cpuBarGradient(thread: CpuThread): string {
  const stops: string[] = [];
  let acc = 0;
  for (const c of CPU_CATEGORIES) {
    const v = Math.max(0, thread[c.key]);
    if (v <= 0) continue;
    stops.push(`${c.color} ${acc.toFixed(2)}% ${Math.min(acc + v, 100).toFixed(2)}%`);
    acc += v;
  }
  const dim = "color-mix(in oklab, var(--color-border) 45%, transparent)";
  stops.push(`${dim} ${Math.min(acc, 100).toFixed(2)}% 100%`);
  return `linear-gradient(90deg, ${stops.join(", ")})`;
}

function CpuBar({ thread }: { thread: CpuThread }) {
  return (
    <div
      className="h-[10px] min-w-0 flex-1"
      style={{ backgroundImage: cpuBarGradient(thread), ...CPU_BAR_MASK }}
    />
  );
}

function CpuThreadRow({ thread }: { thread: CpuThread }) {
  const total = thread.user + thread.system + thread.nice + thread.iowait + thread.steal;
  return (
    <div className="flex items-center gap-2">
      <CpuBar thread={thread} />
      <span className="w-9 text-right text-[10px] font-semibold tabular-nums text-foreground">
        {Math.round(total)}%
      </span>
    </div>
  );
}

// memo: the parent re-renders on every poll, keystroke in the process filter, and load
// history tick — this component only needs to redraw when its own (scalar/array) props
// actually change with a new poll.
const CpuUsageChart = memo(function CpuUsageChart({
  cpuPct,
  cores,
  model,
  coreMetrics,
}: {
  cpuPct: number;
  cores: number;
  model: string;
  coreMetrics?: CoreMetrics[];
}) {
  const [open, setOpen] = useState(false);
  const data = useMemo(() => buildCpuData(cpuPct, cores, coreMetrics), [cpuPct, cores, coreMetrics]);

  return (
    <section className="overflow-hidden rounded-2xl border border-border bg-[var(--color-surface)] p-4">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full items-center gap-3 text-left"
        aria-expanded={open}
      >
        <span className="flex items-center gap-2 text-sm font-semibold" style={{ color: "var(--color-brand-cyan)" }}>
          <Cpu className="h-4 w-4" />
          CPU Usage
        </span>
        <ChevronRight
          className={`h-4 w-4 text-muted-foreground transition-transform ${open ? "rotate-90" : ""}`}
        />
        <span className="ml-auto truncate font-mono text-[10px] text-muted-foreground">{model}</span>
      </button>

      <div className="mt-3 flex items-baseline gap-2">
        <span className="text-3xl font-bold tabular-nums leading-none text-foreground">
          {Math.round(data.total)}
        </span>
        <span className="text-sm font-medium text-muted-foreground">%</span>
      </div>

      {/* always-visible single-line overall load bar */}
      <div className="mt-3 flex">
        <CpuBar thread={data.breakdown} />
      </div>

      {open && (
        <div className="mt-3 space-y-1 border-t border-border pt-3">
          {data.threads.map((t, i) => (
            <CpuThreadRow key={i} thread={t} />
          ))}
        </div>
      )}

      <div className="mt-4 flex flex-wrap items-center gap-x-6 gap-y-2 border-t border-border pt-3 text-[11px]">
        <div className="flex items-center gap-1.5">
          <span className="text-muted-foreground">Cores</span>
          <span className="font-mono font-bold tabular-nums text-foreground">{cores}</span>
        </div>
        {CPU_CATEGORIES.map((c) => (
          <div key={c.key} className="flex items-center gap-1.5">
            <span className="h-2 w-2 rounded-sm" style={{ background: c.color }} />
            <span className="text-muted-foreground">{c.label}</span>
            <span className="font-mono font-bold tabular-nums text-foreground">
              {Math.round(data.breakdown[c.key])}%
            </span>
          </div>
        ))}
        <div className="flex items-center gap-1.5">
          <span className="h-2 w-2 rounded-sm" style={{ background: "var(--color-border)" }} />
          <span className="text-muted-foreground">Idle</span>
          <span className="font-mono font-bold tabular-nums text-foreground">
            {Math.max(0, Math.round(100 - data.total))}%
          </span>
        </div>
      </div>
    </section>
  );
});

function PanelHeader({
  icon: Icon,
  title,
  color,
  action,
}: {
  icon: typeof Server;
  title: string;
  color: string;
  action?: React.ReactNode;
}) {
  return (
    <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-3">
      <CardTitle className="flex items-center gap-2 text-sm font-semibold" style={{ color }}>
        <Icon className="h-4 w-4" />
        {title}
      </CardTitle>
      {action}
    </CardHeader>
  );
}

function MiniGauge({
  value,
  label,
  color,
}: {
  value: number;
  label: string;
  color: string;
}) {
  const display = Math.round(value);
  const fill = thresholdColor(value, color);
  const circumference = 2 * Math.PI * 18;
  const offset = circumference - (display / 100) * circumference;
  return (
    <div className="flex items-center gap-2.5">
      <div className="relative h-11 w-11">
        <svg viewBox="0 0 44 44" className="-rotate-90">
          <circle cx="22" cy="22" r="18" fill="none" stroke="var(--color-border)" strokeWidth="3" opacity="0.5" />
          <circle
            cx="22"
            cy="22"
            r="18"
            fill="none"
            stroke={fill}
            strokeWidth="3"
            strokeLinecap="round"
            strokeDasharray={circumference}
            strokeDashoffset={offset}
            style={{ transition: "stroke-dashoffset 400ms ease, stroke 200ms" }}
          />
        </svg>
        <div className="absolute inset-0 flex items-center justify-center text-[10px] font-bold tabular-nums text-foreground">
          {display}
        </div>
      </div>
      <div>
        <div className="text-[9px] font-bold uppercase tracking-[0.12em] text-muted-foreground">{label}</div>
        <div className="text-[11px] font-semibold tabular-nums text-foreground">{display}%</div>
      </div>
    </div>
  );
}

function SectionLabel({
  color,
  icon: Icon,
  title,
  subtitle,
  action,
}: {
  color: string;
  icon: typeof Server;
  title: string;
  subtitle?: string;
  action?: React.ReactNode;
}) {
  return (
    <div className="mb-4 flex items-end justify-between gap-3">
      <div className="flex items-center gap-2.5">
        <span className="h-4 w-[3px] rounded-full" style={{ background: color }} />
        <Icon className="h-3.5 w-3.5" style={{ color }} />
        <h3 className="text-[12px] font-bold uppercase tracking-[0.14em] text-foreground">{title}</h3>
        {subtitle && (
          <span className="text-[10px] font-medium text-muted-foreground">· {subtitle}</span>
        )}
      </div>
      {action}
    </div>
  );
}

/** Zero-value container card shown while the per-container list is still loading but we
 *  already know (from containerSummary) how many containers to expect — same "structure
 *  exists, data is zero" pattern as the overview cards, no shimmer. */
function ContainerPlaceholderCard({ index, idPrefix }: { index: number; idPrefix: string }) {
  return (
    <div className="relative overflow-hidden rounded-xl border border-border bg-background/40 p-3">
      <div aria-hidden className="absolute inset-y-0 left-0 w-[3px]" style={{ background: "var(--color-border)" }} />
      <div className="flex items-center justify-between gap-2">
        <div className="min-w-0 truncate text-[12px] font-semibold text-muted-foreground">Container</div>
        <div className="flex shrink-0 items-center gap-1.5 text-[10px] text-muted-foreground">
          <span className="h-1.5 w-1.5 rounded-full bg-muted-foreground/40 animate-pulse" />
          <span className="font-mono">loading…</span>
        </div>
      </div>
      <div className="mt-2.5 flex items-start gap-2.5">
        <RingGauge value={0} label="CPU" gradientId={`${idPrefix}-g-cpu-ph-${index}`} size={40} stroke={5} />
        <RingGauge value={0} label="RAM" gradientId={`${idPrefix}-g-ram-ph-${index}`} size={40} stroke={5} />
        <IoStat
          label="Network"
          rows={[
            { icon: ArrowDownToLine, value: fmtBytes(0), unit: "/s" },
            { icon: ArrowUpFromLine, value: fmtBytes(0), unit: "/s" },
          ]}
        />
        <IoStat
          label="Disk I/O"
          rows={[
            { letter: "R", icon: ArrowDownToLine, value: fmtBytes(0), unit: "/s" },
            { letter: "W", icon: ArrowUpFromLine, value: fmtBytes(0), unit: "/s" },
          ]}
        />
      </div>
    </div>
  );
}

const LOAD_CHART_MARGIN = { top: 6, right: 8, left: 0, bottom: 0 };
const AXIS_TICK_STYLE = { fontSize: 9, fill: "var(--color-muted-foreground)" };
const LOAD_TOOLTIP_CONTENT_STYLE = {
  background: "var(--color-surface)",
  border: "1px solid var(--color-border)",
  borderRadius: 8,
  fontSize: 11,
};

export function HostDashboardView({
  host,
  hostStatus: hostStatusProp,
  onBack,
  onOpenInNewTab,
}: {
  host: Host;
  hostStatus?: HostStatusEntry;
  onBack?: () => void;
  onOpenInNewTab?: () => void;
}) {
  const svgUid = useId().replace(/:/g, "");
  // detail comes straight from the shared dashboardStore — already seeded from the
  // overview poll, so it's non-null the moment any poll for this host has landed,
  // even before this view mounts.
  const { detail: poll, status: storeStatus, reconnect } = useHostDetail(host.id);
  const hostStatus = storeStatus ?? hostStatusProp;
  const sys = poll?.system ?? null;
  const pollProcesses = poll?.processes ?? null;
  const pollContainers = poll?.containers ?? null; // null until the per-container list has loaded
  // Comes from the (much cheaper) overview poll, so it's usually already known — running/
  // stopped counts and the section itself can show immediately instead of appearing empty
  // while the full per-container list is still loading. null = docker not installed.
  const containerSummary = poll?.containerSummary ?? null;
  const phase: HostPhase = hostStatus?.phase ?? "connecting";

  const [procSearch, setProcSearch] = useState("");

  // Briefly highlight a container card when its state changes between polls (e.g. a crash
  // or restart) — a client-side diff against the previous poll, no backend support needed.
  const prevContainerStatesRef = useRef<Record<string, string>>({});
  const [changedContainerIds, setChangedContainerIds] = useState<Set<string>>(new Set());
  useEffect(() => {
    if (!pollContainers) return;
    const prevStates = prevContainerStatesRef.current;
    const nextStates: Record<string, string> = {};
    const changed: string[] = [];
    for (const c of pollContainers) {
      nextStates[c.id] = c.state;
      if (prevStates[c.id] !== undefined && prevStates[c.id] !== c.state) changed.push(c.id);
    }
    prevContainerStatesRef.current = nextStates;
    if (changed.length === 0) return;
    setChangedContainerIds((prev) => new Set([...prev, ...changed]));
    const timer = setTimeout(() => {
      setChangedContainerIds((prev) => {
        const next = new Set(prev);
        for (const id of changed) next.delete(id);
        return next;
      });
    }, 2500);
    return () => clearTimeout(timer);
  }, [pollContainers]);

  // Accumulate load average history for the chart (max 32 points)
  const loadHistoryRef = useRef<{ t: number; m1: number; m5: number; m15: number }[]>([]);
  const [loadHistory, setLoadHistory] = useState<{ t: number; m1: number; m5: number; m15: number }[]>([]);
  useEffect(() => {
    if (!sys) return;
    const entry = { t: loadHistoryRef.current.length, m1: sys.load1m, m5: sys.load5m, m15: sys.load15m };
    const next = [...loadHistoryRef.current.slice(-31), entry];
    loadHistoryRef.current = next;
    setLoadHistory(next);
  }, [sys?.load1m, sys?.load5m, sys?.load15m]);

  // Memory calculations (in GB)
  const memTotalGb = sys ? sys.memTotalKb / 1_048_576 : 0;
  const memUsedGb = sys ? sys.memUsedKb / 1_048_576 : 0;
  const memCachedGb = sys ? sys.memCachedKb / 1_048_576 : 0;
  const memFree = Math.max(memTotalGb - memUsedGb - memCachedGb, 0);
  const memUsedPct = memTotalGb > 0 ? (memUsedGb / memTotalGb) * 100 : 0;
  const swapUsedGb = sys ? sys.swapUsedKb / 1_048_576 : 0;
  const swapTotalGb = sys ? sys.swapTotalKb / 1_048_576 : 0;
  const swapPct = swapTotalGb > 0 ? (swapUsedGb / swapTotalGb) * 100 : 0;
  const diskPct = sys && sys.diskTotalKb > 0 ? (sys.diskUsedKb / sys.diskTotalKb) * 100 : 0;
  const diskTotalGb = sys ? sys.diskTotalKb / 1_048_576 : 0;
  const diskUsedGb = sys ? sys.diskUsedKb / 1_048_576 : 0;

  const memData = useMemo(
    () => [
      { name: "Used", value: memUsedGb || 0.001, fill: "oklch(0.7 0.28 320)" },
      { name: "Cached", value: memCachedGb || 0.001, fill: "oklch(0.55 0.18 320)" },
      { name: "Free", value: memFree || 0.001, fill: "var(--color-border)" },
    ],
    [memUsedGb, memCachedGb, memFree],
  );

  return (
    // Native overflow scroll, NOT Radix ScrollArea: its viewport wraps content in a
    // `display:table` div whose width tracks content max-content. Combined with the fixed
    // pixel width recharts leaves on its rendered SVG, that deadlocks window shrinking
    // (everything grows fine, nothing ever shrinks until a remount re-measures).
    <div className="@container h-full min-h-0 w-full min-w-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-[1400px] space-y-4 p-4 @[600px]:space-y-5 @[600px]:p-6">
        {/* ─── HERO IDENTITY BAR ───────────────────────────────────── */}
        <header className="relative overflow-hidden rounded-2xl border border-border bg-[var(--color-surface)] p-4 sm:p-5">
          <div
            aria-hidden
            className="pointer-events-none absolute inset-x-0 top-0 h-px"
            style={{
              background:
                "linear-gradient(90deg, transparent, color-mix(in oklab, var(--color-brand-cyan) 40%, transparent), transparent)",
            }}
          />
          <div className="flex flex-wrap items-center justify-between gap-4 sm:gap-6">
            <div className="flex min-w-0 items-center gap-3 sm:gap-4">
              {onBack && (
                <Button
                  variant="outline"
                  size="icon"
                  className="h-9 w-9 shrink-0 border-border bg-background"
                  onClick={onBack}
                  aria-label="Back"
                >
                  <ArrowLeft className="h-4 w-4" />
                </Button>
              )}

              <div
                className="hidden h-14 w-14 shrink-0 items-center justify-center rounded-xl border border-border bg-background shadow-inner sm:flex"
                style={{
                  boxShadow:
                    "inset 0 1px 0 color-mix(in oklab, var(--color-brand-cyan) 12%, transparent), 0 0 24px color-mix(in oklab, var(--color-brand-cyan) 8%, transparent)",
                }}
              >
                <Server className="h-6 w-6" style={{ color: "var(--color-brand-cyan)" }} />
              </div>

              <div className="min-w-0 space-y-1.5">
                <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
                  <h1 className="text-xl font-bold tracking-tight text-foreground">{host.name}</h1>
                  <Badge
                    variant="secondary"
                    className="border border-[color-mix(in_oklab,var(--color-brand-orange)_25%,transparent)] bg-[color-mix(in_oklab,var(--color-brand-orange)_12%,transparent)] px-2 py-0 text-[10px] font-bold uppercase tracking-wider text-[var(--color-brand-orange)] hover:bg-[color-mix(in_oklab,var(--color-brand-orange)_12%,transparent)]"
                  >
                    {host.os}
                  </Badge>
                  <span className="flex items-center gap-1.5 text-[11px] font-medium text-muted-foreground">
                    <span className="relative flex h-1.5 w-1.5">
                      {phase === "online" && (
                        <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-[var(--color-brand-green)] opacity-60" />
                      )}
                      <span className={`relative inline-flex h-1.5 w-1.5 rounded-full ${statusDotClass(phase)}`} />
                    </span>
                    {statusLabel(phase, hostStatus)}
                  </span>
                </div>
                <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-[11px] text-muted-foreground">
                  <span className="font-mono tabular-nums text-foreground/80">{sys?.ip ?? "—"}</span>
                  <span className="h-1 w-1 rounded-full bg-border" />
                  <span>
                    <span className="text-muted-foreground/70">Uptime</span>{" "}
                    <span className="font-mono tabular-nums text-foreground/80">{sys ? fmtUptime(sys.uptimeSecs) : "—"}</span>
                  </span>
                  <span className="h-1 w-1 rounded-full bg-border" />
                  <span>
                    <span className="text-muted-foreground/70">Cores</span>{" "}
                    <span className="font-mono tabular-nums text-foreground/80">{sys?.cores ?? "—"}</span>
                  </span>
                  <span className="h-1 w-1 rounded-full bg-border" />
                  <span>
                    <span className="text-muted-foreground/70">RAM</span>{" "}
                    <span className="font-mono tabular-nums text-foreground/80">{sys ? `${memTotalGb.toFixed(1)} GB` : "—"}</span>
                  </span>
                </div>
              </div>
            </div>

            {/* Grows to a full evenly-spread row when it wraps under the title on
                narrow screens; compact pill on desktop. */}
            <div className="flex flex-1 items-center gap-3 @[720px]:flex-none">
              <div className="flex flex-1 items-center justify-around gap-3 rounded-xl border border-border bg-background/60 px-4 py-2.5 @[500px]:gap-5 @[720px]:flex-none @[720px]:justify-start">
                <MiniGauge value={sys?.cpuPct ?? 0} label="CPU" color="var(--color-brand-cyan)" />
                <span className="h-9 w-px bg-border" />
                <MiniGauge value={memUsedPct} label="RAM" color="oklch(0.7 0.28 320)" />
                <span className="h-9 w-px bg-border" />
                <MiniGauge value={diskPct} label="Disk" color="var(--color-brand-yellow)" />
              </div>
              {onOpenInNewTab && (
                <Button
                  variant="outline"
                  size="icon"
                  className="h-9 w-9 shrink-0 border-border bg-background"
                  onClick={onOpenInNewTab}
                  title="Open in new tab"
                  aria-label="Open in new tab"
                >
                  <ExternalLink className="h-4 w-4" />
                </Button>
              )}
            </div>
          </div>
        </header>

        {phase === "offline" && (
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[oklch(0.55_0.2_25)]/40 bg-[oklch(0.55_0.2_25)]/10 px-4 py-2.5 text-xs text-[oklch(0.75_0.16_25)]">
            <span className="min-w-0 break-words">
              {hostStatus?.error || "Unable to connect to host."}
            </span>
            <Button
              variant="outline"
              size="sm"
              className="h-7 shrink-0 border-[oklch(0.55_0.2_25)]/40 bg-transparent text-xs hover:bg-[oklch(0.55_0.2_25)]/20"
              onClick={reconnect}
            >
              Reconnect
            </Button>
          </div>
        )}

        {/* ─── CPU USAGE ──────────────────────────────────────────── */}
        <CpuUsageChart
          cpuPct={sys?.cpuPct ?? 0}
          cores={sys?.cores ?? 1}
          model={sys ? `Load: ${sys.load1m.toFixed(2)} / ${sys.load5m.toFixed(2)} / ${sys.load15m.toFixed(2)}` : "—"}
          coreMetrics={sys?.cpuCores}
        />

        {/* ─── CPU LOAD CHART + PROCESSES ─────────────────────────── */}
        <div className="grid grid-cols-1 gap-4 @[760px]:grid-cols-12 @[760px]:gap-5">
          {/* min-w-0: let the grid item shrink below the chart SVG's last rendered width */}
          <section className="flex min-w-0 flex-col rounded-2xl border border-border bg-[var(--color-surface)] p-4 @[600px]:p-5 @[760px]:col-span-7">
            <SectionLabel
              color="var(--color-brand-yellow)"
              icon={Activity}
              title="CPU Load Average"
              action={
                <div className="flex flex-wrap justify-end gap-x-3 gap-y-1 text-[11px]">
                  <span className="flex items-center gap-1.5">
                    <span className="h-2 w-2 rounded-full bg-[var(--color-brand-red)]" />
                    <span className="text-muted-foreground">1m</span>
                    <span className="font-mono font-bold tabular-nums text-foreground">{sys?.load1m?.toFixed(2) ?? "—"}</span>
                  </span>
                  <span className="flex items-center gap-1.5">
                    <span className="h-2 w-2 rounded-full bg-[var(--color-brand-cyan)]" />
                    <span className="text-muted-foreground">5m</span>
                    <span className="font-mono font-bold tabular-nums text-foreground">{sys?.load5m?.toFixed(2) ?? "—"}</span>
                  </span>
                  <span className="flex items-center gap-1.5">
                    <span className="h-2 w-2 rounded-full bg-[var(--color-brand-yellow)]" />
                    <span className="text-muted-foreground">15m</span>
                    <span className="font-mono font-bold tabular-nums text-foreground">{sys?.load15m?.toFixed(2) ?? "—"}</span>
                  </span>
                </div>
              }
            />
            {/* Explicit height when stacked in single column inside narrow split panes */}
            <div className="h-[220px] w-full @[760px]:h-auto @[760px]:min-h-[200px] @[760px]:flex-1">
              <ResponsiveContainer width="100%" height="100%">
                <AreaChart data={loadHistory} margin={LOAD_CHART_MARGIN}>
                  <defs>
                    <linearGradient id={`${svgUid}-g1m`} x1="0" y1="0" x2="0" y2="1">
                      <stop offset="0%" stopColor="var(--color-brand-red)" stopOpacity={0.45} />
                      <stop offset="100%" stopColor="var(--color-brand-red)" stopOpacity={0} />
                    </linearGradient>
                    <linearGradient id={`${svgUid}-g5m`} x1="0" y1="0" x2="0" y2="1">
                      <stop offset="0%" stopColor="var(--color-brand-cyan)" stopOpacity={0.35} />
                      <stop offset="100%" stopColor="var(--color-brand-cyan)" stopOpacity={0} />
                    </linearGradient>
                    <linearGradient id={`${svgUid}-g15m`} x1="0" y1="0" x2="0" y2="1">
                      <stop offset="0%" stopColor="oklch(0.85 0.17 95)" stopOpacity={0.18} />
                      <stop offset="100%" stopColor="oklch(0.85 0.17 95)" stopOpacity={0} />
                    </linearGradient>
                  </defs>
                  <CartesianGrid strokeDasharray="2 4" stroke="var(--color-border)" vertical={false} />
                  <XAxis
                    dataKey="t"
                    tick={AXIS_TICK_STYLE}
                    tickLine={false}
                    axisLine={false}
                  />
                  <YAxis
                    tick={AXIS_TICK_STYLE}
                    tickLine={false}
                    axisLine={false}
                    width={28}
                  />
                  <RTooltip contentStyle={LOAD_TOOLTIP_CONTENT_STYLE} />
                  <Area type="monotone" dataKey="m1" stroke="var(--color-brand-red)" fill={`url(#${svgUid}-g1m)`} strokeWidth={2} />
                  <Area type="monotone" dataKey="m5" stroke="var(--color-brand-cyan)" fill={`url(#${svgUid}-g5m)`} strokeWidth={2} />
                  <Area type="monotone" dataKey="m15" stroke="var(--color-brand-yellow)" fill={`url(#${svgUid}-g15m)`} strokeWidth={1.5} strokeDasharray="3 3" />
                </AreaChart>
              </ResponsiveContainer>
            </div>
          </section>

          <section className="min-w-0 overflow-hidden rounded-2xl border border-border bg-[var(--color-surface)] @[760px]:col-span-5">
            <div className="px-4 pt-4 pb-2">
              <SectionLabel
                color="var(--color-brand-red)"
                icon={List}
                title="Top Processes"
                action={
                  <div className="relative">
                    <Search className="absolute left-2 top-1/2 h-3 w-3 -translate-y-1/2 text-muted-foreground" />
                    <input
                      type="text"
                      value={procSearch}
                      onChange={(e) => setProcSearch(e.target.value)}
                      placeholder="filter…"
                      className="h-6 w-28 rounded-md border border-border bg-transparent pl-6 pr-2 text-[10px] text-foreground placeholder:text-muted-foreground/50 focus:outline-none focus:ring-1 focus:ring-border"
                    />
                  </div>
                }
              />
            </div>
            <ScrollArea className="h-[230px]">
              <Table>
                <TableHeader className="sticky top-0 z-10 bg-[var(--color-surface)] backdrop-blur">
                  <TableRow className="border-border hover:bg-transparent">
                    <TableHead className="h-6 px-3 text-[9px] font-bold uppercase tracking-wider text-muted-foreground">Process</TableHead>
                    <TableHead className="h-6 w-16 text-[9px] font-bold uppercase tracking-wider text-muted-foreground">User</TableHead>
                    <TableHead className="h-6 w-12 text-right text-[9px] font-bold uppercase tracking-wider text-muted-foreground">CPU%</TableHead>
                    <TableHead className="h-6 w-20 px-3 text-right text-[9px] font-bold uppercase tracking-wider text-muted-foreground">Mem</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {pollProcesses === null && (
                    <TableRow>
                      <TableCell colSpan={4} className="text-center text-xs text-muted-foreground py-4">Loading processes…</TableCell>
                    </TableRow>
                  )}
                  {(() => {
                    if (pollProcesses === null) return null;
                    const q = procSearch.trim().toLowerCase();
                    const filtered = q
                      ? pollProcesses.filter(
                          (p) =>
                            p.name.toLowerCase().includes(q) ||
                            p.user.toLowerCase().includes(q) ||
                            String(p.pid).includes(q),
                        )
                      : pollProcesses;
                    if (filtered.length === 0) {
                      return (
                        <TableRow>
                          <TableCell colSpan={4} className="text-center text-xs text-muted-foreground py-4">
                            {q ? "No matching processes" : "No processes found"}
                          </TableCell>
                        </TableRow>
                      );
                    }
                    return filtered.map((p) => {
                      const isHot = p.cpuPct >= 100;
                      const isWarm = p.cpuPct >= 4 && p.cpuPct < 100;
                      return (
                        <TableRow key={p.pid} className="border-border/60 text-[10.5px]">
                          <TableCell className="px-3 py-1">
                            <div className="font-medium leading-tight text-foreground">{p.name}</div>
                            <div className="font-mono text-[9px] leading-tight text-muted-foreground/60">{p.pid}</div>
                          </TableCell>
                          <TableCell className="w-16 max-w-[4rem] truncate py-1 font-mono text-muted-foreground">{p.user}</TableCell>
                          <TableCell
                            className="w-12 py-1 text-right font-mono font-bold tabular-nums"
                            style={{
                              color: isHot
                                ? "var(--color-brand-red)"
                                : isWarm
                                  ? "var(--color-brand-yellow)"
                                  : "var(--color-brand-cyan)",
                            }}
                          >
                            {p.cpuPct.toFixed(1)}
                          </TableCell>
                          <TableCell className="w-20 px-3 py-1 text-right font-mono tabular-nums text-foreground/80">{fmtBytes(p.memKb * 1024)}</TableCell>
                        </TableRow>
                      );
                    });
                  })()}
                </TableBody>
              </Table>
            </ScrollArea>
          </section>

        </div>

        {/* ─── MEMORY · NETWORK · STORAGE BENTO ───────────────────── */}
        <div className="grid grid-cols-1 gap-4 @[560px]:grid-cols-2 @[560px]:gap-5 @[900px]:grid-cols-3">
          {/* Memory */}
          <section className="rounded-2xl border border-border bg-[var(--color-surface)] p-4 @[600px]:p-5">
            <SectionLabel color="oklch(0.7 0.28 320)" icon={Activity} title="Memory" />
            <div className="flex items-center gap-5">
              <div className="relative h-[120px] w-[120px] shrink-0">
                <ResponsiveContainer width="100%" height="100%">
                  <PieChart>
                    <Pie data={memData} dataKey="value" innerRadius={42} outerRadius={56} paddingAngle={3} stroke="none">
                      {memData.map((d) => <Cell key={d.name} fill={d.fill} />)}
                    </Pie>
                  </PieChart>
                </ResponsiveContainer>
                <div className="absolute inset-0 flex flex-col items-center justify-center">
                  <span className="text-[9px] font-bold uppercase tracking-wider text-muted-foreground">Used</span>
                  <span className="text-lg font-bold tabular-nums text-foreground">{Math.round(memUsedPct)}%</span>
                </div>
              </div>
              <div className="flex-1 space-y-2.5 text-[11px]">
                {[
                  { c: "oklch(0.7 0.28 320)", v: `${memUsedGb.toFixed(2)} G`, l: "Used" },
                  { c: "oklch(0.55 0.18 320)", v: `${memCachedGb.toFixed(2)} G`, l: "Cached" },
                  { c: "var(--color-border)", v: `${memFree.toFixed(2)} G`, l: "Free" },
                ].map((row) => (
                  <div key={row.l} className="flex items-center justify-between gap-2">
                    <span className="flex items-center gap-2">
                      <span className="h-2.5 w-2.5 rounded-sm" style={{ background: row.c }} />
                      <span className="text-muted-foreground">{row.l}</span>
                    </span>
                    <span className="font-mono font-bold tabular-nums text-foreground">{row.v}</span>
                  </div>
                ))}
              </div>
            </div>
            <div className="mt-4 border-t border-border pt-3">
              <div className="mb-1.5 flex justify-between text-[11px]">
                <span className="font-medium text-foreground">Swap</span>
                <span className="font-mono tabular-nums text-muted-foreground">{(swapUsedGb * 1024).toFixed(0)} M / {(swapTotalGb * 1024).toFixed(0)} M</span>
              </div>
              <Progress value={swapPct} className="h-1.5 [&>div]:bg-[oklch(0.7_0.28_320)]" />
            </div>
          </section>

          {/* Network */}
          <section className="rounded-2xl border border-border bg-[var(--color-surface)] p-5">
            <SectionLabel
              color="var(--color-brand-orange)"
              icon={Network}
              title="Network I/O"
              action={<span className="font-mono text-[10px] text-muted-foreground">{sys?.netIface ?? "—"}</span>}
            />
            <div className="space-y-4">
              <div>
                <div className="mb-1.5 flex items-center justify-between">
                  <span className="flex items-center gap-2 text-[11px]">
                    <span className="flex h-6 w-6 items-center justify-center rounded-md bg-[color-mix(in_oklab,var(--color-brand-green)_15%,transparent)]">
                      <Download className="h-3 w-3 text-[var(--color-brand-green)]" />
                    </span>
                    <span className="font-medium text-foreground">Inbound</span>
                  </span>
                  <span className="font-mono text-[12px] font-bold tabular-nums text-[var(--color-brand-green)]">
                    {fmtBytes(sys?.netRxRate ?? 0)}/s
                  </span>
                </div>
                <div className="h-1.5 overflow-hidden rounded-full bg-border/60">
                  <div className="h-full rounded-full bg-[var(--color-brand-green)]" style={{ width: "40%" }} />
                </div>
              </div>
              <div>
                <div className="mb-1.5 flex items-center justify-between">
                  <span className="flex items-center gap-2 text-[11px]">
                    <span className="flex h-6 w-6 items-center justify-center rounded-md bg-[color-mix(in_oklab,var(--color-brand-orange)_15%,transparent)]">
                      <Upload className="h-3 w-3 text-[var(--color-brand-orange)]" />
                    </span>
                    <span className="font-medium text-foreground">Outbound</span>
                  </span>
                  <span className="font-mono text-[12px] font-bold tabular-nums text-[var(--color-brand-orange)]">
                    {fmtBytes(sys?.netTxRate ?? 0)}/s
                  </span>
                </div>
                <div className="h-1.5 overflow-hidden rounded-full bg-border/60">
                  <div className="h-full rounded-full bg-[var(--color-brand-orange)]" style={{ width: "12%" }} />
                </div>
              </div>
            </div>
            <div className="mt-4 flex items-center justify-between border-t border-border pt-3 text-[11px]">
              <span className="text-muted-foreground">IP Address</span>
              <span className="font-mono font-bold tabular-nums text-foreground">{sys?.ip ?? "—"}</span>
            </div>
          </section>

          {/* Storage — spans the full second row in the 2-col layout below 900px */}
          <section className="rounded-2xl border border-border bg-[var(--color-surface)] p-4 @[560px]:col-span-2 @[900px]:col-span-1">
            <SectionLabel
              color="var(--color-brand-green)"
              icon={HardDrive}
              title="Storage"
            />
            <div className="mt-2 flex items-center gap-3">
              <RingGauge
                value={diskPct}
                label="DISK"
                gradientId={`${svgUid}-g-disk`}
                size={52}
                stroke={5}
              />
              <div className="flex-1 space-y-1.5">
                <div className="font-mono text-[10px] text-muted-foreground">
                  {sys?.diskDev ? `/dev/${sys.diskDev}` : "—"}
                </div>
                <div className="flex items-baseline gap-1.5">
                  <span className="text-xl font-bold tabular-nums text-foreground">{diskPct.toFixed(0)}</span>
                  <span className="text-[10px] text-muted-foreground">%</span>
                  <span className="ml-auto font-mono text-[10px] tabular-nums text-muted-foreground">
                    {diskUsedGb.toFixed(1)} G / {diskTotalGb.toFixed(1)} G
                  </span>
                </div>
                <Progress
                  value={diskPct}
                  className="h-1 [&>div]:bg-[var(--color-brand-green)]"
                />
              </div>
            </div>
            <div className="mt-2 grid grid-cols-2 gap-x-3 gap-y-1.5 border-t border-border pt-2 text-[10px]">
              <div className="flex items-center gap-1">
                <Badge variant="outline" className="h-3.5 border-[var(--color-brand-orange)]/40 px-1 text-[9px] text-[var(--color-brand-orange)]">R</Badge>
                <span className="font-mono font-bold tabular-nums text-foreground">
                  {sys?.diskDev ? fmtBytes(sys.diskReadRate) + "/s" : "—"}
                </span>
              </div>
              <div className="flex items-center gap-1">
                <Badge variant="outline" className="h-3.5 border-[var(--color-brand-cyan)]/40 px-1 text-[9px] text-[var(--color-brand-cyan)]">W</Badge>
                <span className="font-mono font-bold tabular-nums text-foreground">
                  {sys?.diskDev ? fmtBytes(sys.diskWriteRate) + "/s" : "—"}
                </span>
              </div>
              <div className="text-muted-foreground">
                Latency{" "}
                <span className="font-mono font-bold text-foreground">
                  {sys?.diskDev
                    ? (() => {
                        const r = sys.diskReadLatencyMs;
                        const w = sys.diskWriteLatencyMs;
                        const avg = r > 0 && w > 0 ? (r + w) / 2 : r > 0 ? r : w;
                        return avg > 0 ? `${avg.toFixed(1)} ms` : "0 ms";
                      })()
                    : "—"}
                </span>
              </div>
              <div className="text-muted-foreground">
                IOPS{" "}
                <span className="font-mono font-bold text-foreground">
                  {sys?.diskDev ? Math.round(sys.diskIops).toLocaleString() : "—"}
                </span>
              </div>
            </div>
          </section>
        </div>

        {/* ─── DOCKER CONTAINERS ──────────────────────────────────── */}
        {/* Shown as soon as containerSummary is known (from the cheap overview poll) —
            running/stopped counts don't wait on the full per-container list. */}
        {(pollContainers !== null || containerSummary !== null) && (
          <section className="rounded-2xl border border-border bg-[var(--color-surface)] p-5">
            <SectionLabel
              color="oklch(0.65 0.22 270)"
              icon={Container}
              title="Docker Containers"
              action={
                <div className="flex items-center gap-2 text-[11px]">
                  <span className="flex items-center gap-1 text-muted-foreground">
                    <span className="h-1.5 w-1.5 rounded-full bg-[var(--color-brand-green)]" />
                    {pollContainers !== null
                      ? pollContainers.filter((c) => c.state === "running").length
                      : (containerSummary?.running ?? 0)}{" "}
                    running
                  </span>
                  <span className="h-1 w-1 rounded-full bg-border" />
                  <span className="flex items-center gap-1 text-muted-foreground">
                    <span className="h-1.5 w-1.5 rounded-full bg-muted-foreground/60" />
                    {pollContainers !== null
                      ? pollContainers.filter((c) => c.state !== "running").length
                      : (containerSummary?.stopped ?? 0)}{" "}
                    stopped
                  </span>
                </div>
              }
            />
            {pollContainers === null ? (
              containerSummary && containerSummary.running + containerSummary.stopped > 0 ? (
                <div className="grid grid-cols-1 gap-3 @[500px]:grid-cols-2 @[1060px]:grid-cols-4">
                  {Array.from({ length: containerSummary.running + containerSummary.stopped }).map((_, i) => (
                    <ContainerPlaceholderCard key={i} index={i} idPrefix={svgUid} />
                  ))}
                </div>
              ) : (
                <div className="py-8 text-center text-sm text-muted-foreground">No containers found.</div>
              )
            ) : pollContainers.length === 0 ? (
              <div className="py-8 text-center text-sm text-muted-foreground">No containers found.</div>
            ) : (
              <div className="grid grid-cols-1 gap-3 @[500px]:grid-cols-2 @[1060px]:grid-cols-4">
                {pollContainers.map((c) => {
                  const isUp = c.state === "running";
                  const memPct = c.memLimitBytes > 0 ? (c.memUsedBytes / c.memLimitBytes) * 100 : 0;
                  const dotClass =
                    c.health === "unhealthy"
                      ? "bg-[var(--color-brand-red)] shadow-[0_0_6px_var(--color-brand-red)]"
                      : c.health === "starting"
                        ? "bg-[var(--color-brand-yellow)]"
                        : c.health === "healthy" || isUp
                          ? "bg-[var(--color-brand-green)] shadow-[0_0_6px_var(--color-brand-green)]"
                          : "bg-muted-foreground/50";
                  const justChangedState = changedContainerIds.has(c.id);
                  return (
                    <div
                      key={c.id}
                      className={`group relative overflow-hidden rounded-xl border bg-background/40 p-3 transition-colors hover:border-[color-mix(in_oklab,var(--color-brand-cyan)_30%,var(--color-border))] ${
                        justChangedState ? "border-[var(--color-brand-orange)] ring-1 ring-[var(--color-brand-orange)]" : "border-border"
                      }`}
                    >
                      <div
                        aria-hidden
                        className="absolute inset-y-0 left-0 w-[3px]"
                        style={{ background: isUp ? "var(--color-brand-green)" : "var(--color-border)" }}
                      />
                      {/* Row 1 — name (left) · status (right) */}
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex min-w-0 items-center gap-1.5">
                          <div className="truncate text-[12px] font-semibold text-foreground">{c.name}</div>
                          {c.restartCount > 0 && (
                            <span
                              className={`shrink-0 rounded px-1 text-[9px] font-bold tabular-nums ${
                                c.restartCount >= 3
                                  ? "bg-[color-mix(in_oklab,var(--color-brand-red)_18%,transparent)] text-[var(--color-brand-red)]"
                                  : "bg-[color-mix(in_oklab,var(--color-brand-orange)_18%,transparent)] text-[var(--color-brand-orange)]"
                              }`}
                              title={`Restarted ${c.restartCount} time${c.restartCount === 1 ? "" : "s"}`}
                            >
                              ↻ {c.restartCount}
                            </span>
                          )}
                        </div>
                        <div className="flex min-w-0 shrink items-center gap-1.5 text-[10px] text-muted-foreground">
                          <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${dotClass}`} />
                          <span className="truncate font-mono" title={c.statusText || c.state}>{c.statusText || c.state}</span>
                        </div>
                      </div>
                      {/* Row 2 — all four stats on a single compact line */}
                      <div className="mt-2.5 flex items-start gap-2.5">
                        <RingGauge value={c.cpuPct} label="CPU" gradientId={`${svgUid}-g-cpu-${c.id}`} size={40} stroke={5} />
                        <RingGauge value={memPct} label="RAM" gradientId={`${svgUid}-g-ram-${c.id}`} size={40} stroke={5} />
                        <IoStat
                          label="Network"
                          rows={[
                            { icon: ArrowDownToLine, value: fmtBytes(c.netRxRate), unit: "/s" },
                            { icon: ArrowUpFromLine, value: fmtBytes(c.netTxRate), unit: "/s" },
                          ]}
                        />
                        <IoStat
                          label="Disk I/O"
                          rows={[
                            { letter: "R", icon: ArrowDownToLine, value: fmtBytes(c.diskReadRate), unit: "/s" },
                            { letter: "W", icon: ArrowUpFromLine, value: fmtBytes(c.diskWriteRate), unit: "/s" },
                          ]}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        )}
      </div>
    </div>
  );
}



export function HostDashboardTabView({
  hostId,
  initialHost,
  onClose,
}: {
  hostId: string;
  initialHost?: Host;
  onClose?: () => void;
}) {
  const [host, setHost] = useState<Host | null>(initialHost ?? null);
  const [loaded, setLoaded] = useState(Boolean(initialHost));

  useEffect(() => {
    let cancelled = false;
    const loadHost = () => {
      listHosts()
        .then((v) => {
          if (cancelled) return;
          const found = v.hosts.find((h) => h.id === hostId) ?? null;
          setHost(found);
          setLoaded(true);
        })
        .catch((err) => {
          console.error(err);
          if (!cancelled) setLoaded(true);
        });
    };
    loadHost();
    window.addEventListener(HOSTS_CHANGED_EVENT, loadHost);
    return () => {
      cancelled = true;
      window.removeEventListener(HOSTS_CHANGED_EVENT, loadHost);
    };
  }, [hostId]);

  if (!loaded && !host) {
    return (
      <div className="flex flex-1 items-center justify-center text-sm text-muted-foreground">
        Loading host…
      </div>
    );
  }

  if (!host) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-3 text-sm text-muted-foreground">
        <span>Host not found</span>
        {onClose && (
          <Button variant="outline" size="sm" onClick={onClose}>
            Close tab
          </Button>
        )}
      </div>
    );
  }

  return <HostDashboardView key={host.id} host={host} />;
}

/* ---------------- Snippets view ---------------- */

