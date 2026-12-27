import { ChevronRight, ShieldCheck, Terminal } from "lucide-react";
import type { HomaiContextInfo } from "@/lib/api/homai";
import { homaiSkills } from "./skills";

export function HomaiContextBadge({ context }: { context: HomaiContextInfo }) {
  const hasContent =
    context.terminalLive ||
    context.skills.length > 0 ||
    context.memoryCount > 0 ||
    context.omittedMemoryCount > 0;
  if (!hasContent) return null;

  const redactedCount = context.terminalRedactedCount ?? 0;

  return (
    <details className="group mb-2 min-w-0 max-w-full">
      <summary className="flex cursor-pointer list-none flex-wrap items-center gap-1.5 rounded-lg border border-border/50 bg-surface/30 px-2 py-1 text-[11px] text-muted-foreground transition-colors hover:bg-surface/60 hover:text-foreground">
        <ChevronRight
          className="h-3 w-3 shrink-0 transition-transform group-open:rotate-90"
          aria-hidden="true"
        />
        {context.terminalLive && (
          <span className="inline-flex items-center gap-1 rounded-full border border-[var(--color-brand-green)]/25 bg-[var(--color-brand-green)]/10 px-1.5 py-0.5 text-[10px] font-medium text-[var(--color-brand-green)]">
            <Terminal className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
            Live {context.terminalLinesIncluded ?? 0}/{context.terminalTotalLines ?? 0} lines
          </span>
        )}
        {redactedCount > 0 && (
          <span className="inline-flex items-center gap-1 rounded-full border border-[var(--color-brand-cyan)]/30 bg-[var(--color-brand-cyan)]/10 px-1.5 py-0.5 text-[10px] font-medium text-[var(--color-brand-cyan)]">
            <ShieldCheck className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
            {redactedCount} redacted
          </span>
        )}
        {context.strictPrivacy && (
          <span className="rounded-full bg-muted px-1.5 py-0.5 text-[10px] font-medium text-foreground/80">
            Strict
          </span>
        )}
        {context.skills.length > 0 && (
          <span className="rounded-full bg-muted/70 px-1.5 py-0.5 text-[10px]">
            {context.skills.length} {context.skills.length === 1 ? "skill" : "skills"}
          </span>
        )}
        {context.memoryCount > 0 && (
          <span className="rounded-full bg-muted/70 px-1.5 py-0.5 text-[10px]">
            {context.memoryCount} {context.memoryCount === 1 ? "note" : "notes"}
          </span>
        )}
      </summary>

      <div className="mt-1.5 space-y-2 rounded-lg border border-border/60 bg-surface/40 p-2.5 text-[11px] text-muted-foreground">
        {context.terminalLive && (
          <p>
            Attached {context.terminalLinesIncluded ?? 0} of {context.terminalTotalLines ?? 0} live
            terminal lines
            {redactedCount > 0 ? ` (${redactedCount} redacted locally)` : ""}
            {context.strictPrivacy ? " with strict privacy enabled" : ""}.
          </p>
        )}
        {context.skills.length > 0 && (
          <div className="flex flex-wrap gap-1">
            {context.skills.map(id => (
              <span
                key={id}
                className="rounded-md border border-border/60 bg-background/50 px-1.5 py-0.5 text-[10px] text-foreground/80"
              >
                {homaiSkills.find(skill => skill.id === id)?.name ?? id}
              </span>
            ))}
          </div>
        )}
        {(context.memoryCount > 0 || context.omittedMemoryCount > 0) && (
          <p>
            {context.memoryCount} saved {context.memoryCount === 1 ? "note" : "notes"} included
            {context.omittedMemoryCount > 0
              ? ` · ${context.omittedMemoryCount} omitted by context budget`
              : ""}
            .
          </p>
        )}
      </div>
    </details>
  );
}
