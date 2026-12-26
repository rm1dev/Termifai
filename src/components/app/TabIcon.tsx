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

  const showHomai = homaiOpen && tab.kind !== "vaults";
  if (!showHomai) {
    return baseIcon;
  }

  return (
    <span
      data-homai-open="true"
      title="Homai chat open"
      aria-label="Homai chat open"
      role="img"
      className="relative inline-flex size-3.5 shrink-0"
    >
      {baseIcon}
      <HomaiIcon className="absolute -right-1.5 -top-1 size-2.5 text-[var(--color-brand-yellow)]" />
    </span>
  );
}
