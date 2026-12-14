import { Folder, LayoutDashboard, LayoutGrid, Server, TerminalSquare } from "lucide-react";
import { HomaiIcon } from "@/features/homai/HomaiIcon";
import type { AppTab } from "./types";

/** Renders the tab type icon and visually distinguishes tabs with an open Homai chat panel. */
export function TabIcon({ tab, homaiOpen = false }: { tab: AppTab; homaiOpen?: boolean }) {
  const baseIcon =
    tab.kind === "terminal" && tab.hostId ? (
      <Server className="h-3.5 w-3.5 shrink-0 text-[var(--color-brand-orange)]" />
    ) : tab.kind === "terminal" ? (
      <TerminalSquare className="h-3.5 w-3.5 shrink-0 text-[var(--color-brand-green)]" />
    ) : tab.kind === "sftp" ? (
      <Folder className="h-3.5 w-3.5 shrink-0 text-[var(--color-brand-cyan)]" />
    ) : tab.kind === "dashboard" ? (
      <LayoutDashboard className="h-3.5 w-3.5 shrink-0 text-[var(--color-brand-cyan)]" />
    ) : (
      <LayoutGrid className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
    );

  if (!homaiOpen) {
    return baseIcon;
  }

  return (
    <span
      data-homai-open="true"
      title="Homai chat open"
      aria-label="Homai chat open"
      className="inline-flex shrink-0 items-center gap-1 rounded-md bg-[var(--color-brand-yellow)]/15 px-1.5 py-0.5 ring-1 ring-inset ring-[var(--color-brand-yellow)]/35"
    >
      {baseIcon}
      <HomaiIcon className="h-3 w-3 shrink-0 text-[var(--color-brand-yellow)]" />
    </span>
  );
}
