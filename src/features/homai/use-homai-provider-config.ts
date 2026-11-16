import { useEffect, useState } from "react";
import { getHomaiApiConfig, onHomaiProvidersChanged, type HomaiApiConfig } from "@/lib/api/homai";

export function useHomaiProviderConfig() {
  const [config, setConfig] = useState<HomaiApiConfig | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    let generation = 0;
    let stop: (() => void) | undefined;
    async function refresh() {
      const version = ++generation;
      setLoading(true);
      try {
        const next = await getHomaiApiConfig();
        if (active && version === generation) { setConfig(next); setError(""); }
      } catch (err) { if (active && version === generation) setError(String(err)); }
      finally { if (active && version === generation) setLoading(false); }
    }
    void onHomaiProvidersChanged(() => void refresh()).then(unlisten => {
      if (!active) { unlisten(); return; }
      stop = unlisten; void refresh();
    }).catch(() => { if (active) void refresh(); });
    return () => { active = false; stop?.(); };
  }, []);
  return { config, loading, error };
}
