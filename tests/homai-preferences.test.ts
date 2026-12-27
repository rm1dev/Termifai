import { expect, test } from "bun:test";
import { readHomaiPreferences, saveHomaiPreferences } from "../src/features/homai/use-homai-preferences";

function storage(initial: string | null = null) {
  let value = initial;
  return { getItem: (_key: string) => value, setItem: (_key: string, next: string) => { value = next; } };
}

test("legacy chat defaults retain provider and start in Supervised", () => {
  const saved = storage(JSON.stringify({ provider: "codex", disabledSkills: [] }));
  expect(readHomaiPreferences(saved)).toEqual({ provider: "codex", model: "", reasoningEffort: "", mode: "supervised", disabledSkills: [], shareLiveTerminal: true, strictPrivacy: false });
});

test("a new preference reader restores the selected model and permission mode", () => {
  const saved = storage();
  saveHomaiPreferences({ provider: "claude", model: "selected-model", mode: "supervised" }, saved);
  expect(readHomaiPreferences(saved)).toMatchObject({ provider: "claude", model: "selected-model", mode: "supervised" });
  saveHomaiPreferences({ mode: "chatOnly" }, saved);
  expect(readHomaiPreferences(saved)).toMatchObject({ provider: "claude", model: "selected-model", mode: "chatOnly" });
  saveHomaiPreferences({ disabledSkills: [] }, saved);
  expect(readHomaiPreferences(saved)).toMatchObject({ provider: "claude", model: "selected-model", mode: "chatOnly" });
});

test("provider/model pairs survive switching providers and selecting in an older chat", () => {
  const saved = storage();
  saveHomaiPreferences({ provider: "codex", model: "codex-model" }, saved);
  saveHomaiPreferences({ provider: "claude", model: "" }, saved);
  expect(readHomaiPreferences(saved)).toMatchObject({ provider: "claude", model: "" });
  saveHomaiPreferences({ provider: "codex", model: "another-codex-model" }, saved);
  expect(readHomaiPreferences(saved)).toMatchObject({ provider: "codex", model: "another-codex-model" });
  saveHomaiPreferences({ provider: "openCode", model: "provider/model" }, saved);
  expect(readHomaiPreferences(saved)).toMatchObject({ provider: "openCode", model: "provider/model" });
  saveHomaiPreferences({ provider: "antigravity", model: "gemini-4-neon-high" }, saved);
  expect(readHomaiPreferences(saved)).toMatchObject({ provider: "antigravity", model: "gemini-4-neon-high" });
});

test("invalid saved selections fall back without restoring a terminal binding", () => {
  for (const model of ["-invalid", "bad\nmodel", "x".repeat(257)]) {
    expect(readHomaiPreferences(storage(JSON.stringify({ provider: "codex", model, mode: "auto" })))).toMatchObject({ model: "", mode: "supervised" });
  }
  expect(readHomaiPreferences(storage(JSON.stringify({ provider: "removed-provider", model: "orphan-model" })))).toMatchObject({ provider: "openAiCompatible", model: "" });
  expect(readHomaiPreferences(storage("{broken"))).toMatchObject({ model: "", mode: "supervised" });
  const saved = storage(JSON.stringify({ provider: "codex", model: "saved-model", sessionId: "old-session", inputRevision: 9 }));
  saveHomaiPreferences({ mode: "supervised" }, saved);
  const raw = JSON.parse(saved.getItem("")!);
  expect(raw).not.toHaveProperty("sessionId");
  expect(raw).not.toHaveProperty("inputRevision");
});

test("legacy fullAccess mode falls back to supervised", () => {
  const saved = storage(JSON.stringify({ provider: "claude", model: "saved-model", mode: "fullAccess" }));
  expect(readHomaiPreferences(saved)).toMatchObject({ provider: "claude", model: "saved-model", mode: "supervised" });
});

test("live terminal sharing and strict privacy persist and fall back safely on invalid values", () => {
  const saved = storage();
  saveHomaiPreferences({ shareLiveTerminal: false, strictPrivacy: true }, saved);
  expect(readHomaiPreferences(saved)).toMatchObject({ shareLiveTerminal: false, strictPrivacy: true });
  expect(readHomaiPreferences(storage(JSON.stringify({ shareLiveTerminal: "yes", strictPrivacy: 1 })))).toMatchObject({ shareLiveTerminal: true, strictPrivacy: false });
});

test("reasoning stays with the saved provider and model only", () => {
  const saved = storage();
  saveHomaiPreferences({ provider: "codex", model: "gpt-6.3-astra", reasoningEffort: "low" }, saved);
  saveHomaiPreferences({ mode: "chatOnly" }, saved);
  expect(readHomaiPreferences(saved).reasoningEffort).toBe("low");
  saveHomaiPreferences({ model: "other" }, saved);
  expect(readHomaiPreferences(saved).reasoningEffort).toBe("");
  saveHomaiPreferences({ reasoningEffort: "high" }, saved);
  saveHomaiPreferences({ provider: "claude" }, saved);
  expect(readHomaiPreferences(saved).reasoningEffort).toBe("");
  for (const reasoningEffort of ["-bad", "low\n", "default", "x".repeat(33), 1]) {
    const invalid = storage(JSON.stringify({ provider: "codex", model: "model", reasoningEffort }));
    expect(readHomaiPreferences(invalid).reasoningEffort).toBe("");
  }
});
