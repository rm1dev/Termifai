import { publish } from "./api/transport";

const isMac = typeof navigator !== "undefined" && navigator.platform.toLowerCase().startsWith("mac");

export type ShortcutActionId =
  | "new-terminal"
  | "duplicate-tab"
  | "split-horizontal"
  | "split-vertical"
  | "close-tab"
  | "next-tab"
  | "previous-tab"
  | "open-settings"
  | "open-snippets"
  | "lock-vault"
  | "terminal-copy"
  | "terminal-paste"
  | "clear-terminal"
  | "find-in-terminal"
  | "find-next"
  | "find-previous"
  | "open-terminal-here"
  | "open-sftp-here";

export interface ShortcutBinding {
  key: string;
  code?: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

export interface ShortcutDefinition {
  id: ShortcutActionId;
  label: string;
  description: string;
  defaultBinding: ShortcutBinding;
}

export type ShortcutMap = Record<ShortcutActionId, ShortcutBinding>;

export const shortcutsChangedEvent = "termifai:shortcuts-changed";
export const shortcutsStorageKey = "termifai:shortcuts";

export const shortcutDefinitions: ShortcutDefinition[] = [
  {
    id: "new-terminal",
    label: "New terminal",
    description: "Open a new local terminal tab",
    defaultBinding: cmdOrCtrl("t", { code: "KeyT" }),
  },
  {
    id: "duplicate-tab",
    label: "Duplicate tab",
    description: "Open a duplicate of the current tab",
    defaultBinding: cmdOrCtrl("d", { shiftKey: true, code: "KeyD" }),
  },
  {
    id: "split-horizontal",
    label: "Split right",
    description: "Split the active pane horizontally (side by side)",
    defaultBinding: cmdOrCtrl("\\", { shiftKey: true, code: "Backslash" }),
  },
  {
    id: "split-vertical",
    label: "Split down",
    description: "Split the active pane vertically (stacked)",
    defaultBinding: cmdOrCtrl("-", { shiftKey: true, code: "Minus" }),
  },
  {
    id: "close-tab",
    label: "Close tab",
    description: "Close the current tab when possible",
    defaultBinding: cmdOrCtrl("w", { code: "KeyW" }),
  },
  {
    id: "next-tab",
    label: "Next tab",
    description: "Switch to the tab on the right",
    defaultBinding: cmdOrCtrl("]", { shiftKey: true, code: "BracketRight" }),
  },
  {
    id: "previous-tab",
    label: "Previous tab",
    description: "Switch to the tab on the left",
    defaultBinding: cmdOrCtrl("[", { shiftKey: true, code: "BracketLeft" }),
  },
  {
    id: "open-settings",
    label: "Open settings",
    description: "Open or focus the Settings window",
    defaultBinding: cmdOrCtrl(",", { code: "Comma" }),
  },
  {
    id: "open-snippets",
    label: "Snippets",
    description: "Open snippets list in the terminal",
    defaultBinding: cmdOrCtrl("s", { shiftKey: true, code: "KeyS" }),
  },
  {
    id: "lock-vault",
    label: "Lock vault",
    description: "Lock the password vault immediately",
    defaultBinding: cmdOrCtrl("l", { shiftKey: true, code: "KeyL" }),
  },
  {
    id: "terminal-copy",
    label: "Terminal copy",
    description: "Copy selected text in the terminal",
    defaultBinding: binding("c", { ctrlKey: true, shiftKey: true, code: "KeyC" }),
  },
  {
    id: "terminal-paste",
    label: "Terminal paste",
    description: "Paste into the terminal",
    defaultBinding: binding("v", { ctrlKey: true, shiftKey: true, code: "KeyV" }),
  },
  {
    id: "clear-terminal",
    label: "Clear terminal",
    description: "Clear the terminal screen and scrollback buffer",
    defaultBinding: cmdOrCtrl("k", { code: "KeyK" }),
  },
  {
    id: "find-in-terminal",
    label: "Find in terminal",
    description: "Open the find bar for the active terminal",
    defaultBinding: cmdOrCtrl("f", { code: "KeyF" }),
  },
  {
    id: "find-next",
    label: "Find next",
    description: "Jump to the next find match in the terminal",
    defaultBinding: cmdOrCtrl("g", { code: "KeyG" }),
  },
  {
    id: "find-previous",
    label: "Find previous",
    description: "Jump to the previous find match in the terminal",
    defaultBinding: cmdOrCtrl("g", { shiftKey: true, code: "KeyG" }),
  },
  {
    id: "open-terminal-here",
    label: "Open terminal here",
    description: "Toggle the floating terminal in the current SFTP folder",
    defaultBinding: cmdOrCtrl("t", { shiftKey: true, code: "KeyT" }),
  },
  {
    id: "open-sftp-here",
    label: "Open SFTP here",
    description: "Toggle the floating SFTP browser in the host terminal's current folder",
    defaultBinding: cmdOrCtrl("e", { shiftKey: true, code: "KeyE" }),
  },
];

export const defaultShortcuts = shortcutDefinitions.reduce((acc, definition) => {
  acc[definition.id] = definition.defaultBinding;
  return acc;
}, {} as ShortcutMap);

function binding(
  key: string,
  modifiers: Partial<Omit<ShortcutBinding, "key">> = {}
): ShortcutBinding {
  return {
    key,
    code: modifiers.code,
    metaKey: modifiers.metaKey ?? false,
    ctrlKey: modifiers.ctrlKey ?? false,
    altKey: modifiers.altKey ?? false,
    shiftKey: modifiers.shiftKey ?? false,
  };
}

function cmdOrCtrl(
  key: string,
  modifiers: Partial<Omit<ShortcutBinding, "key" | "metaKey" | "ctrlKey">> = {}
): ShortcutBinding {
  return binding(key, {
    ...modifiers,
    metaKey: isMac,
    ctrlKey: !isMac,
  });
}

export function eventToShortcutBinding(event: KeyboardEvent): ShortcutBinding | null {
  const key = keyFromEvent(event);

  if (!key) return null;

  return {
    key,
    code: event.code,
    metaKey: event.metaKey,
    ctrlKey: event.ctrlKey,
    altKey: event.altKey,
    shiftKey: event.shiftKey,
  };
}

export function formatShortcut(binding: ShortcutBinding) {
  const keys = [];

  if (binding.metaKey) keys.push(isMac ? "⌘" : "Ctrl");
  if (binding.ctrlKey) keys.push("Ctrl");
  if (binding.altKey) keys.push(isMac ? "⌥" : "Alt");
  if (binding.shiftKey) keys.push(isMac ? "⇧" : "Shift");
  keys.push(formatKey(binding.key));

  return keys;
}

export function formatShortcutLabel(binding: ShortcutBinding): string {
  return formatShortcut(binding).join(isMac ? "" : "+");
}

export function isShortcutMatch(event: KeyboardEvent, binding: ShortcutBinding) {
  const eventKey = keyFromEvent(event);
  const bindingKey = normalizeKey(binding.key);

  return (
    eventKey === bindingKey &&
    (!binding.code || event.code === binding.code) &&
    event.metaKey === binding.metaKey &&
    event.ctrlKey === binding.ctrlKey &&
    event.altKey === binding.altKey &&
    event.shiftKey === binding.shiftKey
  );
}

export function loadShortcuts(): ShortcutMap {
  try {
    const stored = localStorage.getItem(shortcutsStorageKey);
    if (!stored) return defaultShortcuts;

    const parsed = JSON.parse(stored) as Partial<ShortcutMap>;

    return shortcutDefinitions.reduce((acc, definition) => {
      const candidate = parsed[definition.id];
      // On non-Mac, discard stored bindings that use metaKey (old macOS defaults)
      if (!isMac && isShortcutBinding(candidate) && candidate.metaKey) {
        acc[definition.id] = definition.defaultBinding;
      } else {
        acc[definition.id] = isShortcutBinding(candidate)
          ? candidate
          : definition.defaultBinding;
      }
      return acc;
    }, {} as ShortcutMap);
  } catch {
    return defaultShortcuts;
  }
}

export function getShortcutsUpdatedAt(): string | undefined {
  return localStorage.getItem(`${shortcutsStorageKey}:updatedAt`) ?? undefined;
}

export function saveShortcuts(shortcuts: ShortcutMap) {
  localStorage.setItem(shortcutsStorageKey, JSON.stringify(shortcuts));
  localStorage.setItem(`${shortcutsStorageKey}:updatedAt`, new Date().toISOString());
  window.dispatchEvent(
    new CustomEvent<ShortcutMap>(shortcutsChangedEvent, {
      detail: shortcuts,
    })
  );

  void publish(shortcutsChangedEvent, shortcuts).catch(() => {
    /* Non-Tauri environments fall back to localStorage + storage events. */
  });

  void import("@/lib/sync-settings-cache").then((m) => m.pushSyncSettingsCache());
}

export function resetShortcut(shortcuts: ShortcutMap, actionId: ShortcutActionId) {
  const definition = shortcutDefinitions.find((item) => item.id === actionId);
  if (!definition) return shortcuts;

  return {
    ...shortcuts,
    [actionId]: definition.defaultBinding,
  };
}

function isShortcutBinding(value: unknown): value is ShortcutBinding {
  if (!value || typeof value !== "object") return false;
  const candidate = value as Partial<ShortcutBinding>;

  return (
    typeof candidate.key === "string" &&
    typeof candidate.metaKey === "boolean" &&
    typeof candidate.ctrlKey === "boolean" &&
    typeof candidate.altKey === "boolean" &&
    typeof candidate.shiftKey === "boolean"
  );
}

function normalizeKey(key: string) {
  if (!key || key === "Meta" || key === "Control" || key === "Alt" || key === "Shift") {
    return "";
  }

  return key.length === 1 ? key.toLowerCase() : key;
}

function keyFromEvent(event: KeyboardEvent) {
  if (event.code.startsWith("Key") && event.code.length === 4) {
    return event.code.slice(3).toLowerCase();
  }

  if (event.code.startsWith("Digit") && event.code.length === 6) {
    return event.code.slice(5);
  }

  return normalizeKey(event.key);
}

function formatKey(key: string) {
  if (key === " ") return "Space";
  if (key === "ArrowLeft") return "←";
  if (key === "ArrowRight") return "→";
  if (key === "ArrowUp") return "↑";
  if (key === "ArrowDown") return "↓";
  if (key === "Escape") return "Esc";
  if (key === "Backspace") return "⌫";
  if (key === "Delete") return "⌦";
  if (key === "Enter") return "↵";

  return key.length === 1 ? key.toUpperCase() : key;
}
