export type HomaiPanelState = "open" | "closed";

export type HomaiTabPanels = Record<string, HomaiPanelState>;

/** Returns whether a tab supports opening and displaying the Homai assistant. */
export function canTabUseHomai(tab: { kind: string } | undefined): boolean {
  return Boolean(tab && tab.kind !== "vaults");
}

/** Returns whether Homai has ever been opened (and remains mounted) for `tabId`. */
export function isHomaiTabMounted(panels: HomaiTabPanels, tabId: string): boolean {
  return Object.prototype.hasOwnProperty.call(panels, tabId);
}

/** Returns whether the Homai chat panel is currently open for `tabId`. */
export function isHomaiTabOpen(panels: HomaiTabPanels, tabId: string): boolean {
  return isHomaiTabMounted(panels, tabId) && panels[tabId] === "open";
}

/** Marks `tabId` as mounted and open, preserving reference identity if already open. */
export function openHomaiTab(panels: HomaiTabPanels, tabId: string): HomaiTabPanels {
  if (isHomaiTabOpen(panels, tabId)) return panels;
  return { ...panels, [tabId]: "open" };
}

/** Marks an open `tabId` panel as closed while keeping it mounted. */
export function closeHomaiTab(panels: HomaiTabPanels, tabId: string): HomaiTabPanels {
  if (!isHomaiTabOpen(panels, tabId)) return panels;
  return { ...panels, [tabId]: "closed" };
}

/** Toggles the open/closed state of Homai for `tabId`. */
export function toggleHomaiTab(panels: HomaiTabPanels, tabId: string): HomaiTabPanels {
  return isHomaiTabOpen(panels, tabId)
    ? closeHomaiTab(panels, tabId)
    : openHomaiTab(panels, tabId);
}

/** Removes `tabId` from mounted Homai panels when its tab is closed. */
export function removeHomaiTab(panels: HomaiTabPanels, tabId: string): HomaiTabPanels {
  if (!isHomaiTabMounted(panels, tabId)) return panels;
  const next = { ...panels };
  delete next[tabId];
  return next;
}
