import { expect, test } from "bun:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { HomaiMessage } from "../src/features/homai/HomaiMessage";

test("Homai Markdown formats prose while isolating code direction", () => {
  const html = renderToStaticMarkup(createElement(HomaiMessage, { content: "این پاسخ فارسی دربارهٔ **هاست** است\n\n- مورد اول\n- مورد دوم\n\n```sh\nprintf 'hello'\n```" }));
  expect(html).toContain('dir="rtl"');
  expect(html).toContain("<strong>هاست</strong>");
  expect(html).toContain("<ul>");
  expect(html).toContain('<pre dir="ltr"');
});
test("Homai Markdown never interprets model HTML or javascript links", () => {
  const html = renderToStaticMarkup(createElement(HomaiMessage, { content: '<script>alert(1)</script>\n\n[unsafe](javascript:alert)' }));
  expect(html).not.toContain("<script>");
  expect(html).not.toContain('href="javascript:');
});
