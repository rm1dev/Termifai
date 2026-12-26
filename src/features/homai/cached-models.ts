import { listHomaiModels, onHomaiProvidersChanged, onHomaiModelError, notifyHomaiModelError, type HomaiProvider } from "@/lib/api/homai";
import { ProviderModelCache } from "./model-cache";
const cache = new ProviderModelCache(listHomaiModels);
const origin = crypto.randomUUID();
let listening: Promise<void> | undefined;
export async function cachedHomaiModels(provider: HomaiProvider, available = false, refresh = false, forModel?: string) {
  listening ??= (async () => {
    const stop = await onHomaiProvidersChanged(changed => {
      for (const id of changed) cache.invalidate(id);
    });
    try { await onHomaiModelError(data => { if (data.origin !== origin) cache.invalidate(data.provider); }); }
    catch (error) { stop(); throw error; }
  })().catch(error => { listening = undefined; throw error; });
  await listening;
  return cache.get(provider, available, refresh, forModel);
}
export function invalidateHomaiModels(provider: HomaiProvider) {
  cache.invalidate(provider);
  void notifyHomaiModelError(provider, origin).catch(() => {});
}
