import type { HomaiModel, HomaiProvider } from "@/lib/api/homai";

/** Shared by chats and settings; in-flight requests are cached too. */
export class ProviderModelCache {
  private entries = new Map<HomaiProvider, Map<boolean, Promise<HomaiModel[]>>>();
  constructor(private fetchModels: (provider: HomaiProvider, available: boolean, refresh?: boolean) => Promise<HomaiModel[]>) {}
  get(provider: HomaiProvider, available = false, refresh = false): Promise<HomaiModel[]> {
    if (refresh) this.invalidate(provider);
    let variants = this.entries.get(provider);
    if (!variants) { variants = new Map(); this.entries.set(provider, variants); }
    const cached = variants.get(available);
    if (cached) return cached;
    const result = Promise.resolve().then(() => this.fetchModels(provider, available, refresh)).catch(error => {
      if (this.entries.get(provider)?.get(available) === result) variants.delete(available);
      throw error;
    });
    variants.set(available, result);
    return result;
  }
  invalidate(provider: HomaiProvider) { this.entries.delete(provider); }
}
