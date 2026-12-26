import { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  getHomaiHistoryStatus,
  onHomaiChatsChanged,
  type HomaiChatsChanged,
  type HomaiHistoryStatus,
} from "@/lib/api/homai";
import { subscribe } from "@/lib/api/transport";

export function useHistoryEvents(change: (event: HomaiChatsChanged) => void, lock?: () => void) {
  const handlers = useRef({ change, lock });
  useLayoutEffect(() => {
    handlers.current = { change, lock };
  });
  useEffect(() => {
    let live = true;
    const stops = [
      onHomaiChatsChanged((event) => {
        if (live) handlers.current.change(event);
      }),
    ];
    if (handlers.current.lock)
      stops.push(
        subscribe("vault-locked", () => {
          if (live) handlers.current.lock?.();
        }),
      );
    for (const stop of stops) void stop.catch(console.error);
    return () => {
      live = false;
      for (const stop of stops) void stop.then((unlisten) => unlisten()).catch(console.error);
    };
  }, []);
}

export function useHomaiHistory(onLock?: () => void) {
  const [status, setStatus] = useState<HomaiHistoryStatus>({
    unlocked: false,
    enabled: false,
    vaultReady: false,
  });
  const [loaded, setLoaded] = useState(false);
  const revision = useRef(0);
  const unlocked = useRef(false);
  const cleanup = useRef(onLock);
  useLayoutEffect(() => {
    cleanup.current = onLock;
  });

  function lock() {
    revision.current++;
    unlocked.current = false;
    setStatus((old) => ({ ...old, unlocked: false }));
    cleanup.current?.();
  }
  async function refresh() {
    const token = ++revision.current;
    try {
      const next = await getHomaiHistoryStatus();
      if (token !== revision.current) return;
      if (unlocked.current && !next.unlocked) lock();
      unlocked.current = next.unlocked;
      setStatus(next);
      setLoaded(true);
    } catch {
      if (token === revision.current) {
        if (unlocked.current) lock();
        setLoaded(false);
      }
    }
  }
  useHistoryEvents(refresh, () => {
    lock();
    void refresh();
  });
  useEffect(() => {
    void refresh();
    window.addEventListener("focus", refresh);
    return () => {
      revision.current++;
      window.removeEventListener("focus", refresh);
    };
  }, []);
  return { status, loaded, refresh };
}
