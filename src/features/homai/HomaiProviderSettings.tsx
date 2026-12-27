import { cachedHomaiModels, invalidateHomaiModels } from "./cached-models";
import { ArrowDown, ArrowUp, Server, TerminalSquare, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { useEffect, useRef, useState } from "react";
import { discoverHomaiClis, getHomaiApiConfig, hasHomaiApiKey, saveHomaiApiConfig, type HomaiApiConfig, type HomaiModel, type HomaiCliDiagnostic, type HomaiProvider } from "@/lib/api/homai";
import { homaiProviders } from "./providers";

export function HomaiProviderSettings() {
  const [config, setConfig] = useState<HomaiApiConfig | null>(null);
  const [baseUrl, setBaseUrl] = useState("https://api.openai.com/v1");
  const [key, setKey] = useState("");
  const [hasKey, setHasKey] = useState(false);
  const [keyChecked, setKeyChecked] = useState(false);
  const [removeKey, setRemoveKey] = useState(false);
  const [models, setModels] = useState<HomaiModel[]>([]);
  const [query, setQuery] = useState("");
  const [modelError, setModelError] = useState("");
  const [modelsLoading, setModelsLoading] = useState(false);
  const [modelRevision, setModelRevision] = useState(0);
  const [clis, setClis] = useState<HomaiCliDiagnostic[]>([]);
  const clisRef = useRef<HomaiCliDiagnostic[]>([]);
  const [checkingClis, setCheckingClis] = useState(true);
  const [cliError, setCliError] = useState("");
  const [probeRevision, setProbeRevision] = useState(0);
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(true);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const apiEnabled = config?.enabledProviders.includes("openAiCompatible") ?? false;
  const connectionDirty = baseUrl !== config?.baseUrl || !!key || removeKey;
  const isDefaultOpenAiWithoutKey = /^https:\/\/api\.openai\.com(\/|$)/i.test(config?.baseUrl ?? "") && !hasKey;
  useEffect(() => {
    let active = true;
    void getHomaiApiConfig().then(value => {
      if (active) { setConfig(value); setBaseUrl(value.baseUrl); }
    }).catch(err => { if (active) setError(String(err)); }).finally(() => { if (active) setLoading(false); });
    void hasHomaiApiKey().then(value => { if (active) setHasKey(value); }).catch(() => {}).finally(() => { if (active) setKeyChecked(true); });
    return () => { active = false; };
  }, []);
  useEffect(() => {
    let active = true;
    setCheckingClis(true); setCliError("");
    void discoverHomaiClis(probeRevision > 0).then(value => { if (active) {
        for (const next of value) {
          const previous = clisRef.current.find(item => item.executable === next.executable);
          const provider = homaiProviders.find(item => item.executable === next.executable);
          if (previous && provider && (previous.version !== next.version || previous.status !== next.status)) invalidateHomaiModels(provider.id);
        }
        clisRef.current = value;
        setClis(value);
      } })
      .catch(err => { if (active) setCliError(String(err)); })
      .finally(() => { if (active) setCheckingClis(false); });
    return () => { active = false; };
  }, [probeRevision]);
  useEffect(() => {
    if (!config?.baseUrl || !apiEnabled || !keyChecked) { setModelsLoading(false); return; }
    if (isDefaultOpenAiWithoutKey && modelRevision === 0) {
      setModels([]);
      setModelError("");
      setModelsLoading(false);
      return;
    }
    let active = true; setModelsLoading(true); setModelError(""); setModels([]);
    void cachedHomaiModels("openAiCompatible", true, modelRevision > 0).then(value => { if (active) setModels(value); })
      .catch(err => { if (active) setModelError(String(err)); })
      .finally(() => { if (active) setModelsLoading(false); });
    return () => { active = false; };
  }, [config?.baseUrl, apiEnabled, keyChecked, isDefaultOpenAiWithoutKey, modelRevision]);
  async function persist(next: HomaiApiConfig, apiKey?: string) {
    await saveHomaiApiConfig(next, apiKey);
    const saved = await getHomaiApiConfig();
    setConfig(saved);
    return saved;
  }
  async function saveConnection() {
    if (!config || busy) return;
    setBusy(true); setMessage(""); setError("");
    try {
      const changedServer = baseUrl !== config.baseUrl;
      const saved = await persist({ ...config, baseUrl, ...(changedServer ? { models: [], model: "" } : {}) }, removeKey ? "" : key || undefined);
      setBaseUrl(saved.baseUrl); setKey(""); setRemoveKey(false);
      setHasKey(await hasHomaiApiKey().catch(() => false));
      invalidateHomaiModels("openAiCompatible");
      setModelRevision(value => value + 1);
      setMessage(changedServer ? "Connection saved. Select models for this server below." : "Connection saved");
    } catch (err) { setError(String(err)); } finally { setBusy(false); }
  }
  async function toggleProvider(provider: HomaiProvider, enabled: boolean) {
    if (!config || busy) return;
    setBusy(true); setMessage(""); setError("");
    try {
      await persist({ ...config, enabledProviders: enabled ? [...config.enabledProviders, provider] : config.enabledProviders.filter(id => id !== provider) });
      setMessage("Provider settings saved");
    } catch (err) { setError(String(err)); } finally { setBusy(false); }
  }
  async function selectModels(next: string[]) {
    if (!config || busy || connectionDirty) return;
    setBusy(true); setMessage(""); setError("");
    try { await persist({ ...config, models: next, model: next[0] ?? "" }); setMessage("Chat models saved"); }
    catch (err) { setError(String(err)); } finally { setBusy(false); }
  }
  function moveModel(index: number, delta: number) {
    if (!config) return;
    const next = [...config.models];
    [next[index], next[index + delta]] = [next[index + delta], next[index]];
    void selectModels(next);
  }
  const selected = config?.models ?? [];
  const controlsDisabled = busy || loading || !config;
  const modelsDisabled = controlsDisabled || connectionDirty;
  const filtered = models.filter(item => `${item.name} ${item.id}`.toLowerCase().includes(query.toLowerCase()));
  return <div className="space-y-4">
    <Card><CardHeader><div className="flex items-center justify-between gap-4"><CardTitle className="flex items-center gap-2 text-base"><Server className="h-4 w-4 text-[var(--color-brand-green)]" />OpenAI-compatible API</CardTitle><Switch aria-label="Enable OpenAI-compatible API" checked={apiEnabled} disabled={controlsDisabled} onCheckedChange={enabled => void toggleProvider("openAiCompatible", enabled)} /></div><CardDescription>Connect a server, then select and arrange the models shown in chat.</CardDescription></CardHeader><CardContent className="space-y-6">
      <form className="space-y-4" onSubmit={event => { event.preventDefault(); void saveConnection(); }}>
        <label className="block space-y-2 text-sm"><span>OpenAI-compatible base URL</span><Input type="url" dir="ltr" value={baseUrl} disabled={controlsDisabled} onChange={event => { setBaseUrl(event.target.value); setKey(""); setRemoveKey(false); }} required /></label>
        <div className="space-y-2"><div className="flex items-center justify-between"><label htmlFor="homai-api-key" className="text-sm">API key</label>{hasKey && baseUrl === config?.baseUrl && <Button type="button" variant="ghost" size="sm" disabled={controlsDisabled} onClick={() => { setRemoveKey(!removeKey); setKey(""); }}>{removeKey ? "Keep saved key" : "Remove saved key"}</Button>}</div><Input id="homai-api-key" type="password" dir="ltr" autoComplete="new-password" value={key} placeholder={hasKey && baseUrl === config?.baseUrl && !removeKey ? "Saved key · leave blank to keep" : "Optional for local servers"} disabled={controlsDisabled} onChange={event => { setKey(event.target.value); setRemoveKey(false); }} /><p className="text-xs text-muted-foreground">{removeKey ? "The saved key will be removed when you save." : "Stored in your system keychain for this server only."}</p></div>
        <Button type="submit" size="sm" disabled={controlsDisabled}>{busy ? "Saving…" : "Save connection"}</Button>
      </form>
      <div className="space-y-3 border-t border-border pt-5"><div><h3 className="text-sm font-medium">Chat models</h3><p className="mt-1 text-xs text-muted-foreground">Only selected models appear in chat. Move a model up or down to sort; the first is the default. Changes save automatically.</p></div>
        {selected.length > 0 ? <ol aria-label="Selected API models in order" className="divide-y divide-border rounded-lg border border-border">{selected.map((id, index) => <li key={id} className="flex items-center gap-2 px-3 py-2"><div className="min-w-0 flex-1"><p className="truncate text-sm" title={id}>{models.find(item => item.id === id)?.name ?? id}</p>{index === 0 && <span className="text-[10px] text-muted-foreground">Default</span>}</div><Button type="button" size="icon" variant="ghost" aria-label={`Move ${id} up`} disabled={modelsDisabled || index === 0} onClick={() => moveModel(index, -1)}><ArrowUp className="h-3.5 w-3.5" /></Button><Button type="button" size="icon" variant="ghost" aria-label={`Move ${id} down`} disabled={modelsDisabled || index === selected.length - 1} onClick={() => moveModel(index, 1)}><ArrowDown className="h-3.5 w-3.5" /></Button><Button type="button" size="icon" variant="ghost" aria-label={`Remove ${id} from chat`} disabled={modelsDisabled} onClick={() => void selectModels(selected.filter(value => value !== id))}><X className="h-3.5 w-3.5" /></Button></li>)}</ol> : <p className="rounded-lg border border-dashed border-border p-3 text-xs text-muted-foreground">No chat models selected. Choose models below.</p>}
        <div className="flex items-center gap-2"><Input aria-label="Search available API models" placeholder="Search available models…" value={query} onChange={event => setQuery(event.target.value)} disabled={loading} /></div>
        {!apiEnabled && <p className="text-xs text-muted-foreground">Enable this provider to fetch its catalog. Saved model choices are kept.</p>}
        {apiEnabled && isDefaultOpenAiWithoutKey && modelRevision === 0 && <p className="text-xs text-muted-foreground">Save an API key above to fetch OpenAI models, or switch Base URL to a local server (e.g. Ollama or LM Studio).</p>}
        {connectionDirty && <p className="text-xs text-muted-foreground">Save the connection before changing its models.</p>}
        {modelsLoading && <p role="status" className="text-xs text-muted-foreground">Fetching available models…</p>}
        {modelError && <div role="alert" className="space-y-2 text-xs text-destructive"><p>{modelError}</p><Button type="button" size="sm" variant="outline" onClick={() => setModelRevision(value => value + 1)}>Try again</Button></div>}
        <div aria-label="Available API models" className="max-h-64 overflow-y-auto divide-y divide-border">{filtered.map(item => <label key={item.id} className="flex cursor-pointer items-center gap-3 py-2 text-sm"><input type="checkbox" aria-label={`Show ${item.id} in chat`} checked={selected.includes(item.id)} disabled={modelsDisabled} onChange={event => void selectModels(event.target.checked ? [...selected, item.id] : selected.filter(id => id !== item.id))} /><span className="min-w-0 truncate" title={item.id}>{item.name}</span></label>)}</div>
      </div>
    </CardContent></Card>
    <Card><CardHeader><CardTitle className="flex items-center gap-2 text-base"><TerminalSquare className="h-4 w-4 text-[var(--color-brand-green)]" />CLI Providers</CardTitle><CardDescription>Enable each installed CLI independently. Disabled providers are hidden from the chat model menu.</CardDescription></CardHeader><CardContent className="space-y-4">
      <Button type="button" variant="outline" size="sm" disabled={checkingClis} onClick={() => setProbeRevision(value => value + 1)}>{checkingClis ? "Checking installed CLIs…" : "Check CLIs again"}</Button>
      {cliError && <p role="alert" className="text-xs text-destructive">{cliError}</p>}
      <div className="divide-y divide-border">{homaiProviders.filter(provider => provider.executable).map(provider => {
        const cli = clis.find(item => item.executable === provider.executable);
        return <div key={provider.id} className="flex items-start justify-between gap-4 py-4 first:pt-0 last:pb-0"><div className="min-w-0"><p className="flex items-center gap-2 text-sm font-medium"><provider.icon className="h-4 w-4 shrink-0 text-muted-foreground" />{provider.name}<span className={`text-xs font-normal ${!checkingClis && cli?.status === "ready" ? "text-[var(--color-brand-green)]" : "text-muted-foreground"}`}>{checkingClis ? "checking…" : cli?.status ?? "not checked"}</span></p>{cli?.version && <p className="mt-1 break-words text-xs text-muted-foreground">{cli.version}</p>}{cli?.detail && <p className="mt-1 whitespace-pre-wrap break-words text-xs text-muted-foreground">{cli.detail}</p>}</div><Switch aria-label={`Enable ${provider.name}`} checked={config?.enabledProviders.includes(provider.id) ?? false} disabled={controlsDisabled} onCheckedChange={enabled => void toggleProvider(provider.id, enabled)} /></div>;
      })}</div>
    </CardContent></Card>
    {error && <p role="alert" className="text-xs text-destructive">{error}</p>}
    {message && <p role="status" className="text-xs text-muted-foreground">{message}</p>}
  </div>;
}
