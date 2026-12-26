import React, { useEffect, useRef, useState } from "react";
import { ChevronDown, Maximize2, Minimize2, X } from "lucide-react";
import { formatShortcut, formatShortcutLabel, type ShortcutBinding } from "@/lib/shortcuts";

interface FloatingBottomPanelProps {
  panelKind: "terminal" | "sftp";
  isOpen: boolean;
  storageKey: string;
  title: string;
  subtitle?: string;
  icon: React.ReactNode;
  shortcut?: ShortcutBinding;
  headerActions?: React.ReactNode;
  onHide: () => void;
  onClose: () => void;
  children: React.ReactNode;
}

const MIN_PANEL_HEIGHT = 200;
const DEFAULT_HEIGHT_RATIO = 0.42;
const MAX_HEIGHT_RATIO = 0.88;

function clampHeight(height: number, parentHeight: number): number {
  const maxHeight = parentHeight > 0 ? Math.max(MIN_PANEL_HEIGHT, Math.floor(parentHeight * MAX_HEIGHT_RATIO)) : 640;
  return Math.max(MIN_PANEL_HEIGHT, Math.min(maxHeight, Math.round(height)));
}

function readStoredHeight(storageKey: string): number | null {
  try {
    const raw = Number(localStorage.getItem(storageKey));
    return Number.isFinite(raw) && raw >= MIN_PANEL_HEIGHT ? Math.round(raw) : null;
  } catch {
    return null;
  }
}

export function FloatingBottomPanel({
  panelKind,
  isOpen,
  storageKey,
  title,
  subtitle,
  icon,
  shortcut,
  headerActions,
  onHide,
  onClose,
  children,
}: FloatingBottomPanelProps) {
  const panelRef = useRef<HTMLDivElement>(null);
  const [maximized, setMaximized] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [height, setHeight] = useState<number>(() => readStoredHeight(storageKey) ?? 320);
  const dragRef = useRef<{ startY: number; startHeight: number; parentHeight: number } | null>(null);

  useEffect(() => {
    if (!isOpen && panelRef.current?.contains(document.activeElement)) {
      (document.activeElement as HTMLElement | null)?.blur?.();
    }
  }, [isOpen]);

  useEffect(() => {
    const updateForParent = () => {
      const parent = panelRef.current?.parentElement;
      const parentHeight = parent?.clientHeight ?? window.innerHeight;
      if (parentHeight <= 0) return;
      setHeight((prev) => {
        const stored = readStoredHeight(storageKey);
        const base = stored ?? Math.round(parentHeight * DEFAULT_HEIGHT_RATIO);
        return clampHeight(prev >= MIN_PANEL_HEIGHT ? prev : base, parentHeight);
      });
    };

    const parent = panelRef.current?.parentElement;
    if (!parent) return;
    const stored = readStoredHeight(storageKey);
    const initial = stored ?? Math.round(parent.clientHeight * DEFAULT_HEIGHT_RATIO);
    setHeight(clampHeight(initial, parent.clientHeight));

    const ro = new ResizeObserver(updateForParent);
    ro.observe(parent);
    return () => ro.disconnect();
  }, [storageKey]);

  const onResizePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (maximized) return;
    event.preventDefault();
    event.stopPropagation();
    const parentHeight = panelRef.current?.parentElement?.clientHeight ?? window.innerHeight;
    dragRef.current = { startY: event.clientY, startHeight: height, parentHeight };
    setDragging(true);
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const onResizePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag) return;
    const delta = drag.startY - event.clientY;
    setHeight(clampHeight(drag.startHeight + delta, drag.parentHeight));
  };

  const onResizePointerUp = (event: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag) return;
    const delta = drag.startY - event.clientY;
    const finalHeight = clampHeight(drag.startHeight + delta, drag.parentHeight);
    dragRef.current = null;
    setDragging(false);
    setHeight(finalHeight);
    try {
      localStorage.setItem(storageKey, String(finalHeight));
    } catch {
      /* Storage write is best-effort. */
    }
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  };

  return (
    <div
      ref={panelRef}
      data-floating-panel={panelKind}
      aria-hidden={!isOpen}
      inert={!isOpen}
      style={maximized ? undefined : { height }}
      className={[
        "absolute z-30 flex flex-col overflow-hidden border border-border bg-background/95 shadow-[0_-12px_40px_rgba(0,0,0,0.5)] backdrop-blur-md",
        maximized ? "inset-2 rounded-xl" : "inset-x-3 bottom-3 rounded-xl",
        dragging ? "" : "transition-[transform,opacity] duration-200 ease-out",
        isOpen ? "translate-y-0 opacity-100" : "pointer-events-none translate-y-[calc(100%+1.5rem)] opacity-0",
      ].join(" ")}
    >
      {/* Top resize handle */}
      {!maximized && (
        <div
          role="separator"
          aria-orientation="horizontal"
          aria-label={`Resize floating ${panelKind} panel`}
          className="group flex h-2 shrink-0 cursor-ns-resize touch-none items-center justify-center bg-[var(--color-surface)]/80 hover:bg-primary/15"
          onPointerDown={onResizePointerDown}
          onPointerMove={onResizePointerMove}
          onPointerUp={onResizePointerUp}
          onPointerCancel={onResizePointerUp}
        >
          <span className="h-0.5 w-10 rounded-full bg-border transition-colors group-hover:bg-primary/60" />
        </div>
      )}

      {/* Compact header bar */}
      <div className="flex h-9 shrink-0 items-center justify-between gap-2 border-b border-border bg-[var(--color-surface)] px-3 select-none">
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <span className="shrink-0">{icon}</span>
          <span className="shrink-0 text-xs font-semibold text-foreground">{title}</span>
          {subtitle && (
            <span
              dir="ltr"
              title={subtitle}
              className="min-w-0 truncate rounded bg-[var(--color-surface-2)] px-1.5 py-0.5 font-mono text-[11px] text-muted-foreground"
            >
              {subtitle}
            </span>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {headerActions}
          {shortcut && (
            <span
              dir="ltr"
              aria-label={`Shortcut ${formatShortcutLabel(shortcut)}`}
              title={`Toggle panel (${formatShortcutLabel(shortcut)})`}
              className="mr-0.5 hidden items-center gap-1 sm:inline-flex"
            >
              {formatShortcut(shortcut).map((key, idx) => (
                <kbd
                  key={`${key}-${idx}`}
                  className="inline-flex h-5 min-w-5 items-center justify-center rounded border border-border bg-[var(--color-surface-2)] px-1.5 font-sans text-[11px] font-medium leading-none text-muted-foreground"
                >
                  {key === "`" ? (
                    <span className="translate-y-[2.5px] font-mono text-[13px] leading-none">`</span>
                  ) : (
                    key
                  )}
                </kbd>
              ))}
            </span>
          )}
          <button
            type="button"
            onClick={() => setMaximized((prev) => !prev)}
            title={maximized ? "Restore panel size" : "Maximize panel"}
            aria-label={maximized ? "Restore panel size" : "Maximize panel"}
            className="flex h-6 w-6 items-center justify-center rounded text-muted-foreground transition-colors hover:bg-[var(--color-surface-2)] hover:text-foreground"
          >
            {maximized ? <Minimize2 className="h-3.5 w-3.5" /> : <Maximize2 className="h-3.5 w-3.5" />}
          </button>
          <button
            type="button"
            onClick={onHide}
            title="Hide panel"
            aria-label="Hide panel"
            className="flex h-6 w-6 items-center justify-center rounded text-muted-foreground transition-colors hover:bg-[var(--color-surface-2)] hover:text-foreground"
          >
            <ChevronDown className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={onClose}
            title="Close panel"
            aria-label="Close panel"
            className="flex h-6 w-6 items-center justify-center rounded text-muted-foreground transition-colors hover:bg-red-500/15 hover:text-red-400"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Panel body */}
      <div className="relative flex min-h-0 flex-1 flex-col overflow-hidden">
        {children}
      </div>
    </div>
  );
}
