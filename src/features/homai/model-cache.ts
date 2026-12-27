import type { HomaiModel, HomaiProvider } from "@/lib/api/homai";

/** Shared by chats and settings; in-flight requests are cached too. */
export class ProviderModelCache {
  private entries = new Map<HomaiProvider, Map<boolean | string, Promise<HomaiModel[]>>>();
  constructor(private fetchModels: (provider: HomaiProvider, available: boolean, refresh?: boolean, forModel?: string) => Promise<HomaiModel[]>) {}
  get(provider: HomaiProvider, available = false, refresh = false, forModel?: string): Promise<HomaiModel[]> {
    if (refresh) this.invalidate(provider);
    let variants = this.entries.get(provider);
    if (!variants) { variants = new Map(); this.entries.set(provider, variants); }
    const key = forModel ?? available;
    const cached = variants.get(key);
    if (cached) return cached;
    const result = Promise.resolve().then(() => this.fetchModels(provider, available, refresh, forModel)).catch(error => {
      if (this.entries.get(provider)?.get(key) === result) variants.delete(key);
      throw error;
    });
    variants.set(key, result);
    return result;
  }
  invalidate(provider: HomaiProvider) { this.entries.delete(provider); }
}
