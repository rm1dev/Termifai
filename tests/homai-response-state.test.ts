import { expect, test } from "bun:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { updateAction, updateResponse, finishResponse, chatHistory, chatMarkdown, savedMessages, restoreMessages, type ChatEntry } from "../src/features/homai/response-state";
import { HomaiTerminalActions } from "../src/features/homai/HomaiTerminalActions";
import type { HomaiActionProgress } from "../src/lib/api/homai";
const response = (requestId: string): ChatEntry => ({ role: "assistant", content: "", requestId, pending: true, rounds: [], actions: [] });
const action = (requestId: string, status: HomaiActionProgress["status"] = "running"): HomaiActionProgress => ({ requestId, actionId: "tool", sessionId: "terminal", status, description: "printf hello", result: status === "completed" ? "hello" : null });

test("actions remain under their own reply across later messages and status updates", () => {
  let entries = [response("first"), response("second")];
  entries = entries.map(entry => updateAction(entry, action("first")));
  entries = entries.map(entry => updateAction(entry, action("first", "completed")));
  expect(entries[0].actions).toEqual([action("first", "completed")]);
  expect(entries[1].actions).toEqual([]);
});
test("text and thinking are visible before completion and survive tool rounds", () => {
  let entry = response("one");
  entry = updateResponse(entry, { requestId: "one", round: 0, thinking: "Checking the host" });
  expect(entry.pending).toBe(true);
  expect(entry.rounds?.[0].thinking).toBe("Checking the host");
  entry = updateResponse(entry, { requestId: "one", round: 0, content: "Checking" });
  expect(entry.content).toBe("Checking");
  entry = updateResponse(entry, { requestId: "one", round: 1, content: "" });
  expect(entry.content).toBe("Checking");
  entry = finishResponse(entry, "Host is Linux");
  expect(entry.content).toBe("Checking\n\nHost is Linux");
  expect(entry.rounds?.[0].thinking).toBe("Checking the host");
  expect(entry.pending).toBe(false);
  expect(updateResponse(entry, { requestId: "other", content: "Wrong" })).toBe(entry);
});
test("interrupted responses retain partial text, thinking and action evidence", () => {
  let entry = updateResponse(response("one"), { requestId: "one", content: "Partial", thinking: "Observed summary" });
  entry = updateAction(entry, action("one"));
  entry = finishResponse(entry);
  expect(entry.content).toBe("Partial");
  expect(entry.interrupted).toBe(true);
  expect(entry.actions?.[0].status).toBe("interrupted");
  expect(entry.rounds?.[0].thinking).toBe("Observed summary");
});
test("terminal actions show a four-line preview by default with an expand control", () => {
  expect(renderToStaticMarkup(createElement(HomaiTerminalActions, { actions: [] }))).toBe("");
  const html = renderToStaticMarkup(createElement(HomaiTerminalActions, {
    actions: [{ ...action("one", "completed"), risk: "Sensitive SSH note" }],
  }));
  expect(html).toContain('aria-expanded="false"');
  expect(html).toContain("line-clamp-4");
  expect(html.replace(/<[^>]+>/g, "")).toContain("printf hello");
  expect(html).toContain("hello");
  expect(html).not.toContain("Sensitive SSH note");
});

test("step explanations stay with their model round and credential waits become interrupted on stop", () => {
  let entry = response("one");
  const waiting = { ...action("one"), status: "waitingForInput" as const, round: 2, explanation: "برای ادامه، اعتبار sudo را در ترمینال بررسی کنید" };
  entry = updateAction(entry, waiting);
  expect(entry.rounds?.map(round => round.index)).toEqual([2]);
  expect(entry.actions?.[0].explanation).toBe(waiting.explanation);
  expect(finishResponse(entry).actions?.[0].status).toBe("interrupted");
});

test("chatHistory trims oldest entries when exceeding message or byte limits", () => {
  const many: ChatEntry[] = Array.from({ length: 120 }, (_, i) => ({
    role: i % 2 === 0 ? "user" : "assistant",
    content: `msg-${i}`,
  }));
  const trimmedByCount = chatHistory(many);
  expect(trimmedByCount).toHaveLength(96);
  expect(trimmedByCount[0].content).toBe("msg-24");
  expect(trimmedByCount[95].content).toBe("msg-119");

  const large: ChatEntry[] = [
    { role: "user", content: "old".repeat(35_000) },
    { role: "assistant", content: "mid".repeat(35_000) },
    { role: "user", content: "recent".repeat(16_000) },
    { role: "user", content: "oversized".repeat(20_000) },
    { role: "assistant", content: "latest-ok" },
  ];
  const trimmedByBytes = chatHistory(large);
  expect(trimmedByBytes.map(item => item.content)).toEqual([
    "mid".repeat(35_000),
    "recent".repeat(16_000),
    "latest-ok",
  ]);
});

test("chatHistory retains observed action summaries across action-only and interrupted turns", () => {
  const interruptedWithAction: ChatEntry = {
    role: "assistant",
    requestId: "r1",
    content: "Unverified partial claim",
    interrupted: true,
    actions: [
      {
        requestId: "r1",
        actionId: "a1",
        sessionId: "term",
        status: "completed",
        description: "ssh -o BatchMode=yes user77@2.188.243.250 'echo OK'",
        result: JSON.stringify({ exitCode: 255, output: "user77@2.188.243.250: Permission denied (publickey)." }),
      },
      {
        requestId: "r1",
        actionId: "a2",
        sessionId: "term",
        status: "interrupted",
        description: "echo skipped",
        result: null,
      },
    ],
  };
  const actionOnlyCompleted: ChatEntry = {
    role: "assistant",
    requestId: "r2",
    content: "",
    actions: [
      {
        requestId: "r2",
        actionId: "a3",
        sessionId: "term",
        status: "completed",
        description: "echo hi",
        result: JSON.stringify({ exitCode: 0, output: "hi" }),
      },
    ],
  };
  const interruptedWithoutAction: ChatEntry = {
    role: "assistant",
    requestId: "r3",
    content: "I have no tools",
    interrupted: true,
    actions: [],
  };

  const history = chatHistory([
    { role: "user", content: "وصل شو به سرور" },
    interruptedWithAction,
    { role: "user", content: "کلید نداریم" },
    actionOnlyCompleted,
    { role: "user", content: "تست" },
    interruptedWithoutAction,
  ]);

  expect(history).toHaveLength(5);
  expect(history[1].role).toBe("assistant");
  expect(history[1].content).toContain("[Turn interrupted after observed actions]");
  expect(history[1].content).toContain("user77@2.188.243.250: Permission denied (publickey).");
  expect(history[1].content).not.toContain("Unverified partial claim");
  expect(history[1].content).not.toContain("echo skipped");
  expect(history[3].role).toBe("assistant");
  expect(history[3].content).toContain("echo hi (exit 0) -> hi");
});

test("Markdown preserves all chat turns and code without terminal or thinking data", () => {
  const user: ChatEntry = { role: "user", displayContent: "سلام", content: "internal", selectionAttachment: { label: "host", content: "secret" } };
  const first = updateResponse(response("id"), { requestId: "id", content: "**Example**", thinking: "private" });
  const code = "```sh\necho hello\n```";
  const reply = updateResponse(first, { requestId: "id", round: 1, content: code });
  expect(chatMarkdown([user, reply, response("pending")])).toBe(
    "## You\n\nسلام\n\n## Homai\n\n**Example**\n\n" + code,
  );
  expect(chatMarkdown(Array(100).fill(user)).match(/## You/g)).toHaveLength(100);
  expect(chatMarkdown([])).toBe("");
});

test("savedMessages and restoreMessages strip transient metadata and preserve sanitized text", () => {
  const user: ChatEntry = {
    role: "user",
    content: "internal prompt",
    displayContent: "بررسی وضعیت nginx",
    selectionAttachment: { label: "prod", content: "secret selection" },
  };
  let assistant: ChatEntry = {
    ...response("req-1"),
    provider: "codex",
    model: "gpt-test",
    plan: [{ title: "Check service", status: "done" }],
    context: { requestId: "req-1", skills: ["linux"], references: [], memoryCount: 1, omittedMemoryCount: 0 },
  };
  assistant = updateResponse(assistant, { requestId: "req-1", round: 0, thinking: "private thought", content: "Checking" });
  assistant = updateAction(assistant, action("req-1", "completed"));
  assistant = updateResponse(assistant, { requestId: "req-1", round: 1, content: "Service is active" });
  assistant = finishResponse(assistant, undefined, "Raw backend timeout detail");

  const saved = savedMessages([user, assistant]);
  expect(saved).toEqual([
    { role: "user", content: "بررسی وضعیت nginx", interrupted: undefined, provider: undefined, model: undefined },
    {
      role: "assistant",
      content: "Checking\n\nService is active",
      interrupted: true,
      provider: "codex",
      model: "gpt-test",
    },
  ]);

  const restored = restoreMessages(saved);
  expect(restored).toEqual([
    { role: "user", content: "بررسی وضعیت nginx", interrupted: undefined, provider: undefined, model: undefined },
    {
      role: "assistant",
      content: "Checking\n\nService is active",
      interrupted: true,
      provider: "codex",
      model: "gpt-test",
    },
  ]);
  expect(restored[1].rounds).toBeUndefined();
  expect(restored[1].actions).toBeUndefined();
  expect(restored[1].plan).toBeUndefined();
  expect(restored[1].context).toBeUndefined();
  expect(restored[1].error).toBeUndefined();
  expect(restored[1].pending).toBeUndefined();
});
