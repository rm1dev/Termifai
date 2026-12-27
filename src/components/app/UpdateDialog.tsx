import { useEffect, useRef } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import {
  AlertCircle,
  CheckCircle2,
  Download,
  ExternalLink,
  Loader2,
  RefreshCw,
  Sparkles,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import type { UpdaterStatusSnapshot } from "@/lib/api/updater";
import {
  computeDownloadPercent,
  formatBytes,
  formatUpdateDate,
} from "@/lib/updater-utils";

interface UpdateDialogProps {
  open: boolean;
  status: UpdaterStatusSnapshot | null;
  onClose: () => void;
  onCheckAgain: () => void;
  onInstallAndRestart: () => void;
  onDownload: () => void;
  onSkipVersion: (version: string) => void;
  onOpenReleasePage: (url?: string | null) => void;
}

export function UpdateDialog({
  open,
  status,
  onClose,
  onCheckAgain,
  onInstallAndRestart,
  onDownload,
  onSkipVersion,
  onOpenReleasePage,
}: UpdateDialogProps) {
  const backdropMouseDownRef = useRef(false);
  const phase = status?.phase ?? "idle";
  const update = status?.update ?? null;
  const isInstalling = phase === "installing";
  const canDismiss = !isInstalling;

  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && canDismiss) {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, canDismiss, onClose]);

  if (!open) return null;

  const currentVersion = status?.currentVersion ?? update?.currentVersion ?? "";
  const percent = computeDownloadPercent(
    status?.downloadedBytes ?? 0,
    status?.totalBytes ?? null,
  );
  const formattedDate = formatUpdateDate(update?.pubDate);

  return (
    <div
      className="fixed inset-0 z-[85] flex items-center justify-center bg-black/65 backdrop-blur-sm"
      onMouseDown={(event) => {
        backdropMouseDownRef.current = event.target === event.currentTarget;
      }}
      onClick={(event) => {
        if (
          event.target === event.currentTarget &&
          backdropMouseDownRef.current &&
          canDismiss
        ) {
          backdropMouseDownRef.current = false;
          onClose();
        }
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="termifai-update-dialog-title"
        className="flex max-h-[85vh] w-[520px] max-w-[92vw] flex-col overflow-hidden rounded-xl border border-border bg-[var(--color-surface)] shadow-2xl"
        onClick={(event) => event.stopPropagation()}
      >
        {/* Header */}
        <div className="flex shrink-0 items-center justify-between border-b border-border bg-[var(--color-sidebar)] px-5 py-3.5">
          <div className="flex items-center gap-2">
            <Sparkles className="h-4 w-4 text-[var(--color-brand-cyan)]" />
            <h3
              id="termifai-update-dialog-title"
              className="text-sm font-semibold text-foreground"
            >
              Software Update
            </h3>
            {update && (phase === "available" || phase === "downloading" || phase === "ready" || phase === "installing") && (
              <span className="rounded bg-[var(--color-surface-2)] px-1.5 py-0.5 font-mono text-[10px] font-medium text-muted-foreground">
                v{currentVersion} → v{update.version}
              </span>
            )}
          </div>
          {canDismiss && (
            <button
              type="button"
              onClick={onClose}
              className="flex h-6 w-6 items-center justify-center rounded text-muted-foreground transition hover:bg-[var(--color-surface-2)] hover:text-foreground"
              aria-label="Close update dialog"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          )}
        </div>

        {/* Body */}
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-5">
          {phase === "checking" && (
            <div className="flex flex-col items-center gap-3 py-8 text-center">
              <Loader2 className="h-7 w-7 animate-spin text-[var(--color-brand-cyan)]" />
              <div className="text-sm font-medium text-foreground">
                Checking for updates…
              </div>
              <p className="text-xs text-muted-foreground">
                Current version: v{currentVersion}
              </p>
            </div>
          )}

          {(phase === "idle" || phase === "upToDate") && (
            <div className="flex flex-col items-center gap-3 py-8 text-center">
              <CheckCircle2 className="h-8 w-8 text-[var(--color-brand-green)]" />
              <div className="text-sm font-medium text-foreground">
                {phase === "upToDate"
                  ? `Termifai v${currentVersion} is up to date.`
                  : `Running Termifai v${currentVersion}`}
              </div>
              <p className="text-xs text-muted-foreground">
                {phase === "upToDate"
                  ? "You already have the latest published release."
                  : "Check GitHub Releases to see if a newer version is available."}
              </p>
            </div>
          )}

          {update &&
            (phase === "available" ||
              phase === "downloading" ||
              phase === "ready" ||
              phase === "installing") && (
              <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <div className="text-base font-semibold text-foreground">
                      Termifai v{update.version}
                    </div>
                    {formattedDate && (
                      <div className="mt-0.5 text-xs text-muted-foreground">
                        Released {formattedDate}
                      </div>
                    )}
                  </div>
                  {phase === "ready" && (
                    <span className="inline-flex items-center gap-1.5 rounded-full bg-[var(--color-brand-green)]/15 px-2.5 py-1 text-xs font-medium text-[var(--color-brand-green)]">
                      <CheckCircle2 className="h-3.5 w-3.5" />
                      Ready to install
                    </span>
                  )}
                  {phase === "available" && !update.canAutoUpdate && (
                    <span className="inline-flex items-center gap-1.5 rounded-full bg-[var(--color-brand-yellow)]/15 px-2.5 py-1 text-xs font-medium text-[var(--color-brand-yellow)]">
                      Manual download
                    </span>
                  )}
                </div>

                {phase === "downloading" && (
                  <div className="space-y-2 rounded-lg border border-border bg-[var(--color-surface-2)]/50 p-3.5">
                    <div className="flex items-center justify-between text-xs">
                      <span className="flex items-center gap-2 font-medium text-foreground">
                        <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--color-brand-cyan)]" />
                        Downloading update…
                      </span>
                      <span className="font-mono text-muted-foreground">
                        {status?.totalBytes
                          ? `${formatBytes(status.downloadedBytes)} / ${formatBytes(status.totalBytes)}${percent !== null ? ` (${percent}%)` : ""}`
                          : formatBytes(status?.downloadedBytes ?? 0)}
                      </span>
                    </div>
                    <Progress
                      value={percent ?? undefined}
                      className={percent === null ? "animate-pulse" : undefined}
                    />
                  </div>
                )}

                {phase === "installing" && (
                  <div className="flex items-center gap-2.5 rounded-lg border border-border bg-[var(--color-surface-2)]/50 p-3.5 text-sm text-foreground">
                    <Loader2 className="h-4 w-4 animate-spin text-[var(--color-brand-cyan)]" />
                    <span>Installing update and restarting Termifai…</span>
                  </div>
                )}

                {phase === "ready" && (
                  <div className="rounded-lg border border-[var(--color-brand-green)]/30 bg-[var(--color-brand-green)]/10 px-3.5 py-2.5 text-xs leading-relaxed text-foreground">
                    The update package has been downloaded and cryptographically verified. Restarting will close active terminal sessions.
                  </div>
                )}

                {phase === "available" && update.canAutoUpdate && (
                  <div className="rounded-lg border border-border bg-[var(--color-surface-2)]/40 px-3.5 py-2.5 text-xs leading-relaxed text-muted-foreground">
                    Termifai will download, verify the signature, install the update, and restart. Active terminal sessions will close on restart.
                  </div>
                )}

                {phase === "available" && !update.canAutoUpdate && (
                  <div className="rounded-lg border border-[var(--color-brand-yellow)]/30 bg-[var(--color-brand-yellow)]/10 px-3.5 py-2.5 text-xs leading-relaxed text-foreground">
                    Automatic installation is unavailable for this release (missing signed updater manifest for your platform). Download the latest installer directly from GitHub Releases.
                  </div>
                )}

                {update.notes && (
                  <div className="space-y-2">
                    <div className="text-xs font-medium uppercase tracking-wider text-muted-foreground">
                      Release Notes
                    </div>
                    <div className="max-h-56 overflow-y-auto rounded-lg border border-border bg-background/60 p-3.5 text-xs leading-relaxed text-foreground [&_a]:text-[var(--color-brand-cyan)] [&_a]:underline [&_code]:rounded [&_code]:bg-[var(--color-surface-2)] [&_code]:px-1 [&_code]:py-0.5 [&_code]:font-mono [&_h1]:mb-2 [&_h1]:text-sm [&_h1]:font-semibold [&_h2]:mb-1.5 [&_h2]:mt-3 [&_h2]:text-xs [&_h2]:font-semibold [&_h3]:mb-1 [&_h3]:mt-2 [&_h3]:text-xs [&_h3]:font-semibold [&_li]:ml-4 [&_li]:list-disc [&_p]:mb-2 [&_table]:w-full [&_table]:border-collapse [&_td]:border [&_td]:border-border [&_td]:px-2 [&_td]:py-1 [&_th]:border [&_th]:border-border [&_th]:bg-[var(--color-surface-2)] [&_th]:px-2 [&_th]:py-1 [&_th]:text-left [&_ul]:mb-2 [&_ul]:space-y-1">
                      <ReactMarkdown
                        remarkPlugins={[remarkGfm]}
                        components={{
                          a: ({ href, children, ...props }) => (
                            <a
                              {...props}
                              href={href}
                              onClick={(event) => {
                                event.preventDefault();
                                if (href?.startsWith("https://github.com/rm1dev/termifai/")) {
                                  onOpenReleasePage(href);
                                } else if (href) {
                                  onOpenReleasePage(update.releaseUrl);
                                }
                              }}
                            >
                              {children}
                            </a>
                          ),
                        }}
                      >
                        {update.notes}
                      </ReactMarkdown>
                    </div>
                  </div>
                )}
              </div>
            )}

          {phase === "error" && (
            <div className="space-y-3 py-2">
              <div className="flex items-start gap-2.5 rounded-lg border border-destructive/40 bg-destructive/10 p-3.5 text-xs leading-relaxed text-foreground">
                <AlertCircle className="mt-0.5 h-4 w-4 shrink-0 text-destructive" />
                <div>
                  <div className="font-medium">Update failed</div>
                  <div className="mt-1 text-muted-foreground">
                    {status?.error ?? "An unexpected error occurred while checking or installing the update."}
                  </div>
                </div>
              </div>
              {update && (
                <p className="text-xs text-muted-foreground">
                  You can retry or download Termifai v{update.version} directly from GitHub Releases.
                </p>
              )}
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t border-border bg-[var(--color-sidebar)]/60 px-5 py-3">
          <div className="flex items-center gap-2">
            {update && (phase === "available" || phase === "ready") && (
              <button
                type="button"
                onClick={() => {
                  onSkipVersion(update.version);
                  onClose();
                }}
                className="text-xs text-muted-foreground transition hover:text-foreground"
              >
                Skip this version
              </button>
            )}
            {(update || phase === "error") && (
              <button
                type="button"
                onClick={() => onOpenReleasePage(update?.releaseUrl)}
                className="inline-flex items-center gap-1 text-xs text-muted-foreground transition hover:text-foreground"
              >
                <ExternalLink className="h-3 w-3" />
                GitHub
              </button>
            )}
          </div>

          <div className="flex items-center gap-2">
            {canDismiss && (
              <Button variant="ghost" size="sm" onClick={onClose}>
                {phase === "available" || phase === "ready" ? "Later" : "Close"}
              </Button>
            )}

            {(phase === "idle" || phase === "upToDate") && (
              <Button size="sm" onClick={onCheckAgain} className="gap-1.5">
                <RefreshCw className="h-3.5 w-3.5" />
                Check Again
              </Button>
            )}

            {phase === "error" && (
              <Button
                size="sm"
                onClick={update?.canAutoUpdate ? onDownload : onCheckAgain}
                className="gap-1.5"
              >
                <RefreshCw className="h-3.5 w-3.5" />
                Retry
              </Button>
            )}

            {phase === "available" && update && !update.canAutoUpdate && (
              <Button
                size="sm"
                onClick={() => onOpenReleasePage(update.releaseUrl)}
                className="gap-1.5"
              >
                <Download className="h-3.5 w-3.5" />
                Download from GitHub
              </Button>
            )}

            {phase === "available" && update?.canAutoUpdate && (
              <Button size="sm" onClick={onInstallAndRestart} className="gap-1.5">
                <Download className="h-3.5 w-3.5" />
                Update &amp; Restart
              </Button>
            )}

            {phase === "ready" && (
              <Button size="sm" onClick={onInstallAndRestart} className="gap-1.5">
                <RefreshCw className="h-3.5 w-3.5" />
                Restart to Update
              </Button>
            )}

            {phase === "downloading" && (
              <Button size="sm" disabled className="gap-1.5">
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                Downloading…
              </Button>
            )}

            {phase === "installing" && (
              <Button size="sm" disabled className="gap-1.5">
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                Installing…
              </Button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
