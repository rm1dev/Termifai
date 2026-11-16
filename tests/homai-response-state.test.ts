import { expect, test } from "bun:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { updateAction, updateResponse, finishResponse, type ChatEntry } from "../src/features/homai/response-state";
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
  const html = renderToStaticMarkup(createElement(HomaiTerminalActions, { actions: [action("one", "completed")] }));
  expect(html).toContain('aria-expanded="false"');
  expect(html).toContain("line-clamp-4");
  expect(html.replace(/<[^>]+>/g, "")).toContain("printf hello");
  expect(html).toContain("hello");
});

test("step explanations stay with their model round and credential waits become interrupted on stop", () => {
  let entry = response("one");
  const waiting = { ...action("one"), status: "waitingForInput" as const, round: 2, explanation: "برای ادامه، اعتبار sudo را در ترمینال بررسی کنید" };
  entry = updateAction(entry, waiting);
  expect(entry.rounds?.map(round => round.index)).toEqual([2]);
  expect(entry.actions?.[0].explanation).toBe(waiting.explanation);
  expect(finishResponse(entry).actions?.[0].status).toBe("interrupted");
});
