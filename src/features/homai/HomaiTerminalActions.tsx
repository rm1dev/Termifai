import { messageDirection } from "./message-direction";
import { HomaiBashCode } from "./HomaiBashCode";
import { actionResult } from "./action-result";
import { Fragment, useState } from "react";
import {
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Circle,
  Eye,
  FileSearch,
  Loader2,
  Search,
  ShieldCheck,
  Terminal,
  XCircle,
} from "lucide-react";
import type { HomaiActionProgress, HomaiPlanStep } from "@/lib/api/homai";

const BOILERPLATE_EXPLANATIONS = new Set([
  "Live terminal buffer (sanitized)",
  "Read-only inspection",
]);

function statusColor(status: HomaiActionProgress["status"], exitCode?: number) {
  return status === "failed" ||
    status === "rejected" ||
    status === "interrupted" ||
    (exitCode !== undefined && exitCode !== 0)
    ? "text-destructive"
    : status === "completed"
      ? "text-[var(--color-brand-green,var(--brand-green))]"
      : "text-[var(--color-brand-yellow,var(--brand-yellow))]";
}

function classifyAction(action: HomaiActionProgress) {
  if (
    action.actionId.startsWith("terminal-buf-") ||
    action.description.startsWith("read_terminal") ||
    action.description.startsWith("search_terminal")
  ) {
    return {
      kind: "live" as const,
      label: "Live terminal",
      Icon: action.description.startsWith("search_terminal") ? Search : Eye,
    };
  }
  if (action.actionId.startsWith("inspect-")) {
    return {
      kind: "inspect" as const,
      label: "Inspect",
      Icon: FileSearch,
    };
  }
  return {
    kind: "terminal" as const,
    label: "Terminal action",
    Icon: Terminal,
  };
}

export function HomaiTerminalActions({ actions }: { actions: HomaiActionProgress[] }) {
  if (!actions.length) return null;
  return (
    <div className="min-w-0 max-w-full space-y-2">
      {actions.map(action => (
        <HomaiActionCard key={action.actionId} action={action} />
      ))}
    </div>
  );
}

function HomaiActionCard({ action }: { action: HomaiActionProgress }) {
  const [expanded, setExpanded] = useState(false);
  const id = action.actionId;
  const display = actionResult(action.result);
  const meta = classifyAction(action);
  const ActionIcon = meta.Icon;
  const showExplanation = Boolean(
    action.explanation && !BOILERPLATE_EXPLANATIONS.has(action.explanation.trim()),
  );
  const showRisk = Boolean(
    action.risk && (action.status === "awaitingApproval" || action.status === "rejected"),
  );
  const statusLabel =
    action.status === "waitingForInput"
      ? "Input needed"
      : action.status === "awaitingApproval"
        ? "Approval needed"
        : action.status;

  return (
    <div className="min-w-0 max-w-full">
      {showExplanation && (
        <p
          dir={messageDirection(action.explanation!)}
          className="mt-2 select-text text-sm leading-relaxed text-muted-foreground"
        >
          {action.explanation}
        </p>
      )}
      {showRisk && (
        <p
          dir={messageDirection(action.risk!)}
          className="mt-1 select-text text-xs text-destructive"
        >
          {action.risk}
        </p>
      )}
      <section
        aria-label="Terminal actions"
        className="mt-2 min-w-0 max-w-full select-text overflow-hidden rounded-lg border border-border/70 bg-surface/40 text-xs"
      >
        <button
          type="button"
          aria-expanded={expanded}
          aria-controls={`actions-${id}`}
          onClick={() => setExpanded(value => !value)}
          className="flex w-full items-center gap-1.5 px-2.5 py-1.5 text-muted-foreground transition-colors hover:bg-surface/70 hover:text-foreground"
        >
          <ActionIcon className="h-3.5 w-3.5 shrink-0 opacity-80" aria-hidden="true" />
          <span className="truncate font-medium text-foreground/85">{meta.label}</span>
          {meta.kind === "live" && (
            <span className="shrink-0 rounded-full border border-[var(--color-brand-cyan)]/30 bg-[var(--color-brand-cyan)]/10 px-1.5 py-0.5 text-[9px] font-medium text-[var(--color-brand-cyan)]">
              sanitized
            </span>
          )}
          {display.envValuesMasked && (
            <span className="shrink-0 rounded-full border border-[var(--color-brand-yellow)]/30 bg-[var(--color-brand-yellow)]/10 px-1.5 py-0.5 text-[9px] font-medium text-[var(--color-brand-yellow)]">
              env masked
            </span>
          )}
          {display.redactedCount !== undefined && display.redactedCount > 0 && (
            <span className="inline-flex shrink-0 items-center gap-0.5 rounded-full border border-[var(--color-brand-cyan)]/30 bg-[var(--color-brand-cyan)]/10 px-1.5 py-0.5 text-[9px] font-medium text-[var(--color-brand-cyan)]">
              <ShieldCheck className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
              {display.redactedCount} redacted
            </span>
          )}
          <span
            className={`ml-auto shrink-0 text-[10px] ${statusColor(action.status, display.exitCode)}`}
          >
            {statusLabel}
            {display.exitCode !== undefined && ` · exit ${display.exitCode}`}
            {display.truncated && " · truncated"}
          </span>
          {expanded ? (
            <ChevronUp className="h-3 w-3 shrink-0" aria-hidden="true" />
          ) : (
            <ChevronDown className="h-3 w-3 shrink-0" aria-hidden="true" />
          )}
        </button>
        <div id={`actions-${id}`} className="border-t border-border/40 px-2.5 py-1.5">
          <pre
            dir="ltr"
            className={`whitespace-pre-wrap break-words text-left leading-[1.4] ${
              expanded ? "" : "line-clamp-4"
            }`}
            style={expanded ? undefined : { maxHeight: "5.6em", overflow: "hidden" }}
          >
            <Fragment>
              <HomaiBashCode source={action.description.replace(/(?:\r?\n)+$/u, "")} />
              {display.text && (
                <span className="text-muted-foreground">
                  {"\n"}
                  {display.text}
                </span>
              )}
            </Fragment>
          </pre>
        </div>
      </section>
    </div>
  );
}

export function HomaiPlan({ steps }: { steps: HomaiPlanStep[] }) {
  const doneCount = steps.filter(step => step.status === "done").length;

  return (
    <div className="mb-2 rounded-xl border border-border/70 bg-surface/40 p-2.5 text-xs">
      <div className="mb-1.5 flex items-center justify-between gap-2 text-[11px]">
        <span className="font-semibold text-foreground/90">Plan</span>
        <span className="rounded-full bg-muted px-1.5 py-0.5 text-[10px] text-muted-foreground">
          {doneCount}/{steps.length}
        </span>
      </div>
      <ol aria-label="Task plan" className="space-y-1.5">
        {steps.map((step, index) => (
          <li
            key={index}
            className="flex items-start gap-2"
            aria-label={`${step.title}: ${step.status}`}
          >
            {step.status === "done" ? (
              <CheckCircle2
                className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--color-brand-green,var(--brand-green))]"
                aria-hidden="true"
              />
            ) : step.status === "failed" ? (
              <XCircle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-destructive" aria-hidden="true" />
            ) : step.status === "inProgress" ? (
              <Loader2
                className="mt-0.5 h-3.5 w-3.5 shrink-0 animate-spin text-[var(--color-brand-yellow,var(--brand-yellow))]"
                aria-hidden="true"
              />
            ) : (
              <Circle
                className="mt-0.5 h-3.5 w-3.5 shrink-0 text-muted-foreground"
                aria-hidden="true"
              />
            )}
            <span
              dir="auto"
              className={step.status === "done" ? "text-muted-foreground line-through" : ""}
            >
              {step.title}
              {step.validation && (
                <span className="block text-[10px] text-muted-foreground">✔︎ {step.validation}</span>
              )}
            </span>
          </li>
        ))}
      </ol>
    </div>
  );
}
