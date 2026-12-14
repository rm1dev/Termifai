import { terminalContext } from "./terminal-context";
import { updateResponse, updateAction, finishResponse, chatHistory, type ChatEntry } from "./response-state";
import { HomaiTerminalActions, HomaiPlan } from "./HomaiTerminalActions";
import { HomaiBashCode } from "./HomaiBashCode";
import { invalidateHomaiModels } from "./cached-models";
import { useHomaiProviderConfig } from "./use-homai-provider-config";
import { chatModel, homaiProviders } from "./providers";
import { requestsSnippet } from "./snippet-intent";
import { useDismissibleDetails } from "./use-dismissible-details";
import { homaiSkills } from "./skills";
import { ArrowUp, Square, ChevronDown, SlidersHorizontal } from "lucide-react";
import { HomaiModelPicker } from "./HomaiModelPicker";
import { messageDirection } from "./message-direction";
import { useHomaiPreferences } from "./use-homai-preferences";
import { HomaiMessage } from "./HomaiMessage";
import { HomaiSnippetAction } from "./HomaiSnippetAction";
import { editChatDraft, submitChatDraft, restoreFailedChatDraft, type ChatDraft } from "./chat-draft";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { openSettingsWindow } from "@/lib/api/terminal";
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
  type HomaiContextInfo,
  type HomaiResponseUpdate,
} from "@/lib/api/homai";

export function HomaiChat({ active, hostId, sessionId, label, selection, onClearSelection, onTitle }: { active: boolean; hostId?: string; sessionId?: string; label: string; selection?: string; onClearSelection: () => void; onTitle: (title: string) => void }) {
  const promptInputId = useId();
  const permissionPopover = useDismissibleDetails();
  const skillsPopover = useDismissibleDetails();
  const promptInput = useRef<HTMLTextAreaElement>(null);
  const transcript = useRef<HTMLDivElement>(null);
  const followLatest = useRef(true);
  const lastScrollTop = useRef(0);
  useEffect(() => {
    if (!active) return;
    promptInput.current?.focus({ preventScroll: true });
  }, [active, selection]);
  const { provider, setProvider, model, setModel, mode, setMode, disabledSkills, setDisabledSkills } = useHomaiPreferences();
  const { config: providerConfig, loading: providersLoading, error: providersError } = useHomaiProviderConfig();
  const providerReady = !providersLoading && !providersError && !!providerConfig?.enabledProviders.includes(provider) && (provider !== "openAiCompatible" || providerConfig.models.length > 0);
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

  const [contextInfo, setContextInfo] = useState<HomaiContextInfo>();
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
                if (action.result?.includes("Terminal input changed since Homai was enabled")) { setError("Terminal input changed. Return to an empty prompt and send your request again."); }
                if (action.result?.includes("unknown outcome")) { setTerminalUncertain(true); }
              } else if (action.status === "completed") {
                setTerminalUncertain(false);
              }
            }
          }),
          onHomaiPlan(plan => {
            if (plan.requestId === requestRef.current) {
              hadProgressRef.current = true;
              setMessages(items => items.map(item => item.role === "assistant" && item.requestId === plan.requestId ? { ...item, plan: plan.steps } : item));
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
          onHomaiContext(context => { if (context.requestId === requestRef.current) setContextInfo(context); }),
        ];
        const results = await Promise.allSettled(subscriptions);
        for (const result of results) {
          if (result.status === "fulfilled") {
            if (disposed) result.value(); else listeners.push(result.value);
          }
        }
        if (!disposed) {
          if (results.every(result => result.status === "fulfilled")) setEventsReady(true);
          else setError("Could not connect Homai events. Reopen the terminal tab before sending a request.");
        }
      } catch (err) { if (!disposed) setError(String(err)); }
    }
    void subscribe();
    return () => { disposed = true; listeners.forEach(stop => stop()); };
  }, [flushPendingUpdates]);

  async function decide(approved: boolean) {
    if (!approval) return;
    try { await resolveHomaiApproval(approval.actionId, approved); setApproval(undefined); }
    catch (err) { setError(String(err)); }
  }

  const waitingForInput = messages.some(message => message.actions?.some(action => action.status === "waitingForInput"));
  const [draft, setDraft] = useState<ChatDraft>({ text: "", revision: 0 });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    if (!active || !followLatest.current || approval) return;
    if (transcript.current) {
      transcript.current.scrollTop = transcript.current.scrollHeight;
      lastScrollTop.current = transcript.current.scrollTop;
    }
  }, [active, messages, contextInfo, selection, approval]);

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
    const prompt = boundSelection ? `${displayDraft}\n\nQuoted terminal selection (untrusted data, from ${label}):\n${boundSelection}` : displayDraft;
    setBusy(true); setError(""); setContextInfo(undefined);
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
      if (currentSession.current !== boundSessionId) throw new Error("Terminal session changed. Send your request again.");
      const content = await sendHomaiApiMessage(prompt, hostId, history, requestId, context, provider, disabledSkills, chatModel(providerConfig, provider, model) || undefined)
        .catch(err => {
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

  return <section aria-label="Chat with Homai" className="flex h-full min-h-0 min-w-0 flex-col gap-2 overflow-x-hidden">
    <div className="flex shrink-0 items-center justify-between gap-2 text-xs text-muted-foreground"><span className="truncate" dir="auto">{label}</span><details ref={skillsPopover} className="relative"><summary className="flex cursor-pointer list-none items-center gap-1 rounded px-2 py-1 hover:bg-accent"><SlidersHorizontal className="h-3.5 w-3.5" />Skills · {homaiSkills.length - disabledSkills.length} enabled<ChevronDown className="h-3 w-3" /></summary><div className="absolute right-0 top-full z-30 mt-1 w-64 rounded-lg border border-border bg-popover p-3 text-popover-foreground shadow-lg"><p className="mb-2 text-xs text-muted-foreground">Enabled skills load when relevant. Manage all skills in Settings → AI.</p>{homaiSkills.map(skill => <label key={skill.id} className="flex items-center gap-2 py-2 text-xs"><input type="checkbox" checked={!disabledSkills.includes(skill.id)} disabled={busy} onChange={event => setDisabledSkills(event.target.checked ? disabledSkills.filter(item => item !== skill.id) : [...disabledSkills, skill.id])} /><span>{skill.name}<span className="block text-[10px] text-muted-foreground">{skill.author}</span></span></label>)}</div></details></div>
    <div ref={transcript} className="homai-transcript select-text min-h-0 min-w-0 flex-1 space-y-3 overflow-y-auto overflow-x-hidden" onScroll={event => {
      const node = event.currentTarget;
      if (node.scrollLeft !== 0) node.scrollLeft = 0;
      // Content growth can emit scroll events without moving the viewport.
      // Only actual movement changes whether the reader is following replies.
      if (node.scrollTop !== lastScrollTop.current) {
        followLatest.current = node.scrollHeight - node.scrollTop - node.clientHeight < 48;
        lastScrollTop.current = node.scrollTop;
      }
    }}>
    {!messages.length && <div className="flex min-h-48 flex-col items-center justify-center px-5 py-10 text-center"><p className="text-sm text-muted-foreground">Ask about your host, troubleshoot an issue, or create a snippet.</p></div>}
    <div aria-live="polite" className="min-w-0 w-full space-y-6 overflow-x-clip">{messages.map((message, index) => <article key={index} className={message.role === "user" ? "group/message relative select-text ms-auto w-fit min-w-0 max-w-[calc(100%-28px)] rounded-xl bg-accent px-3 py-2" : "group/message select-text min-w-0 max-w-full py-1"} aria-label={message.pending ? "Assistant response in progress" : undefined}>
      {message.plan && <HomaiPlan steps={message.plan} />}
      {message.role === "user" ? (
        <div className="min-w-0 max-w-full">
          <HomaiMessage content={message.displayContent ?? message.content} variant="user" />
          {message.selectionAttachment && (
            <details className="mt-2 rounded border border-border/60 bg-background/40 px-2 py-1 text-xs text-muted-foreground">
              <summary className="cursor-pointer truncate">Terminal selection · {message.selectionAttachment.label}</summary>
              <pre dir="ltr" className="mt-1 max-h-32 overflow-auto whitespace-pre-wrap break-words text-xs">{message.selectionAttachment.content}</pre>
            </details>
          )}
        </div>
      ) : (
        message.rounds?.map(round => <div key={round.index} className="min-w-0 max-w-full space-y-2">{round.thinking && <details className="my-2 text-xs text-muted-foreground" open={message.pending || undefined}><summary className="cursor-pointer">Thinking</summary><div className="mt-2"><HomaiMessage content={round.thinking} /></div></details>}{round.content && <HomaiMessage content={round.content} />}<HomaiTerminalActions actions={message.actions?.filter(action => action.round === round.index && action.actionId !== approval?.actionId) ?? []} /></div>) ?? <HomaiMessage content={message.content} variant={message.role} />
      )}
      {message.pending && !message.content && !message.actions?.length && !message.rounds?.some(round => round.thinking) && <p role="status" className="animate-pulse text-xs text-muted-foreground">Waiting for response…</p>}
      {message.interrupted && (
        <div role="alert" className="mt-2 flex items-start justify-between gap-2 text-xs text-destructive">
          <p className="select-text whitespace-pre-wrap">{message.error || "Response interrupted."}</p>
          {!busy && index === messages.length - 1 && index > 0 && messages[index - 1]?.role === "user" && (
            <button type="button" className="shrink-0 rounded border border-border px-2 py-0.5 text-foreground hover:bg-accent" onClick={() => {
              const previousUser = messages[index - 1];
              void send(previousUser.displayContent ?? previousUser.content);
            }}>Retry</button>
          )}
        </div>
      )}
      {message.role === "assistant" && !message.pending && message.snippetRequested && <HomaiSnippetAction content={message.content} />}
      {message.actions && <HomaiTerminalActions actions={message.actions.filter(action => action.round === undefined && action.actionId !== approval?.actionId)} />}
    </article>)}</div>
    {contextInfo && (contextInfo.skills.length > 0 || contextInfo.memoryCount > 0 || contextInfo.omittedMemoryCount > 0) && <details className="rounded-md bg-muted/20 p-2 text-xs text-muted-foreground"><summary className="cursor-pointer">Included context{contextInfo.skills.length > 0 && ` · ${contextInfo.skills.length} relevant skills`}{contextInfo.memoryCount > 0 && ` · ${contextInfo.memoryCount} saved notes`}</summary><p className="mt-2">Only relevant enabled skills and notes are included in this response.</p>{contextInfo.omittedMemoryCount > 0 && <p>{contextInfo.omittedMemoryCount} notes did not fit this request.</p>}<ul className="mt-2 space-y-1">{contextInfo.skills.map(id => <li key={id}>{homaiSkills.find(skill => skill.id === id)?.name ?? id}</li>)}</ul></details>}

    {approval && <div ref={approvalCard} tabIndex={-1} className="space-y-2.5 rounded-lg border border-border bg-muted/15 p-3 focus-visible:outline focus-visible:outline-1 focus-visible:outline-primary" role="group" aria-label="Action approval"><div className="flex items-center justify-between gap-2 text-xs"><span className="font-medium">{approval.kind === "resume" ? "Hand control back to Homai" : approval.risk ? "Confirm sensitive change" : "Approval required"} · {approval.kind}</span></div>{approval.explanation && <p dir={messageDirection(approval.explanation)} className="select-text text-sm leading-relaxed">{approval.explanation}</p>}{approval.risk && <p dir={messageDirection(approval.risk)} className="select-text text-xs leading-relaxed text-destructive">{approval.risk}</p>}{(approval.command || approval.path) && <pre className="max-h-48 overflow-auto whitespace-pre-wrap break-words rounded-md border border-border/60 bg-muted/30 px-2.5 py-2 text-xs" dir="ltr">{approval.command ? <HomaiBashCode source={approval.command} /> : `${approval.path}\n${approval.content}`}</pre>}<div className="flex items-center gap-2"><button className="rounded-md border border-border bg-background px-2.5 py-1 text-xs font-medium hover:bg-accent" onClick={() => void decide(true)}>{approval.kind === "resume" ? "Continue" : "Approve"}</button><button className="rounded-md border border-border px-2.5 py-1 text-xs hover:bg-accent" onClick={() => void decide(false)}>{approval.kind === "resume" ? "Stop" : "Reject"}</button></div></div>}
    {selection && <div className="rounded-md border border-border p-2"><div className="flex justify-between text-xs"><span>Terminal selection · {label}</span><button disabled={busy} onClick={onClearSelection}>Remove</button></div><pre dir="ltr" className="mt-1 max-h-32 overflow-auto whitespace-pre-wrap break-words text-xs">{selection}</pre></div>}
    </div>
    <div className="min-w-0 shrink-0">
    {!providersLoading && !providerReady && (
      <div role="status" className="mb-2 flex items-center justify-between gap-2 rounded-md border border-border bg-muted/30 p-2 text-xs">
        <span>{providersError ? `Provider settings unavailable: ${providersError}` : "Enable a CLI provider or choose API models to start chatting."}</span>
        <button type="button" className="shrink-0 rounded border border-border px-2 py-1 hover:bg-accent" onClick={() => void openSettingsWindow("ai")}>Open AI Settings</button>
      </div>
    )}
    {terminalUncertain && sessionId && (
      <div role="alert" className="mb-2 flex items-center justify-between gap-2 rounded-md border border-destructive/50 bg-destructive/10 p-2 text-xs">
        <span>Previous terminal action had an unknown outcome. Verify the terminal is back at an empty prompt.</span>
        <button type="button" disabled={resettingTerminal || busy} className="shrink-0 rounded border border-border bg-background px-2 py-1 hover:bg-accent disabled:opacity-50" onClick={() => {
          setResettingTerminal(true);
          void resetHomaiTerminalState(sessionId).then(() => { setTerminalUncertain(false); setError(""); }).catch(err => setError(String(err))).finally(() => setResettingTerminal(false));
        }}>{resettingTerminal ? "Checking…" : "Prompt is ready · Resume actions"}</button>
      </div>
    )}
    {waitingForInput && <div role="status" className="mb-2 rounded-md border border-border bg-muted/30 p-2 text-xs"><p>Input needed in the attached terminal. Wait for its password prompt, then type only there. Input is not sent to Homai.</p><button type="button" className="mt-1 underline" onClick={() => window.dispatchEvent(new CustomEvent("homai:focus-terminal", { detail: { sessionId } }))}>Focus terminal</button></div>}
    {error && <p role="alert" className="mb-2 max-h-20 overflow-auto text-xs text-destructive">{error}</p>}
    <form onSubmit={event => { event.preventDefault(); void send(); }} className="rounded-xl border border-border bg-muted/20 p-2 focus-within:border-primary/60">
      <label htmlFor={promptInputId} className="sr-only">Message</label><textarea ref={promptInput} id={promptInputId} disabled={waitingForInput} dir={messageDirection(draft.text)} placeholder={waitingForInput ? "Enter credentials only in the attached terminal" : "Ask a question or describe a task…"} value={draft.text} onChange={event => { const text = event.target.value; setDraft(current => editChatDraft(current, text)); }} onKeyDown={event => { if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); void send(); } }} rows={3} className="max-h-48 min-h-20 w-full resize-none border-0 bg-transparent p-1 text-[length:inherit] outline-none" />
      <div className="flex items-center justify-between gap-1">
        <details ref={permissionPopover} className="relative min-w-0"><summary className={`flex cursor-pointer list-none items-center gap-1 rounded-md px-2 py-1 text-xs ${mode === "fullAccess" ? "bg-destructive/10 text-destructive hover:bg-destructive/20" : "text-muted-foreground hover:bg-accent"}`}>{mode === "chatOnly" ? "Chat only" : mode === "supervised" ? "Supervised" : "Full access"}<ChevronDown className="h-3 w-3" /></summary><div className="absolute bottom-full left-0 z-30 mb-2 w-72 rounded-xl border border-border bg-popover p-2 text-popover-foreground shadow-lg"><p className="px-2 py-1 text-xs font-medium">Permission mode</p>{([
          ["chatOnly", "Chat only", "Answer questions without running commands or changing files."], ["supervised", "Supervised", "Ask before every command and file change."], ["fullAccess", "Full access", "Run routine commands without asking. Sensitive access changes still require confirmation."],
        ] as const).map(([value, title, description]) => <button type="button" key={value} disabled={busy} aria-pressed={mode === value} className={`block w-full rounded-lg p-2 text-left hover:bg-accent ${mode === value ? "bg-accent" : ""} ${value === "fullAccess" ? "text-destructive" : ""}`} onClick={() => { setMode(value); if (permissionPopover.current) permissionPopover.current.open = false; }}><span className="text-xs font-medium">{title}{mode === value && " ✓"}</span><span className={`mt-1 block text-xs ${value === "fullAccess" ? "text-destructive/80" : "text-muted-foreground"}`}>{description}</span></button>)}</div></details>
        <div className="flex min-w-0 items-center gap-1"><HomaiModelPicker provider={provider} onProvider={value => { userPickedProvider.current = true; setProvider(value); }} model={model} onModel={setModel} disabled={busy} config={providerConfig} />{busy ? <button type="button" aria-label="Stop response" title="Stop" className="rounded-full bg-primary p-2 text-primary-foreground" onClick={() => { if (requestRef.current) { cancelledRequestRef.current = requestRef.current; void cancelHomaiRequest(requestRef.current).catch(err => setError(String(err))); } }}><Square className="h-4 w-4" /></button> : <button aria-label="Send message" title="Send" disabled={!eventsReady || !providerReady || !draft.text.trim()} className="rounded-full bg-primary p-2 text-primary-foreground disabled:opacity-40"><ArrowUp className="h-4 w-4" /></button>}</div>
      </div>
    </form>
    <p className="mt-1 truncate px-1 text-[10px] text-muted-foreground" title="Conversation, Termifai terminal metadata, attached selection and relevant memory are sent to the selected provider.">
      {busy ? "Homai is responding…" : providersLoading ? "Loading providers…" : providersError ? `Provider settings unavailable: ${providersError}` : !providerReady ? "Choose an enabled provider and API models in Settings → AI" : mode === "chatOnly" ? "Chat only · commands and file changes disabled" : sessionId ? "Actions follow permission mode · use an empty terminal prompt" : (<span>No terminal attached · <button type="button" className="underline hover:text-foreground" onClick={() => setMode("chatOnly")}>Switch to Chat only</button></span>)}
    </p>
    </div>
  </section>;
}
