import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { ChevronLeft, ChevronRight, History, PanelRightClose, Plus, Settings, X } from "lucide-react";

type Chat = { id: string; title: string };
export function HomaiChatTabs({
  chats,
  active,
  onSelect,
  onClose,
  onNew,
  historyOpen = false, onToggleHistory,
  onOpenSettings,
  onClosePanel,
}: {
  chats: Chat[];
  active: string;
  onSelect: (id: string) => void;
  onClose: (id: string) => void;
  onNew: () => void;
  historyOpen?: boolean; onToggleHistory?: () => void;
  onOpenSettings?: () => void;
  onClosePanel?: () => void;
}) {
  const viewport = useRef<HTMLDivElement>(null);
  const track = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState({ overflow: false, left: false, right: false });
  const measure = useCallback(() => {
    const node = viewport.current;
    if (!node) return;
    const end = node.scrollWidth - node.clientWidth;
    const next = { overflow: end > 1, left: node.scrollLeft > 1, right: node.scrollLeft < end - 1 };
    setEdges(old => old.overflow === next.overflow && old.left === next.left && old.right === next.right ? old : next);
  }, []);
  useEffect(() => {
    const observer = new ResizeObserver(measure);
    if (viewport.current) observer.observe(viewport.current);
    if (track.current) observer.observe(track.current);
    measure();
    return () => observer.disconnect();
  }, [measure]);
  useLayoutEffect(() => {
    measure();
    const node = viewport.current;
    const tab = document.getElementById(`chat-tab-${active}`)?.parentElement;
    if (!node || !tab) return;
    const bounds = node.getBoundingClientRect(), item = tab.getBoundingClientRect();
    if (item.left < bounds.left) node.scrollBy({ left: item.left - bounds.left, behavior: "smooth" });
    else if (item.right > bounds.right) node.scrollBy({ left: item.right - bounds.right, behavior: "smooth" });
  }, [active, chats, edges.overflow, measure]);
  function scroll(direction: number) { const node = viewport.current; if (node) node.scrollBy({ left: direction * Math.max(120, node.clientWidth * .7), behavior: "smooth" }); }
  const control = "shrink-0 self-center rounded-md p-1.5 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-30";
  return <div className="flex min-w-0 shrink-0 items-center border-b border-border bg-surface/40">
    {edges.overflow && <button type="button" aria-label="Scroll chats left" disabled={!edges.left} onClick={() => scroll(-1)} className={control}><ChevronLeft className="h-4 w-4" /></button>}
    <div ref={viewport} onScroll={measure} className="homai-tabs-viewport min-w-0 flex-1 overflow-x-auto" onWheel={event => { if (!edges.overflow) return; event.preventDefault(); event.currentTarget.scrollLeft += Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY; }}>
      <div ref={track} role="tablist" aria-label="Conversations" className="flex w-max min-w-full" onKeyDown={event => {
        const index = chats.findIndex(chat => chat.id === active);
        const next = event.key === "ArrowRight" ? (index + 1) % chats.length : event.key === "ArrowLeft" ? (index + chats.length - 1) % chats.length : event.key === "Home" ? 0 : event.key === "End" ? chats.length - 1 : -1;
        if (next >= 0) { event.preventDefault(); onSelect(chats[next].id); document.getElementById(`chat-tab-${chats[next].id}`)?.focus({ preventScroll: true }); }
      }}>
        {chats.map(chat => <div key={chat.id} onMouseDown={event => { if (event.button === 1) event.preventDefault(); }} onAuxClick={event => { if (event.button === 1) { event.preventDefault(); event.stopPropagation(); onClose(chat.id); } }} className={`group flex min-w-24 max-w-44 shrink-0 items-center border-r border-t-2 border-border transition-colors ${active === chat.id ? "border-t-primary bg-background text-foreground" : "border-t-transparent text-muted-foreground hover:bg-accent/40 hover:text-foreground"}`}>
          <button role="tab" id={`chat-tab-${chat.id}`} aria-controls={`chat-panel-${chat.id}`} aria-selected={active === chat.id} tabIndex={active === chat.id ? 0 : -1} title={chat.title} onClick={() => onSelect(chat.id)} className="min-w-0 flex-1 truncate px-3 py-2 text-left text-xs">{chat.title}</button>
          <button type="button" aria-label={`Close ${chat.title}`} onClick={() => onClose(chat.id)} className={`mr-1 rounded p-1 text-muted-foreground transition-opacity hover:bg-accent hover:text-foreground ${active === chat.id ? "opacity-80" : "opacity-0 group-hover:opacity-100 focus-visible:opacity-100"}`}><X className="h-3 w-3" /></button>
        </div>)}
      </div>
    </div>
    {edges.overflow && <button type="button" aria-label="Scroll chats right" disabled={!edges.right} onClick={() => scroll(1)} className={control}><ChevronRight className="h-4 w-4" /></button>}
    <div className="flex shrink-0 items-center border-l border-border/60 px-1 py-1">
      <button type="button" aria-label="New chat" title="New chat" onClick={onNew} className={control}><Plus className="h-4 w-4" /></button>
      {onToggleHistory && <button type="button" aria-label="Chat history" title="Chat history" aria-pressed={historyOpen} onClick={onToggleHistory} className={control + " aria-pressed:bg-primary/15 aria-pressed:text-primary"}><History className="h-4 w-4" /></button>}
      {onOpenSettings && <button type="button" aria-label="Open AI settings" title="AI Settings" onClick={onOpenSettings} className={control}><Settings className="h-3.5 w-3.5" /></button>}
      {onClosePanel && <button type="button" aria-label="Close assistant panel" title="Close Homai" onClick={onClosePanel} className={control}><PanelRightClose className="h-3.5 w-3.5" /></button>}
    </div>
  </div>;
}
