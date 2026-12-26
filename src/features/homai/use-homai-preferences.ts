import { useEffect, useState } from "react";
import { homaiSkills } from "./skills";
import type { HomaiPermissionMode, HomaiProvider } from "@/lib/api/homai";

const storageKey = "homai-view-preferences-v1";
const providers: HomaiProvider[] = ["codex", "claude", "kiroCli", "openCode", "openAiCompatible"];
const modes: HomaiPermissionMode[] = ["chatOnly", "supervised"];
const skillIds: string[] = homaiSkills.map(skill => skill.id);
type Preferences = { provider: HomaiProvider; model: string; mode: HomaiPermissionMode; disabledSkills: string[]; shareLiveTerminal: boolean; strictPrivacy: boolean };
const defaults: Preferences = { provider: "openAiCompatible", model: "", mode: "supervised", disabledSkills: [], shareLiveTerminal: true, strictPrivacy: false };

export function readHomaiPreferences(storage?: Pick<Storage, "getItem">): Preferences {
  try {
    const value = JSON.parse((storage ?? localStorage).getItem(storageKey) ?? "null");
    const validProvider = providers.includes(value?.provider);
    return {
      provider: validProvider ? value.provider : defaults.provider,
      model: validProvider && typeof value?.model === "string" && value.model.length <= 256 && !value.model.startsWith("-") && !/[\u0000-\u001f\u007f-\u009f]/u.test(value.model) ? value.model : defaults.model,
      mode: modes.includes(value?.mode) ? value.mode : defaults.mode,
      disabledSkills: Array.isArray(value?.disabledSkills) ? skillIds.filter(id => value.disabledSkills.includes(id)) : [],
      shareLiveTerminal: typeof value?.shareLiveTerminal === "boolean" ? value.shareLiveTerminal : defaults.shareLiveTerminal,
      strictPrivacy: typeof value?.strictPrivacy === "boolean" ? value.strictPrivacy : defaults.strictPrivacy,
    };
  } catch { return defaults; }
}

export function saveHomaiPreferences(patch: Partial<Preferences>, storage?: Pick<Storage, "getItem" | "setItem">) {
  const target = storage ?? localStorage;
  target.setItem(storageKey, JSON.stringify({ ...readHomaiPreferences(target), ...patch }));
}

/** Saved defaults seed new chats; another chat's provider/model/mode stays unchanged.
 * Never persist terminal bindings, input revisions, messages or secrets. */
export function useHomaiPreferences() {
  const [preferences, setPreferences] = useState(() => readHomaiPreferences());
  useEffect(() => {
    const refresh = () => {
      const next = readHomaiPreferences();
      setPreferences(current => ({
        ...current,
        disabledSkills: next.disabledSkills,
        shareLiveTerminal: next.shareLiveTerminal,
        strictPrivacy: next.strictPrivacy,
      }));
    };
    const storage = (event: StorageEvent) => { if (event.key === storageKey) refresh(); };
    window.addEventListener("storage", storage); window.addEventListener("homai:preferences", refresh);
    return () => { window.removeEventListener("storage", storage); window.removeEventListener("homai:preferences", refresh); };
  }, []);
  function update(patch: Partial<Preferences>) {
    setPreferences(current => ({ ...current, ...patch }));
    try {
      saveHomaiPreferences(patch);
      window.dispatchEvent(new Event("homai:preferences"));
    } catch { /* Preferences still work for this mounted chat when storage is unavailable. */ }
  }
  return {
    ...preferences,
    setProvider: (provider: HomaiProvider) => update({ provider, model: provider === preferences.provider ? preferences.model : "" }),
    setModel: (model: string) => update({ provider: preferences.provider, model }),
    setMode: (mode: HomaiPermissionMode) => update({ mode }),
    setDisabledSkills: (disabledSkills: string[]) => update({ disabledSkills }),
    setShareLiveTerminal: (shareLiveTerminal: boolean) => update({ shareLiveTerminal }),
    setStrictPrivacy: (strictPrivacy: boolean) => update({ strictPrivacy }),
  };
}
