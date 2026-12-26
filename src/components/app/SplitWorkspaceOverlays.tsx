import type React from "react";
import {
  ArrowUpRightFromSquare,
  Columns2,
  GripVertical,
  LayoutGrid,
  Maximize2,
  Minimize2,
  Rows2,
  X,
} from "lucide-react";
import { TabIcon } from "./TabIcon";
import type { AppTab } from "./types";
import type { DividerRect, DropZone, PaneRect } from "./split-layout";

export interface SplitDragPreview {
  sourceTabId: string;
  targetTabId: string;
  targetWorkspaceId: string;
  zone: DropZone;
  targetRect: PaneRect;
  canFit: boolean;
  requiredWidth: number;
  requiredHeight: number;
}

const ZONE_LABELS: Record<DropZone, string> = {
  left: "Split Left",
  right: "Split Right",
  top: "Split Top",
  bottom: "Split Bottom",
};

interface SplitPaneHeaderProps {
  tab: AppTab;
  focused: boolean;
  homaiOpen: boolean;
  zoomed: boolean;
  onFocus: () => void;
  onSplitRight: () => void;
  onSplitDown: () => void;
  onDetach: () => void;
  onToggleZoom: () => void;
  onClose: () => void;
  onStartDrag: (event: React.PointerEvent<HTMLDivElement>) => void;
}

export function SplitPaneHeader({
  tab,
  focused,
  homaiOpen,
  zoomed,
  onFocus,
  onSplitRight,
  onSplitDown,
  onDetach,
  onToggleZoom,
  onClose,
  onStartDrag,
}: SplitPaneHeaderProps) {
  return (
    <div
      data-pane-header-for={tab.id}
      onPointerDown={(e) => {
        onFocus();
        if (e.button !== 0) return;
        if ((e.target as HTMLElement).closest("button")) return;
        onStartDrag(e);
      }}
      onDoubleClick={(e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        onToggleZoom();
      }}
      className={[
        "group/pane flex h-7 shrink-0 cursor-grab select-none items-center gap-1.5 border-b px-2 text-[11px] transition-colors active:cursor-grabbing",
        focused
          ? "border-primary/40 bg-[var(--color-tab-active)] text-foreground"
          : "border-border bg-[var(--color-surface)] text-muted-foreground hover:text-foreground",
      ].join(" ")}
    >
      <GripVertical className="h-3 w-3 shrink-0 opacity-40 transition-opacity group-hover/pane:opacity-80" />
      <TabIcon tab={tab} homaiOpen={homaiOpen} />
      <span className="min-w-0 flex-1 truncate font-medium">{tab.title}</span>
      {tab.connectionLabel && (
        <span className="hidden truncate font-mono text-[10px] text-muted-foreground/70 @[420px]:inline">
          {tab.connectionLabel}
        </span>
      )}
      <div
        className={[
          "ml-1 flex shrink-0 items-center gap-0.5 transition-opacity",
          focused ? "opacity-100" : "opacity-50 group-hover/pane:opacity-100",
        ].join(" ")}
      >
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onSplitRight();
          }}
          title="Split right"
          aria-label={`Split ${tab.title} right`}
          className="flex h-5 w-5 items-center justify-center rounded text-muted-foreground hover:bg-[var(--color-surface-2)] hover:text-foreground"
        >
          <Columns2 className="h-3 w-3" />
        </button>
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onSplitDown();
          }}
          title="Split down"
          aria-label={`Split ${tab.title} down`}
          className="flex h-5 w-5 items-center justify-center rounded text-muted-foreground hover:bg-[var(--color-surface-2)] hover:text-foreground"
        >
          <Rows2 className="h-3 w-3" />
        </button>
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onDetach();
          }}
          title="Move to separate tab"
          aria-label={`Move ${tab.title} to separate tab`}
          className="flex h-5 w-5 items-center justify-center rounded text-muted-foreground hover:bg-[var(--color-surface-2)] hover:text-foreground"
        >
          <ArrowUpRightFromSquare className="h-3 w-3" />
        </button>
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onToggleZoom();
          }}
          title={zoomed ? "Restore grid" : "Maximize pane"}
          aria-label={zoomed ? "Restore grid" : `Maximize ${tab.title}`}
          className="flex h-5 w-5 items-center justify-center rounded text-muted-foreground hover:bg-[var(--color-surface-2)] hover:text-foreground"
        >
          {zoomed ? <Minimize2 className="h-3 w-3" /> : <Maximize2 className="h-3 w-3" />}
        </button>
        {tab.closable && (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onClose();
            }}
            title="Close pane"
            aria-label={`Close ${tab.title} pane`}
            className="flex h-5 w-5 items-center justify-center rounded text-muted-foreground hover:bg-[var(--color-brand-red)]/20 hover:text-[var(--color-brand-red)]"
          >
            <X className="h-3 w-3" />
          </button>
        )}
      </div>
    </div>
  );
}

interface SplitDividerProps {
  divider: DividerRect;
  active: boolean;
  onPointerDown: (event: React.PointerEvent<HTMLDivElement>, divider: DividerRect) => void;
}

export function SplitDivider({ divider, active, onPointerDown }: SplitDividerProps) {
  const isHorizontal = divider.direction === "horizontal";
  return (
    <div
      role="separator"
      aria-orientation={isHorizontal ? "vertical" : "horizontal"}
      onPointerDown={(e) => onPointerDown(e, divider)}
      style={{
        left: divider.x,
        top: divider.y,
        width: divider.width,
        height: divider.height,
      }}
      className={[
        "group/divider absolute z-20 flex items-center justify-center bg-border/80 transition-colors",
        isHorizontal ? "cursor-col-resize" : "cursor-row-resize",
        active ? "bg-primary" : "hover:bg-primary/70",
      ].join(" ")}
    >
      {/* Expanded invisible hit target so thin dividers are easy to grab */}
      <div
        className={
          isHorizontal
            ? "absolute inset-y-0 -left-1.5 -right-1.5"
            : "absolute inset-x-0 -top-1.5 -bottom-1.5"
        }
      />
    </div>
  );
}

export function SplitDropOverlay({ preview }: { preview: SplitDragPreview }) {
  const { targetRect, zone, canFit, requiredWidth, requiredHeight } = preview;
  const halfW = Math.round(targetRect.width / 2);
  const halfH = Math.round(targetRect.height / 2);

  let x = targetRect.x;
  let y = targetRect.y;
  let width = targetRect.width;
  let height = targetRect.height;

  if (zone === "left") {
    width = halfW;
  } else if (zone === "right") {
    x = targetRect.x + halfW;
    width = targetRect.width - halfW;
  } else if (zone === "top") {
    height = halfH;
  } else {
    y = targetRect.y + halfH;
    height = targetRect.height - halfH;
  }

  return (
    <div
      style={{ left: x, top: y, width, height }}
      className={[
        "pointer-events-none absolute z-40 flex items-center justify-center rounded-md border-2 border-dashed p-3 transition-[left,top,width,height] duration-100",
        canFit
          ? "border-primary bg-primary/15 text-foreground"
          : "border-[var(--color-brand-red)] bg-[var(--color-brand-red)]/15 text-[var(--color-brand-red)]",
      ].join(" ")}
    >
      <div className="flex flex-col items-center gap-1 rounded-md border border-border bg-popover/95 px-3 py-1.5 text-center shadow-lg">
        <span className="text-xs font-semibold">
          {canFit ? ZONE_LABELS[zone] : "Not enough space"}
        </span>
        {!canFit && (
          <span className="text-[10px] text-muted-foreground">
            Min size {requiredWidth}×{requiredHeight}px
          </span>
        )}
      </div>
    </div>
  );
}

export function TabDragGhost({
  ghostRef,
  tab,
  title,
  x,
  y,
  hint,
  canFit = true,
  isGrid = false,
}: {
  ghostRef?: React.Ref<HTMLDivElement>;
  tab?: AppTab;
  title: string;
  x: number;
  y: number;
  hint?: string;
  canFit?: boolean;
  isGrid?: boolean;
}) {
  return (
    <div
      ref={ghostRef}
      style={{ left: 0, top: 0, transform: `translate3d(${x + 14}px, ${y + 14}px, 0)` }}
      className={[
        "pointer-events-none fixed z-[100] flex max-w-[260px] items-center gap-2 rounded-lg border bg-popover/95 px-3 py-2 text-xs font-medium text-foreground shadow-2xl backdrop-blur will-change-transform",
        canFit ? "border-primary/60" : "border-[var(--color-brand-red)]/70",
      ].join(" ")}
    >
      {isGrid ? (
        <LayoutGrid className="h-3.5 w-3.5 shrink-0 text-primary" />
      ) : tab ? (
        <TabIcon tab={tab} />
      ) : null}
      <span className="truncate">{title}</span>
      {hint && (
        <span
          className={[
            "ml-1 shrink-0 rounded px-1.5 py-0.5 text-[10px] font-semibold",
            canFit
              ? "bg-primary/20 text-primary"
              : "bg-[var(--color-brand-red)]/20 text-[var(--color-brand-red)]",
          ].join(" ")}
        >
          {hint}
        </span>
      )}
    </div>
  );
}
