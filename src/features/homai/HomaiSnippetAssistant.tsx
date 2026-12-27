import { useCallback, useEffect, useId, useRef, useState } from "react";
import { ArrowUp, Check, RotateCcw, Square, X } from "lucide-react";
import type { SnippetGroup } from "@/components/app/types";
import { openSettingsWindow } from "@/lib/api/terminal";
import {
  authorHomaiSnippet,
  cancelHomaiRequest,
  discoverHomaiClis,
  onHomaiResponse,
  type HomaiResponseUpdate,
  type HomaiSnippetDraft,
} from "@/lib/api/homai";
import { invalidateHomaiModels } from "./cached-models";
import { editChatDraft, restoreFailedChatDraft, submitChatDraft, type ChatDraft } from "./chat-draft";
import { HomaiIcon } from "./HomaiIcon";
import { HomaiMessage } from "./HomaiMessage";
import { HomaiModelPicker } from "./HomaiModelPicker";
import { messageDirection } from "./message-direction";
import { chatModel, homaiProviders } from "./providers";
import {
  finishSnippetReply,
  formStateToDraft,
  snippetChatHistory,
  summarizeHomaiDraft,
  updateSnippetStream,
  type SnippetChatEntry,
  type SnippetFormState,
} from "./snippet-draft";
import { useHomaiPreferences } from "./use-homai-preferences";
import { useHomaiProviderConfig } from "./use-homai-provider-config";
import { useHomaiTypography } from "./use-homai-typography";

const EXAMPLE_PROMPTS = [
  {
    label: "Tail Docker logs",
    prompt: "Create a command snippet to tail Docker logs with service and line count variables",
  },
  {
    label: "Systemd service script",
    prompt: "Write a sudo script to manage a systemd service with an enum action variable (status, restart, reload)",
  },
  {
    label: "Keyword shortcut",
    prompt: "Create a text snippet with keyword dkps for docker ps --format table",
  },
] as const;

export interface HomaiSnippetAssistantProps {
  currentForm: SnippetFormState;
  groups: SnippetGroup[];
  isEditingExisting: boolean;
  autoFocus?: boolean;
  onApplyDraft: (draft: HomaiSnippetDraft) => void;
  onClose: () => void;
}

export function HomaiSnippetAssistant({
  currentForm,
  groups,
  isEditingExisting,
  autoFocus = false,
  onApplyDraft,
  onClose,
}: HomaiSnippetAssistantProps) {
  const promptInputId = useId();
  const typography = useHomaiTypography();
  const promptInput = useRef<HTMLTextAreaElement>(null);
  const transcript = useRef<HTMLDivElement>(null);
  const followLatest = useRef(true);
  const lastScrollTop = useRef(0);

  const { provider, setProvider, model, setModel, reasoningEffort, disabledSkills } = useHomaiPreferences();
  const { config: providerConfig, loading: providersLoading, error: providersError } = useHomaiProviderConfig();
  const providerReady =
    !providersLoading &&
    !providersError &&
    !!providerConfig?.enabledProviders.includes(provider) &&
    (provider !== "openAiCompatible" || providerConfig.models.length > 0);

  const userPickedProvider = useRef(false);
  useEffect(() => {
    if (providersLoading || providersError || !providerConfig || providerReady || userPickedProvider.current) return;
    let mounted = true;
    void discoverHomaiClis(false)
      .then((diagnostics) => {
        if (!mounted) return;
        const readyCli = homaiProviders.find(
          (item) =>
            item.executable &&
            providerConfig.enabledProviders.includes(item.id) &&
            diagnostics.some((diag) => diag.executable === item.executable && diag.status === "ready"),
        );
        if (readyCli) setProvider(readyCli.id);
      })
      .catch(() => {});
    return () => {
      mounted = false;
    };
  }, [providersLoading, providersError, providerConfig, providerReady]);

  useEffect(() => {
    if (autoFocus) {
      promptInput.current?.focus({ preventScroll: true });
    }
  }, [autoFocus]);

  const requestRef = useRef<string | undefined>(undefined);
  const cancelledRequestRef = useRef<string | undefined>(undefined);
  const hadProgressRef = useRef(false);
  useEffect(
    () => () => {
      if (requestRef.current) void cancelHomaiRequest(requestRef.current);
    },
    [],
  );

  const [eventsReady, setEventsReady] = useState(false);
  const [messages, setMessages] = useState<SnippetChatEntry[]>([]);
  const [appliedRequestId, setAppliedRequestId] = useState<string | null>(null);
  const [draft, setDraft] = useState<ChatDraft>({ text: "", revision: 0 });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const pendingUpdatesRef = useRef<HomaiResponseUpdate[]>([]);
  const updateFrameRef = useRef<number | undefined>(undefined);
  const flushPendingUpdates = useCallback(() => {
    if (updateFrameRef.current !== undefined) {
      cancelAnimationFrame(updateFrameRef.current);
      updateFrameRef.current = undefined;
    }
    const queued = pendingUpdatesRef.current;
    if (!queued.length) return;
    pendingUpdatesRef.current = [];
    setMessages((items) => {
      let next = items;
      for (const update of queued) {
        next = next.map((item) => updateSnippetStream(item, update));
      }
      return next;
    });
  }, []);

  useEffect(
    () => () => {
      if (updateFrameRef.current !== undefined) cancelAnimationFrame(updateFrameRef.current);
    },
    [],
  );

  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    void onHomaiResponse((update) => {
      if (update.requestId === requestRef.current) {
        if (update.content || update.thinking) hadProgressRef.current = true;
        pendingUpdatesRef.current.push(update);
        if (updateFrameRef.current === undefined) {
          updateFrameRef.current = requestAnimationFrame(() => {
            updateFrameRef.current = undefined;
            flushPendingUpdates();
          });
        }
      }
    })
      .then((unlisten) => {
        if (disposed) {
          unlisten();
        } else {
          stop = unlisten;
          setEventsReady(true);
        }
      })
      .catch((err) => {
        if (!disposed) setError(String(err));
      });
    return () => {
      disposed = true;
      stop?.();
    };
  }, [flushPendingUpdates]);

  useEffect(() => {
    if (!followLatest.current) return;
    if (transcript.current) {
      transcript.current.scrollTop = transcript.current.scrollHeight;
      lastScrollTop.current = transcript.current.scrollTop;
    }
  }, [messages]);

  const currentFormRef = useRef(currentForm);
  currentFormRef.current = currentForm;
  const onApplyDraftRef = useRef(onApplyDraft);
  onApplyDraftRef.current = onApplyDraft;

  async function send(retryText?: string) {
    const isRetry = typeof retryText === "string";
    const effectiveModel = chatModel(providerConfig, provider, model);
    const textToSend = isRetry ? retryText : draft.text;
    if (!textToSend.trim() || busy || requestRef.current || !eventsReady || !providerReady) return;

    followLatest.current = true;
    const requestId = crypto.randomUUID();
    requestRef.current = requestId;
    cancelledRequestRef.current = undefined;
    hadProgressRef.current = false;

    const originalDraft = isRetry ? undefined : draft;
    const history = snippetChatHistory(messages);
    const currentSnippetDraft = formStateToDraft(currentFormRef.current);

    setBusy(true);
    setError("");
    if (!isRetry) setDraft(submitChatDraft(draft));

    setMessages((items) => [
      ...items,
      { role: "user", content: textToSend },
      { role: "assistant", content: "", requestId, pending: true, rounds: [] },
    ]);

    try {
      const response = await authorHomaiSnippet(
        textToSend,
        history,
        currentSnippetDraft,
        requestId,
        provider,
        disabledSkills,
        effectiveModel || undefined,
        model === effectiveModel ? reasoningEffort : undefined,
      ).catch((err) => {
        if (/model|not enabled|404|catalog/i.test(String(err))) invalidateHomaiModels(provider);
        throw err;
      });
      flushPendingUpdates();
      setMessages((items) =>
        items.map((item) =>
          item.requestId === requestId
            ? finishSnippetReply(item, response.reply, response.draft)
            : item,
        ),
      );
      if (response.draft) {
        onApplyDraftRef.current(response.draft);
        setAppliedRequestId(requestId);
      }
    } catch (err) {
      flushPendingUpdates();
      const messageText = String(err);
      const wasCancelled =
        cancelledRequestRef.current === requestId || /Request cancelled/i.test(messageText);
      if (!wasCancelled && !hadProgressRef.current) {
        setMessages((items) => {
          const assistantIdx = items.findIndex((item) => item.requestId === requestId);
          if (assistantIdx < 0) return items;
          const removeFrom =
            assistantIdx > 0 && items[assistantIdx - 1].role === "user"
              ? assistantIdx - 1
              : assistantIdx;
          return items.slice(0, removeFrom).concat(items.slice(assistantIdx + 1));
        });
        setError(messageText);
        if (originalDraft) {
          setDraft((current) => restoreFailedChatDraft(current, originalDraft));
        }
      } else {
        setMessages((items) =>
          items.map((item) =>
            item.requestId === requestId
              ? finishSnippetReply(item, undefined, undefined, messageText)
              : item,
          ),
        );
      }
    } finally {
      if (cancelledRequestRef.current === requestId) cancelledRequestRef.current = undefined;
      requestRef.current = undefined;
      setBusy(false);
    }
  }

  function resetChat() {
    if (busy) return;
    setMessages([]);
    setAppliedRequestId(null);
    setError("");
  }

  const groupNameMap = new Map<string, string>();
  for (const g of groups) {
    groupNameMap.set(g.id, g.name);
  }

  return (
    <aside
      aria-label="Homai Snippet Builder"
      style={typography}
      className="homai-chat flex w-[400px] max-w-[46%] shrink-0 flex-col border-l border-border bg-background/60 p-3 text-foreground"
    >
      <div className="mb-2 flex shrink-0 items-center justify-between gap-2 border-b border-border pb-2">
        <div className="flex min-w-0 items-center gap-1.5">
          <HomaiIcon className="h-3.5 w-3.5 shrink-0 text-[var(--color-brand-orange)]" />
          <span className="truncate text-xs font-semibold text-foreground">
            Homai Snippet Builder
          </span>
        </div>
        <div className="flex items-center gap-1">
          {messages.length > 0 && (
            <button
              type="button"
              disabled={busy}
              onClick={resetChat}
              title="Clear conversation"
              className="flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-muted-foreground hover:bg-accent hover:text-foreground disabled:opacity-40"
            >
              <RotateCcw className="h-3 w-3" />
              Clear
            </button>
          )}
          <button
            type="button"
            onClick={onClose}
            aria-label="Hide Homai assistant"
            title="Hide Homai"
            className="flex h-6 w-6 items-center justify-center rounded text-muted-foreground hover:bg-accent hover:text-foreground"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      <div
        ref={transcript}
        className="homai-transcript select-text min-h-0 min-w-0 flex-1 space-y-3 overflow-y-auto overflow-x-hidden pr-0.5"
        onScroll={(event) => {
          const node = event.currentTarget;
          if (node.scrollLeft !== 0) node.scrollLeft = 0;
          if (node.scrollTop !== lastScrollTop.current) {
            followLatest.current =
              node.scrollHeight - node.scrollTop - node.clientHeight < 48;
            lastScrollTop.current = node.scrollTop;
          }
        }}
      >
        {messages.length === 0 ? (
          <div className="flex flex-col justify-center gap-3 px-1 py-4">
            <div className="space-y-1.5">
              <p className="text-xs font-medium text-foreground">
                Describe the command, text template, or bash script you want to define.
              </p>
              <p className="text-[11px] leading-relaxed text-muted-foreground">
                Homai knows Termifai&apos;s snippet types,{" "}
                <code className="rounded bg-muted px-1 font-mono text-[10px]">{"{{variables}}"}</code>,
                keywords, sudo scripts, and OS targeting.
              </p>
              {isEditingExisting && (
                <p className="rounded-md border border-border bg-muted/25 px-2.5 py-1.5 text-[11px] text-muted-foreground">
                  Homai sees your current form fields and can update or extend them.
                </p>
              )}
            </div>
            <div className="space-y-1.5">
              <p className="text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
                Examples
              </p>
              {EXAMPLE_PROMPTS.map((item) => (
                <button
                  key={item.label}
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    setDraft((current) => editChatDraft(current, item.prompt));
                    promptInput.current?.focus({ preventScroll: true });
                  }}
                  className="block w-full rounded-lg border border-border bg-[var(--color-surface)] px-2.5 py-2 text-left text-[11px] text-foreground transition hover:bg-[var(--color-surface-2)] disabled:opacity-50"
                >
                  <span className="block font-medium">{item.label}</span>
                  <span className="mt-0.5 block truncate text-[10px] text-muted-foreground">
                    {item.prompt}
                  </span>
                </button>
              ))}
            </div>
          </div>
        ) : (
          <div aria-live="polite" className="min-w-0 w-full space-y-4 overflow-x-clip">
            {messages.map((message, index) => (
              <article
                key={index}
                className={
                  message.role === "user"
                    ? "group/message relative ms-auto w-fit min-w-0 max-w-[calc(100%-24px)] select-text rounded-xl bg-accent px-3 py-2"
                    : "group/message min-w-0 max-w-full select-text py-1"
                }
                aria-label={message.pending ? "Assistant response in progress" : undefined}
              >
                {message.role === "user" ? (
                  <HomaiMessage content={message.content} variant="user" />
                ) : (
                  message.rounds?.map((round) => (
                    <div key={round.index} className="min-w-0 max-w-full space-y-2">
                      {round.thinking && (
                        <details
                          className="my-1.5 text-xs text-muted-foreground"
                          open={message.pending || undefined}
                        >
                          <summary className="cursor-pointer">Thinking</summary>
                          <div className="mt-1.5">
                            <HomaiMessage content={round.thinking} />
                          </div>
                        </details>
                      )}
                      {round.content && <HomaiMessage content={round.content} />}
                    </div>
                  )) ?? <HomaiMessage content={message.content} />
                )}

                {message.pending &&
                  !message.content &&
                  !message.rounds?.some((round) => round.thinking) && (
                    <p role="status" className="animate-pulse text-xs text-muted-foreground">
                      Drafting snippet…
                    </p>
                  )}

                {message.interrupted && (
                  <div
                    role="alert"
                    className="mt-2 flex items-start justify-between gap-2 text-xs text-destructive"
                  >
                    <p className="select-text whitespace-pre-wrap">
                      {message.error || "Response interrupted."}
                    </p>
                    {!busy &&
                      index === messages.length - 1 &&
                      index > 0 &&
                      messages[index - 1]?.role === "user" && (
                        <button
                          type="button"
                          className="shrink-0 rounded border border-border px-2 py-0.5 text-foreground hover:bg-accent"
                          onClick={() => void send(messages[index - 1].content)}
                        >
                          Retry
                        </button>
                      )}
                  </div>
                )}

                {message.role === "assistant" && !message.pending && message.draft && (() => {
                  const summary = summarizeHomaiDraft(message.draft);
                  const isApplied = appliedRequestId === message.requestId;
                  const groupName = message.draft.groupId
                    ? groupNameMap.get(message.draft.groupId)
                    : undefined;
                  return (
                    <div className="mt-2 rounded-lg border border-border bg-[var(--color-surface)] p-2.5 text-xs">
                      <div className="flex items-start justify-between gap-2">
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span className="rounded bg-[var(--color-surface-2)] px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground">
                              {summary.kindLabel}
                            </span>
                            {groupName && (
                              <span className="truncate rounded bg-[var(--color-surface-2)] px-1.5 py-0.5 text-[10px] text-muted-foreground">
                                {groupName}
                              </span>
                            )}
                          </div>
                          <p className="mt-1 truncate font-medium text-foreground">
                            {message.draft.name}
                          </p>
                        </div>
                        <button
                          type="button"
                          onClick={() => {
                            onApplyDraft(message.draft!);
                            setAppliedRequestId(message.requestId ?? null);
                          }}
                          className="flex shrink-0 items-center gap-1 rounded border border-border bg-background px-2 py-1 text-[11px] font-medium text-foreground hover:bg-accent"
                        >
                          {isApplied ? (
                            <>
                              <Check className="h-3 w-3 text-[var(--color-brand-orange)]" />
                              Applied
                            </>
                          ) : (
                            "Re-apply"
                          )}
                        </button>
                      </div>
                      {summary.badges.length > 0 && (
                        <div className="mt-1.5 flex flex-wrap gap-1">
                          {summary.badges.map((badge) => (
                            <span
                              key={badge}
                              className="rounded border border-border/70 px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground"
                            >
                              {badge}
                            </span>
                          ))}
                        </div>
                      )}
                    </div>
                  );
                })()}
              </article>
            ))}
          </div>
        )}
      </div>

      <div className="mt-2 min-w-0 shrink-0 overflow-visible">
        {!providersLoading && !providerReady && (
          <div
            role="status"
            className="mb-2 flex items-center justify-between gap-2 rounded-md border border-border bg-muted/30 p-2 text-xs"
          >
            <span>
              {providersError
                ? `Provider settings unavailable: ${providersError}`
                : "Enable a CLI provider or choose API models."}
            </span>
            <button
              type="button"
              className="shrink-0 rounded border border-border px-2 py-1 hover:bg-accent"
              onClick={() => void openSettingsWindow("ai")}
            >
              AI Settings
            </button>
          </div>
        )}
        {error && (
          <p role="alert" className="mb-2 max-h-20 overflow-auto text-xs text-destructive">
            {error}
          </p>
        )}
        <form
          onSubmit={(event) => {
            event.preventDefault();
            event.stopPropagation();
            void send();
          }}
          className="overflow-visible rounded-xl border border-border bg-muted/20 p-2 focus-within:border-primary/60"
        >
          <label htmlFor={promptInputId} className="sr-only">
            Describe snippet
          </label>
          <textarea
            ref={promptInput}
            id={promptInputId}
            dir={messageDirection(draft.text)}
            placeholder="Describe what snippet to create or change…"
            value={draft.text}
            onChange={(event) => {
              const text = event.target.value;
              setDraft((current) => editChatDraft(current, text));
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
                event.preventDefault();
                void send();
              }
            }}
            rows={3}
            className="max-h-36 min-h-16 w-full resize-none border-0 bg-transparent p-1 text-xs outline-none"
          />
          <div className="flex items-center justify-between gap-1 pt-1">
            <span className="truncate px-1 text-[10px] text-muted-foreground">
              {busy ? "Homai is drafting…" : "Enter to send"}
            </span>
            <div className="flex min-w-0 items-center gap-1">
              <HomaiModelPicker
                provider={provider}
                onProvider={(value) => {
                  userPickedProvider.current = true;
                  setProvider(value);
                }}
                model={model}
                reasoningEffort={reasoningEffort}
                onModel={setModel}
                disabled={busy}
                config={providerConfig}
              />
              {busy ? (
                <button
                  type="button"
                  aria-label="Stop response"
                  title="Stop"
                  className="rounded-full bg-primary p-1.5 text-primary-foreground"
                  onClick={() => {
                    if (requestRef.current) {
                      cancelledRequestRef.current = requestRef.current;
                      void cancelHomaiRequest(requestRef.current).catch((err) =>
                        setError(String(err)),
                      );
                    }
                  }}
                >
                  <Square className="h-3.5 w-3.5" />
                </button>
              ) : (
                <button
                  type="submit"
                  aria-label="Send message"
                  title="Send"
                  disabled={!eventsReady || !providerReady || !draft.text.trim()}
                  className="rounded-full bg-primary p-1.5 text-primary-foreground disabled:opacity-40"
                >
                  <ArrowUp className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
          </div>
        </form>
      </div>
    </aside>
  );
}
