import { expect, test } from "bun:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { HomaiBashCode } from "../src/features/homai/HomaiBashCode";
import { actionResult } from "../src/features/homai/action-result";

test("Bash commands have token colors while shell strings remain escaped text", () => {
  const html = renderToStaticMarkup(createElement(HomaiBashCode, { source: 'printf "%s\\n" "$target"; uname -a # host\ncat <<EOF\n<script>alert(1)</script>\nEOF' }));
  expect(html).toContain('dir="ltr"');
  expect(html).toContain("token builtin");
  expect(html).toContain("token string");
  expect(html).toContain("token variable");
  expect(html).toContain("token comment");
  expect(html).not.toContain("<script>");
});
test("command output is decoded into actual lines with exit and truncation information", () => {
  expect(actionResult(JSON.stringify({ output: "Darwin\nARM64\n", exitCode: 0, truncated: true }))).toEqual({ text: "Darwin\nARM64", exitCode: 0, truncated: true });
  expect(actionResult('{"error":"Terminal disconnected"}')).toMatchObject({ text: "Error: Terminal disconnected" });
  expect(actionResult("plain output\n")).toEqual({ text: "plain output" });
  expect(actionResult('{"unexpected":1}')).toEqual({ text: '{\n  "unexpected": 1\n}' });
});

test("action rationale is displayed separately from Bash command text", async () => {
  const { HomaiTerminalActions } = await import("../src/features/homai/HomaiTerminalActions");
  const html = renderToStaticMarkup(createElement(HomaiTerminalActions, { actions: [{ requestId: "one", actionId: "a", sessionId: "s", status: "running", description: "sudo -n id", result: null, explanation: "بررسی هویت کاربر فعلی", round: 0 }] }));
  expect(html).toContain("بررسی هویت کاربر فعلی");
  expect(html).toContain('dir="rtl"');
  expect(html).toContain("language-bash");
});
