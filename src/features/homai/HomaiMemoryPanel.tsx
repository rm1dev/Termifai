import { toast } from "sonner";
import { listHosts } from "@/lib/api/hosts";
import { getHomaiChat, type HomaiChat as SavedChat, type HomaiSavedMessage } from "@/lib/api/homai";
import { HomaiHistoryPanel, hostLabel } from "./HomaiHistoryPanel";
import { useHomaiHistory } from "./use-homai-history";
import { HomaiChatTabs } from "./HomaiChatTabs";
import { useEffect, useRef, useState } from "react";
import { HomaiChat } from "./HomaiChat";
import { useHomaiTypography } from "./use-homai-typography";

interface ChatTab {
  id: string;
  key: string;
  title: string;
  persisted: boolean;
  initialChat?: SavedChat;
  seedMessages?: HomaiSavedMessage[];
  sourceHostId?: string;
}

function freshTab(sourceHostId?: string, seedMessages?: HomaiSavedMessage[], title = "New chat"): ChatTab {
  const id = crypto.randomUUID();
  return { id, key: id, title, persisted: false, seedMessages, sourceHostId };
}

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
    const clampOnResize = () => setWidth((current) => clampPanelWidth(current));
    window.addEventListener(PANEL_WIDTH_EVENT, sync);
    window.addEventListener("resize", clampOnResize);
    return () => {
      window.removeEventListener(PANEL_WIDTH_EVENT, sync);
      window.removeEventListener("resize", clampOnResize);
    };
  }, []);

  const [chats, setChats] = useState<ChatTab[]>(() => [freshTab(hostId)]);
  const [activeChat, setActiveChat] = useState(chats[0].id);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [hostNames, setHostNames] = useState(new Map<string, string>());
  const opening = useRef(0);
  const typography = useHomaiTypography();
  const displayLabel = label || hostId || "Local terminal";

  function select(id: string) {
    opening.current++;
    setHistoryOpen(false);
    setActiveChat(id);
  }

  const { status: historyStatus, loaded: historyLoaded } = useHomaiHistory(() => {
    opening.current++;
    setHistoryOpen(false);
    setChats((items) => {
      const kept = items.filter((item) => !item.persisted && !item.seedMessages && item.sourceHostId === hostId);
      const next = kept.length ? kept : [freshTab(hostId)];
      setActiveChat((current) => (next.some((item) => item.id === current) ? current : next[next.length - 1].id));
      return next;
    });
  });

  useEffect(() => {
    if (!historyOpen || !historyStatus.unlocked) return;
    let live = true;
    void listHosts()
      .then(({ hosts }) => {
        if (live) setHostNames(new Map(hosts.map((host) => [host.id, host.name])));
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [historyOpen, historyStatus.unlocked]);

  function newChat(messages?: HomaiSavedMessage[], title?: string) {
    const next = freshTab(hostId, messages, title);
    setChats((items) => [...items, next]);
    select(next.id);
  }

  async function openSaved(id: string) {
    if (chats.some((chat) => chat.id === id)) return select(id);
    const token = ++opening.current;
    try {
      const chat = await getHomaiChat(id);
      if (token !== opening.current) return;
      if (!chat) return toast.error("This chat is no longer available.");
      const next: ChatTab = {
        id,
        key: id,
        title: chat.title,
        persisted: true,
        initialChat: chat,
        sourceHostId: chat.hostId ?? undefined,
      };
      setChats((items) => (items.some((item) => item.id === id) ? items : [...items, next]));
      select(id);
    } catch (error) {
      if (token === opening.current) toast.error(String(error));
    }
  }

  function closeChat(id: string) {
    const remaining = chats.filter((chat) => chat.id !== id);
    if (!remaining.length) {
      const next = freshTab(hostId);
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
          onPointerDown={(event) => {
            drag.current = { x: event.clientX, width: clampedWidth };
            setDragging(true);
            event.currentTarget.setPointerCapture(event.pointerId);
          }}
          onPointerMove={(event) => {
            if (drag.current) setWidth(clampPanelWidth(drag.current.width + drag.current.x - event.clientX));
          }}
          onPointerUp={(event) => {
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
          onKeyDown={(event) => {
            if (["ArrowLeft", "ArrowRight"].includes(event.key)) {
              event.preventDefault();
              setWidth(writeStoredPanelWidth(width + (event.key === "ArrowLeft" ? 24 : -24)));
            }
          }}
        />
        <HomaiChatTabs
          chats={chats}
          active={activeChat}
          onSelect={select}
          historyOpen={historyOpen}
          onToggleHistory={() => {
            opening.current++;
            setHistoryOpen(!historyOpen);
          }}
          onClose={closeChat}
          onNew={() => newChat()}
          onOpenSettings={onOpenSettings}
          onClosePanel={onClosePanel}
        />
        {historyOpen && (
          <HomaiHistoryPanel hostId={hostId} hosts={hostNames} status={historyStatus} loaded={historyLoaded} onSelect={openSaved} />
        )}
        {chats.map((chat) => (
          <div
            key={chat.key}
            id={`chat-panel-${chat.id}`}
            role="tabpanel"
            aria-labelledby={`chat-tab-${chat.id}`}
            hidden={historyOpen || chat.id !== activeChat}
            className={
              !historyOpen && chat.id === activeChat ? "min-h-0 min-w-0 flex-1 overflow-hidden" : "hidden"
            }
          >
            <HomaiChat
              chatId={chat.id}
              title={chat.title}
              persisted={chat.persisted}
              initialChat={chat.initialChat}
              seedMessages={chat.seedMessages}
              readOnly={(chat.sourceHostId ?? null) !== (hostId ?? null)}
              sourceHostLabel={hostLabel(hostNames, chat.sourceHostId)}
              historyStatus={historyStatus}
              historyLoaded={historyLoaded}
              onContinueInNewChat={newChat}
              onPersisted={(saved) => {
                setChats((items) =>
                  items.map((item) =>
                    item.key === chat.key
                      ? {
                          ...item,
                          id: saved.id,
                          title: saved.title,
                          persisted: true,
                          initialChat: undefined,
                          seedMessages: undefined,
                        }
                      : item,
                  ),
                );
                setActiveChat((current) => (current === chat.id ? saved.id : current));
              }}
              active={isVisible && !historyOpen && chat.id === activeChat}
              sessionId={sessionId}
              selection={chat.id === activeChat ? selection : undefined}
              onClearSelection={onClearSelection}
              hostId={hostId}
              label={displayLabel}
              onTitle={(title) =>
                setChats((items) => items.map((item) => (item.key === chat.key ? { ...item, title } : item)))
              }
            />
          </div>
        ))}
      </aside>
    </div>
  );
}
