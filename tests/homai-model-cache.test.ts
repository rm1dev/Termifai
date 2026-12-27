import { expect, test } from "bun:test";
import { ProviderModelCache } from "../src/features/homai/model-cache";
import type { HomaiModel } from "../src/lib/api/homai";
const models = (id: string): HomaiModel[] => [{ id, name: id, description: "", isDefault: true }];
test("reopening shares both cached results and in-flight requests", async () => {
  let calls = 0;
  const cache = new ProviderModelCache(async () => { calls++; return models("one"); });
  const first = cache.get("claude");
  expect(cache.get("claude")).toBe(first);
  await first;
  expect(await cache.get("claude")).toEqual(models("one"));
  expect(calls).toBe(1);
});
test("invalidating one provider preserves every other provider", async () => {
  const calls: string[] = [];
  const cache = new ProviderModelCache(async (provider, available) => { calls.push(`${provider}:${available}`); return models(provider); });
  const codex = cache.get("codex");
  await Promise.all([codex, cache.get("claude"), cache.get("claude", true)]);
  cache.invalidate("claude");
  expect(cache.get("codex")).toBe(codex);
  await Promise.all([cache.get("claude"), cache.get("claude", true)]);
  expect(calls.filter(value => value.startsWith("codex"))).toHaveLength(1);
  expect(calls.filter(value => value.startsWith("claude"))).toHaveLength(4);
});
test("an invalidated in-flight response cannot replace its newer result", async () => {
  let resolve!: (value: HomaiModel[]) => void;
  let calls = 0;
  const cache = new ProviderModelCache(async () => ++calls === 1 ? await new Promise<HomaiModel[]>(done => { resolve = done; }) : models("new"));
  const old = cache.get("kiroCli");
  await Promise.resolve();
  cache.invalidate("kiroCli");
  expect(await cache.get("kiroCli")).toEqual(models("new"));
  resolve(models("old")); await old;
  expect(await cache.get("kiroCli")).toEqual(models("new"));
  expect(calls).toBe(2);
});
test("a failed catalog can be retried without keeping a rejected promise", async () => {
  let calls = 0;
  const cache = new ProviderModelCache(async () => { if (++calls === 1) throw Error("offline"); return models("back"); });
  await expect(cache.get("codex")).rejects.toThrow("offline");
  expect(await cache.get("codex")).toEqual(models("back"));
});

test("OpenCode effort discovery is cached per model and cleared with its catalog", async () => {
  let calls = 0;
  const cache = new ProviderModelCache(async (_, __, ___, model) => {
    calls++;
    return models(model ?? "default");
  });
  const a = cache.get("openCode", false, false, "p/a");
  const b = cache.get("openCode", false, false, "p/b");
  expect(cache.get("openCode", false, false, "p/a")).toBe(a);
  expect(await a).toEqual(models("p/a"));
  expect(await b).toEqual(models("p/b"));
  await cache.get("openCode", false, true);
  await cache.get("openCode", false, false, "p/a");
  expect(calls).toBe(4);
});
