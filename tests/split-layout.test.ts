import { describe, expect, test } from "bun:test";
import {
  PANE_MIN_SIZES,
  SPLIT_DIVIDER_SIZE,
  canFitSplit,
  canSplitTab,
  collectLeafTabIds,
  computeSplitLayout,
  countLeaves,
  createWorkspace,
  detachTabToNewWorkspace,
  getNodeMinSize,
  getWorkspaceDisplayTitle,
  getWorkspaceSplitSummary,
  moveTabIntoWorkspace,
  reconcileWorkspaces,
  removeTabFromTree,
  resolveDropZone,
  splitLeafWithTab,
  updateBranchRatio,
  type SplitNode,
} from "../src/components/app/split-layout";
import type { AppTab, TabKind } from "../src/components/app/types";

function makeTab(id: string, kind: TabKind, title = id, closable = true): AppTab {
  return { id, kind, title, closable };
}

function kindsOf(tabs: AppTab[]): Map<string, TabKind> {
  return new Map(tabs.map((t) => [t.id, t.kind]));
}

describe("split-layout tree operations", () => {
  test("canSplitTab allows terminal, sftp, dashboard and rejects pinned vaults", () => {
    expect(canSplitTab(makeTab("t1", "terminal"))).toBe(true);
    expect(canSplitTab(makeTab("s1", "sftp"))).toBe(true);
    expect(canSplitTab(makeTab("d1", "dashboard"))).toBe(true);
    expect(canSplitTab(makeTab("v1", "vaults", "Hosts", false))).toBe(false);
    expect(canSplitTab(makeTab("v2", "vaults", "Hosts", true))).toBe(false);
    expect(canSplitTab(undefined)).toBe(false);
  });

  test("builds user example: dashboard on right, two terminals stacked on left", () => {
    const tabs = [
      makeTab("term-1", "terminal", "API"),
      makeTab("term-2", "terminal", "Logs"),
      makeTab("dash-1", "dashboard", "Prod Dashboard"),
    ];
    const kinds = kindsOf(tabs);
    let root: SplitNode = createWorkspace("term-1").root;
    root = splitLeafWithTab(root, "term-1", "dash-1", "right", 0.5);
    root = splitLeafWithTab(root, "term-1", "term-2", "bottom", 0.5);

    expect(collectLeafTabIds(root)).toEqual(["term-1", "term-2", "dash-1"]);
    expect(countLeaves(root)).toBe(3);

    const min = getNodeMinSize(root, kinds);
    expect(min.minWidth).toBe(
      PANE_MIN_SIZES.terminal.minWidth + SPLIT_DIVIDER_SIZE + PANE_MIN_SIZES.dashboard.minWidth,
    );
    expect(min.minHeight).toBe(
      PANE_MIN_SIZES.terminal.minHeight + SPLIT_DIVIDER_SIZE + PANE_MIN_SIZES.terminal.minHeight,
    );

    const layout = computeSplitLayout(root, { width: 1200, height: 800 }, kinds);
    const t1 = layout.paneRects.get("term-1")!;
    const t2 = layout.paneRects.get("term-2")!;
    const d1 = layout.paneRects.get("dash-1")!;

    expect(t1.x).toBe(0);
    expect(t2.x).toBe(0);
    expect(t1.width).toBe(t2.width);
    expect(t2.y).toBe(t1.height + SPLIT_DIVIDER_SIZE);
    expect(t1.height + SPLIT_DIVIDER_SIZE + t2.height).toBe(800);
    expect(d1.x).toBe(t1.width + SPLIT_DIVIDER_SIZE);
    expect(d1.height).toBe(800);
    expect(t1.width + SPLIT_DIVIDER_SIZE + d1.width).toBe(1200);
    expect(layout.dividers.length).toBe(2);
  });

  test("strictly enforces minWidth and minHeight when ratio tries to crush panes", () => {
    const tabs = [
      makeTab("term-1", "terminal"),
      makeTab("sftp-1", "sftp"),
    ];
    const kinds = kindsOf(tabs);
    let root = splitLeafWithTab(createWorkspace("term-1").root, "term-1", "sftp-1", "right", 0.05);
    let layout = computeSplitLayout(root, { width: 1000, height: 600 }, kinds);

    expect(layout.paneRects.get("term-1")!.width).toBe(PANE_MIN_SIZES.terminal.minWidth);
    expect(layout.paneRects.get("sftp-1")!.width).toBe(
      1000 - SPLIT_DIVIDER_SIZE - PANE_MIN_SIZES.terminal.minWidth,
    );

    root = updateBranchRatio(root, root.type === "branch" ? root.id : "", 0.99);
    layout = computeSplitLayout(root, { width: 1000, height: 600 }, kinds);
    expect(layout.paneRects.get("sftp-1")!.width).toBe(PANE_MIN_SIZES.sftp.minWidth);
    expect(layout.paneRects.get("term-1")!.width).toBe(
      1000 - SPLIT_DIVIDER_SIZE - PANE_MIN_SIZES.sftp.minWidth,
    );
  });

  test("expands canvas instead of crushing panes when viewport is smaller than minimums", () => {
    const tabs = [
      makeTab("term-1", "terminal"),
      makeTab("sftp-1", "sftp"),
      makeTab("dash-1", "dashboard"),
    ];
    const kinds = kindsOf(tabs);
    let root = splitLeafWithTab(createWorkspace("term-1").root, "term-1", "sftp-1", "right");
    root = splitLeafWithTab(root, "sftp-1", "dash-1", "right");

    const layout = computeSplitLayout(root, { width: 500, height: 200 }, kinds);
    const expectedMinW =
      PANE_MIN_SIZES.terminal.minWidth +
      SPLIT_DIVIDER_SIZE +
      PANE_MIN_SIZES.sftp.minWidth +
      SPLIT_DIVIDER_SIZE +
      PANE_MIN_SIZES.dashboard.minWidth;

    expect(layout.canvasWidth).toBe(expectedMinW);
    expect(layout.canvasHeight).toBe(PANE_MIN_SIZES.dashboard.minHeight);
    expect(layout.paneRects.get("term-1")!.width).toBeGreaterThanOrEqual(PANE_MIN_SIZES.terminal.minWidth);
    expect(layout.paneRects.get("sftp-1")!.width).toBeGreaterThanOrEqual(PANE_MIN_SIZES.sftp.minWidth);
    expect(layout.paneRects.get("dash-1")!.width).toBeGreaterThanOrEqual(PANE_MIN_SIZES.dashboard.minWidth);
  });

  test("canFitSplit blocks splits that would violate minimum dimensions", () => {
    const tabs = [
      makeTab("term-1", "terminal"),
      makeTab("sftp-1", "sftp"),
    ];
    const kinds = kindsOf(tabs);
    const root = createWorkspace("term-1").root;

    const tooNarrow = canFitSplit(root, "term-1", "sftp", "right", { width: 600, height: 400 }, kinds);
    expect(tooNarrow.ok).toBe(false);
    expect(tooNarrow.requiredWidth).toBe(
      PANE_MIN_SIZES.terminal.minWidth + SPLIT_DIVIDER_SIZE + PANE_MIN_SIZES.sftp.minWidth,
    );

    const wideEnough = canFitSplit(root, "term-1", "sftp", "right", { width: 700, height: 400 }, kinds);
    expect(wideEnough.ok).toBe(true);
  });

  test("supports 2x2 grid with terminal, terminal, sftp, and dashboard", () => {
    const tabs = [
      makeTab("t1", "terminal"),
      makeTab("t2", "terminal"),
      makeTab("s1", "sftp"),
      makeTab("d1", "dashboard"),
    ];
    const kinds = kindsOf(tabs);
    let root = createWorkspace("t1").root;
    root = splitLeafWithTab(root, "t1", "s1", "right");
    root = splitLeafWithTab(root, "t1", "t2", "bottom");
    root = splitLeafWithTab(root, "s1", "d1", "bottom");

    expect(countLeaves(root)).toBe(4);
    const layout = computeSplitLayout(root, { width: 1200, height: 800 }, kinds);
    expect(layout.paneRects.size).toBe(4);
    expect(layout.dividers.length).toBe(3);

    const ws = { id: "w1", root, focusedTabId: "t1" };
    expect(getWorkspaceSplitSummary(ws)).toBe("grid");
  });

  test("removeTabFromTree collapses parent branch and returns sibling", () => {
    let root = splitLeafWithTab(createWorkspace("a").root, "a", "b", "right");
    root = splitLeafWithTab(root, "b", "c", "bottom");

    const withoutB = removeTabFromTree(root, "b")!;
    expect(collectLeafTabIds(withoutB)).toEqual(["a", "c"]);

    const withoutC = removeTabFromTree(withoutB, "c")!;
    expect(withoutC.type).toBe("leaf");
    expect(collectLeafTabIds(withoutC)).toEqual(["a"]);

    expect(removeTabFromTree(withoutC, "a")).toBeNull();
  });

  test("moveTabIntoWorkspace merges tabs across workspaces and rearranges within same workspace", () => {
    const ws1 = createWorkspace("a", "ws-a");
    const ws2 = createWorkspace("b", "ws-b");
    const ws3 = createWorkspace("c", "ws-c");

    // Drag tab b onto right of a
    let list = moveTabIntoWorkspace([ws1, ws2, ws3], "b", "ws-a", "a", "right");
    expect(list.length).toBe(2);
    expect(collectLeafTabIds(list[0].root)).toEqual(["a", "b"]);
    expect(list[0].focusedTabId).toBe("b");

    // Drag tab c onto bottom of a
    list = moveTabIntoWorkspace(list, "c", "ws-a", "a", "bottom");
    expect(list.length).toBe(1);
    expect(collectLeafTabIds(list[0].root)).toEqual(["a", "c", "b"]);
    expect(getWorkspaceSplitSummary(list[0])).toBe("grid");

    // Rearrange b within same workspace to top of a
    list = moveTabIntoWorkspace(list, "b", "ws-a", "a", "top");
    expect(list.length).toBe(1);
    expect(collectLeafTabIds(list[0].root)).toEqual(["b", "a", "c"]);

    // Detach b back to standalone workspace
    const detached = detachTabToNewWorkspace(list, "b");
    expect(detached.newWorkspaceId).toBe("b");
    expect(detached.workspaces.length).toBe(2);
    expect(collectLeafTabIds(detached.workspaces[0].root)).toEqual(["a", "c"]);
    expect(collectLeafTabIds(detached.workspaces[1].root)).toEqual(["b"]);
  });

  test("resolveDropZone selects the closest edge quadrant", () => {
    const rect = { left: 100, top: 100, width: 400, height: 200 };
    expect(resolveDropZone(rect, 110, 200)).toBe("left");
    expect(resolveDropZone(rect, 490, 200)).toBe("right");
    expect(resolveDropZone(rect, 300, 110)).toBe("top");
    expect(resolveDropZone(rect, 300, 290)).toBe("bottom");
  });

  test("display title and reconciliation handle single, dual, multi, and deleted tabs", () => {
    const tabs = [
      makeTab("a", "terminal", "API"),
      makeTab("b", "dashboard", "Metrics"),
      makeTab("c", "sftp", "Files"),
    ];
    const tabsById = new Map(tabs.map((t) => [t.id, t]));
    const ws = createWorkspace("a", "ws-a");
    expect(getWorkspaceDisplayTitle(ws, tabsById)).toBe("API");

    const ws2 = { ...ws, root: splitLeafWithTab(ws.root, "a", "b", "right") };
    expect(getWorkspaceDisplayTitle(ws2, tabsById)).toBe("API · Metrics");

    const ws3 = { ...ws2, root: splitLeafWithTab(ws2.root, "a", "c", "bottom") };
    expect(getWorkspaceDisplayTitle(ws3, tabsById)).toBe("API + 2");
    expect(getWorkspaceDisplayTitle({ ...ws3, title: "Prod Grid" }, tabsById)).toBe("Prod Grid");

    const reconciled = reconcileWorkspaces([ws3], [tabs[0], tabs[2]]);
    expect(reconciled.length).toBe(1);
    expect(collectLeafTabIds(reconciled[0].root)).toEqual(["a", "c"]);
  });

  test("detachTabToNewWorkspace assigns a unique ID when detaching the root tab whose ID matches its workspace ID", () => {
    const initial = createWorkspace("a", "a");
    const split = {
      ...initial,
      root: splitLeafWithTab(initial.root, "a", "b", "right"),
    };

    const detached = detachTabToNewWorkspace([split], "a");
    expect(detached.newWorkspaceId).not.toBeNull();
    expect(detached.newWorkspaceId).not.toBe("a");
    expect(detached.workspaces.length).toBe(2);
    expect(new Set(detached.workspaces.map((ws) => ws.id)).size).toBe(2);
    expect(collectLeafTabIds(detached.workspaces[0].root)).toEqual(["b"]);
    expect(collectLeafTabIds(detached.workspaces[1].root)).toEqual(["a"]);

    // Subsequent merge between the two workspaces must collapse back into one cleanly.
    const merged = moveTabIntoWorkspace(
      detached.workspaces,
      "a",
      detached.workspaces[0].id,
      "b",
      "left",
    );
    expect(merged.length).toBe(1);
    expect(collectLeafTabIds(merged[0].root)).toEqual(["a", "b"]);
  });

  test("repeated split and detach cycles always preserve unique workspace IDs", () => {
    let list = [createWorkspace("a", "a"), createWorkspace("b", "b")];
    for (let i = 0; i < 6; i++) {
      list = moveTabIntoWorkspace(list, "b", list[0].id, "a", "right");
      expect(list.length).toBe(1);
      const detached = detachTabToNewWorkspace(list, "a");
      expect(detached.workspaces.length).toBe(2);
      expect(new Set(detached.workspaces.map((ws) => ws.id)).size).toBe(2);
      list = [detached.workspaces[1], detached.workspaces[0]];
      const reMerged = moveTabIntoWorkspace(list, "a", list[1].id, "b", "bottom");
      expect(reMerged.length).toBe(1);
      const detachedAgain = detachTabToNewWorkspace(reMerged, "b");
      expect(detachedAgain.workspaces.length).toBe(2);
      expect(new Set(detachedAgain.workspaces.map((ws) => ws.id)).size).toBe(2);
      list = detachedAgain.workspaces;
    }
  });

  test("reconcileWorkspaces deduplicates colliding workspace IDs and reopened deterministic tab IDs", () => {
    const dashId = "t-dashboard-host1";
    const termId = "t-term";
    const tabs = [makeTab(termId, "terminal", "Term"), makeTab(dashId, "dashboard", "Dash")];

    // Existing workspace keeps id === dashId after dashboard was split in and closed.
    const wsHoldingDashId = createWorkspace(termId, dashId);
    const reconciled = reconcileWorkspaces([wsHoldingDashId], tabs);
    expect(reconciled.length).toBe(2);
    expect(new Set(reconciled.map((ws) => ws.id)).size).toBe(2);
    expect(reconciled[0].id).toBe(dashId);
    expect(reconciled[1].id).not.toBe(dashId);
    expect(collectLeafTabIds(reconciled[1].root)).toEqual([dashId]);

    // Pre-existing duplicate workspace IDs are also deduplicated.
    const dupA = createWorkspace(termId, "dup-id");
    const dupB = createWorkspace(dashId, "dup-id");
    const deduped = reconcileWorkspaces([dupA, dupB], tabs);
    expect(deduped.length).toBe(2);
    expect(new Set(deduped.map((ws) => ws.id)).size).toBe(2);
  });

  test("updateBranchRatio returns the same reference for equal or epsilon-equal ratios", () => {
    const root = splitLeafWithTab(createWorkspace("a").root, "a", "b", "right", 0.5);
    if (root.type !== "branch") throw new Error("expected branch");

    expect(updateBranchRatio(root, root.id, 0.5)).toBe(root);
    expect(updateBranchRatio(root, root.id, 0.5 + 1e-7)).toBe(root);

    const updated = updateBranchRatio(root, root.id, 0.6);
    expect(updated).not.toBe(root);
    if (updated.type === "branch") {
      expect(updated.ratio).toBeCloseTo(0.6, 6);
    }
  });
});
