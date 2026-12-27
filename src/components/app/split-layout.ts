import type { AppTab, TabKind } from "./types";

/**
 * Axis along which a split branch divides space between its two children.
 * - `"horizontal"`: left | right (side by side)
 * - `"vertical"`: top / bottom (stacked)
 */
export type SplitDirection = "horizontal" | "vertical";

/** Edge of a pane where a dragged tab or pane can be dropped to create a split. */
export type DropZone = "left" | "right" | "top" | "bottom";

export interface PaneMinSize {
  minWidth: number;
  minHeight: number;
}

/** Thickness in pixels reserved for each interactive split divider. */
export const SPLIT_DIVIDER_SIZE = 4;

/** Minimum allowed rendered width and height (in CSS pixels) per tab kind. */
export const PANE_MIN_SIZES: Record<TabKind, PaneMinSize> = {
  terminal: { minWidth: 260, minHeight: 160 },
  sftp: { minWidth: 380, minHeight: 220 },
  dashboard: { minWidth: 320, minHeight: 240 },
  vaults: { minWidth: 400, minHeight: 300 },
};

export interface SplitLeafNode {
  type: "leaf";
  id: string;
  tabId: string;
}

export interface SplitBranchNode {
  type: "branch";
  id: string;
  direction: SplitDirection;
  /** Fraction (0..1) of available space allocated to `first`. */
  ratio: number;
  first: SplitNode;
  second: SplitNode;
}

export type SplitNode = SplitLeafNode | SplitBranchNode;

export interface Workspace {
  id: string;
  root: SplitNode;
  /** Optional user-defined title shown on the workspace tab chip. */
  title?: string;
  /** Tab ID of the pane that should receive focus when this workspace is active. */
  focusedTabId: string;
}

export interface PaneRect {
  leafId: string;
  tabId: string;
  x: number;
  y: number;
  width: number;
  height: number;
  minWidth: number;
  minHeight: number;
}

export interface DividerRect {
  branchId: string;
  direction: SplitDirection;
  x: number;
  y: number;
  width: number;
  height: number;
  /** Total span of the parent branch along its split axis (including divider). */
  containerSize: number;
  /** Minimum pixel span required for the `first` subtree along the split axis. */
  firstMin: number;
  /** Minimum pixel span required for the `second` subtree along the split axis. */
  secondMin: number;
  /** Actual pixel span currently allocated to `first`. */
  firstSize: number;
  /** Actual pixel span currently allocated to `second`. */
  secondSize: number;
}

export interface SplitLayoutResult {
  paneRects: Map<string, PaneRect>;
  dividers: DividerRect[];
  canvasWidth: number;
  canvasHeight: number;
  minWidth: number;
  minHeight: number;
}

let nodeSeq = 0;

function makeId(prefix: string): string {
  nodeSeq += 1;
  return `${prefix}-${Date.now().toString(36)}-${nodeSeq}`;
}

export function createLeaf(tabId: string, id?: string): SplitLeafNode {
  return { type: "leaf", id: id ?? makeId("leaf"), tabId };
}

export function createUniqueWorkspaceId(
  existingIds: ReadonlySet<string>,
  preferredId?: string,
): string {
  if (preferredId && !existingIds.has(preferredId)) return preferredId;
  let candidate = makeId("ws");
  while (existingIds.has(candidate)) {
    candidate = makeId("ws");
  }
  return candidate;
}

export function createWorkspace(tabId: string, id?: string): Workspace {
  const wsId = id ?? tabId;
  return {
    id: wsId,
    root: createLeaf(tabId, `leaf-${tabId}`),
    focusedTabId: tabId,
  };
}

export function isSplitNode(node: SplitNode): node is SplitBranchNode {
  return node.type === "branch";
}

export function canSplitTab(tab: Pick<AppTab, "kind" | "closable"> | undefined): boolean {
  return Boolean(tab && tab.closable && tab.kind !== "vaults");
}

export function getTabMinSize(kind: TabKind | undefined): PaneMinSize {
  return PANE_MIN_SIZES[kind ?? "terminal"];
}

export function collectLeafTabIds(node: SplitNode): string[] {
  if (node.type === "leaf") return [node.tabId];
  return [...collectLeafTabIds(node.first), ...collectLeafTabIds(node.second)];
}

export function countLeaves(node: SplitNode): number {
  if (node.type === "leaf") return 1;
  return countLeaves(node.first) + countLeaves(node.second);
}

export function containsTab(node: SplitNode, tabId: string): boolean {
  if (node.type === "leaf") return node.tabId === tabId;
  return containsTab(node.first, tabId) || containsTab(node.second, tabId);
}

export function findWorkspaceByTab(
  workspaces: Workspace[],
  tabId: string,
): Workspace | undefined {
  return workspaces.find((ws) => containsTab(ws.root, tabId));
}

export function getNodeMinSize(
  node: SplitNode,
  tabKindById: ReadonlyMap<string, TabKind>,
): PaneMinSize {
  if (node.type === "leaf") {
    return getTabMinSize(tabKindById.get(node.tabId));
  }
  const firstMin = getNodeMinSize(node.first, tabKindById);
  const secondMin = getNodeMinSize(node.second, tabKindById);
  if (node.direction === "horizontal") {
    return {
      minWidth: firstMin.minWidth + SPLIT_DIVIDER_SIZE + secondMin.minWidth,
      minHeight: Math.max(firstMin.minHeight, secondMin.minHeight),
    };
  }
  return {
    minWidth: Math.max(firstMin.minWidth, secondMin.minWidth),
    minHeight: firstMin.minHeight + SPLIT_DIVIDER_SIZE + secondMin.minHeight,
  };
}

function clamp(value: number, min: number, max: number): number {
  if (max < min) return min;
  return Math.min(max, Math.max(min, value));
}

/**
 * Computes exact pixel rectangles for every leaf pane and resize divider in a
 * split tree while strictly enforcing each pane's minimum width and height.
 * When the viewport is smaller than the tree's combined minimums, the returned
 * `canvasWidth` / `canvasHeight` expands so panes never shrink below their limits.
 */
export function computeSplitLayout(
  root: SplitNode,
  bounds: { width: number; height: number },
  tabKindById: ReadonlyMap<string, TabKind>,
): SplitLayoutResult {
  const rootMin = getNodeMinSize(root, tabKindById);
  const canvasWidth = Math.max(Math.floor(bounds.width), rootMin.minWidth);
  const canvasHeight = Math.max(Math.floor(bounds.height), rootMin.minHeight);

  const paneRects = new Map<string, PaneRect>();
  const dividers: DividerRect[] = [];

  const visit = (node: SplitNode, x: number, y: number, width: number, height: number) => {
    if (node.type === "leaf") {
      const min = getTabMinSize(tabKindById.get(node.tabId));
      paneRects.set(node.tabId, {
        leafId: node.id,
        tabId: node.tabId,
        x,
        y,
        width,
        height,
        minWidth: min.minWidth,
        minHeight: min.minHeight,
      });
      return;
    }

    const firstMinSize = getNodeMinSize(node.first, tabKindById);
    const secondMinSize = getNodeMinSize(node.second, tabKindById);

    if (node.direction === "horizontal") {
      const available = Math.max(0, width - SPLIT_DIVIDER_SIZE);
      const firstMin = firstMinSize.minWidth;
      const secondMin = secondMinSize.minWidth;
      const firstSize = clamp(
        Math.round(available * node.ratio),
        firstMin,
        available - secondMin,
      );
      const secondSize = Math.max(secondMin, available - firstSize);

      dividers.push({
        branchId: node.id,
        direction: "horizontal",
        x: x + firstSize,
        y,
        width: SPLIT_DIVIDER_SIZE,
        height,
        containerSize: width,
        firstMin,
        secondMin,
        firstSize,
        secondSize,
      });

      visit(node.first, x, y, firstSize, height);
      visit(node.second, x + firstSize + SPLIT_DIVIDER_SIZE, y, secondSize, height);
    } else {
      const available = Math.max(0, height - SPLIT_DIVIDER_SIZE);
      const firstMin = firstMinSize.minHeight;
      const secondMin = secondMinSize.minHeight;
      const firstSize = clamp(
        Math.round(available * node.ratio),
        firstMin,
        available - secondMin,
      );
      const secondSize = Math.max(secondMin, available - firstSize);

      dividers.push({
        branchId: node.id,
        direction: "vertical",
        x,
        y: y + firstSize,
        width,
        height: SPLIT_DIVIDER_SIZE,
        containerSize: height,
        firstMin,
        secondMin,
        firstSize,
        secondSize,
      });

      visit(node.first, x, y, width, firstSize);
      visit(node.second, x, y + firstSize + SPLIT_DIVIDER_SIZE, width, secondSize);
    }
  };

  visit(root, 0, 0, canvasWidth, canvasHeight);

  return {
    paneRects,
    dividers,
    canvasWidth,
    canvasHeight,
    minWidth: rootMin.minWidth,
    minHeight: rootMin.minHeight,
  };
}

export function dropZoneToDirection(zone: DropZone): SplitDirection {
  return zone === "left" || zone === "right" ? "horizontal" : "vertical";
}

export function resolveDropZone(
  rect: { left: number; top: number; width: number; height: number },
  clientX: number,
  clientY: number,
): DropZone {
  const safeW = Math.max(1, rect.width);
  const safeH = Math.max(1, rect.height);
  const nx = clamp((clientX - rect.left) / safeW, 0, 1);
  const ny = clamp((clientY - rect.top) / safeH, 0, 1);

  const distLeft = nx;
  const distRight = 1 - nx;
  const distTop = ny;
  const distBottom = 1 - ny;

  const minDist = Math.min(distLeft, distRight, distTop, distBottom);
  if (minDist === distLeft) return "left";
  if (minDist === distRight) return "right";
  if (minDist === distTop) return "top";
  return "bottom";
}

export function updateBranchRatio(
  node: SplitNode,
  branchId: string,
  ratio: number,
): SplitNode {
  if (node.type === "leaf") return node;
  if (node.id === branchId) {
    const safeRatio = clamp(ratio, 0.05, 0.95);
    if (Math.abs(safeRatio - node.ratio) < 1e-6) return node;
    return { ...node, ratio: safeRatio };
  }
  const first = updateBranchRatio(node.first, branchId, ratio);
  const second = updateBranchRatio(node.second, branchId, ratio);
  if (first === node.first && second === node.second) return node;
  return { ...node, first, second };
}

export function splitLeafWithTab(
  root: SplitNode,
  targetTabId: string,
  newTabId: string,
  zone: DropZone,
  ratio = 0.5,
): SplitNode {
  if (root.type === "leaf") {
    if (root.tabId !== targetTabId) return root;
    const newLeaf = createLeaf(newTabId);
    const direction = dropZoneToDirection(zone);
    const first = zone === "left" || zone === "top" ? newLeaf : root;
    const second = zone === "left" || zone === "top" ? root : newLeaf;
    return {
      type: "branch",
      id: makeId("split"),
      direction,
      ratio: clamp(ratio, 0.1, 0.9),
      first,
      second,
    };
  }
  const first = splitLeafWithTab(root.first, targetTabId, newTabId, zone, ratio);
  const second = splitLeafWithTab(root.second, targetTabId, newTabId, zone, ratio);
  if (first === root.first && second === root.second) return root;
  return { ...root, first, second };
}

export function removeTabFromTree(root: SplitNode, tabId: string): SplitNode | null {
  if (root.type === "leaf") {
    return root.tabId === tabId ? null : root;
  }
  const nextFirst = removeTabFromTree(root.first, tabId);
  if (nextFirst === null) return root.second;
  const nextSecond = removeTabFromTree(root.second, tabId);
  if (nextSecond === null) return root.first;
  if (nextFirst === root.first && nextSecond === root.second) return root;
  return { ...root, first: nextFirst, second: nextSecond };
}

/**
 * Checks whether splitting `targetTabId` in `workspace` with a tab of `incomingKind`
 * (optionally moving an already-present `sourceTabId`) fits within `workspaceSize`
 * while respecting every pane's minimum width and height.
 */
export function canFitSplit(
  root: SplitNode,
  targetTabId: string,
  incomingKind: TabKind,
  zone: DropZone,
  workspaceSize: { width: number; height: number },
  tabKindById: ReadonlyMap<string, TabKind>,
  sourceTabId?: string,
): { ok: boolean; requiredWidth: number; requiredHeight: number } {
  const placeholderId = "__split_probe__";
  let baseRoot: SplitNode = root;
  if (sourceTabId && sourceTabId !== targetTabId && containsTab(root, sourceTabId)) {
    const collapsed = removeTabFromTree(root, sourceTabId);
    if (!collapsed) {
      return { ok: false, requiredWidth: 0, requiredHeight: 0 };
    }
    baseRoot = collapsed;
  }
  if (!containsTab(baseRoot, targetTabId)) {
    return { ok: false, requiredWidth: 0, requiredHeight: 0 };
  }
  const probeRoot = splitLeafWithTab(baseRoot, targetTabId, placeholderId, zone);
  const probeKinds = new Map(tabKindById);
  probeKinds.set(placeholderId, incomingKind);
  const min = getNodeMinSize(probeRoot, probeKinds);
  return {
    ok: workspaceSize.width >= min.minWidth && workspaceSize.height >= min.minHeight,
    requiredWidth: min.minWidth,
    requiredHeight: min.minHeight,
  };
}

/**
 * Moves `sourceTabId` (either from another workspace or from elsewhere inside
 * the same workspace) into a split beside `targetTabId` in `targetWorkspaceId`.
 */
export function moveTabIntoWorkspace(
  workspaces: Workspace[],
  sourceTabId: string,
  targetWorkspaceId: string,
  targetTabId: string,
  zone: DropZone,
): Workspace[] {
  if (sourceTabId === targetTabId) return workspaces;
  const sourceWs = findWorkspaceByTab(workspaces, sourceTabId);
  const targetWs = workspaces.find((ws) => ws.id === targetWorkspaceId);
  if (!sourceWs || !targetWs || !containsTab(targetWs.root, targetTabId)) {
    return workspaces;
  }

  // Moving/rearranging within the same workspace.
  if (sourceWs.id === targetWs.id) {
    const collapsed = removeTabFromTree(targetWs.root, sourceTabId);
    if (!collapsed || !containsTab(collapsed, targetTabId)) return workspaces;
    const nextRoot = splitLeafWithTab(collapsed, targetTabId, sourceTabId, zone);
    return workspaces.map((ws) =>
      ws.id === targetWs.id
        ? { ...ws, root: nextRoot, focusedTabId: sourceTabId }
        : ws,
    );
  }

  // Moving from another workspace into target workspace.
  const next: Workspace[] = [];
  for (const ws of workspaces) {
    if (ws.id === sourceWs.id) {
      const remaining = removeTabFromTree(ws.root, sourceTabId);
      if (remaining) {
        const remainingIds = collectLeafTabIds(remaining);
        next.push({
          ...ws,
          root: remaining,
          focusedTabId: remainingIds.includes(ws.focusedTabId)
            ? ws.focusedTabId
            : remainingIds[remainingIds.length - 1],
          title: remainingIds.length === 1 ? undefined : ws.title,
        });
      }
      continue;
    }
    if (ws.id === targetWs.id) {
      next.push({
        ...ws,
        root: splitLeafWithTab(ws.root, targetTabId, sourceTabId, zone),
        focusedTabId: sourceTabId,
      });
      continue;
    }
    next.push(ws);
  }
  return next;
}

/**
 * Extracts a pane from a split workspace into its own standalone workspace tab
 * placed immediately after the source workspace.
 */
export function detachTabToNewWorkspace(
  workspaces: Workspace[],
  tabId: string,
): { workspaces: Workspace[]; newWorkspaceId: string | null } {
  const sourceWs = findWorkspaceByTab(workspaces, tabId);
  if (!sourceWs || countLeaves(sourceWs.root) <= 1) {
    return { workspaces, newWorkspaceId: null };
  }
  const remaining = removeTabFromTree(sourceWs.root, tabId);
  if (!remaining) return { workspaces, newWorkspaceId: null };

  const remainingIds = collectLeafTabIds(remaining);
  const existingIds = new Set(workspaces.map((ws) => ws.id));
  const newWs = createWorkspace(tabId, createUniqueWorkspaceId(existingIds, tabId));
  const next: Workspace[] = [];
  for (const ws of workspaces) {
    if (ws.id === sourceWs.id) {
      next.push({
        ...ws,
        root: remaining,
        focusedTabId: remainingIds.includes(ws.focusedTabId)
          ? ws.focusedTabId
          : remainingIds[remainingIds.length - 1],
        title: remainingIds.length === 1 ? undefined : ws.title,
      });
      next.push(newWs);
    } else {
      next.push(ws);
    }
  }
  return { workspaces: next, newWorkspaceId: newWs.id };
}

export function getWorkspaceSplitSummary(
  workspace: Workspace,
): "none" | "horizontal" | "vertical" | "grid" {
  if (workspace.root.type === "leaf") return "none";
  let hasHorizontal = false;
  let hasVertical = false;
  const walk = (node: SplitNode) => {
    if (node.type === "leaf") return;
    if (node.direction === "horizontal") hasHorizontal = true;
    else hasVertical = true;
    walk(node.first);
    walk(node.second);
  };
  walk(workspace.root);
  if (hasHorizontal && hasVertical) return "grid";
  return hasHorizontal ? "horizontal" : "vertical";
}

export function getWorkspaceDisplayTitle(
  workspace: Workspace,
  tabsById: ReadonlyMap<string, AppTab>,
): string {
  if (workspace.title) return workspace.title;
  const ids = collectLeafTabIds(workspace.root);
  const titles = ids
    .map((id) => tabsById.get(id)?.title)
    .filter((t): t is string => Boolean(t));
  if (titles.length === 0) return "Workspace";
  if (titles.length === 1) return titles[0];
  if (titles.length === 2) return `${titles[0]} · ${titles[1]}`;
  return `${titles[0]} + ${titles.length - 1}`;
}

export function getWorkspaceClosable(
  workspace: Workspace,
  tabsById: ReadonlyMap<string, AppTab>,
): boolean {
  const ids = collectLeafTabIds(workspace.root);
  return ids.every((id) => tabsById.get(id)?.closable ?? true);
}

/**
 * Ensures every tab in `tabs` belongs to exactly one workspace and removes
 * stale leaf references to closed tabs.
 */
export function reconcileWorkspaces(
  workspaces: Workspace[],
  tabs: AppTab[],
): Workspace[] {
  const tabIdSet = new Set(tabs.map((t) => t.id));
  const seen = new Set<string>();
  const usedWorkspaceIds = new Set<string>();
  const next: Workspace[] = [];

  for (const ws of workspaces) {
    let root: SplitNode | null = ws.root;
    for (const leafId of collectLeafTabIds(ws.root)) {
      if (!tabIdSet.has(leafId) || seen.has(leafId)) {
        root = root ? removeTabFromTree(root, leafId) : null;
      } else {
        seen.add(leafId);
      }
    }
    if (!root) continue;
    const ids = collectLeafTabIds(root);
    const focusedTabId = ids.includes(ws.focusedTabId) ? ws.focusedTabId : ids[0];
    const wsId = usedWorkspaceIds.has(ws.id)
      ? createUniqueWorkspaceId(usedWorkspaceIds)
      : ws.id;
    usedWorkspaceIds.add(wsId);
    next.push({
      ...ws,
      id: wsId,
      root,
      focusedTabId,
      title: ids.length === 1 ? undefined : ws.title,
    });
  }

  for (const tab of tabs) {
    if (!seen.has(tab.id)) {
      const wsId = createUniqueWorkspaceId(usedWorkspaceIds, tab.id);
      usedWorkspaceIds.add(wsId);
      next.push(createWorkspace(tab.id, wsId));
    }
  }

  return next;
}
