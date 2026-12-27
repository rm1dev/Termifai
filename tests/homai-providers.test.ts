import { expect, test } from "bun:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { chatModel, homaiProviders } from "../src/features/homai/providers";
import type { HomaiApiConfig } from "../src/lib/api/homai";

const config: HomaiApiConfig = { baseUrl: "http://localhost/v1", model: "top", models: ["top", "selected"], enabledProviders: ["openAiCompatible", "claude"] };
test("chat uses only selected API models and falls back to the first for removed selections", () => {
  expect(chatModel(config, "openAiCompatible", "selected")).toBe("selected");
  expect(chatModel(config, "openAiCompatible", "removed")).toBe("top");
  expect(chatModel(config, "openAiCompatible", "")).toBe("top");
  expect(chatModel({ ...config, model: "selected", models: ["selected", "top"] }, "openAiCompatible", "")).toBe("selected");
  expect(chatModel({ ...config, model: "", models: [] }, "openAiCompatible", "old")).toBe("");
  expect(chatModel(config, "claude", "cli-model")).toBe("cli-model");
  expect(chatModel(config, "openCode", "opencode/model")).toBe("opencode/model");
  expect(chatModel(config, "antigravity", "gemini-4-neon-high")).toBe("gemini-4-neon-high");
});
test("provider labels match the official CLI names", () => {
  expect(homaiProviders.filter(item => item.executable).map(item => item.name)).toEqual(["Claude CLI", "Codex", "Kiro CLI", "OpenCode", "Antigravity CLI"]);
});
test("CLI harnesses render their own custom SVG icons instead of lucide placeholders", () => {
  const cliProviders = homaiProviders.filter(item => item.executable);
  const renderedById = new Map<string, string>();
  for (const item of cliProviders) {
    const html = renderToStaticMarkup(createElement(item.icon, { className: "h-5 w-5" }));
    expect(html).toContain("<svg");
    expect(html).toContain('viewBox="0 0 24 24"');
    expect(html).toContain('fill="currentColor"');
    expect(html).toContain('aria-hidden="true"');
    expect(html).toContain('class="h-5 w-5"');
    expect(html).not.toContain("lucide");
    renderedById.set(item.id, html);
  }
  expect(new Set(renderedById.values()).size).toBe(cliProviders.length);

  for (const id of ["codex", "kiroCli", "openCode"] as const) {
    expect(renderedById.get(id)).toContain('fill-rule="evenodd"');
  }
  expect(renderedById.get("openCode")).toContain('fill-opacity="0.28"');

  const apiProvider = homaiProviders.find(item => item.id === "openAiCompatible")!;
  const apiHtml = renderToStaticMarkup(createElement(apiProvider.icon, { className: "h-4 w-4" }));
  expect(apiHtml).toContain("<svg");
  expect(apiHtml).toContain("h-4 w-4");
});
