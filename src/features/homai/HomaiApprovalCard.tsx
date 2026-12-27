import type { RefObject } from "react";
import { CornerDownLeft, FileCode2, ShieldAlert, ShieldCheck } from "lucide-react";
import type { HomaiApprovalPrompt } from "@/lib/api/homai";
import { HomaiBashCode } from "./HomaiBashCode";
import { messageDirection } from "./message-direction";

const kindLabels: Record<string, string> = {
  command: "Command",
  fileEdit: "File edit",
  terminalInput: "Terminal input",
  resume: "Resume",
};

export function HomaiApprovalCard({
  approval,
  cardRef,
  onDecide,
}: {
  approval: HomaiApprovalPrompt;
  cardRef?: RefObject<HTMLDivElement | null>;
  onDecide: (approved: boolean) => void;
}) {
  const isResume = approval.kind === "resume";
  const isRisky = Boolean(approval.risk);
  const kindLabel = kindLabels[approval.kind] ?? approval.kind;
  const title = isResume
    ? "Hand control back to Homai"
    : isRisky
      ? "Confirm sensitive change"
      : "Approval required";

  const containerTone = isResume
    ? "border-[var(--color-brand-cyan)]/40 bg-[var(--color-brand-cyan)]/5"
    : isRisky
      ? "border-destructive/50 bg-destructive/5"
      : "border-primary/40 bg-surface/80";

  const iconTone = isResume
    ? "text-[var(--color-brand-cyan)]"
    : isRisky
      ? "text-destructive"
      : "text-primary";

  const primaryButtonTone = isRisky
    ? "bg-destructive text-destructive-foreground hover:bg-destructive/90"
    : "bg-primary text-primary-foreground hover:bg-primary/90";

  return (
    <div
      ref={cardRef}
      tabIndex={-1}
      role="group"
      aria-label="Action approval"
      className={`space-y-2.5 rounded-xl border p-3 focus-visible:outline focus-visible:outline-1 focus-visible:outline-primary ${containerTone}`}
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          {isResume ? (
            <CornerDownLeft className={`h-4 w-4 shrink-0 ${iconTone}`} aria-hidden="true" />
          ) : isRisky ? (
            <ShieldAlert className={`h-4 w-4 shrink-0 ${iconTone}`} aria-hidden="true" />
          ) : (
            <ShieldCheck className={`h-4 w-4 shrink-0 ${iconTone}`} aria-hidden="true" />
          )}
          <span className="truncate text-xs font-semibold text-foreground">{title}</span>
        </div>
        <span className="shrink-0 rounded-full border border-border/70 bg-background/60 px-2 py-0.5 text-[10px] font-medium text-muted-foreground">
          {kindLabel}
        </span>
      </div>

      {approval.explanation && (
        <p dir={messageDirection(approval.explanation)} className="select-text text-sm leading-relaxed text-foreground/90">
          {approval.explanation}
        </p>
      )}

      {approval.risk && (
        <div className="rounded-lg border border-destructive/35 bg-destructive/10 px-2.5 py-2">
          <p dir={messageDirection(approval.risk)} className="select-text text-xs leading-relaxed text-destructive">
            {approval.risk}
          </p>
        </div>
      )}

      {approval.command ? (
        <pre
          className="max-h-48 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border/60 bg-background/60 px-2.5 py-2 text-xs"
          dir="ltr"
        >
          <HomaiBashCode source={approval.command} />
        </pre>
      ) : approval.path ? (
        <div className="overflow-hidden rounded-lg border border-border/60 bg-background/60">
          <div className="flex items-center gap-1.5 border-b border-border/50 bg-muted/30 px-2.5 py-1.5 text-[11px] text-muted-foreground">
            <FileCode2 className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            <span dir="ltr" className="truncate font-mono">
              {approval.path}
            </span>
          </div>
          {approval.content && (
            <pre
              className="max-h-48 overflow-auto whitespace-pre-wrap break-words px-2.5 py-2 text-xs"
              dir="ltr"
            >
              {approval.content}
            </pre>
          )}
        </div>
      ) : null}

      <div className="flex items-center gap-2 pt-0.5">
        <button
          type="button"
          className={`rounded-lg px-3 py-1.5 text-xs font-medium transition-colors ${primaryButtonTone}`}
          onClick={() => onDecide(true)}
        >
          {isResume ? "Continue" : "Approve"}
        </button>
        <button
          type="button"
          className="rounded-lg border border-border bg-background/60 px-3 py-1.5 text-xs font-medium text-foreground hover:bg-accent"
          onClick={() => onDecide(false)}
        >
          {isResume ? "Stop" : "Reject"}
        </button>
      </div>
    </div>
  );
}
