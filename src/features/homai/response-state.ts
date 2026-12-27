import { actionResult } from "./action-result";
import type { HomaiSavedMessage, HomaiProvider, HomaiActionProgress, HomaiChatMessage, HomaiContextInfo, HomaiPlanStep, HomaiResponseUpdate } from "@/lib/api/homai";

export interface ResponseRound { index: number; content: string; thinking: string }
export interface ChatEntry extends HomaiChatMessage {
  provider?: HomaiProvider;
  model?: string;
  requestId?: string;
  displayContent?: string;
  selectionAttachment?: { label: string; content: string };
  snippetRequested?: boolean;
  rounds?: ResponseRound[];
  actions?: HomaiActionProgress[];
  plan?: HomaiPlanStep[];
  context?: HomaiContextInfo;
  pending?: boolean;
  interrupted?: boolean;
  error?: string;
}
export function updateResponse(entry: ChatEntry, update: HomaiResponseUpdate): ChatEntry {
  if (entry.role !== "assistant" || entry.requestId !== update.requestId) return entry;
  const index = update.round ?? 0;
  const rounds = [...(entry.rounds ?? [])];
  const position = rounds.findIndex(round => round.index === index);
  const previous = rounds[position] ?? { index, content: "", thinking: "" };
  const next = { ...previous, ...(update.content !== undefined ? { content: update.content } : {}), ...(update.thinking !== undefined ? { thinking: update.thinking } : {}) };
  if (position < 0) rounds.push(next); else rounds[position] = next;
  rounds.sort((a, b) => a.index - b.index);
  return { ...entry, rounds, content: rounds.map(round => round.content).filter(Boolean).join("\n\n") };
}
export function updateAction(entry: ChatEntry, action: HomaiActionProgress): ChatEntry {
  if (entry.role !== "assistant" || entry.requestId !== action.requestId) return entry;
  const actions = [...(entry.actions ?? [])];
  const index = actions.findIndex(item => item.actionId === action.actionId);
  if (index < 0) actions.push(action); else actions[index] = action;
  const rounds = [...(entry.rounds ?? [])];
  if (action.round !== undefined && !rounds.some(round => round.index === action.round)) rounds.push({ index: action.round, content: "", thinking: "" });
  rounds.sort((a, b) => a.index - b.index);
  return { ...entry, actions, rounds };
}
export function updateContext(entry: ChatEntry, context: HomaiContextInfo): ChatEntry {
  if (entry.role !== "assistant" || entry.requestId !== context.requestId) return entry;
  return { ...entry, context };
}
export function finishResponse(entry: ChatEntry, content?: string, error?: string): ChatEntry {
  const last = entry.rounds?.at(-1)?.index ?? 0;
  const result = content !== undefined ? updateResponse(entry, { requestId: entry.requestId!, round: last, content }) : entry;
  return { ...result, pending: false, interrupted: content === undefined, error, actions: result.actions?.map(action => action.status === "running" || action.status === "awaitingApproval" || action.status === "waitingForInput" ? { ...action, status: "interrupted" } : action) };
}

// Export the conversation without model history limits or terminal metadata.
export function chatMarkdown(messages: readonly ChatEntry[]): string {
  return messages.flatMap(({ role, displayContent, content }) => {
    const body = displayContent ?? content;
    return body.trim() ? [`## ${role === "user" ? "You" : "Homai"}\n\n${body}`] : [];
  }).join("\n\n");
}

const MAX_HISTORY_MESSAGES = 96;
const MAX_HISTORY_BYTES = 240_000;
const MAX_SINGLE_HISTORY_ENTRY_BYTES = 120_000;
const MAX_OBSERVED_ACTIONS = 8;
const MAX_ACTION_DESC = 240;
const MAX_ACTION_OUTPUT = 400;
const utf8Encoder = new TextEncoder();

function truncateSnippet(text: string, limit: number): string {
  return text.length <= limit ? text : `${text.slice(0, limit - 1)}…`;
}

function summarizeObservedActions(actions?: HomaiActionProgress[]): string {
  if (!actions?.length) return "";
  const observed = actions
    .filter(action => (action.status === "completed" || action.status === "failed") && action.result !== null)
    .slice(-MAX_OBSERVED_ACTIONS);
  if (!observed.length) return "";
  const lines = observed.map(action => {
    const parsed = actionResult(action.result);
    const statusLabel = parsed.exitCode !== undefined ? `exit ${parsed.exitCode}` : action.status;
    const desc = truncateSnippet(action.description.replace(/\s+/g, " ").trim(), MAX_ACTION_DESC);
    const snippet = parsed.text
      ? ` -> ${truncateSnippet(parsed.text.replace(/\s+/g, " ").trim(), MAX_ACTION_OUTPUT)}`
      : "";
    return `- ${desc} (${statusLabel})${snippet}`;
  });
  return `Observed actions:\n${lines.join("\n")}`;
}

/** Failed assistant claims must not override current terminal capabilities on retry,
 * while completed/failed observed action outputs are preserved across turns.
 * Keep a sliding window from the newest entries within backend validation bounds. */
export function chatHistory(entries: ChatEntry[]): HomaiChatMessage[] {
  const eligible: HomaiChatMessage[] = [];
  for (const entry of entries) {
    if (entry.role === "user") {
      if (entry.content) eligible.push({ role: "user", content: entry.content });
      continue;
    }
    const summary = summarizeObservedActions(entry.actions);
    if (entry.interrupted) {
      if (summary) {
        eligible.push({
          role: "assistant",
          content: `[Turn interrupted after observed actions]\n${summary}`,
        });
      }
      continue;
    }
    const content = [entry.content, summary].filter(Boolean).join("\n\n");
    if (content) eligible.push({ role: "assistant", content });
  }
  const selected: HomaiChatMessage[] = [];
  let totalBytes = 0;
  for (let i = eligible.length - 1; i >= 0; i--) {
    if (selected.length >= MAX_HISTORY_MESSAGES) break;
    const entry = eligible[i];
    const bytes = utf8Encoder.encode(entry.content).length;
    if (bytes > MAX_SINGLE_HISTORY_ENTRY_BYTES) continue;
    if (totalBytes + bytes > MAX_HISTORY_BYTES) break;
    totalBytes += bytes;
    selected.push(entry);
  }
  selected.reverse();
  return selected;
}

export function savedMessages(entries: readonly ChatEntry[]): HomaiSavedMessage[] {
  return entries.map(({ role, content, displayContent, rounds, interrupted, provider, model }) => ({
    role, interrupted, provider, model,
    content: role === "user" ? displayContent ?? content :
      rounds?.length ? rounds.map(round => round.content).filter(Boolean).join("\n\n") : content,
  }));
}

export function restoreMessages(messages: readonly HomaiSavedMessage[]): ChatEntry[] {
  return messages.map(({ role, content, interrupted, provider, model }) =>
    ({ role, content, interrupted, provider, model }));
}
