import { HomaiChatTabs } from "./HomaiChatTabs";
import { useEffect, useRef, useState } from "react";
import { HomaiChat } from "./HomaiChat";
import { useHomaiTypography } from "./use-homai-typography";

const PANEL_WIDTH_STORAGE_KEY = "homai-panel-width";
const PANEL_WIDTH_EVENT = "homai:panel-width";

function maxPanelWidth() {
  const viewport = typeof window !== "undefined" ? window.innerWidth : 1280;
  return Math.max(320, Math.floor(viewport * 0.75));
}

function clampPanelWidth(value: number) {
  return Math.max(320, Math.min(maxPanelWidth(), Math.round(value)));
}

function readStoredPanelWidth() {
  try {
    const parsed = Number(localStorage.getItem(PANEL_WIDTH_STORAGE_KEY));
    return Number.isFinite(parsed) && parsed > 0 ? clampPanelWidth(parsed) : clampPanelWidth(420);
  } catch {
    return clampPanelWidth(420);
  }
}

function writeStoredPanelWidth(width: number) {
  const clamped = clampPanelWidth(width);
  try {
    localStorage.setItem(PANEL_WIDTH_STORAGE_KEY, String(clamped));
    window.dispatchEvent(new Event(PANEL_WIDTH_EVENT));
  } catch {
    /* Persistence is best-effort when storage is unavailable. */
  }
  return clamped;
}

export function HomaiMemoryPanel({
  isVisible,
  hostId,
  sessionId,
  label,
  selection,
  onClearSelection,
  onClosePanel,
  onOpenSettings,
}: {
  isVisible: boolean;
  hostId?: string;
  sessionId?: string;
  label?: string;
  selection?: string;
  onClearSelection: () => void;
  onClosePanel?: () => void;
  onOpenSettings?: () => void;
}) {
  const [width, setWidth] = useState(readStoredPanelWidth);
  const [dragging, setDragging] = useState(false);
  const drag = useRef<{ x: number; width: number } | null>(null);
  const clampedWidth = clampPanelWidth(width);

  useEffect(() => {
    const sync = () => setWidth(readStoredPanelWidth());
    const clampOnResize = () => setWidth(current => clampPanelWidth(current));
    window.addEventListener(PANEL_WIDTH_EVENT, sync);
    window.addEventListener("resize", clampOnResize);
    return () => {
      window.removeEventListener(PANEL_WIDTH_EVENT, sync);
      window.removeEventListener("resize", clampOnResize);
    };
  }, []);

  const [chats, setChats] = useState(() => [{ id: crypto.randomUUID(), title: "New chat" }]);
  const [activeChat, setActiveChat] = useState<string>(chats[0].id);
  const typography = useHomaiTypography();
  const displayLabel = label || hostId || "Local terminal";

  function newChat() {
    const id = crypto.randomUUID();
    setChats(items => [...items, { id, title: "New chat" }]);
    setActiveChat(id);
  }

  function closeChat(id: string) {
    const remaining = chats.filter(chat => chat.id !== id);
    if (!remaining.length) {
      const next = { id: crypto.randomUUID(), title: "New chat" };
      setChats([next]);
      setActiveChat(next.id);
    } else {
      setChats(remaining);
      if (activeChat === id) setActiveChat(remaining[remaining.length - 1].id);
    }
  }

  return (
    <div
      aria-hidden={!isVisible}
      inert={!isVisible}
      style={{ width: isVisible ? clampedWidth : 0 }}
      className={`homai-panel min-h-0 max-w-[75vw] shrink-0 justify-end ${isVisible ? "flex" : "hidden"} ${!isVisible || dragging ? "overflow-hidden" : "overflow-visible"}`}
    >
      <aside
        aria-label="DevOps assistant"
        style={{ width: clampedWidth, ...typography }}
        className="homai-chat relative flex min-h-0 max-w-[75vw] shrink-0 flex-col overflow-hidden border-l border-border bg-background text-foreground"
      >
        <div
          role="separator"
          aria-label="Resize assistant panel"
          aria-orientation="vertical"
          aria-valuenow={clampedWidth}
          aria-valuemin={320}
          aria-valuemax={maxPanelWidth()}
          tabIndex={0}
          className="absolute inset-y-0 left-0 z-10 w-2 cursor-col-resize touch-none hover:bg-primary/20 focus-visible:bg-primary/20"
          onPointerDown={event => {
            drag.current = { x: event.clientX, width: clampedWidth };
            setDragging(true);
            event.currentTarget.setPointerCapture(event.pointerId);
          }}
          onPointerMove={event => {
            if (drag.current) setWidth(clampPanelWidth(drag.current.width + drag.current.x - event.clientX));
          }}
          onPointerUp={event => {
            if (drag.current) {
              const next = writeStoredPanelWidth(drag.current.width + drag.current.x - event.clientX);
              setWidth(next);
            }
            drag.current = null;
            setDragging(false);
            if (event.currentTarget.hasPointerCapture(event.pointerId)) {
              event.currentTarget.releasePointerCapture(event.pointerId);
            }
          }}
          onPointerCancel={() => {
            drag.current = null;
            setDragging(false);
          }}
          onKeyDown={event => {
            if (["ArrowLeft", "ArrowRight"].includes(event.key)) {
              event.preventDefault();
              setWidth(value => writeStoredPanelWidth(value + (event.key === "ArrowLeft" ? 24 : -24)));
            }
          }}
        />
        <HomaiChatTabs
          chats={chats}
          active={activeChat}
          onSelect={setActiveChat}
          onClose={closeChat}
          onNew={newChat}
          onOpenSettings={onOpenSettings}
          onClosePanel={onClosePanel}
        />
        {chats.map(chat => (
          <div
            key={chat.id}
            id={`chat-panel-${chat.id}`}
            role="tabpanel"
            aria-labelledby={`chat-tab-${chat.id}`}
            hidden={chat.id !== activeChat}
            className={chat.id === activeChat ? "min-h-0 min-w-0 flex-1 overflow-hidden p-3" : "hidden"}
          >
            <HomaiChat
              active={isVisible && chat.id === activeChat}
              sessionId={sessionId}
              selection={chat.id === activeChat ? selection : undefined}
              onClearSelection={onClearSelection}
              hostId={hostId}
              label={displayLabel}
              onTitle={title => setChats(items => items.map(item => item.id === chat.id ? { ...item, title } : item))}
            />
          </div>
        ))}
      </aside>
    </div>
  );
}
