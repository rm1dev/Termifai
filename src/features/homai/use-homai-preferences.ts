import { useEffect, useState } from "react";
import { homaiSkills } from "./skills";
import type { HomaiPermissionMode, HomaiProvider } from "@/lib/api/homai";

const storageKey = "homai-view-preferences-v1";
const providers: HomaiProvider[] = ["codex", "claude", "kiroCli", "openCode", "antigravity", "openAiCompatible"];
const modes: HomaiPermissionMode[] = ["chatOnly", "supervised"];
const skillIds: string[] = homaiSkills.map(skill => skill.id);
type Preferences = { provider: HomaiProvider; model: string; reasoningEffort: string; mode: HomaiPermissionMode; disabledSkills: string[]; shareLiveTerminal: boolean; strictPrivacy: boolean };
const defaults: Preferences = { provider: "openAiCompatible", model: "", reasoningEffort: "", mode: "supervised", disabledSkills: [], shareLiveTerminal: true, strictPrivacy: false };

export function readHomaiPreferences(storage?: Pick<Storage, "getItem">): Preferences {
  try {
    const value = JSON.parse((storage ?? localStorage).getItem(storageKey) ?? "null");
    const validProvider = providers.includes(value?.provider);
    const model = validProvider && typeof value?.model === "string" && value.model.length <= 256 && !value.model.startsWith("-") && !/[\u0000-\u001f\u007f-\u009f]/u.test(value.model) ? value.model : defaults.model;
    return {
      provider: validProvider ? value.provider : defaults.provider,
      model,
      reasoningEffort: model && value.provider !== "antigravity" && typeof value.reasoningEffort === "string" &&
        /^[a-zA-Z0-9][a-zA-Z0-9_-]{0,31}$/.test(value.reasoningEffort) && value.reasoningEffort !== "default"
        ? value.reasoningEffort : "",
      mode: modes.includes(value?.mode) ? value.mode : defaults.mode,
      disabledSkills: Array.isArray(value?.disabledSkills) ? skillIds.filter(id => value.disabledSkills.includes(id)) : [],
      shareLiveTerminal: typeof value?.shareLiveTerminal === "boolean" ? value.shareLiveTerminal : defaults.shareLiveTerminal,
      strictPrivacy: typeof value?.strictPrivacy === "boolean" ? value.strictPrivacy : defaults.strictPrivacy,
    };
  } catch { return defaults; }
}

export function saveHomaiPreferences(patch: Partial<Preferences>, storage?: Pick<Storage, "getItem" | "setItem">) {
  const target = storage ?? localStorage;
  const previous = readHomaiPreferences(target);
  const changed = (patch.provider !== undefined && patch.provider !== previous.provider) ||
    (patch.model !== undefined && patch.model !== previous.model);
  target.setItem(storageKey, JSON.stringify({ ...previous, ...(changed && { reasoningEffort: "" }), ...patch }));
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
    setProvider: (provider: HomaiProvider) => { if (provider !== preferences.provider) update({ provider, model: "", reasoningEffort: "" }); },
    setModel: (model: string, reasoningEffort = "") => update({ provider: preferences.provider, model, reasoningEffort }),
    setMode: (mode: HomaiPermissionMode) => update({ mode }),
    setDisabledSkills: (disabledSkills: string[]) => update({ disabledSkills }),
    setShareLiveTerminal: (shareLiveTerminal: boolean) => update({ shareLiveTerminal }),
    setStrictPrivacy: (strictPrivacy: boolean) => update({ strictPrivacy }),
  };
}
