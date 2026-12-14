import { useEffect, useRef } from "react";

export function useDismissibleDetails() {
  const ref = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    const details = ref.current;
    if (!details) return;
    let listening = false;
    const outside = (event: PointerEvent) => {
      if (details.open && !details.contains(event.target as Node)) {
        details.open = false;
      }
    };
    const keyboard = (event: KeyboardEvent) => {
      if (event.key === "Escape" && details.open && details.offsetParent !== null) {
        event.preventDefault();
        event.stopPropagation();
        const hadFocus = details.contains(document.activeElement);
        details.open = false;
        if (hadFocus) details.querySelector("summary")?.focus();
      }
    };
    const attach = () => {
      if (listening) return;
      listening = true;
      document.addEventListener("pointerdown", outside);
      document.addEventListener("keydown", keyboard);
    };
    const detach = () => {
      if (!listening) return;
      listening = false;
      document.removeEventListener("pointerdown", outside);
      document.removeEventListener("keydown", keyboard);
    };
    const sync = () => {
      if (details.open) attach();
      else detach();
    };
    sync();
    details.addEventListener("toggle", sync);
    return () => {
      details.removeEventListener("toggle", sync);
      detach();
    };
  }, []);
  return ref;
}
