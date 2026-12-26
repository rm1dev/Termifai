import { useCallback, useEffect, useState } from "react";
import {
  ChevronDown,
  Copy,
  Layers,
  Lock,
  RefreshCw,
  ShieldCheck,
  ShieldOff,
  SlidersHorizontal,
  Terminal,
} from "lucide-react";
import { Switch } from "@/components/ui/switch";
import {
  getHomaiTerminalBufferStats,
  type HomaiTerminalBufferStats,
} from "@/lib/api/homai";
import { openSettingsWindow } from "@/lib/api/terminal";
import { homaiSkills } from "./skills";
import { useDismissibleDetails } from "./use-dismissible-details";

export function HomaiContextHeader({
  label,
  onCopyChat,
  sessionId,
  busy,
  shareLiveTerminal,
  onShareLiveTerminal,
  strictPrivacy,
  onStrictPrivacy,
  disabledSkills,
  onDisabledSkills,
}: {
  label: string;
  onCopyChat?: () => void;
  sessionId?: string;
  busy: boolean;
  shareLiveTerminal: boolean;
  onShareLiveTerminal: (value: boolean) => void;
  strictPrivacy: boolean;
  onStrictPrivacy: (value: boolean) => void;
  disabledSkills: string[];
  onDisabledSkills: (ids: string[]) => void;
}) {
  const livePopover = useDismissibleDetails();
  const skillsPopover = useDismissibleDetails();
  const [liveStats, setLiveStats] = useState<HomaiTerminalBufferStats | null>(null);
  const [refreshingStats, setRefreshingStats] = useState(false);

  const loadStats = useCallback(async (sid: string) => {
    setRefreshingStats(true);
    try {
      const stats = await getHomaiTerminalBufferStats(sid);
      setLiveStats(stats);
    } catch {
      setLiveStats(null);
    } finally {
      setRefreshingStats(false);
    }
  }, []);

  useEffect(() => {
    setLiveStats(null);
  }, [sessionId]);

  const enabledCount = homaiSkills.length - disabledSkills.length;

  return (
    <header className="relative flex shrink-0 items-center justify-between gap-2 border-b border-border/60 bg-surface/30 px-3 py-2">
      <div className="flex min-w-0 flex-1 items-center gap-2">
        {sessionId ? (
          <Terminal className="h-3.5 w-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
        ) : (
          <Layers className="h-3.5 w-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
        )}
        <span
          className="truncate text-xs font-medium text-foreground/90"
          dir="auto"
          title={label}
        >
          {label}
        </span>
      </div>

      <div className="flex shrink-0 items-center gap-1.5">
        <button
          type="button"
          title="Copy chat as Markdown"
          aria-label="Copy chat as Markdown"
          disabled={!onCopyChat}
          onClick={onCopyChat}
          className="rounded p-1 text-muted-foreground enabled:hover:bg-accent enabled:hover:text-foreground disabled:opacity-40"
        >
          <Copy className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
        {sessionId && (
          <details
            ref={livePopover}
            onToggle={event => {
              if (event.currentTarget.open) {
                void loadStats(sessionId);
              }
            }}
          >
            <summary
              className={`flex cursor-pointer list-none items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] font-medium transition-colors ${
                shareLiveTerminal
                  ? strictPrivacy
                    ? "border-[var(--color-brand-cyan)]/35 bg-[var(--color-brand-cyan)]/10 text-[var(--color-brand-cyan)] hover:bg-[var(--color-brand-cyan)]/15"
                    : "border-[var(--color-brand-green)]/30 bg-[var(--color-brand-green)]/10 text-[var(--color-brand-green)] hover:bg-[var(--color-brand-green)]/15"
                  : "border-border bg-muted/40 text-muted-foreground hover:bg-accent hover:text-foreground"
              }`}
              title="Live terminal privacy shield"
              aria-label={`Live terminal shield: ${
                shareLiveTerminal ? (strictPrivacy ? "Strict" : "Live") : "Paused"
              }`}
            >
              {shareLiveTerminal ? (
                strictPrivacy ? (
                  <ShieldCheck className="h-3 w-3 shrink-0" aria-hidden="true" />
                ) : (
                  <span
                    className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--color-brand-green)]"
                    aria-hidden="true"
                  />
                )
              ) : (
                <ShieldOff className="h-3 w-3 shrink-0" aria-hidden="true" />
              )}
              <span>{shareLiveTerminal ? (strictPrivacy ? "Strict" : "Live") : "Paused"}</span>
              <ChevronDown className="h-3 w-3 shrink-0 opacity-75" aria-hidden="true" />
            </summary>

            <div className="absolute right-3 top-full z-30 mt-1 w-72 max-w-[calc(100%-1.5rem)] space-y-3 rounded-xl border border-border bg-popover p-3 text-popover-foreground shadow-xl">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-1.5">
                  {shareLiveTerminal ? (
                    <ShieldCheck
                      className={`h-3.5 w-3.5 shrink-0 ${
                        strictPrivacy
                          ? "text-[var(--color-brand-cyan)]"
                          : "text-[var(--color-brand-green)]"
                      }`}
                      aria-hidden="true"
                    />
                  ) : (
                    <ShieldOff className="h-3.5 w-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
                  )}
                  <span className="truncate text-xs font-semibold text-foreground">
                    Live Terminal Shield
                  </span>
                </div>
                {liveStats && (
                  <div className="flex shrink-0 items-center gap-1">
                    {liveStats.alternateScreen && (
                      <span className="rounded-full bg-[var(--color-brand-yellow)]/15 px-1.5 py-0.5 text-[10px] font-medium text-[var(--color-brand-yellow)]">
                        Alt screen
                      </span>
                    )}
                    <span className="rounded-full bg-muted px-1.5 py-0.5 text-[10px] text-muted-foreground">
                      {liveStats.totalLines} lines
                    </span>
                  </div>
                )}
              </div>

              {liveStats && (
                <div className="flex items-center justify-between gap-2 rounded-lg bg-muted/35 px-2.5 py-1.5 text-[11px] text-muted-foreground">
                  <div className="min-w-0 space-y-0.5">
                    <p className="truncate">
                      Buffer {liveStats.totalLines} lines · {liveStats.cols}×{liveStats.rows}
                    </p>
                    {liveStats.droppedLines > 0 && (
                      <p className="text-[10px] text-muted-foreground/80">
                        {liveStats.droppedLines} older lines evicted
                      </p>
                    )}
                  </div>
                  <button
                    type="button"
                    aria-label="Refresh buffer stats"
                    title="Refresh buffer stats"
                    disabled={refreshingStats}
                    onClick={() => void loadStats(sessionId)}
                    className="shrink-0 rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground disabled:opacity-40"
                  >
                    <RefreshCw
                      className={`h-3 w-3 ${refreshingStats ? "animate-spin" : ""}`}
                      aria-hidden="true"
                    />
                  </button>
                </div>
              )}

              <div className="space-y-2.5">
                <div className="flex items-start justify-between gap-3">
                  <label htmlFor={`live-share-${sessionId}`} className="cursor-pointer space-y-0.5">
                    <span className="block text-xs font-medium text-foreground">
                      Share live terminal
                    </span>
                    <span className="block text-[11px] leading-snug text-muted-foreground">
                      Attach sanitized screen &amp; scrollback on each turn.
                    </span>
                  </label>
                  <Switch
                    id={`live-share-${sessionId}`}
                    checked={shareLiveTerminal}
                    disabled={busy}
                    onCheckedChange={onShareLiveTerminal}
                  />
                </div>

                <div className="flex items-start justify-between gap-3">
                  <label htmlFor={`live-strict-${sessionId}`} className="cursor-pointer space-y-0.5">
                    <span className="block text-xs font-medium text-foreground">
                      Strict privacy
                    </span>
                    <span className="block text-[11px] leading-snug text-muted-foreground">
                      Also redact public IPv4 and email addresses.
                    </span>
                  </label>
                  <Switch
                    id={`live-strict-${sessionId}`}
                    checked={strictPrivacy}
                    disabled={busy || !shareLiveTerminal}
                    onCheckedChange={onStrictPrivacy}
                  />
                </div>
              </div>

              <div className="flex items-start gap-2 rounded-lg border border-border/60 bg-background/40 p-2 text-[11px] leading-relaxed text-muted-foreground">
                <Lock className="mt-0.5 h-3 w-3 shrink-0 text-muted-foreground" aria-hidden="true" />
                <p>
                  RAM-only buffer. Passwords, API keys, tokens, private keys, JWTs, auth headers,
                  cookies, and .env secrets are always redacted or blocked locally before leaving
                  Termifai.
                </p>
              </div>
            </div>
          </details>
        )}

        <details ref={skillsPopover} className="relative">
          <summary
            className="flex cursor-pointer list-none items-center gap-1 rounded-full border border-border/70 bg-background/40 px-2 py-0.5 text-[11px] font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
            title={`DevOps skills · ${enabledCount} of ${homaiSkills.length} enabled`}
            aria-label={`DevOps skills: ${enabledCount} of ${homaiSkills.length} enabled`}
          >
            <SlidersHorizontal className="h-3 w-3 shrink-0" aria-hidden="true" />
            <span>{enabledCount}</span>
          </summary>

          <div className="absolute right-0 top-full z-30 mt-1.5 w-72 max-w-[calc(100vw-24px)] rounded-xl border border-border bg-popover p-3 text-popover-foreground shadow-xl">
            <div className="mb-2 flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5">
                <span className="text-xs font-semibold text-foreground">DevOps Skills</span>
                <span className="rounded-full bg-muted px-1.5 py-0.5 text-[10px] text-muted-foreground">
                  {enabledCount}/{homaiSkills.length}
                </span>
              </div>
              <button
                type="button"
                onClick={() => {
                  if (skillsPopover.current) skillsPopover.current.open = false;
                  void openSettingsWindow("ai");
                }}
                className="rounded px-1.5 py-0.5 text-[11px] font-medium text-primary hover:bg-accent"
              >
                Manage
              </button>
            </div>

            <div className="max-h-64 divide-y divide-border/50 overflow-y-auto">
              {homaiSkills.map(skill => {
                const enabled = !disabledSkills.includes(skill.id);
                const switchId = `homai-header-skill-${skill.id}`;
                return (
                  <div key={skill.id} className="flex items-center justify-between gap-3 py-2">
                    <label htmlFor={switchId} className="min-w-0 flex-1 cursor-pointer">
                      <span className="block truncate text-xs font-medium text-foreground">
                        {skill.name}
                      </span>
                      <span className="block truncate text-[10px] text-muted-foreground">
                        {skill.author}
                      </span>
                    </label>
                    <Switch
                      id={switchId}
                      checked={enabled}
                      disabled={busy}
                      onCheckedChange={checked =>
                        onDisabledSkills(
                          checked
                            ? disabledSkills.filter(item => item !== skill.id)
                            : [...disabledSkills, skill.id],
                        )
                      }
                    />
                  </div>
                );
              })}
            </div>
          </div>
        </details>
      </div>
    </header>
  );
}
