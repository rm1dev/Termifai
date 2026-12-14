import { expect, test } from "bun:test";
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
});
test("provider labels match the official CLI names", () => {
  expect(homaiProviders.filter(item => item.executable).map(item => item.name)).toEqual(["Claude CLI", "Codex", "Kiro CLI", "OpenCode"]);
});
