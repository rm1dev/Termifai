import { useEffect, useState, type CSSProperties } from "react";
import { getTerminalFontStack, loadTerminalAppearance, terminalAppearanceChangedEvent, terminalAppearanceStorageKey, type TerminalAppearance } from "@/lib/terminal-appearance";
import { subscribe } from "@/lib/api/transport";
export function useHomaiTypography(): CSSProperties {
  const [appearance, setAppearance] = useState(loadTerminalAppearance);
  useEffect(() => {
    const local = () => setAppearance(loadTerminalAppearance());
    const storage = (event: StorageEvent) => { if (event.key === terminalAppearanceStorageKey) local(); };
    window.addEventListener(terminalAppearanceChangedEvent, local);
    window.addEventListener("storage", storage);
    let disposed = false; let stop: (() => void) | undefined;
    void subscribe<TerminalAppearance>(terminalAppearanceChangedEvent, event => setAppearance(event.payload)).then(fn => { if (disposed) fn(); else stop = fn; }).catch(() => {});
    return () => { disposed = true; stop?.(); window.removeEventListener(terminalAppearanceChangedEvent, local); window.removeEventListener("storage", storage); };
  }, []);
  return { fontFamily: !appearance.textFontFamily || appearance.textFontFamily === "System" ? "var(--font-sans)" : `"${appearance.textFontFamily}", sans-serif`, fontSize: appearance.textFontSize ?? 14, "--homai-code-font": getTerminalFontStack(appearance.fontFamily), "--homai-code-size": `${appearance.fontSize}px` } as CSSProperties;
}
