import { messageDirection } from "./message-direction";
import { HomaiBashCode } from "./HomaiBashCode";
import { actionResult } from "./action-result";
import { Fragment, useState } from "react";
import { ChevronDown, ChevronUp } from "lucide-react";
import type { HomaiActionProgress, HomaiPlanStep } from "@/lib/api/homai";

function statusColor(status: HomaiActionProgress["status"], exitCode?: number) {
  return status === "failed" || status === "rejected" || status === "interrupted" || (exitCode !== undefined && exitCode !== 0) ? "text-destructive" : status === "completed" ? "text-[var(--color-brand-green,var(--brand-green))]" : "text-[var(--color-brand-yellow,var(--brand-yellow))]";
}
export function HomaiTerminalActions({ actions }: { actions: HomaiActionProgress[] }) {
  if (!actions.length) return null;
  return <div className="min-w-0 max-w-full space-y-2">{actions.map(action => <HomaiActionCard key={action.actionId} action={action} />)}</div>;
}
function HomaiActionCard({ action }: { action: HomaiActionProgress }) {
  const actions = [action];
  const [expanded, setExpanded] = useState(false);
  const id = actions[0]?.requestId;
  if (!actions.length) return null;
  const entries = actions.map(action => ({ ...action, display: actionResult(action.result) }));
  const single = entries.length === 1 ? entries[0] : undefined;
  const showRisk = Boolean(action.risk && (action.status === "awaitingApproval" || action.status === "rejected"));
  return <div className="min-w-0 max-w-full">{action.explanation && <p dir={messageDirection(action.explanation)} className="mt-2 select-text text-sm leading-relaxed text-muted-foreground">{action.explanation}</p>}{showRisk && <p dir={messageDirection(action.risk!)} className="mt-1 select-text text-xs text-destructive">{action.risk}</p>}<section aria-label="Terminal actions" className="mt-2 min-w-0 max-w-full select-text overflow-hidden rounded-md border border-border bg-muted/20 text-xs">
    <button type="button" aria-expanded={expanded} aria-controls={`actions-${id}`} onClick={() => setExpanded(value => !value)} className="flex w-full items-center gap-2 px-2 py-1 text-muted-foreground hover:text-foreground"><span className="mr-auto">Terminal actions · {actions.length}</span>{single && <span className={`text-[10px] ${statusColor(single.status, single.display.exitCode)}`}>{single.status === "waitingForInput" ? "Input needed" : single.status === "awaitingApproval" ? "Approval needed" : single.status}{single.display.exitCode !== undefined && ` · exit ${single.display.exitCode}`}{single.display.truncated && " · truncated"}</span>}{expanded ? <ChevronUp className="h-3 w-3 shrink-0" /> : <ChevronDown className="h-3 w-3 shrink-0" />}</button>
    <div id={`actions-${id}`} className="px-2 pb-1.5"><pre dir="ltr" className={`whitespace-pre-wrap break-words text-left leading-[1.4] ${expanded ? "" : "line-clamp-4"}`} style={expanded ? undefined : { maxHeight: "5.6em", overflow: "hidden" }}>{entries.map((action, index) => <Fragment key={action.actionId}>{index > 0 && "\n"}{!single && <><span className={statusColor(action.status, action.display.exitCode)}>[{action.status}{action.display.exitCode !== undefined && ` · exit ${action.display.exitCode}`}{action.display.truncated && " · truncated"}]</span>{" "}</>}<HomaiBashCode source={action.description.replace(/(?:\r?\n)+$/u, "")} />{action.display.text && <span className="text-muted-foreground">{"\n"}{action.display.text}</span>}</Fragment>)}</pre></div>
  </section></div>;
}
const planMark = { pending: "○", inProgress: "◐", done: "✓", failed: "✗" } as const;
export function HomaiPlan({ steps }: { steps: HomaiPlanStep[] }) {
  return <ol aria-label="Task plan" className="mb-2 space-y-1 rounded-md border border-border bg-muted/20 p-2 text-xs">{steps.map((step, index) => <li key={index} className="flex gap-2" aria-label={`${step.title}: ${step.status}`}><span aria-hidden className={step.status === "done" ? "text-[var(--color-brand-green,var(--brand-green))]" : step.status === "failed" ? "text-destructive" : step.status === "inProgress" ? "text-[var(--color-brand-yellow,var(--brand-yellow))]" : "text-muted-foreground"}>{planMark[step.status]}</span><span dir="auto" className={step.status === "done" ? "text-muted-foreground line-through" : ""}>{step.title}{step.validation && <span className="block text-[10px] text-muted-foreground">✔︎ {step.validation}</span>}</span></li>)}</ol>;
}
