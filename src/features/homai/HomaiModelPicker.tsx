import { cachedHomaiModels } from "./cached-models";
import { useEffect, useMemo, useRef, useState } from "react";
import { Check, ChevronDown, RefreshCw, Search, Settings } from "lucide-react";
import { type HomaiApiConfig, type HomaiModel, type HomaiProvider } from "@/lib/api/homai";
import { openSettingsWindow } from "@/lib/api/terminal";
import { useDismissibleDetails } from "./use-dismissible-details";

import { homaiProviders, chatModel } from "./providers";
import { antigravityModels, effortLabel, type PickerModel } from "./reasoning";

interface PickerProps {
  provider: HomaiProvider;
  onProvider: (value: HomaiProvider) => void;
  model: string;
  reasoningEffort: string;
  onModel: (value: string, effort?: string) => void;
  disabled: boolean;
  config: HomaiApiConfig | null;
}

export function HomaiModelPicker({ provider, onProvider, model, reasoningEffort, onModel, disabled, config }: PickerProps) {
  const [open, setOpen] = useState(false);
  const popover = useDismissibleDetails();
  const [models, setModels] = useState<HomaiModel[]>([]);
  const [query, setQuery] = useState("");
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [revision, setRevision] = useState(0);
  const lastRevisionRef = useRef(0);
  const selectedProvider = homaiProviders.find(item => item.id === provider)!;
  const Icon = selectedProvider.icon;
  const enabled = config?.enabledProviders.includes(provider) ?? false;
  useEffect(() => {
    if (!enabled) { setModels([]); setLoading(false); setError(""); return; }
    const refresh = revision > lastRevisionRef.current;
    lastRevisionRef.current = revision;
    let current = true; setLoading(true); setError(""); setModels([]);
    void cachedHomaiModels(provider, false, refresh).then(value => { if (current) setModels(value); }).catch(err => { if (current) setError(String(err)); }).finally(() => { if (current) setLoading(false); });
    return () => { current = false; };
  }, [provider, revision, config, enabled]);
  const effectiveModel = chatModel(config, provider, model);
  const items: PickerModel[] = useMemo(() => provider === "antigravity"
    ? antigravityModels(models, effectiveModel) : models, [models, provider, effectiveModel]);
  const selected = items.find(item => item.id === effectiveModel);
  const effort = selected?.selectedVariant ?? (effectiveModel === model ? reasoningEffort : "");
  const label = !enabled ? `${selectedProvider.short} · disabled` : selected?.name || effectiveModel ||
    (provider === "openAiCompatible" ? "Choose API models in Settings" : `${selectedProvider.short} default`);
  const filtered = items.filter(item => `${item.name} ${item.id}`.toLowerCase().includes(query.toLowerCase()));

  function chooseModel(item?: PickerModel) {
    if (item?.id !== effectiveModel) onModel(item && !(provider === "openAiCompatible" && item.isDefault) ? item.id : "");
    const canChooseEffort = item && (item.reasoningEfforts?.length || provider === "openCode" || provider === "openAiCompatible");
    if (!canChooseEffort && popover.current) popover.current.open = false;
  }

  return <details ref={popover} onToggle={event => setOpen(event.currentTarget.open)} className="relative min-w-0">
    <summary aria-label={`Choose model: ${label}${effort ? ", reasoning " + effortLabel(effort) : ""}`} className="flex max-w-48 cursor-pointer list-none items-center gap-1.5 rounded-lg border border-border/60 bg-background/50 px-2 py-1 text-xs transition-colors hover:bg-accent">
      <Icon className="h-3.5 w-3.5 shrink-0" />
      <span className="truncate">{label}</span>
      {effort && <span className="shrink-0 text-[11px] text-muted-foreground">{effortLabel(effort)}</span>}
      <ChevronDown className="h-3 w-3 shrink-0" />
    </summary>
    <div className="absolute bottom-full right-0 z-40 mb-3 flex w-[min(336px,calc(100vw-24px))] max-w-[calc(100vw-24px)] overflow-hidden rounded-xl border border-border bg-popover text-popover-foreground shadow-xl">
      <nav aria-label="Model providers" className="flex w-12 shrink-0 flex-col items-center gap-2 border-r border-border bg-muted/20 py-3">
        {homaiProviders.filter(item => config?.enabledProviders.includes(item.id)).map(item => <button type="button" key={item.id} title={item.name} aria-label={item.name} aria-pressed={provider === item.id} disabled={disabled} onClick={() => { onProvider(item.id); setQuery(""); }} className={`relative rounded-lg p-2 transition-colors disabled:opacity-40 ${provider === item.id ? "bg-primary/15 text-primary" : "text-muted-foreground hover:bg-accent"}`}><item.icon className="h-5 w-5" /></button>)}
        <button type="button" title="AI Settings" aria-label="Open AI settings" onClick={() => { if (popover.current) popover.current.open = false; void openSettingsWindow("ai"); }} className="mt-auto rounded-lg p-2 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"><Settings className="h-4 w-4" /></button>
      </nav>
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2 border-b border-border px-3 py-3"><Search className="h-4 w-4 shrink-0 text-muted-foreground" /><input aria-label="Search models" placeholder="Search models…" value={query} onChange={event => setQuery(event.target.value)} className="min-w-0 flex-1 bg-transparent text-sm outline-none" /><button type="button" title="Refresh models" aria-label="Refresh models" disabled={loading || !enabled} onClick={() => setRevision(value => value + 1)} className="rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground disabled:opacity-40"><RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} /></button></div>
        <div className="px-3 pb-1 pt-2 text-[11px] text-muted-foreground">{selectedProvider.name}</div>
        <div role="listbox" aria-label={`${selectedProvider.short} models`} className="max-h-[min(16rem,calc(100vh-17rem))] min-h-24 overflow-y-auto p-1.5">
          {enabled && provider !== "openAiCompatible" && !query && <button type="button" role="option" aria-selected={!model} disabled={disabled} onClick={() => chooseModel()} className="flex w-full items-center gap-2 rounded-lg px-2 py-2.5 text-left hover:bg-accent"><span className="min-w-0 flex-1"><span className="block text-xs">CLI default</span><span className="block truncate text-[11px] text-muted-foreground">Use your CLI's current default</span></span>{!model && <Check className="h-4 w-4 shrink-0 text-primary" />}</button>}
          {filtered.map(item => <button type="button" role="option" aria-selected={effectiveModel === item.id} key={item.id} disabled={disabled} onClick={() => chooseModel(item)} title={item.description || item.id} className={`flex w-full items-center gap-2 rounded-lg px-2 py-2.5 text-left hover:bg-accent ${effectiveModel === item.id ? "bg-accent/60" : ""}`}><span className="min-w-0 flex-1"><span className="block truncate text-sm">{item.name}{provider === "openAiCompatible" && item.isDefault && <span className="ml-2 text-[10px] text-muted-foreground">Default</span>}</span>{item.description && <span className="mt-0.5 block truncate text-[11px] text-muted-foreground">{item.description}</span>}</span>{effectiveModel === item.id && <Check className="h-4 w-4 shrink-0 text-primary" />}</button>)}
          {!enabled && <p className="p-3 text-xs text-muted-foreground">This provider is disabled in Settings → AI. Choose an enabled provider.</p>}
          {loading && <p role="status" className="p-3 text-xs text-muted-foreground">Fetching available models…</p>}
          {error && <div role="alert" className="space-y-2 p-3 text-xs"><p className="text-destructive">{error}</p><button type="button" onClick={() => setRevision(value => value + 1)} className="underline">Try again</button></div>}
          {enabled && !loading && !error && !filtered.length && <p className="p-3 text-xs text-muted-foreground">{provider === "openAiCompatible" && !config?.models.length ? "Select and arrange API models in Settings → AI." : "No matching models."}</p>}
        </div>
        {open && enabled && selected && <ReasoningPicker
          key={`${provider}:${selected.id}:${revision}`}
          provider={provider}
          item={selected}
          effort={effort}
          disabled={disabled}
          onSelect={level => {
            const variant = selected.variants?.get(level);
            const useApiDefault = !level && provider === "openAiCompatible" && selected.isDefault;
            onModel(useApiDefault ? "" : variant ?? selected.id, variant ? "" : level);
            if (popover.current) popover.current.open = false;
          }}
        />}
      </div>
    </div>
  </details>;
}

function ReasoningPicker({ provider, item, effort, disabled, onSelect }: {
  provider: HomaiProvider;
  item: PickerModel;
  effort: string;
  disabled: boolean;
  onSelect: (level: string) => void;
}) {
  // OpenCode only returns effort options for the active ACP model. An API
  // catalog can be remote, so query either one only while the menu is open.
  const probe = provider === "openAiCompatible" || (provider === "openCode" && !item.isDefault);
  const [levels, setLevels] = useState<string[] | null>(probe ? null : item.reasoningEfforts ?? []);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    if (!probe) return;
    let active = true;
    void cachedHomaiModels(provider, provider === "openAiCompatible", false, provider === "openCode" ? item.id : undefined)
      .then(catalog => {
        if (active) setLevels(catalog.find(model => model.id === item.id)?.reasoningEfforts ?? []);
      })
      .catch(() => { if (active) { setFailed(true); setLevels([]); } });
    return () => { active = false; };
  }, [provider, item.id, probe]);
  if (!levels) return <p role="status" className="border-t border-border p-3 text-xs text-muted-foreground">Checking reasoning levels…</p>;
  if (!levels.length && !effort && !failed) return null;
  const choices = item.variants ? levels : ["", ...levels];
  return <fieldset className="border-t border-border px-3 py-2.5" disabled={disabled}>
    <legend className="sr-only">Reasoning</legend>
    <div className="mb-2 flex items-center justify-between gap-2 text-xs">
      <span className="font-medium">Reasoning</span>
      {item.defaultReasoningEffort && <span className="text-[11px] text-muted-foreground">Model default · {effortLabel(item.defaultReasoningEffort)}</span>}
    </div>
    {failed && <p role="alert" className="mb-2 text-xs text-muted-foreground">Couldn’t load reasoning levels. Refresh models to retry.</p>}
    {!failed && effort && !levels.includes(effort) && <p role="alert" className="mb-2 text-xs text-destructive">Choose a new level. The saved level is unavailable.</p>}
    <div className="flex flex-wrap gap-1">
      {choices.map(level => <button key={level} type="button" aria-pressed={effort === level}
        onClick={() => onSelect(level)}
        className={`rounded-md px-2 py-1 text-xs transition-colors disabled:opacity-50 ${effort === level ? "bg-primary/15 font-medium text-primary" : "bg-muted/50 text-muted-foreground hover:bg-accent hover:text-foreground"}`}>
        {effortLabel(level)}
      </button>)}
    </div>
  </fieldset>;
}
