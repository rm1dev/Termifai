import { expect, test } from "bun:test";
import {
  applyHomaiDraftToForm,
  finishSnippetReply,
  formStateToDraft,
  snippetChatHistory,
  summarizeHomaiDraft,
  updateSnippetStream,
  type SnippetChatEntry,
  type SnippetFormState,
} from "../src/features/homai/snippet-draft";

function emptyForm(overrides: Partial<SnippetFormState> = {}): SnippetFormState {
  return {
    name: "",
    kind: "command",
    body: "",
    command: "",
    script: "",
    runAsSudo: false,
    groupId: null,
    keyword: "",
    osTargets: ["all"],
    variables: [],
    ...overrides,
  };
}

test("formStateToDraft returns null for blank forms and strips internal UI fields when populated", () => {
  expect(formStateToDraft(emptyForm())).toBeNull();
  expect(formStateToDraft(emptyForm({ body: "ignored for command", runAsSudo: true, keyword: "ignored" }))).toBeNull();

  const commandDraft = formStateToDraft(
    emptyForm({
      name: "  Tail Logs ",
      kind: "command",
      command: "journalctl -u {{unit}} -n {{lines}} -f",
      variables: [
        { _id: "internal-1", name: " unit ", label: " Systemd Unit ", type: "text", defaultValue: " nginx ", options: [] },
        { _id: "internal-2", name: "", type: "text", defaultValue: "", options: [] },
        { _id: "internal-3", name: " server ", type: "host", hostField: "hostname", defaultValue: " h-1 " },
      ],
      groupId: "g-ops",
      osTargets: ["ubuntu", "debian", "ubuntu"],
    }),
  );

  expect(commandDraft).toEqual({
    kind: "command",
    name: "Tail Logs",
    command: "journalctl -u {{unit}} -n {{lines}} -f",
    variables: [
      { name: "unit", label: "Systemd Unit", type: "text", defaultValue: "nginx" },
      { name: "server", type: "host", hostField: "hostname", defaultValue: "h-1" },
    ],
    groupId: "g-ops",
    osTargets: ["ubuntu", "debian"],
  });
  expect((commandDraft?.variables?.[0] as Record<string, unknown>)?._id).toBeUndefined();

  const textDraft = formStateToDraft(
    emptyForm({
      name: "Docker Format",
      kind: "text",
      body: "--format 'table {{.Names}}\\t{{.Status}}'",
      keyword: " dkfmt ",
      osTargets: [],
    }),
  );
  expect(textDraft).toEqual({
    kind: "text",
    name: "Docker Format",
    body: "--format 'table {{.Names}}\\t{{.Status}}'",
    groupId: null,
    keyword: "dkfmt",
    osTargets: ["all"],
  });
});

test("applyHomaiDraftToForm normalizes kinds, groupId, keyword invariants, and assigns fresh variable ids", () => {
  let counter = 0;
  const makeId = () => `var-${++counter}`;
  const validGroups = new Set(["g-1"]);

  // Script draft with sudo and valid group
  const scriptForm = applyHomaiDraftToForm(
    {
      kind: "script",
      name: "Update System",
      script: "#!/usr/bin/env bash\napt-get update && apt-get upgrade -y\n",
      runAsSudo: true,
      groupId: "g-1",
      osTargets: ["ubuntu", "debian"],
      variables: [
        { name: "mode", label: "Mode", type: "enum", options: ["safe", "full"], defaultValue: "safe" },
      ],
    },
    validGroups,
    makeId,
  );
  expect(scriptForm.kind).toBe("script");
  expect(scriptForm.runAsSudo).toBe(true);
  expect(scriptForm.groupId).toBe("g-1");
  expect(scriptForm.keyword).toBe("");
  expect(scriptForm.variables[0]._id).toBe("var-1");
  expect(scriptForm.variables[0].options).toEqual(["safe", "full"]);

  // Text draft with variables clears keyword and unknown groupId falls back to null
  const textWithVars = applyHomaiDraftToForm(
    {
      kind: "text",
      name: "Flag",
      body: "-n {{count}}",
      keyword: "cnt",
      groupId: "deleted-group",
      osTargets: ["all", "linux"],
      variables: [{ name: "count", type: "text", defaultValue: "50" }],
    },
    validGroups,
    makeId,
  );
  expect(textWithVars.groupId).toBeNull();
  expect(textWithVars.keyword).toBe("");
  expect(textWithVars.osTargets).toEqual(["all"]);
  expect(textWithVars.variables[0]._id).toBe("var-2");

  // Text draft without variables preserves keyword
  const textWithKeyword = applyHomaiDraftToForm(
    {
      kind: "text",
      name: "Compose Down",
      body: "docker compose down --remove-orphans",
      keyword: "dcd",
      osTargets: [],
    },
    validGroups,
    makeId,
  );
  expect(textWithKeyword.keyword).toBe("dcd");
  expect(textWithKeyword.osTargets).toEqual(["all"]);

  // Host variables default hostField to userAtHost when omitted and preserve explicit hostField
  const hostCommand = applyHomaiDraftToForm(
    {
      kind: "command",
      name: "Rsync Push",
      command: "rsync -az {{localpath}} {{dstserver}}:{{dstpath}}",
      variables: [
        { name: "localpath", type: "text" },
        { name: "dstserver", type: "host" },
        { name: "probe", type: "host", hostField: "hostname" },
      ],
    },
    validGroups,
    makeId,
  );
  expect(hostCommand.variables[1]).toEqual({
    _id: "var-4",
    name: "dstserver",
    type: "host",
    defaultValue: "",
    options: [],
    hostField: "userAtHost",
  });
  expect(hostCommand.variables[2]).toEqual({
    _id: "var-5",
    name: "probe",
    type: "host",
    defaultValue: "",
    options: [],
    hostField: "hostname",
  });
});

test("summarizeHomaiDraft produces concise kind labels and feature badges", () => {
  expect(
    summarizeHomaiDraft({
      kind: "script",
      name: "Backup",
      script: "echo ok",
      runAsSudo: true,
      osTargets: ["ubuntu", "local"],
      variables: [
        { name: "src", type: "text" },
        { name: "dst", type: "text" },
      ],
    }),
  ).toEqual({
    kindLabel: "Script",
    badges: ["2 vars: src, dst", "sudo", "Ubuntu, Local"],
  });

  expect(
    summarizeHomaiDraft({
      kind: "text",
      name: "Quick",
      body: "git status -sb",
      keyword: "gs",
      osTargets: ["all"],
    }),
  ).toEqual({
    kindLabel: "Text Template",
    badges: ["keyword: gs"],
  });
});

test("snippet stream helpers preserve rounds, drafts, and exclude interrupted replies from history", () => {
  let assistant: SnippetChatEntry = {
    role: "assistant",
    content: "",
    requestId: "req-1",
    pending: true,
    rounds: [],
  };
  assistant = updateSnippetStream(assistant, {
    requestId: "req-1",
    round: 0,
    thinking: "Planning variables",
    content: "Drafting...",
  });
  expect(assistant.rounds?.[0].thinking).toBe("Planning variables");
  expect(assistant.content).toBe("Drafting...");

  const draft = {
    kind: "command" as const,
    name: "Disk Usage",
    command: "df -h",
    osTargets: ["linux" as const],
  };
  assistant = finishSnippetReply(assistant, "Created Disk Usage command snippet.", draft);
  expect(assistant.pending).toBe(false);
  expect(assistant.interrupted).toBe(false);
  expect(assistant.draft).toEqual(draft);

  const interrupted: SnippetChatEntry = finishSnippetReply(
    { role: "assistant", content: "Partial", requestId: "req-2", pending: true, rounds: [] },
    undefined,
    undefined,
    "Cancelled",
  );
  expect(interrupted.interrupted).toBe(true);

  const history = snippetChatHistory([
    { role: "user", content: "Create disk usage snippet" },
    assistant,
    { role: "user", content: "Make it recursive" },
    interrupted,
  ]);
  expect(history).toEqual([
    { role: "user", content: "Create disk usage snippet" },
    { role: "assistant", content: "Created Disk Usage command snippet." },
    { role: "user", content: "Make it recursive" },
  ]);
});
