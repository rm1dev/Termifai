import { expect, test } from "bun:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { actionResult } from "../src/features/homai/action-result";
import { updateContext, type ChatEntry } from "../src/features/homai/response-state";
import { HomaiContextBadge } from "../src/features/homai/HomaiContextBadge";
import { HomaiTerminalActions } from "../src/features/homai/HomaiTerminalActions";
import { HomaiApprovalCard } from "../src/features/homai/HomaiApprovalCard";
import { HomaiComposer } from "../src/features/homai/HomaiComposer";
import type { HomaiContextInfo } from "../src/lib/api/homai";

test("actionResult extracts redactedCount and envValuesMasked only when present", () => {
  expect(
    actionResult(JSON.stringify({ output: "DB_PASS=[REDACTED]", exitCode: 0, redactedCount: 2, envValuesMasked: true })),
  ).toEqual({
    text: "DB_PASS=[REDACTED]",
    exitCode: 0,
    truncated: false,
    redactedCount: 2,
    envValuesMasked: true,
  });

  expect(
    actionResult(JSON.stringify({ output: "ok", exitCode: 0, redactedCount: 0, envValuesMasked: false })),
  ).toEqual({
    text: "ok",
    exitCode: 0,
    truncated: false,
  });
});

test("updateContext attaches context only to the matching assistant entry", () => {
  const ctx: HomaiContextInfo = {
    requestId: "req-1",
    skills: ["docker"],
    references: [],
    memoryCount: 2,
    omittedMemoryCount: 1,
    terminalLive: true,
    terminalLinesIncluded: 80,
    terminalTotalLines: 200,
    terminalRedactedCount: 3,
    strictPrivacy: true,
  };
  const user: ChatEntry = { role: "user", content: "check logs" };
  const target: ChatEntry = { role: "assistant", content: "", requestId: "req-1", pending: true };
  const other: ChatEntry = { role: "assistant", content: "", requestId: "req-2", pending: false };

  expect(updateContext(user, ctx)).toBe(user);
  expect(updateContext(other, ctx)).toBe(other);
  expect(updateContext(target, ctx).context).toEqual(ctx);
});

test("HomaiContextBadge displays live lines, redacted count, strict privacy, skills, and notes", () => {
  const html = renderToStaticMarkup(
    createElement(HomaiContextBadge, {
      context: {
        requestId: "req-1",
        skills: ["ssh-security", "unknown-skill"],
        references: [],
        memoryCount: 2,
        omittedMemoryCount: 1,
        terminalLive: true,
        terminalLinesIncluded: 45,
        terminalTotalLines: 120,
        terminalRedactedCount: 4,
        strictPrivacy: true,
      },
    }),
  );
  expect(html).toContain("Live 45/120 lines");
  expect(html).toContain("4 redacted");
  expect(html).toContain("Strict");
  expect(html).toContain("2 skills");
  expect(html).toContain("2 notes");
  expect(html).toContain("1 omitted by context budget");
});

test("HomaiTerminalActions classifies live buffer, inspect, and terminal actions accurately", () => {
  const html = renderToStaticMarkup(
    createElement(HomaiTerminalActions, {
      actions: [
        {
          requestId: "r1",
          actionId: "terminal-buf-1",
          sessionId: "s1",
          status: "completed",
          description: "search_terminal \"error\"",
          explanation: "Live terminal buffer (sanitized)",
          result: JSON.stringify({ output: "err line", exitCode: 0, redactedCount: 2 }),
        },
        {
          requestId: "r1",
          actionId: "inspect-1",
          sessionId: "s1",
          status: "completed",
          description: "read_file .env",
          explanation: "Read-only inspection",
          result: JSON.stringify({ output: "API_KEY=[REDACTED]", exitCode: 0, envValuesMasked: true }),
        },
        {
          requestId: "r1",
          actionId: "cmd-1",
          sessionId: "s1",
          status: "running",
          description: "systemctl status nginx",
          explanation: "Checking web server status",
          result: null,
        },
      ],
    }),
  );
  expect(html).toContain("Live terminal");
  expect(html).toContain("sanitized");
  expect(html).toContain("2 redacted");
  expect(html).toContain("Inspect");
  expect(html).toContain("env masked");
  expect(html).toContain("Terminal action");
  expect(html).toContain("Checking web server status");
  expect(html).not.toContain("Live terminal buffer (sanitized)");
  expect(html).not.toContain("Read-only inspection");
});

test("HomaiApprovalCard renders standard, risky, and resume variants cleanly", () => {
  const standard = renderToStaticMarkup(
    createElement(HomaiApprovalCard, {
      approval: {
        actionId: "a1",
        requestId: "r1",
        sessionId: "s1",
        hostId: "h1",
        kind: "command",
        command: "ls -la",
        path: null,
        content: null,
        explanation: "List directory contents",
        risk: null,
      },
      onDecide: () => {},
    }),
  );
  expect(standard).toContain("Approval required");
  expect(standard).toContain("Command");
  expect(standard).toContain("Approve");
  expect(standard).toContain("Reject");
  expect(standard).toContain('tabindex="-1"');

  const risky = renderToStaticMarkup(
    createElement(HomaiApprovalCard, {
      approval: {
        actionId: "a2",
        requestId: "r1",
        sessionId: "s1",
        hostId: "h1",
        kind: "fileEdit",
        command: null,
        path: "/etc/ssh/sshd_config",
        content: "PermitRootLogin no",
        explanation: "Disable root SSH login",
        risk: "Can lock out SSH connections",
      },
      onDecide: () => {},
    }),
  );
  expect(risky).toContain("Confirm sensitive change");
  expect(risky).toContain("File edit");
  expect(risky).toContain("/etc/ssh/sshd_config");
  expect(risky).toContain("Can lock out SSH connections");

  const resume = renderToStaticMarkup(
    createElement(HomaiApprovalCard, {
      approval: {
        actionId: "a3",
        requestId: "r1",
        sessionId: "s1",
        hostId: "h1",
        kind: "resume",
        command: null,
        path: null,
        content: null,
        explanation: "Leave an empty prompt",
        risk: null,
      },
      onDecide: () => {},
    }),
  );
  expect(resume).toContain("Hand control back to Homai");
  expect(resume).toContain("Resume");
  expect(resume).toContain("Continue");
  expect(resume).toContain("Stop");
});

test("HomaiComposer exposes only Supervised and Chat only modes", () => {
  const html = renderToStaticMarkup(
    createElement(HomaiComposer, {
      promptInputId: "prompt",
      draftText: "",
      onDraftChange: () => {},
      onSubmit: () => {},
      onStop: () => {},
      busy: false,
      eventsReady: true,
      providerReady: true,
      providersLoading: false,
      providersError: "",
      providerConfig: {
        baseUrl: "https://api.openai.com/v1",
        model: "gpt-4o",
        models: ["gpt-4o"],
        enabledProviders: ["openAiCompatible"],
      },
      provider: "openAiCompatible",
      onProvider: () => {},
      model: "gpt-4o",
      onModel: () => {},
      mode: "supervised",
      onMode: () => {},
      sessionId: "s1",
      shareLiveTerminal: true,
      label: "prod-1",
      onClearSelection: () => {},
      terminalUncertain: false,
      resettingTerminal: false,
      onResetTerminal: () => {},
      waitingForInput: false,
      error: "",
      onDismissError: () => {},
    }),
  );
  expect(html).toContain("Supervised");
  expect(html).toContain("Chat only");
  expect(html.toLowerCase()).not.toContain("full access");
  expect(html).not.toContain("fullAccess");
});
