import type { HomaiActionProgress, HomaiChatMessage, HomaiPlanStep, HomaiResponseUpdate } from "@/lib/api/homai";

export interface ResponseRound { index: number; content: string; thinking: string }
export interface ChatEntry extends HomaiChatMessage {
  requestId?: string;
  snippetRequested?: boolean;
  rounds?: ResponseRound[];
  actions?: HomaiActionProgress[];
  plan?: HomaiPlanStep[];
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
export function finishResponse(entry: ChatEntry, content?: string, error?: string): ChatEntry {
  const last = entry.rounds?.at(-1)?.index ?? 0;
  const result = content !== undefined ? updateResponse(entry, { requestId: entry.requestId!, round: last, content }) : entry;
  return { ...result, pending: false, interrupted: content === undefined, error, actions: result.actions?.map(action => action.status === "running" || action.status === "awaitingApproval" || action.status === "waitingForInput" ? { ...action, status: "interrupted" } : action) };
}

/** Failed assistant claims must not override current terminal capabilities on retry. */
export function chatHistory(entries: ChatEntry[]): HomaiChatMessage[] {
  return entries.filter(entry => entry.content && !(entry.role === "assistant" && entry.interrupted)).map(({ role, content }) => ({ role, content }));
}
