import type { RefObject } from "react";
import {
  ArrowUp,
  ChevronDown,
  Lock,
  MessageSquare,
  ShieldCheck,
  Square,
  Terminal,
  X,
} from "lucide-react";
import type {
  HomaiApiConfig,
  HomaiPermissionMode,
  HomaiProvider,
} from "@/lib/api/homai";
import { openSettingsWindow } from "@/lib/api/terminal";
import { HomaiModelPicker } from "./HomaiModelPicker";
import { messageDirection } from "./message-direction";
import { useDismissibleDetails } from "./use-dismissible-details";

const permissionOptions: ReadonlyArray<{
  value: HomaiPermissionMode;
  title: string;
  description: string;
}> = [
  {
    value: "supervised",
    title: "Supervised",
    description: "Ask for approval before every command and file change.",
  },
  {
    value: "chatOnly",
    title: "Chat only",
    description:
      "Discuss and inspect live terminal context without running commands or changing files.",
  },
];

export function HomaiComposer({
  promptInputId,
  promptInputRef,
  draftText,
  onDraftChange,
  onSubmit,
  onStop,
  busy,
  eventsReady,
  providerReady,
  providersLoading,
  providersError,
  providerConfig,
  provider,
  onProvider,
  model,
  reasoningEffort,
  onModel,
  mode,
  onMode,
  sessionId,
  shareLiveTerminal,
  label,
  selection,
  onClearSelection,
  terminalUncertain,
  resettingTerminal,
  onResetTerminal,
  waitingForInput,
  error,
  onDismissError,
}: {
  promptInputId: string;
  promptInputRef?: RefObject<HTMLTextAreaElement | null>;
  draftText: string;
  onDraftChange: (text: string) => void;
  onSubmit: () => void;
  onStop: () => void;
  busy: boolean;
  eventsReady: boolean;
  providerReady: boolean;
  providersLoading: boolean;
  providersError: string;
  providerConfig: HomaiApiConfig | null;
  provider: HomaiProvider;
  onProvider: (value: HomaiProvider) => void;
  model: string;
  reasoningEffort: string;
  onModel: (value: string, effort?: string) => void;
  mode: HomaiPermissionMode;
  onMode: (mode: HomaiPermissionMode) => void;
  sessionId?: string;
  shareLiveTerminal: boolean;
  label: string;
  selection?: string;
  onClearSelection: () => void;
  terminalUncertain: boolean;
  resettingTerminal: boolean;
  onResetTerminal: () => void;
  waitingForInput: boolean;
  error: string;
  onDismissError: () => void;
}) {
  const permissionPopover = useDismissibleDetails();
  const selectionLines = selection ? selection.split(/\r?\n/).length : 0;

  return (
    <div className="min-w-0 shrink-0 border-t border-border/50 bg-background/80 px-3 pb-2.5 pt-2">
      {!providersLoading && !providerReady && (
        <div
          role="status"
          className="mb-2 flex items-center justify-between gap-2 rounded-lg border border-border bg-surface/60 p-2 text-xs"
        >
          <span className="min-w-0 text-muted-foreground">
            {providersError
              ? `Provider settings unavailable: ${providersError}`
              : "Enable a CLI provider or choose API models to start chatting."}
          </span>
          <button
            type="button"
            className="shrink-0 rounded-md border border-border bg-background/60 px-2 py-1 font-medium text-foreground hover:bg-accent"
            onClick={() => void openSettingsWindow("ai")}
          >
            Open AI Settings
          </button>
        </div>
      )}

      {terminalUncertain && sessionId && (
        <div
          role="alert"
          className="mb-2 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-destructive/45 bg-destructive/10 p-2 text-xs"
        >
          <span className="min-w-0 text-foreground">
            Previous terminal action had an unknown outcome. Verify the terminal is back at an empty
            prompt.
          </span>
          <button
            type="button"
            disabled={resettingTerminal || busy}
            className="shrink-0 rounded-md border border-border bg-background px-2 py-1 font-medium hover:bg-accent disabled:opacity-50"
            onClick={onResetTerminal}
          >
            {resettingTerminal ? "Checking…" : "Prompt is ready · Resume actions"}
          </button>
        </div>
      )}

      {waitingForInput && (
        <div
          role="status"
          className="mb-2 flex items-start gap-2 rounded-lg border border-[var(--color-brand-cyan)]/35 bg-[var(--color-brand-cyan)]/10 p-2 text-xs"
        >
          <Lock
            className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--color-brand-cyan)]"
            aria-hidden="true"
          />
          <div className="min-w-0 space-y-1">
            <p className="text-foreground/90">
              Input needed in the attached terminal. Wait for its password prompt, then type only
              there. Input is not sent to Homai.
            </p>
            <button
              type="button"
              className="font-medium text-[var(--color-brand-cyan)] underline hover:opacity-80"
              onClick={() =>
                window.dispatchEvent(
                  new CustomEvent("homai:focus-terminal", { detail: { sessionId } }),
                )
              }
            >
              Focus terminal
            </button>
          </div>
        </div>
      )}

      {error && (
        <div
          role="alert"
          className="mb-2 flex items-start justify-between gap-2 rounded-lg border border-destructive/40 bg-destructive/10 px-2.5 py-1.5 text-xs text-destructive"
        >
          <p className="max-h-20 min-w-0 select-text overflow-auto whitespace-pre-wrap">{error}</p>
          <button
            type="button"
            aria-label="Dismiss error"
            onClick={onDismissError}
            className="shrink-0 rounded p-0.5 text-destructive/80 hover:bg-destructive/15 hover:text-destructive"
          >
            <X className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>
      )}

      <form
        onSubmit={event => {
          event.preventDefault();
          onSubmit();
        }}
        className="overflow-visible rounded-xl border border-border bg-surface/60 transition-colors focus-within:border-primary/60 focus-within:bg-surface/80"
      >
        {selection && (
          <div className="border-b border-border/60 bg-background/40 px-2.5 py-2">
            <div className="flex items-center justify-between gap-2 text-[11px] text-muted-foreground">
              <div className="flex min-w-0 items-center gap-1.5">
                <Terminal className="h-3 w-3 shrink-0" aria-hidden="true" />
                <span className="truncate font-medium text-foreground/85" dir="auto">
                  Selection · {label}
                </span>
                <span className="shrink-0 rounded-full bg-muted px-1.5 py-0.5 text-[10px]">
                  {selectionLines} {selectionLines === 1 ? "line" : "lines"}
                </span>
              </div>
              <button
                type="button"
                aria-label="Remove selection"
                disabled={busy}
                onClick={onClearSelection}
                className="shrink-0 rounded p-0.5 text-muted-foreground hover:bg-accent hover:text-foreground disabled:opacity-40"
              >
                <X className="h-3.5 w-3.5" aria-hidden="true" />
              </button>
            </div>
            <pre
              dir="ltr"
              className="mt-1.5 max-h-24 overflow-auto whitespace-pre-wrap break-words rounded-md bg-background/50 px-2 py-1 text-[11px] text-foreground/85"
            >
              {selection}
            </pre>
          </div>
        )}

        <label htmlFor={promptInputId} className="sr-only">
          Message
        </label>
        <textarea
          ref={promptInputRef}
          id={promptInputId}
          disabled={waitingForInput}
          dir={messageDirection(draftText)}
          placeholder={
            waitingForInput
              ? "Enter credentials only in the attached terminal"
              : sessionId && shareLiveTerminal
                ? "Ask about your live terminal or describe a task…"
                : "Ask a question or describe a task…"
          }
          value={draftText}
          onChange={event => onDraftChange(event.target.value)}
          onKeyDown={event => {
            if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
              event.preventDefault();
              onSubmit();
            }
          }}
          rows={3}
          className="max-h-48 min-h-[72px] w-full resize-none border-0 bg-transparent px-3 pb-1 pt-2.5 text-[length:inherit] outline-none placeholder:text-muted-foreground/75"
        />

        <div className="flex items-center justify-between gap-1.5 px-2 pb-2 pt-1">
          <details ref={permissionPopover} className="relative min-w-0 shrink-0">
            <summary
              className={`flex cursor-pointer list-none items-center gap-1 rounded-lg border px-2 py-1 text-xs font-medium transition-colors ${
                mode === "supervised"
                  ? "border-border/70 bg-background/50 text-foreground hover:bg-accent"
                  : "border-border/60 bg-background/30 text-muted-foreground hover:bg-accent hover:text-foreground"
              }`}
              aria-label={`Permission mode: ${mode === "supervised" ? "Supervised" : "Chat only"}`}
            >
              {mode === "supervised" ? (
                <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-primary" aria-hidden="true" />
              ) : (
                <MessageSquare className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              )}
              <span>{mode === "supervised" ? "Supervised" : "Chat only"}</span>
              <ChevronDown className="h-3 w-3 shrink-0 opacity-70" aria-hidden="true" />
            </summary>

            <div className="absolute bottom-full left-0 z-30 mb-2 w-72 max-w-[calc(100vw-24px)] rounded-xl border border-border bg-popover p-2 text-popover-foreground shadow-xl">
              <p className="px-2 py-1 text-[11px] font-semibold text-muted-foreground">
                Permission mode
              </p>
              {permissionOptions.map(option => {
                const selected = mode === option.value;
                return (
                  <button
                    type="button"
                    key={option.value}
                    disabled={busy}
                    aria-pressed={selected}
                    className={`flex w-full items-start gap-2.5 rounded-lg p-2 text-left transition-colors hover:bg-accent disabled:opacity-50 ${
                      selected ? "bg-accent/70" : ""
                    }`}
                    onClick={() => {
                      onMode(option.value);
                      if (permissionPopover.current) permissionPopover.current.open = false;
                    }}
                  >
                    {option.value === "supervised" ? (
                      <ShieldCheck
                        className={`mt-0.5 h-3.5 w-3.5 shrink-0 ${
                          selected ? "text-primary" : "text-muted-foreground"
                        }`}
                        aria-hidden="true"
                      />
                    ) : (
                      <MessageSquare
                        className={`mt-0.5 h-3.5 w-3.5 shrink-0 ${
                          selected ? "text-foreground" : "text-muted-foreground"
                        }`}
                        aria-hidden="true"
                      />
                    )}
                    <span className="min-w-0 flex-1">
                      <span className="block text-xs font-medium text-foreground">
                        {option.title}
                        {selected && " ✓"}
                      </span>
                      <span className="mt-0.5 block text-[11px] leading-snug text-muted-foreground">
                        {option.description}
                      </span>
                    </span>
                  </button>
                );
              })}
            </div>
          </details>

          <div className="flex min-w-0 items-center gap-1.5">
            <HomaiModelPicker
              provider={provider}
              onProvider={onProvider}
              model={model}
              reasoningEffort={reasoningEffort}
              onModel={onModel}
              disabled={busy}
              config={providerConfig}
            />
            {busy ? (
              <button
                type="button"
                aria-label="Stop response"
                title="Stop"
                onClick={onStop}
                className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground transition-opacity hover:opacity-90"
              >
                <Square className="h-3.5 w-3.5 fill-current" aria-hidden="true" />
              </button>
            ) : (
              <button
                type="submit"
                aria-label="Send message"
                title="Send"
                disabled={!eventsReady || !providerReady || !draftText.trim()}
                className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground transition-opacity hover:opacity-90 disabled:opacity-40"
              >
                <ArrowUp className="h-4 w-4" aria-hidden="true" />
              </button>
            )}
          </div>
        </div>
      </form>

      <p
        className="mt-1.5 truncate px-1 text-[10px] text-muted-foreground"
        title="Conversation, Termifai terminal metadata, locally redacted live terminal context, attached selection and relevant memory are sent to the selected provider."
      >
        {busy ? (
          "Homai is responding…"
        ) : providersLoading ? (
          "Loading providers…"
        ) : providersError ? (
          `Provider settings unavailable: ${providersError}`
        ) : !providerReady ? (
          "Choose an enabled provider and API models in Settings → AI"
        ) : mode === "chatOnly" ? (
          sessionId && shareLiveTerminal
            ? "Chat only · live terminal read-only · commands disabled"
            : "Chat only · commands and file changes disabled"
        ) : sessionId ? (
          "Supervised · asks before every command or edit"
        ) : (
          <span>
            No terminal attached ·{" "}
            <button
              type="button"
              className="underline hover:text-foreground"
              onClick={() => onMode("chatOnly")}
            >
              Switch to Chat only
            </button>
          </span>
        )}
      </p>
    </div>
  );
}
