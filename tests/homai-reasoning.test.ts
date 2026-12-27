import { expect, test } from "bun:test";
import { antigravityModels, effortLabel } from "../src/features/homai/reasoning";

test("Antigravity preserves exact model IDs and only groups matching effort variants", () => {
  const catalog = [
    { id: "neon-high", name: "Neon (High)", isDefault: true },
    { id: "neon-xhigh", name: "Neon (XHigh)" },
    { id: "neon-low", name: "Neon (Low)" },
    { id: "carbon-medium", name: "Carbon (Medium)" },
    { id: "orchestrator-neon", name: "Orchestrator (Neon)" },
    { id: "other", name: "Other (Low)" },
  ].map(item => ({ isDefault: false, description: "", ...item }));
  const items = antigravityModels(catalog, "neon-low");
  expect(items.map(item => item.id)).toEqual(["neon-low", "carbon-medium", "orchestrator-neon", "other"]);
  expect(items[0].name).toBe("Neon");
  expect(items[0].selectedVariant).toBe("low");
  expect(items[0].reasoningEfforts).toEqual(["low", "high", "xhigh"]);
  expect(items[0].variants?.get("xhigh")).toBe("neon-xhigh");
  expect(items[1].reasoningEfforts).toEqual(["medium"]);
  expect(antigravityModels(catalog, "")[0].id).toBe("neon-high");
  expect(effortLabel("xhigh")).toBe("Extra high");
  expect(effortLabel("")).toBe("Default");
});
