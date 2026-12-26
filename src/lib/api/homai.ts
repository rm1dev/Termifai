import { call, publish, subscribe } from "./transport";
import type { SnippetKind, SnippetOsTarget, SnippetVariable } from "@/components/app/types";

export type HomaiProvider = "codex" | "claude" | "kiroCli" | "openCode" | "antigravity" | "openAiCompatible";
export type HomaiPermissionMode = "chatOnly" | "supervised";
export interface HomaiMemory {
  id: string;
  content: string;
  hostId?: string;
  createdAt: string;
  updatedAt: string;
}
export function listHomaiMemories(): Promise<HomaiMemory[]> {
  return call("homai_list_memories");
}
export function saveHomaiMemory(request: { id?: string; content: string; hostId?: string }): Promise<HomaiMemory> {
  return call("homai_save_memory", { request });
}
export function removeHomaiMemory(id: string): Promise<void> {
  return call("homai_remove_memory", { id });
}

export interface HomaiCliDiagnostic {
  executable: string;
  status: "ready" | "missing" | "broken" | "timedOut" | "unsupported";
  version: string | null;
  detail: string | null;
}
export function discoverHomaiClis(force = false): Promise<HomaiCliDiagnostic[]> {
  return call("homai_discover_clis", { force });
}

export interface HomaiApiConfig { baseUrl: string; model: string; models: string[]; enabledProviders: HomaiProvider[] }
export function getHomaiApiConfig(): Promise<HomaiApiConfig> {
  return call("homai_get_api_config");
}
/** undefined preserves the endpoint's key; empty string removes it. */
export function saveHomaiApiConfig(config: HomaiApiConfig, apiKey?: string): Promise<void> {
  return call("homai_save_api_config", { config, apiKey: apiKey ?? null });
}
export function hasHomaiApiKey(): Promise<boolean> {
  return call("homai_has_api_key");
}

export interface HomaiChatMessage { role: "user" | "assistant"; content: string }
export interface HomaiSavedMessage {
  role: "user" | "assistant";
  content: string;
  interrupted?: boolean;
  provider?: HomaiProvider;
  model?: string;
}
export interface HomaiChatSummary {
  id: string;
  title: string;
  hostId?: string;
  createdAt: string;
  updatedAt: string;
  messageCount: number;
  preview: string;
}
export interface HomaiChat extends HomaiChatSummary {
  messages: HomaiSavedMessage[];
}
export interface HomaiHistoryStatus {
  enabled: boolean;
  vaultReady: boolean;
  unlocked: boolean;
}
export type HomaiChatScope = "current" | "all";
export interface HomaiListChatsRequest {
  scope: HomaiChatScope;
  hostId?: string;
  query?: string;
}
export interface HomaiSaveChatRequest {
  id: string;
  hostId?: string;
  sessionId?: string;
  strictPrivacy?: boolean;
  title: string;
  messages: HomaiSavedMessage[];
  expectedUpdatedAt?: string;
}
export interface HomaiChatsChanged {
  reason: "save" | "rename" | "delete" | "clear" | "sync" | "settings" | "vault";
  id?: string;
}
export function getHomaiHistoryStatus(): Promise<HomaiHistoryStatus> {
  return call("homai_history_status");
}
export function setHomaiHistoryEnabled(enabled: boolean): Promise<HomaiHistoryStatus> {
  return call("homai_set_history_enabled", { enabled });
}
export function listHomaiChats(request: HomaiListChatsRequest): Promise<HomaiChatSummary[]> {
  return call("homai_list_chats", {
    request: {
      scope: request.scope,
      hostId: request.hostId ?? null,
      query: request.query ?? null,
    },
  });
}
export function getHomaiChat(id: string): Promise<HomaiChat | null> {
  return call("homai_get_chat", { id });
}
export function saveHomaiChat(request: HomaiSaveChatRequest): Promise<HomaiChatSummary> {
  return call("homai_save_chat", {
    request: {
      id: request.id,
      hostId: request.hostId ?? null,
      sessionId: request.sessionId ?? null,
      strictPrivacy: request.strictPrivacy ?? false,
      title: request.title,
      messages: request.messages,
      expectedUpdatedAt: request.expectedUpdatedAt ?? null,
    },
  });
}
export function renameHomaiChat(
  id: string,
  title: string,
  expectedUpdatedAt: string,
): Promise<HomaiChatSummary> {
  return call("homai_rename_chat", { id, title, expectedUpdatedAt });
}
export function removeHomaiChat(id: string): Promise<void> {
  return call("homai_remove_chat", { id });
}
export function clearHomaiChats(): Promise<number> {
  return call("homai_clear_chats");
}
export function onHomaiChatsChanged(handler: (event: HomaiChatsChanged) => void) {
  return subscribe<HomaiChatsChanged>("homai:chats-changed", event => handler(event.payload));
}
export interface HomaiChatRequestOptions {
  reasoningEffort?: string;
  shareLiveTerminal?: boolean;
  strictPrivacy?: boolean;
  selection?: string;
  selectionLabel?: string;
}
export function sendHomaiApiMessage(
  prompt: string,
  hostId?: string,
  history: HomaiChatMessage[] = [],
  requestId: string = crypto.randomUUID(),
  context?: HomaiTerminalContext,
  provider: HomaiProvider = "openAiCompatible",
  disabledSkills: string[] = [],
  model?: string,
  options?: HomaiChatRequestOptions,
): Promise<string> {
  return call("homai_api_chat", {
    request: {
      prompt,
      hostId: hostId ?? null,
      history,
      requestId,
      context: context ?? null,
      provider,
      disabledSkills,
      model: model ?? null,
      reasoningEffort: options?.reasoningEffort || null,
      shareLiveTerminal: options?.shareLiveTerminal ?? true,
      strictPrivacy: options?.strictPrivacy ?? false,
      selection: options?.selection ?? null,
      selectionLabel: options?.selectionLabel ?? null,
    },
  });
}

export interface HomaiSnippetDraft {
  kind: SnippetKind;
  name: string;
  body?: string;
  command?: string;
  script?: string;
  variables?: SnippetVariable[];
  groupId?: string | null;
  keyword?: string;
  osTargets?: SnippetOsTarget[];
  runAsSudo?: boolean;
}

export interface HomaiSnippetAuthorResponse {
  reply: string;
  draft?: HomaiSnippetDraft;
}

export function authorHomaiSnippet(
  prompt: string,
  history: HomaiChatMessage[] = [],
  currentDraft: HomaiSnippetDraft | null = null,
  requestId: string = crypto.randomUUID(),
  provider: HomaiProvider = "openAiCompatible",
  disabledSkills: string[] = [],
  model?: string,
  reasoningEffort?: string,
): Promise<HomaiSnippetAuthorResponse> {
  return call("homai_author_snippet", {
    request: {
      prompt,
      history,
      currentDraft,
      requestId,
      provider,
      disabledSkills,
      model: model ?? null,
      reasoningEffort: reasoningEffort || null,
    },
  });
}

export function cancelHomaiRequest(requestId: string): Promise<void> {
  return call("homai_cancel_request", { requestId });
}

export interface HomaiApprovalPrompt {
  actionId: string;
  requestId: string;
  sessionId: string;
  hostId: string | null;
  kind: string;
  command: string | null;
  path: string | null;
  content: string | null;
  explanation?: string | null;
  risk?: string | null;
}
export function onHomaiApproval(handler: (prompt: HomaiApprovalPrompt) => void) {
  return subscribe<HomaiApprovalPrompt>("homai:approval", event => handler(event.payload));
}
export function resolveHomaiApproval(actionId: string, approved: boolean): Promise<void> {
  return call("homai_resolve_approval", { actionId, approved });
}

export interface HomaiTerminalContext { sessionId: string; shellReady: boolean; inputRevision: number; permissionMode: HomaiPermissionMode }

export interface HomaiActionProgress {
  requestId: string;
  actionId: string;
  sessionId: string;
  status: "awaitingApproval" | "waitingForInput" | "running" | "completed" | "failed" | "rejected" | "interrupted";
  description: string;
  result: string | null;
  explanation?: string;
  risk?: string | null;
  round?: number;
}
export function onHomaiAction(handler: (action: HomaiActionProgress) => void) {
  return subscribe<HomaiActionProgress>("homai:action", event => handler(event.payload));
}

export function getHomaiTerminalInputRevision(sessionId: string): Promise<number> {
  return call("homai_terminal_input_revision", { sessionId });
}

export function resetHomaiTerminalState(sessionId: string): Promise<number> {
  return call("homai_reset_terminal_state", { sessionId });
}

export interface HomaiTerminalBufferStats {
  totalLines: number;
  droppedLines: number;
  alternateScreen: boolean;
  cols: number;
  rows: number;
  liveRevision: number;
}
export function getHomaiTerminalBufferStats(sessionId: string): Promise<HomaiTerminalBufferStats> {
  return call("homai_terminal_buffer_stats", { sessionId });
}

export interface HomaiContextInfo {
  requestId: string;
  skills: string[];
  references: string[];
  memoryCount: number;
  omittedMemoryCount: number;
  terminalLive?: boolean;
  terminalLinesIncluded?: number;
  terminalTotalLines?: number;
  terminalRedactedCount?: number;
  strictPrivacy?: boolean;
}
export function onHomaiContext(handler: (context: HomaiContextInfo) => void) {
  return subscribe<HomaiContextInfo>("homai:context", event => handler(event.payload));
}

export interface HomaiModel {
  id: string;
  name: string;
  description: string;
  isDefault: boolean;
  reasoningEfforts?: string[];
  defaultReasoningEffort?: string;
}
export function listHomaiModels(provider: HomaiProvider = "openAiCompatible", available = false, refresh = false, forModel?: string): Promise<HomaiModel[]> {
  return call("homai_list_models", { provider, available, refresh, forModel });
}

export interface HomaiResponseUpdate { requestId: string; round?: number; content?: string; thinking?: string }
export function onHomaiResponse(handler: (update: HomaiResponseUpdate) => void) { return subscribe<HomaiResponseUpdate>("homai:response", event => handler(event.payload)); }

export function onHomaiProvidersChanged(handler: (providers: HomaiProvider[]) => void) { return subscribe<HomaiProvider[]>("homai:providers-changed", event => handler(event.payload)); }

export function notifyHomaiModelError(provider: HomaiProvider, origin: string) { return publish("homai:model-error", { provider, origin }); }
export function onHomaiModelError(handler: (data: { provider: HomaiProvider; origin: string }) => void) { return subscribe<{ provider: HomaiProvider; origin: string }>("homai:model-error", event => handler(event.payload)); }
export interface HomaiPlanStep { title: string; status: "pending" | "inProgress" | "done" | "failed"; validation?: string }
export interface HomaiPlanUpdate { requestId: string; steps: HomaiPlanStep[] }
export function onHomaiPlan(handler: (plan: HomaiPlanUpdate) => void) { return subscribe<HomaiPlanUpdate>("homai:plan", event => handler(event.payload)); }
