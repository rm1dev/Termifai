import { terminalContext } from "./terminal-context";
import {
  updateResponse,
  updateAction,
  updateContext,
  finishResponse,
  chatHistory,
  type ChatEntry,
} from "./response-state";
import { HomaiTerminalActions, HomaiPlan } from "./HomaiTerminalActions";
import { HomaiContextHeader } from "./HomaiContextHeader";
import { HomaiContextBadge } from "./HomaiContextBadge";
import { HomaiApprovalCard } from "./HomaiApprovalCard";
import { HomaiComposer } from "./HomaiComposer";
import { HomaiIcon } from "./HomaiIcon";
import { invalidateHomaiModels } from "./cached-models";
import { useHomaiProviderConfig } from "./use-homai-provider-config";
import { chatModel, homaiProviders } from "./providers";
import { requestsSnippet } from "./snippet-intent";
import { useHomaiPreferences } from "./use-homai-preferences";
import { HomaiMessage } from "./HomaiMessage";
import { HomaiSnippetAction } from "./HomaiSnippetAction";
import { editChatDraft, submitChatDraft, restoreFailedChatDraft, type ChatDraft } from "./chat-draft";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import {
  cancelHomaiRequest,
  discoverHomaiClis,
  getHomaiTerminalInputRevision,
  onHomaiAction,
  onHomaiApproval,
  onHomaiContext,
  onHomaiPlan,
  onHomaiResponse,
  resetHomaiTerminalState,
  resolveHomaiApproval,
  sendHomaiApiMessage,
  type HomaiApprovalPrompt,
  type HomaiResponseUpdate,
} from "@/lib/api/homai";

const LIVE_STARTERS = [
  "Explain the latest output",
  "Find errors in scrollback",
  "Suggest the next step",
];

const GENERAL_STARTERS = [
  "Troubleshoot an SSH issue",
  "Check disk and memory usage",
  "Create a reusable snippet",
];

export function HomaiChat({
  active,
  hostId,
  sessionId,
  label,
  selection,
  onClearSelection,
  onTitle,
}: {
  active: boolean;
  hostId?: string;
  sessionId?: string;
  label: string;
  selection?: string;
  onClearSelection: () => void;
  onTitle: (title: string) => void;
}) {
  const promptInputId = useId();
  const promptInput = useRef<HTMLTextAreaElement>(null);
  const transcript = useRef<HTMLDivElement>(null);
  const followLatest = useRef(true);
  const lastScrollTop = useRef(0);
  useEffect(() => {
    if (!active) return;
    promptInput.current?.focus({ preventScroll: true });
  }, [active, selection]);

  const {
    provider,
    setProvider,
    model,
    setModel,
    mode,
    setMode,
    disabledSkills,
    setDisabledSkills,
    shareLiveTerminal,
    setShareLiveTerminal,
    strictPrivacy,
    setStrictPrivacy,
  } = useHomaiPreferences();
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
    void discoverHomaiClis(false).then(diagnostics => {
      if (!mounted) return;
      const readyCli = homaiProviders.find(item =>
        item.executable &&
        providerConfig.enabledProviders.includes(item.id) &&
        diagnostics.some(diag => diag.executable === item.executable && diag.status === "ready")
      );
      if (readyCli) setProvider(readyCli.id);
    }).catch(() => {});
    return () => { mounted = false; };
  }, [providersLoading, providersError, providerConfig, providerReady]);

  const currentSession = useRef(sessionId);
  currentSession.current = sessionId;
  const requestRef = useRef<string | undefined>(undefined);
  const cancelledRequestRef = useRef<string | undefined>(undefined);
  const hadProgressRef = useRef(false);
  useEffect(() => () => { if (requestRef.current) void cancelHomaiRequest(requestRef.current); }, []);

  const [approval, setApproval] = useState<HomaiApprovalPrompt>();
  const approvalCard = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!active || !approval) return;
    const frame = requestAnimationFrame(() => {
      approvalCard.current?.scrollIntoView({ block: "nearest" });
      // Focus the review region, never an affirmative action button.
      approvalCard.current?.focus({ preventScroll: true });
    });
    return () => cancelAnimationFrame(frame);
  }, [active, approval?.actionId]);

  const [eventsReady, setEventsReady] = useState(false);
  const [messages, setMessages] = useState<ChatEntry[]>([]);
  const [terminalUncertain, setTerminalUncertain] = useState(false);
  const [resettingTerminal, setResettingTerminal] = useState(false);
  useEffect(() => { setTerminalUncertain(false); }, [sessionId]);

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
    setMessages(items => {
      let next = items;
      for (const update of queued) {
        next = next.map(item => updateResponse(item, update));
      }
      return next;
    });
  }, []);
  useEffect(() => () => {
    if (updateFrameRef.current !== undefined) cancelAnimationFrame(updateFrameRef.current);
  }, []);

  useEffect(() => {
    let disposed = false;
    const listeners: (() => void)[] = [];
    async function subscribe() {
      try {
        const subscriptions = [
          onHomaiApproval(prompt => { if (prompt.requestId === requestRef.current) setApproval(prompt); }),
          onHomaiAction(action => {
            if (action.requestId === requestRef.current) {
              hadProgressRef.current = true;
              setMessages(items => items.map(item => updateAction(item, action)));
              if (action.status === "completed" && action.result?.includes("\"interactiveSessionStarted\":true")) {
                window.dispatchEvent(new CustomEvent("homai:focus-terminal", { detail: { sessionId: action.sessionId } }));
              }
              if (action.status === "failed") {
                if (action.result?.includes("Terminal input changed since Homai was enabled")) {
                  setError("Terminal input changed. Return to an empty prompt and send your request again.");
                }
                if (action.result?.includes("unknown outcome")) {
                  setTerminalUncertain(true);
                }
              } else if (action.status === "completed") {
                setTerminalUncertain(false);
              }
            }
          }),
          onHomaiPlan(plan => {
            if (plan.requestId === requestRef.current) {
              hadProgressRef.current = true;
              setMessages(items =>
                items.map(item =>
                  item.role === "assistant" && item.requestId === plan.requestId
                    ? { ...item, plan: plan.steps }
                    : item,
                ),
              );
            }
          }),
          onHomaiResponse(update => {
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
          }),
          onHomaiContext(context => {
            if (context.requestId === requestRef.current) {
              setMessages(items => items.map(item => updateContext(item, context)));
            }
          }),
        ];
        const results = await Promise.allSettled(subscriptions);
        for (const result of results) {
          if (result.status === "fulfilled") {
            if (disposed) result.value();
            else listeners.push(result.value);
          }
        }
        if (!disposed) {
          if (results.every(result => result.status === "fulfilled")) setEventsReady(true);
          else setError("Could not connect Homai events. Reopen the terminal tab before sending a request.");
        }
      } catch (err) {
        if (!disposed) setError(String(err));
      }
    }
    void subscribe();
    return () => { disposed = true; listeners.forEach(stop => stop()); };
  }, [flushPendingUpdates]);

  async function decide(approved: boolean) {
    if (!approval) return;
    try {
      await resolveHomaiApproval(approval.actionId, approved);
      setApproval(undefined);
    } catch (err) {
      setError(String(err));
    }
  }

  const waitingForInput = messages.some(message =>
    message.actions?.some(action => action.status === "waitingForInput"),
  );
  const [draft, setDraft] = useState<ChatDraft>({ text: "", revision: 0 });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    if (!active || !followLatest.current || approval) return;
    if (transcript.current) {
      transcript.current.scrollTop = transcript.current.scrollHeight;
      lastScrollTop.current = transcript.current.scrollTop;
    }
  }, [active, messages, selection, approval]);

  async function send(retryText?: string) {
    const isRetry = typeof retryText === "string";
    const textToSend = isRetry ? retryText : draft.text;
    if (!textToSend.trim() || busy || requestRef.current || !eventsReady || !providerReady) return;
    followLatest.current = true;
    const requestId = crypto.randomUUID();
    requestRef.current = requestId;
    cancelledRequestRef.current = undefined;
    hadProgressRef.current = false;
    const boundSessionId = sessionId;
    const boundSelection = isRetry ? undefined : selection;
    const originalDraft = isRetry ? undefined : draft;
    const displayDraft = textToSend;
    const prompt = displayDraft;
    setBusy(true);
    setError("");
    if (!isRetry) setDraft(submitChatDraft(draft));
    const history = chatHistory(messages);
    const snippetRequested = requestsSnippet(displayDraft);
    if (!history.length) onTitle(displayDraft.trim().slice(0, 36));
    setMessages(items => [
      ...items,
      {
        role: "user",
        content: prompt,
        displayContent: displayDraft,
        selectionAttachment: boundSelection ? { label, content: boundSelection } : undefined,
      },
      { role: "assistant", content: "", requestId, snippetRequested, pending: true, rounds: [], actions: [] },
    ]);
    try {
      // Sending a request binds its actions to the selected terminal and mode.
      // Later terminal input still invalidates this snapshot in the backend.
      const context = await terminalContext(boundSessionId, mode, getHomaiTerminalInputRevision);
      if (currentSession.current !== boundSessionId) {
        throw new Error("Terminal session changed. Send your request again.");
      }
      const content = await sendHomaiApiMessage(
        prompt,
        hostId,
        history,
        requestId,
        context,
        provider,
        disabledSkills,
        chatModel(providerConfig, provider, model) || undefined,
        {
          shareLiveTerminal,
          strictPrivacy,
          selection: boundSelection,
          selectionLabel: boundSelection ? label : undefined,
        },
      ).catch(err => {
        if (/model|not enabled|404|catalog/i.test(String(err))) invalidateHomaiModels(provider);
        throw err;
      });
      flushPendingUpdates();
      setMessages(items => items.map(item => item.requestId === requestId ? finishResponse(item, content) : item));
      setTerminalUncertain(false);
      if (boundSelection) onClearSelection();
    } catch (err) {
      flushPendingUpdates();
      const messageText = String(err);
      if (messageText.includes("unknown outcome")) setTerminalUncertain(true);
      const wasCancelled = cancelledRequestRef.current === requestId || /Request cancelled/i.test(messageText);
      if (!wasCancelled && !hadProgressRef.current) {
        setMessages(items => {
          const assistantIdx = items.findIndex(item => item.requestId === requestId);
          if (assistantIdx < 0) return items;
          const removeFrom = assistantIdx > 0 && items[assistantIdx - 1].role === "user" ? assistantIdx - 1 : assistantIdx;
          return items.slice(0, removeFrom).concat(items.slice(assistantIdx + 1));
        });
        setError(messageText);
        if (originalDraft) setDraft(current => restoreFailedChatDraft(current, originalDraft));
      } else {
        setMessages(items => items.map(item => item.requestId === requestId ? finishResponse(item, undefined, messageText) : item));
      }
    } finally {
      if (cancelledRequestRef.current === requestId) cancelledRequestRef.current = undefined;
      requestRef.current = undefined;
      setApproval(undefined);
      setBusy(false);
    }
  }

  function applyStarter(text: string) {
    setDraft(current => editChatDraft(current, text));
    promptInput.current?.focus({ preventScroll: true });
  }

  const starters = sessionId && shareLiveTerminal ? LIVE_STARTERS : GENERAL_STARTERS;

  return (
    <section aria-label="Chat with Homai" className="flex h-full min-h-0 min-w-0 flex-col overflow-x-hidden">
      <HomaiContextHeader
        label={label}
        sessionId={sessionId}
        busy={busy}
        shareLiveTerminal={shareLiveTerminal}
        onShareLiveTerminal={setShareLiveTerminal}
        strictPrivacy={strictPrivacy}
        onStrictPrivacy={setStrictPrivacy}
        disabledSkills={disabledSkills}
        onDisabledSkills={setDisabledSkills}
      />

      <div
        ref={transcript}
        className="homai-transcript select-text min-h-0 min-w-0 flex-1 space-y-4 overflow-y-auto overflow-x-hidden px-3 py-3"
        onScroll={event => {
          const node = event.currentTarget;
          if (node.scrollLeft !== 0) node.scrollLeft = 0;
          // Content growth can emit scroll events without moving the viewport.
          // Only actual movement changes whether the reader is following replies.
          if (node.scrollTop !== lastScrollTop.current) {
            followLatest.current = node.scrollHeight - node.scrollTop - node.clientHeight < 48;
            lastScrollTop.current = node.scrollTop;
          }
        }}
      >
        {!messages.length && (
          <div className="flex min-h-56 flex-col items-center justify-center px-3 py-8 text-center">
            <div className="mb-3 flex h-10 w-10 items-center justify-center rounded-2xl border border-[var(--color-brand-yellow)]/25 bg-[var(--color-brand-yellow)]/10 text-[var(--color-brand-yellow)]">
              <HomaiIcon className="h-5 w-5" />
            </div>
            <h2 className="text-sm font-semibold text-foreground">Ask Homai</h2>
            <p className="mt-1 max-w-64 text-xs leading-relaxed text-muted-foreground">
              {sessionId ? (
                shareLiveTerminal ? (
                  strictPrivacy
                    ? "Live terminal shield active in strict privacy mode. Secrets, public IPs, and emails are redacted locally."
                    : "Live terminal context is active. Secrets are redacted locally before leaving Termifai."
                ) : (
                  <>
                    Live terminal sharing is paused.{" "}
                    <button
                      type="button"
                      onClick={() => setShareLiveTerminal(true)}
                      className="font-medium text-primary underline hover:opacity-80"
                    >
                      Resume
                    </button>
                  </>
                )
              ) : (
                "Troubleshoot hosts, inspect configs, or craft reusable snippets."
              )}
            </p>
            <div className="mt-4 flex flex-wrap justify-center gap-1.5">
              {starters.map(starter => (
                <button
                  key={starter}
                  type="button"
                  onClick={() => applyStarter(starter)}
                  className="rounded-full border border-border/70 bg-surface/50 px-2.5 py-1 text-[11px] text-foreground/85 transition-colors hover:border-primary/40 hover:bg-accent hover:text-foreground"
                >
                  {starter}
                </button>
              ))}
            </div>
          </div>
        )}

        <div aria-live="polite" className="w-full min-w-0 space-y-5 overflow-x-clip">
          {messages.map((message, index) => (
            <article
              key={index}
              className={
                message.role === "user"
                  ? "group/message relative ms-auto w-fit min-w-0 max-w-[calc(100%-24px)] select-text rounded-2xl rounded-br-md border border-border/50 bg-surface-2/80 px-3.5 py-2"
                  : "group/message min-w-0 max-w-full select-text py-0.5"
              }
              aria-label={message.pending ? "Assistant response in progress" : undefined}
            >
              {message.role === "assistant" && message.context && (
                <HomaiContextBadge context={message.context} />
              )}
              {message.plan && <HomaiPlan steps={message.plan} />}
              {message.role === "user" ? (
                <div className="min-w-0 max-w-full">
                  <HomaiMessage content={message.displayContent ?? message.content} variant="user" />
                  {message.selectionAttachment && (
                    <details className="mt-2 rounded-lg border border-border/60 bg-background/40 px-2 py-1 text-xs text-muted-foreground">
                      <summary className="cursor-pointer truncate">
                        Terminal selection · {message.selectionAttachment.label}
                      </summary>
                      <pre
                        dir="ltr"
                        className="mt-1 max-h-32 overflow-auto whitespace-pre-wrap break-words text-xs"
                      >
                        {message.selectionAttachment.content}
                      </pre>
                    </details>
                  )}
                </div>
              ) : (
                message.rounds?.map(round => (
                  <div key={round.index} className="min-w-0 max-w-full space-y-2">
                    {round.thinking && (
                      <details
                        className="my-2 border-l-2 border-border/70 pl-2.5 text-xs text-muted-foreground"
                        open={message.pending || undefined}
                      >
                        <summary className="cursor-pointer font-medium hover:text-foreground">
                          Thinking
                        </summary>
                        <div className="mt-1.5">
                          <HomaiMessage content={round.thinking} />
                        </div>
                      </details>
                    )}
                    {round.content && <HomaiMessage content={round.content} />}
                    <HomaiTerminalActions
                      actions={
                        message.actions?.filter(
                          action => action.round === round.index && action.actionId !== approval?.actionId,
                        ) ?? []
                      }
                    />
                  </div>
                )) ?? <HomaiMessage content={message.content} variant={message.role} />
              )}
              {message.pending &&
                !message.content &&
                !message.actions?.length &&
                !message.rounds?.some(round => round.thinking) && (
                  <p role="status" className="flex items-center gap-2 text-xs text-muted-foreground">
                    <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-primary" aria-hidden="true" />
                    Waiting for response…
                  </p>
                )}
              {message.interrupted && (
                <div role="alert" className="mt-2 flex items-start justify-between gap-2 text-xs text-destructive">
                  <p className="select-text whitespace-pre-wrap">{message.error || "Response interrupted."}</p>
                  {!busy && index === messages.length - 1 && index > 0 && messages[index - 1]?.role === "user" && (
                    <button
                      type="button"
                      className="shrink-0 rounded-md border border-border px-2 py-0.5 text-foreground hover:bg-accent"
                      onClick={() => {
                        const previousUser = messages[index - 1];
                        void send(previousUser.displayContent ?? previousUser.content);
                      }}
                    >
                      Retry
                    </button>
                  )}
                </div>
              )}
              {message.role === "assistant" && !message.pending && message.snippetRequested && (
                <HomaiSnippetAction content={message.content} />
              )}
              {message.actions && (
                <HomaiTerminalActions
                  actions={message.actions.filter(
                    action => action.round === undefined && action.actionId !== approval?.actionId,
                  )}
                />
              )}
            </article>
          ))}
        </div>

        {approval && (
          <HomaiApprovalCard
            approval={approval}
            cardRef={approvalCard}
            onDecide={approved => void decide(approved)}
          />
        )}
      </div>

      <HomaiComposer
        promptInputId={promptInputId}
        promptInputRef={promptInput}
        draftText={draft.text}
        onDraftChange={text => setDraft(current => editChatDraft(current, text))}
        onSubmit={() => void send()}
        onStop={() => {
          if (requestRef.current) {
            cancelledRequestRef.current = requestRef.current;
            void cancelHomaiRequest(requestRef.current).catch(err => setError(String(err)));
          }
        }}
        busy={busy}
        eventsReady={eventsReady}
        providerReady={providerReady}
        providersLoading={providersLoading}
        providersError={providersError}
        providerConfig={providerConfig}
        provider={provider}
        onProvider={value => {
          userPickedProvider.current = true;
          setProvider(value);
        }}
        model={model}
        onModel={setModel}
        mode={mode}
        onMode={setMode}
        sessionId={sessionId}
        shareLiveTerminal={shareLiveTerminal}
        label={label}
        selection={selection}
        onClearSelection={onClearSelection}
        terminalUncertain={terminalUncertain}
        resettingTerminal={resettingTerminal}
        onResetTerminal={() => {
          if (!sessionId) return;
          setResettingTerminal(true);
          void resetHomaiTerminalState(sessionId)
            .then(() => {
              setTerminalUncertain(false);
              setError("");
            })
            .catch(err => setError(String(err)))
            .finally(() => setResettingTerminal(false));
        }}
        waitingForInput={waitingForInput}
        error={error}
        onDismissError={() => setError("")}
      />
    </section>
  );
}
