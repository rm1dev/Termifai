import { call, publish, subscribe } from "./transport";

export type HomaiProvider = "codex" | "claude" | "kiroCli" | "openAiCompatible";
export type HomaiPermissionMode = "chatOnly" | "supervised" | "fullAccess";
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
export function discoverHomaiClis(): Promise<HomaiCliDiagnostic[]> {
  return call("homai_discover_clis");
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
export function sendHomaiApiMessage(prompt: string, hostId?: string, history: HomaiChatMessage[] = [], requestId: string = crypto.randomUUID(), context?: HomaiTerminalContext, provider: HomaiProvider = "openAiCompatible", disabledSkills: string[] = [], model?: string): Promise<string> {
  return call("homai_api_chat", { request: { prompt, hostId: hostId ?? null, history, requestId, context: context ?? null, provider, disabledSkills, model: model ?? null } });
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

export interface HomaiContextInfo { requestId: string; skills: string[]; references: string[]; memoryCount: number; omittedMemoryCount: number }
export function onHomaiContext(handler: (context: HomaiContextInfo) => void) {
  return subscribe<HomaiContextInfo>("homai:context", event => handler(event.payload));
}

export interface HomaiModel { id: string; name: string; description: string; isDefault: boolean }
export function listHomaiModels(provider: HomaiProvider = "openAiCompatible", available = false): Promise<HomaiModel[]> { return call("homai_list_models", { provider, available }); }

export interface HomaiResponseUpdate { requestId: string; round?: number; content?: string; thinking?: string }
export function onHomaiResponse(handler: (update: HomaiResponseUpdate) => void) { return subscribe<HomaiResponseUpdate>("homai:response", event => handler(event.payload)); }

export function onHomaiProvidersChanged(handler: (providers: HomaiProvider[]) => void) { return subscribe<HomaiProvider[]>("homai:providers-changed", event => handler(event.payload)); }

export function notifyHomaiModelError(provider: HomaiProvider, origin: string) { return publish("homai:model-error", { provider, origin }); }
export function onHomaiModelError(handler: (data: { provider: HomaiProvider; origin: string }) => void) { return subscribe<{ provider: HomaiProvider; origin: string }>("homai:model-error", event => handler(event.payload)); }
export interface HomaiPlanStep { title: string; status: "pending" | "inProgress" | "done" | "failed"; validation?: string }
export interface HomaiPlanUpdate { requestId: string; steps: HomaiPlanStep[] }
export function onHomaiPlan(handler: (plan: HomaiPlanUpdate) => void) { return subscribe<HomaiPlanUpdate>("homai:plan", event => handler(event.payload)); }
