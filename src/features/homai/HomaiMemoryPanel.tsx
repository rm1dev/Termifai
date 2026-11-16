import { HomaiChatTabs } from "./HomaiChatTabs";
import { useLayoutEffect, useRef, useState } from "react";
import { HomaiChat } from "./HomaiChat";
import { useHomaiTypography } from "./use-homai-typography";

export function HomaiMemoryPanel({ isVisible, hostId, sessionId, selection, onClearSelection }: { isVisible: boolean; hostId?: string; sessionId?: string; selection?: string; onClearSelection: () => void }) {
  const [width, setWidth] = useState(420);
  const drag = useRef<{ x: number; width: number } | null>(null);
  const panelRef = useRef<HTMLElement>(null);
  const motionRef = useRef<Animation | null>(null);
  const [present, setPresent] = useState(isVisible);
  useLayoutEffect(() => {
    const panel = panelRef.current;
    if (!panel) return;
    if (isVisible) setPresent(true);
    // Preserve the current visual position when a toggle interrupts an animation.
    const from = getComputedStyle(panel).transform;
    motionRef.current?.cancel();
    const motion = panel.animate([
      { transform: from },
      { transform: isVisible ? "translateX(0)" : "translateX(100%)" },
    ], {
      duration: window.matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 150,
      easing: "ease-out",
      fill: "forwards",
    });
    motionRef.current = motion;
    void motion.finished.then(() => {
      if (motionRef.current === motion && !isVisible) setPresent(false);
    }, () => { /* A newer toggle cancelled this animation. */ });
  }, [isVisible]);
  useLayoutEffect(() => () => { motionRef.current?.cancel(); }, []);
  const clampWidth = (value: number) => Math.max(300, Math.min(window.innerWidth * 0.75, value));
  const [chats, setChats] = useState(() => [{ id: crypto.randomUUID(), title: "New chat" }]);
  const [activeChat, setActiveChat] = useState<string>(chats[0].id);
  const typography = useHomaiTypography();
  function newChat() { const id = crypto.randomUUID(); setChats(items => [...items, { id, title: "New chat" }]); setActiveChat(id); }
  function closeChat(id: string) {
    const remaining = chats.filter(chat => chat.id !== id);
    if (!remaining.length) { const next = { id: crypto.randomUUID(), title: "New chat" }; setChats([next]); setActiveChat(next.id); }
    else { setChats(remaining); if (activeChat === id) setActiveChat(remaining[remaining.length - 1].id); }
  }
  return <div aria-hidden={!isVisible} inert={!isVisible} style={{ width: isVisible || present ? width : 0 }} className="homai-panel flex min-h-0 max-w-[75vw] shrink-0 justify-end overflow-hidden"><aside ref={panelRef} aria-label="DevOps assistant" style={{ width, ...typography, transform: "translateX(100%)", willChange: isVisible || present ? "transform" : undefined }} className="homai-chat relative flex max-w-[75vw] shrink-0 flex-col border-l border-border bg-background text-foreground">
    <div role="separator" aria-label="Resize assistant panel" aria-orientation="vertical" aria-valuenow={Math.round(width)} aria-valuemin={300} aria-valuemax={Math.round(window.innerWidth * 0.75)} tabIndex={0} className="absolute inset-y-0 left-0 z-10 w-2 cursor-col-resize touch-none hover:bg-primary/20 focus-visible:bg-primary/20"
      onPointerDown={event => { drag.current = { x: event.clientX, width }; event.currentTarget.setPointerCapture(event.pointerId); }}
      onPointerMove={event => { if (drag.current) setWidth(clampWidth(drag.current.width + drag.current.x - event.clientX)); }}
      onPointerUp={event => { drag.current = null; event.currentTarget.releasePointerCapture(event.pointerId); }} onPointerCancel={() => { drag.current = null; }}
      onKeyDown={event => { if (["ArrowLeft", "ArrowRight"].includes(event.key)) { event.preventDefault(); setWidth(value => clampWidth(value + (event.key === "ArrowLeft" ? 24 : -24))); } }} />
    <HomaiChatTabs chats={chats} active={activeChat} onSelect={setActiveChat} onClose={closeChat} onNew={newChat} />
    {chats.map(chat => <div key={chat.id} id={`chat-panel-${chat.id}`} role="tabpanel" aria-labelledby={`chat-tab-${chat.id}`} hidden={chat.id !== activeChat} className={chat.id === activeChat ? "min-h-0 flex-1 p-3" : "hidden"}><HomaiChat active={isVisible && chat.id === activeChat} sessionId={sessionId} selection={chat.id === activeChat ? selection : undefined} onClearSelection={onClearSelection} hostId={hostId} label={hostId ?? "Local terminal"} onTitle={title => setChats(items => items.map(item => item.id === chat.id ? { ...item, title } : item))} /></div>)}
  </aside></div>;
}
