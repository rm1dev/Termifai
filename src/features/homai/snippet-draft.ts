import type { SnippetKind, SnippetOsTarget, SnippetVariable } from "@/components/app/types";
import { SNIPPET_OS_TARGET_OPTIONS } from "@/features/snippets/osTargets";
import type { HomaiChatMessage, HomaiResponseUpdate, HomaiSnippetDraft } from "@/lib/api/homai";
import { chatHistory, finishResponse, updateResponse, type ChatEntry } from "./response-state";

export interface SnippetFormState {
  name: string;
  kind: SnippetKind;
  body: string;
  command: string;
  script: string;
  runAsSudo: boolean;
  groupId: string | null;
  keyword: string;
  osTargets: SnippetOsTarget[];
  variables: SnippetVariable[];
}

export interface SnippetChatEntry extends ChatEntry {
  draft?: HomaiSnippetDraft;
}

function normalizeOsTargets(targets?: SnippetOsTarget[]): SnippetOsTarget[] {
  if (!targets || targets.length === 0 || targets.includes("all")) {
    return ["all"];
  }
  const unique: SnippetOsTarget[] = [];
  for (const target of targets) {
    if (!unique.includes(target)) unique.push(target);
  }
  return unique.length > 0 ? unique : ["all"];
}

export function formStateToDraft(form: SnippetFormState): HomaiSnippetDraft | null {
  const activeContent =
    form.kind === "text" ? form.body : form.kind === "command" ? form.command : form.script;

  const variables: SnippetVariable[] = form.variables
    .filter((v) => v.name.trim().length > 0)
    .map((v) => ({
      name: v.name.trim(),
      ...(v.label?.trim() ? { label: v.label.trim() } : {}),
      type: v.type,
      ...(v.defaultValue?.trim() ? { defaultValue: v.defaultValue.trim() } : {}),
      ...(v.type === "enum" && v.options?.length ? { options: v.options } : {}),
      ...(v.type === "host" && v.hostField ? { hostField: v.hostField } : {}),
    }));

  const trimmedKeyword = form.kind === "text" ? form.keyword.trim() : "";

  if (!form.name.trim() && !activeContent.trim() && variables.length === 0 && !trimmedKeyword) {
    return null;
  }

  return {
    kind: form.kind,
    name: form.name.trim(),
    ...(form.kind === "text" && form.body.trim() ? { body: form.body } : {}),
    ...(form.kind === "command" && form.command.trim() ? { command: form.command } : {}),
    ...(form.kind === "script" && form.script.trim() ? { script: form.script } : {}),
    ...(variables.length > 0 ? { variables } : {}),
    groupId: form.groupId ?? null,
    ...(trimmedKeyword && variables.length === 0 ? { keyword: trimmedKeyword } : {}),
    osTargets: normalizeOsTargets(form.osTargets),
    ...(form.kind === "script" ? { runAsSudo: form.runAsSudo } : {}),
  };
}

export function applyHomaiDraftToForm(
  draft: HomaiSnippetDraft,
  validGroupIds: ReadonlySet<string>,
  makeVarId: () => string,
): SnippetFormState {
  const variables: SnippetVariable[] = (draft.variables ?? []).map((v) => ({
    _id: makeVarId(),
    name: v.name,
    ...(v.label?.trim() ? { label: v.label.trim() } : {}),
    type: v.type,
    defaultValue: v.defaultValue ?? "",
    options: v.type === "enum" ? [...(v.options ?? [])] : [],
    ...(v.type === "host" ? { hostField: v.hostField ?? "userAtHost" } : {}),
  }));

  return {
    name: draft.name ?? "",
    kind: draft.kind,
    body: draft.kind === "text" ? (draft.body ?? "") : "",
    command: draft.kind === "command" ? (draft.command ?? "") : "",
    script: draft.kind === "script" ? (draft.script ?? "") : "",
    runAsSudo: draft.kind === "script" ? Boolean(draft.runAsSudo) : false,
    groupId: draft.groupId && validGroupIds.has(draft.groupId) ? draft.groupId : null,
    keyword: draft.kind === "text" && variables.length === 0 ? (draft.keyword?.trim() ?? "") : "",
    osTargets: normalizeOsTargets(draft.osTargets),
    variables,
  };
}

export function summarizeHomaiDraft(draft: HomaiSnippetDraft): {
  kindLabel: string;
  badges: string[];
} {
  const kindLabel =
    draft.kind === "text" ? "Text Template" : draft.kind === "script" ? "Script" : "Command";

  const badges: string[] = [];
  const vars = draft.variables ?? [];
  if (vars.length > 0) {
    badges.push(`${vars.length} ${vars.length === 1 ? "var" : "vars"}: ${vars.map((v) => v.name).join(", ")}`);
  }
  if (draft.kind === "text" && draft.keyword?.trim() && vars.length === 0) {
    badges.push(`keyword: ${draft.keyword.trim()}`);
  }
  if (draft.kind === "script" && draft.runAsSudo) {
    badges.push("sudo");
  }
  const osTargets = normalizeOsTargets(draft.osTargets);
  if (!osTargets.includes("all")) {
    const labelMap = new Map(SNIPPET_OS_TARGET_OPTIONS.map((opt) => [opt.value, opt.label]));
    badges.push(osTargets.map((target) => labelMap.get(target) ?? target).join(", "));
  }

  return { kindLabel, badges };
}

export function updateSnippetStream(
  entry: SnippetChatEntry,
  update: HomaiResponseUpdate,
): SnippetChatEntry {
  return updateResponse(entry, update) as SnippetChatEntry;
}

export function finishSnippetReply(
  entry: SnippetChatEntry,
  reply?: string,
  draft?: HomaiSnippetDraft,
  error?: string,
): SnippetChatEntry {
  const next = finishResponse(entry, reply, error) as SnippetChatEntry;
  return draft !== undefined ? { ...next, draft } : next;
}

export function snippetChatHistory(entries: SnippetChatEntry[]): HomaiChatMessage[] {
  return chatHistory(entries);
}
