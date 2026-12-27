import { HomaiIcon } from "@/features/homai/HomaiIcon";
import { HomaiMemoryPanel } from "@/features/homai/HomaiMemoryPanel";
import {
  canTabUseHomai,
  closeHomaiTab,
  isHomaiTabMounted,
  isHomaiTabOpen,
  openHomaiTab,
  removeHomaiTab,
  type HomaiTabPanels,
} from "@/features/homai/panel-tabs";
import { TabIcon } from "./TabIcon";
import * as ContextMenu from "@radix-ui/react-context-menu";
import { useState, useRef, useEffect, useLayoutEffect, useCallback, useMemo, forwardRef } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { platform } from "@/lib/platform";
import { subscribe } from "@/lib/api/transport";
import { forceQuitApp, openSettingsWindow, quitApp, takePendingOpenFolders } from "@/lib/api/terminal";
import { listHosts, saveHost } from "@/lib/api/hosts";
import { HOSTS_CHANGED_EVENT } from "@/lib/api/bastion";
import { prepareSshTerminalLaunch } from "@/lib/ssh-launch";
import { pushSyncSettingsCache } from "@/lib/sync-settings-cache";
import { toast } from "sonner";
import {
  Server,
  Shield,
  Network,
  Braces,
  Copy,
  KeyRound,
  ClipboardList,
  Plus,
  PanelTopClose,
  PanelBottomClose,
  PanelLeftClose,
  PanelRightClose,
  Pin,
  PinOff,
  X,
  LayoutDashboard,
  Minus,
  Settings,
  Square,
  Menu,
  Maximize2,
  ChevronLeft,
  ChevronRight,
  ListFilter,
  Search,
  Columns2,
  Rows2,
  LayoutGrid,
  Download,
  Loader2,
  CheckCircle2,
  Folder,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import type { AppTab, Host, HostGroup, SidebarKey, TabKind } from "./types";
import {
  canDuplicateTab,
  canOpenTabDashboard,
  canOpenTabSftp,
  getTabHostId,
  resolveDuplicateTabAction,
  resolveTabDashboardAction,
  resolveTabSettingsAction,
  resolveTabSftpAction,
} from "./tab-actions";
import {
  SPLIT_DIVIDER_SIZE,
  canFitSplit,
  canSplitTab,
  collectLeafTabIds,
  computeSplitLayout,
  countLeaves,
  createUniqueWorkspaceId,
  createWorkspace,
  detachTabToNewWorkspace,
  findWorkspaceByTab,
  getWorkspaceClosable,
  getWorkspaceDisplayTitle,
  getWorkspaceSplitSummary,
  moveTabIntoWorkspace,
  reconcileWorkspaces,
  removeTabFromTree,
  resolveDropZone,
  splitLeafWithTab,
  updateBranchRatio,
  type DividerRect,
  type DropZone,
  type Workspace,
} from "./split-layout";
import {
  SplitDivider,
  SplitDropOverlay,
  SplitPaneHeader,
  TabDragGhost,
  type SplitDragPreview,
} from "./SplitWorkspaceOverlays";
import { TerminalWithFloatingSftp } from "./TerminalWithFloatingSftp";
import type { QuickTerminalEdge } from "@/lib/api/quick-terminal";
import {
  formatShortcutLabel,
  isShortcutMatch,
  loadShortcuts,
  shortcutsChangedEvent,
  shortcutsStorageKey,
  type ShortcutMap,
} from "@/lib/shortcuts";
import {
  DndContext,
  PointerSensor,
  useSensor,
  useSensors,
  closestCenter,
  type DragEndEvent,
} from "@dnd-kit/core";
import { restrictToHorizontalAxis, restrictToParentElement } from "@dnd-kit/modifiers";
import {
  SortableContext,
  horizontalListSortingStrategy,
  useSortable,
  arrayMove,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { VaultGate } from "./VaultGate";
import { vaultStatus, vaultLock } from "@/lib/api/vault";
import type { VaultStatus } from "@/lib/api/vault";
import { EmptyState } from "@/components/shared/modal-primitives";
import { PortForwardingView } from "@/features/port-forwarding/PortForwardingView";
import { SshKeysView } from "@/features/ssh-keys/SshKeysView";
import { HostModal, HostsView } from "@/features/hosts/HostsView";
import { ProvidersView } from "@/features/providers/ProvidersView";
import { OtpChallengeModal } from "./OtpChallengeModal";
import { UpdateDialog } from "./UpdateDialog";
import {
  onUpdaterOpenDialog,
  onUpdaterStatus,
  updaterCheck,
  updaterDownload,
  updaterGetSettings,
  updaterGetStatus,
  updaterInstallAndRestart,
  updaterOpenReleasePage,
  updaterSkipVersion,
  type UpdaterSettings,
  type UpdaterStatusSnapshot,
} from "@/lib/api/updater";
import { shouldNotifyUpdate } from "@/lib/updater-utils";
import { SftpView } from "@/features/sftp/SftpView";
import { DashboardView, HostDashboardTabView } from "@/features/dashboard/DashboardView";
import { openOrFocusDashboardTab } from "@/features/dashboard/dashboard-utils";
import { SnippetsView } from "@/features/snippets/SnippetsView";

const sidebarItems: { key: SidebarKey; label: string; icon: typeof Server }[] = [
  { key: "dashboard", label: "Dashboard", icon: LayoutDashboard },
  { key: "hosts", label: "Hosts", icon: Server },
  { key: "providers", label: "Providers", icon: Shield },
  { key: "port-forwarding", label: "Port Forwarding", icon: Network },
  { key: "snippets", label: "Snippets", icon: Braces },
  { key: "ssh-keys", label: "SSH Keys", icon: KeyRound },
  // { key: "logs", label: "Logs", icon: ClipboardList },
];

const TAB_POINTER_SENSOR_OPTIONS = { activationConstraint: { distance: 5 } };
const TAB_DND_MODIFIERS = [restrictToHorizontalAxis, restrictToParentElement];

interface DragGhostPayload {
  tab?: AppTab;
  title: string;
  x: number;
  y: number;
  hint?: string;
  canFit?: boolean;
  isGrid?: boolean;
}

function isSameSplitDragPreview(
  a: SplitDragPreview | null,
  b: SplitDragPreview | null,
): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.sourceTabId === b.sourceTabId &&
    a.targetTabId === b.targetTabId &&
    a.targetWorkspaceId === b.targetWorkspaceId &&
    a.zone === b.zone &&
    a.canFit === b.canFit &&
    a.requiredWidth === b.requiredWidth &&
    a.requiredHeight === b.requiredHeight &&
    a.targetRect.x === b.targetRect.x &&
    a.targetRect.y === b.targetRect.y &&
    a.targetRect.width === b.targetRect.width &&
    a.targetRect.height === b.targetRect.height
  );
}

function isSameDragGhostMeta(
  a: DragGhostPayload | null,
  b: DragGhostPayload | null,
): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.tab?.id === b.tab?.id &&
    a.title === b.title &&
    a.hint === b.hint &&
    Boolean(a.canFit) === Boolean(b.canFit) &&
    Boolean(a.isGrid) === Boolean(b.isGrid)
  );
}

export interface AppShellProps {
  /**
   * "main" (default): standard window with window controls and drag region.
   * "quick-terminal": Quake-style drop-down panel with glassmorphism,
   * no window dragging, no window controls, and a hide button in the tab
   * bar that collapses the panel via `onRequestClose`.
   */
  variant?: "main" | "quick-terminal";
  onRequestClose?: () => void;
  quickTerminalEdge?: QuickTerminalEdge;
}

export function AppShell({
  variant = "main",
  onRequestClose,
  quickTerminalEdge,
}: AppShellProps = {}) {
  const [tabs, setTabs] = useState<AppTab[]>([
    { id: "t-vaults", kind: "vaults", title: "Hosts", closable: false },
    { id: "t-term", kind: "terminal", title: "Local Terminal", closable: true },
  ]);
  const [rawWorkspaces, setRawWorkspaces] = useState<Workspace[]>(() => [
    createWorkspace("t-vaults", "t-vaults"),
    createWorkspace("t-term", "t-term"),
  ]);
  const [activeWorkspaceId, setActiveWorkspaceId] = useState("t-term");
  const [activeTab, setActiveTab] = useState("t-term");
  const [zoomedTabByWorkspace, setZoomedTabByWorkspace] = useState<Record<string, string | null>>({});
  const [workspaceSize, setWorkspaceSize] = useState<{ width: number; height: number }>({ width: 0, height: 0 });
  const [activeDividerId, setActiveDividerId] = useState<string | null>(null);
  const [splitDragPreview, setSplitDragPreview] = useState<SplitDragPreview | null>(null);
  const [dragGhost, setDragGhost] = useState<DragGhostPayload | null>(null);
  const dragGhostElRef = useRef<HTMLDivElement | null>(null);
  const dragGhostPosRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 });
  const titleBarRef = useRef<HTMLDivElement | null>(null);
  const canvasViewportRef = useRef<HTMLDivElement | null>(null);
  const workspaces = useMemo(() => reconcileWorkspaces(rawWorkspaces, tabs), [rawWorkspaces, tabs]);
  const tabsById = useMemo(() => new Map(tabs.map((t) => [t.id, t])), [tabs]);
  const tabKindById = useMemo(() => new Map(tabs.map((t) => [t.id, t.kind])), [tabs]);
  const activeWorkspace = useMemo(
    () =>
      workspaces.find((ws) => ws.id === activeWorkspaceId) ??
      findWorkspaceByTab(workspaces, activeTab) ??
      workspaces[0],
    [workspaces, activeWorkspaceId, activeTab],
  );
  const activeWorkspaceLeafIds = useMemo(
    () => new Set(activeWorkspace ? collectLeafTabIds(activeWorkspace.root) : []),
    [activeWorkspace],
  );
  const activeWorkspacePaneCount = activeWorkspaceLeafIds.size;
  const activeZoomedTabId =
    activeWorkspace && activeWorkspacePaneCount > 1
      ? zoomedTabByWorkspace[activeWorkspace.id] &&
        activeWorkspaceLeafIds.has(zoomedTabByWorkspace[activeWorkspace.id]!)
        ? zoomedTabByWorkspace[activeWorkspace.id]!
        : null
      : null;
  const activeLayout = useMemo(() => {
    if (!activeWorkspace || activeWorkspacePaneCount <= 1) return null;
    return computeSplitLayout(activeWorkspace.root, workspaceSize, tabKindById);
  }, [activeWorkspace, activeWorkspacePaneCount, workspaceSize, tabKindById]);
  const [homaiSelections, setHomaiSelections] = useState<Record<string, string>>({});
  const [homaiPanels, setHomaiPanels] = useState<HomaiTabPanels>({});
  const [terminalFocusRequest, setTerminalFocusRequest] = useState(0);
  const openHomaiForTab = (tabId: string) => {
    const tab = tabsRef.current.find((item) => item.id === tabId);
    if (!canTabUseHomai(tab)) return;
    setHomaiPanels((prev) => openHomaiTab(prev, tabId));
  };
  const closeHomaiForTab = (tabId: string) => {
    setHomaiPanels((prev) => closeHomaiTab(prev, tabId));
    if (tabId === activeTabRef.current) {
      setTerminalFocusRequest((value) => value + 1);
    }
  };
  const [activeSidebar, setActiveSidebar] = useState<SidebarKey>("hosts");
  // Cached vault status; the Hosts view is gated by VaultGate until the vault
  // is unlocked, rather than prompting with a modal on app startup.
  const [vaultInfo, setVaultInfo] = useState<{ initialized: boolean; unlocked: boolean } | null>(null);
  const [editingHostModal, setEditingHostModal] = useState<{
    host: Host;
    groups: HostGroup[];
    existingTags: string[];
  } | null>(null);
  const [updaterStatus, setUpdaterStatus] = useState<UpdaterStatusSnapshot | null>(null);
  const [updaterSettings, setUpdaterSettings] = useState<UpdaterSettings>({
    autoCheck: true,
    autoDownload: true,
    skippedVersion: null,
  });
  const [updateDialogOpen, setUpdateDialogOpen] = useState(false);
  const updateDialogOpenRef = useRef(false);
  const updaterSettingsRef = useRef(updaterSettings);
  const notifiedUpdateKeyRef = useRef<string | null>(null);
  const upToDateToastShownRef = useRef<string | null>(null);
  useEffect(() => {
    updateDialogOpenRef.current = updateDialogOpen;
    updaterSettingsRef.current = updaterSettings;
  }, [updateDialogOpen, updaterSettings]);

  const handleOpenUpdateDialog = useCallback(() => {
    setUpdateDialogOpen(true);
  }, []);

  const handleCheckForUpdates = useCallback((interactive = true) => {
    void updaterCheck(interactive)
      .then((snapshot) => setUpdaterStatus(snapshot))
      .catch((err) => {
        console.error("updater_check failed:", err);
      });
  }, []);

  const handleDownloadUpdate = useCallback(() => {
    void updaterDownload().catch((err) => {
      toast.error("Failed to download update", { description: String(err) });
    });
  }, []);

  const handleInstallAndRestart = useCallback(() => {
    void updaterInstallAndRestart().catch((err) => {
      toast.error("Failed to install update", { description: String(err) });
    });
  }, []);

  const handleSkipVersion = useCallback((version: string) => {
    void updaterSkipVersion(version)
      .then((next) => {
        setUpdaterSettings(next);
        toast.info(`Skipped Termifai v${next.skippedVersion ?? version}`);
      })
      .catch((err) => {
        toast.error("Failed to skip version", { description: String(err) });
      });
  }, []);

  const handleOpenReleasePage = useCallback((url?: string | null) => {
    void updaterOpenReleasePage(url).catch((err) => {
      toast.error("Failed to open release page", { description: String(err) });
    });
  }, []);

  useEffect(() => {
    if (variant !== "main") return;
    const isPrimaryMainWindow = getCurrentWindow().label === "main";
    let disposed = false;
    let stopStatus: (() => void) | undefined;
    let stopOpenDialog: (() => void) | undefined;

    const processStatus = (next: UpdaterStatusSnapshot) => {
      if (disposed) return;
      setUpdaterStatus(next);

      if (!isPrimaryMainWindow) return;

      if (next.phase === "upToDate" && next.interactive && !updateDialogOpenRef.current) {
        const key = `${next.currentVersion}:${next.lastCheckedAt ?? ""}`;
        if (upToDateToastShownRef.current !== key) {
          upToDateToastShownRef.current = key;
          toast.success(`Termifai v${next.currentVersion} is up to date`);
        }
        return;
      }

      const decision = shouldNotifyUpdate(
        next,
        updaterSettingsRef.current.autoDownload,
        notifiedUpdateKeyRef.current,
      );
      if (decision.key !== null) {
        notifiedUpdateKeyRef.current = decision.key;
      }
      if (!decision.notify || !next.update || updateDialogOpenRef.current) return;

      if (decision.kind === "ready") {
        toast.success(`Termifai v${next.update.version} is ready`, {
          description: "Verified and ready to install.",
          duration: 12000,
          action: {
            label: "Review & Restart",
            onClick: () => setUpdateDialogOpen(true),
          },
        });
      } else if (decision.kind === "available") {
        toast.info(`Termifai v${next.update.version} is available`, {
          description: next.update.canAutoUpdate
            ? "A new version is ready to download."
            : "Download the latest release from GitHub.",
          duration: 12000,
          action: {
            label: "View Update",
            onClick: () => setUpdateDialogOpen(true),
          },
        });
      }
    };

    void updaterGetSettings()
      .then((settings) => {
        if (!disposed) {
          updaterSettingsRef.current = settings;
          setUpdaterSettings(settings);
        }
      })
      .catch(() => {});

    void updaterGetStatus()
      .then((status) => {
        processStatus(status);
      })
      .catch(() => {});

    void onUpdaterStatus(processStatus).then((fn) => {
      if (disposed) fn();
      else stopStatus = fn;
    });

    if (isPrimaryMainWindow) {
      void onUpdaterOpenDialog(() => {
        if (!disposed) setUpdateDialogOpen(true);
      }).then((fn) => {
        if (disposed) fn();
        else stopOpenDialog = fn;
      });
    }

    return () => {
      disposed = true;
      stopStatus?.();
      stopOpenDialog?.();
    };
  }, [variant]);

  const hasVisibleUpdate = Boolean(
    updaterStatus &&
      updaterStatus.update &&
      !updaterStatus.skipped &&
      (updaterStatus.phase === "available" ||
        updaterStatus.phase === "downloading" ||
        updaterStatus.phase === "ready"),
  );
  const [shortcuts, setShortcuts] = useState<ShortcutMap>(() => loadShortcuts());
  const shortcutsRef = useRef<ShortcutMap>(shortcuts);
  const newTabRef = useRef<(kind: TabKind) => void>(null!);
  const duplicateTabRef = useRef<(tabId: string) => Promise<void>>(null!);
  const splitPaneRef = useRef<(tabId: string, zone: DropZone) => Promise<void>>(null!);

  const workspacesRef = useRef(workspaces);
  const activeWorkspaceIdRef = useRef(activeWorkspaceId);
  const workspaceSizeRef = useRef(workspaceSize);
  const activeLayoutRef = useRef(activeLayout);
  const tabKindByIdRef = useRef(tabKindById);
  const activeZoomedTabIdRef = useRef(activeZoomedTabId);
  const splitDragPreviewRef = useRef<SplitDragPreview | null>(splitDragPreview);
  useEffect(() => {
    workspacesRef.current = workspaces;
    activeWorkspaceIdRef.current = activeWorkspaceId;
    workspaceSizeRef.current = workspaceSize;
    activeLayoutRef.current = activeLayout;
    tabKindByIdRef.current = tabKindById;
    activeZoomedTabIdRef.current = activeZoomedTabId;
    splitDragPreviewRef.current = splitDragPreview;
  });

  // Track split canvas dimensions so layout rects and min-size checks stay exact.
  useLayoutEffect(() => {
    const el = canvasViewportRef.current;
    if (!el) return;
    const measure = () => {
      const rect = el.getBoundingClientRect();
      const width = Math.floor(rect.width);
      const height = Math.floor(rect.height);
      if (width > 0 && height > 0) {
        setWorkspaceSize((prev) =>
          prev.width === width && prev.height === height ? prev : { width, height },
        );
      }
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const focusPane = useCallback((tabId: string) => {
    const ws = findWorkspaceByTab(workspacesRef.current, tabId);
    if (ws) {
      setActiveWorkspaceId(ws.id);
      if (ws.focusedTabId !== tabId) {
        setRawWorkspaces((curr) =>
          curr.map((item) => (item.id === ws.id ? { ...item, focusedTabId: tabId } : item)),
        );
      }
    }
    setActiveTab(tabId);
  }, []);

  const selectWorkspace = useCallback((workspaceId: string) => {
    const ws = workspacesRef.current.find((item) => item.id === workspaceId);
    if (!ws) return;
    setActiveWorkspaceId(ws.id);
    setActiveTab(ws.focusedTabId);
  }, []);

  const selectTabOrWorkspace = useCallback((tabId: string) => {
    const ws = findWorkspaceByTab(workspacesRef.current, tabId);
    if (ws) {
      setActiveWorkspaceId(ws.id);
      setRawWorkspaces((curr) =>
        curr.map((item) => (item.id === ws.id ? { ...item, focusedTabId: tabId } : item)),
      );
    }
    setActiveTab(tabId);
  }, []);

  const updateSplitDragPreview = useCallback((next: SplitDragPreview | null) => {
    splitDragPreviewRef.current = next;
    setSplitDragPreview((prev) => (isSameSplitDragPreview(prev, next) ? prev : next));
  }, []);

  const updateDragGhost = useCallback((next: DragGhostPayload | null) => {
    if (!next) {
      setDragGhost((prev) => (prev === null ? prev : null));
      return;
    }
    dragGhostPosRef.current = { x: next.x, y: next.y };
    if (dragGhostElRef.current) {
      dragGhostElRef.current.style.transform = `translate3d(${next.x + 14}px, ${next.y + 14}px, 0)`;
    }
    setDragGhost((prev) => (isSameDragGhostMeta(prev, next) ? prev : next));
  }, []);

  const appendTab = useCallback(
    (
      newTabObj: AppTab,
      options?: { splitTargetTabId?: string; splitZone?: DropZone },
    ) => {
      setTabs((curr) => [...curr, newTabObj]);
      if (options?.splitTargetTabId && options?.splitZone) {
        const targetTabId = options.splitTargetTabId;
        const zone = options.splitZone;
        setRawWorkspaces((curr) => {
          const reconciled = reconcileWorkspaces(curr, tabsRef.current);
          const ws = findWorkspaceByTab(reconciled, targetTabId);
          if (!ws) {
            const wsId = createUniqueWorkspaceId(
              new Set(reconciled.map((w) => w.id)),
              newTabObj.id,
            );
            return [...reconciled, createWorkspace(newTabObj.id, wsId)];
          }
          return reconciled.map((item) =>
            item.id === ws.id
              ? {
                  ...item,
                  root: splitLeafWithTab(item.root, targetTabId, newTabObj.id, zone),
                  focusedTabId: newTabObj.id,
                }
              : item,
          );
        });
        const ws = findWorkspaceByTab(workspacesRef.current, targetTabId);
        if (ws) setActiveWorkspaceId(ws.id);
      } else {
        const newWsId = createUniqueWorkspaceId(
          new Set(workspacesRef.current.map((w) => w.id)),
          newTabObj.id,
        );
        setRawWorkspaces((curr) => [
          ...curr,
          createWorkspace(
            newTabObj.id,
            createUniqueWorkspaceId(new Set(curr.map((w) => w.id)), newWsId),
          ),
        ]);
        setActiveWorkspaceId(newWsId);
      }
      setActiveTab(newTabObj.id);
    },
    [],
  );

  const newTab = (kind: TabKind) => {
    const suffix = Math.random().toString(36).slice(2, 6);
    const id = `t-${kind}-${Date.now()}-${suffix}`;
    const title =
      kind === "terminal"
        ? "Local Terminal"
        : kind === "sftp"
          ? "SFTP"
          : kind === "dashboard"
            ? "Dashboard"
            : "Hosts";
    appendTab({ id, kind, title, closable: true });
  };
  const openFolderTab = (folderPath: string) => {
    const id = `t-terminal-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    const title = folderPath.split(/[/\\]/).filter(Boolean).pop() || folderPath;
    appendTab({ id, kind: "terminal", title, closable: true, cwd: folderPath });
  };

  // Folders arriving from the macOS Finder extension ("Open in Termifai").
  // Paths are queued on the Rust side; drain on mount (covers cold launch,
  // where the URL arrives before the webview is ready) and on every
  // open-folder-pending signal (app already running).
  useEffect(() => {
    if (variant !== "main") return;
    const drain = () => {
      void takePendingOpenFolders().then((paths) => {
        for (const p of paths) openFolderTab(p);
      });
    };
    drain();
    const unlistenPromise = subscribe("open-folder-pending", drain);
    return () => {
      void unlistenPromise.then((unlisten) => unlisten());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [variant]);

  const openSshTerminal = async (
    host: Host,
    options?: { splitTargetTabId?: string; splitZone?: DropZone },
  ) => {
    const suffix = Math.random().toString(36).slice(2, 6);
    const id = `t-ssh-${host.id}-${Date.now()}-${suffix}`;

    let launch;
    try {
      launch = await prepareSshTerminalLaunch(host, { tabId: id });
    } catch (err) {
      toast.error("SSH connection failed", { description: String(err) });
      return;
    }

    const baseTitle = launch.connectionTitle || host.name || host.hostname;
    const existingCount = tabsRef.current.filter((t) => t.hostId === host.id).length;
    const title = existingCount > 0 ? `${baseTitle} (${existingCount + 1})` : baseTitle;
    appendTab(
      {
        id,
        kind: "terminal",
        title,
        closable: true,
        initialCommand: launch.command,
        readyMarker: launch.readyMarker,
        connectionLabel: launch.connectionLabel,
        connectionTitle: baseTitle,
        hostId: host.id,
        isBastion: launch.isBastion,
        remoteShellSid: launch.remoteShellSid,
        tmuxSession: launch.tmuxSession,
      },
      options,
    );
  };

  const openSftpSession = (host?: Host) => {
    const suffix = Math.random().toString(36).slice(2, 6);
    const id = host ? `t-sftp-${host.id}-${Date.now()}-${suffix}` : `t-sftp-${Date.now()}-${suffix}`;
    const baseTitle = host ? (host.name || host.hostname) : "SFTP";
    const existingCount = host ? tabsRef.current.filter((t) => t.sftpHostId === host.id).length : 0;
    const title = existingCount > 0 ? `${baseTitle} (${existingCount + 1})` : baseTitle;
    appendTab({
      id,
      kind: "sftp" as const,
      title,
      closable: true,
      sftpHostId: host?.id,
    });
  };

  const openHostDashboardTab = (host: Host) => {
    const result = openOrFocusDashboardTab(tabsRef.current, host);
    if (result.tabs !== tabsRef.current) {
      tabsRef.current = result.tabs;
      setTabs(result.tabs);
      const newWsId = createUniqueWorkspaceId(
        new Set(workspacesRef.current.map((w) => w.id)),
        result.activeTabId,
      );
      setRawWorkspaces((curr) => [
        ...curr,
        createWorkspace(
          result.activeTabId,
          createUniqueWorkspaceId(new Set(curr.map((w) => w.id)), newWsId),
        ),
      ]);
      setActiveWorkspaceId(newWsId);
      setActiveTab(result.activeTabId);
    } else {
      selectTabOrWorkspace(result.activeTabId);
    }
  };

  const duplicateTab = async (tabId: string) => {
    const tab = tabsRef.current.find((t) => t.id === tabId);
    if (!tab) return;

    const action = resolveDuplicateTabAction(tab);
    switch (action.kind) {
      case "none":
        return;
      case "local-terminal":
        if (action.cwd) openFolderTab(action.cwd);
        else newTab("terminal");
        return;
      case "ssh":
        try {
          const { hosts } = await listHosts();
          const host = hosts.find((h) => h.id === action.hostId);
          if (!host) {
            toast.error("Host not found", { description: "This host is no longer in your vault." });
            return;
          }
          await openSshTerminal(host);
        } catch (err) {
          toast.error("Failed to duplicate tab", { description: String(err) });
        }
        return;
      case "sftp":
        if (!action.hostId) {
          openSftpSession();
          return;
        }
        try {
          const { hosts } = await listHosts();
          const host = hosts.find((h) => h.id === action.hostId);
          if (!host) {
            toast.error("Host not found", { description: "This host is no longer in your vault." });
            return;
          }
          openSftpSession(host);
        } catch (err) {
          toast.error("Failed to duplicate tab", { description: String(err) });
        }
    }
  };

  const openSftpForTab = async (tabId: string) => {
    const tab = tabsRef.current.find((t) => t.id === tabId);
    if (!tab) return;

    const action = resolveTabSftpAction(tab);
    if (action.kind !== "host-sftp") return;

    try {
      const { hosts } = await listHosts();
      const host = hosts.find((h) => h.id === action.hostId);
      if (!host) {
        toast.error("Host not found", { description: "This host is no longer in your vault." });
        return;
      }
      openSftpSession(host);
    } catch (err) {
      toast.error("Failed to open SFTP", { description: String(err) });
    }
  };

  const openDashboardForTab = async (tabId: string) => {
    const tab = tabsRef.current.find((t) => t.id === tabId);
    if (!tab) return;

    const action = resolveTabDashboardAction(tab);
    switch (action.kind) {
      case "none":
        return;
      case "overview-dashboard":
        selectTabOrWorkspace("t-vaults");
        setActiveSidebar("dashboard");
        return;
      case "host-dashboard":
        try {
          const { hosts } = await listHosts();
          const host = hosts.find((h) => h.id === action.hostId);
          if (!host) {
            toast.error("Host not found", { description: "This host is no longer in your vault." });
            return;
          }
          openHostDashboardTab(host);
        } catch (err) {
          toast.error("Failed to open dashboard", { description: String(err) });
        }
    }
  };

  const openSettingsForTab = async (tabId: string) => {
    const tab = tabsRef.current.find((t) => t.id === tabId);
    if (!tab) return;

    const action = resolveTabSettingsAction(tab);
    if (action.kind === "app-settings") {
      void openSettingsWindow().catch((err) =>
        console.error("open_settings_window failed:", err)
      );
      return;
    }

    try {
      const vault = await listHosts();
      const host = vault.hosts.find((h) => h.id === action.hostId);
      if (!host) {
        toast.error("Host not found", { description: "This host is no longer in your vault." });
        return;
      }
      const existingTags = Array.from(
        new Set(vault.hosts.flatMap((item) => item.tags ?? []))
      ).sort();
      setEditingHostModal({ host, groups: vault.groups, existingTags });
    } catch (err) {
      toast.error("Failed to open host settings", { description: String(err) });
    }
  };

  const handleSaveEditedHost = async (data: Omit<Host, "id">) => {
    if (!editingHostModal) return;
    try {
      const saved = await saveHost(data, editingHostModal.host.id);
      setTabs((curr) =>
        curr.map((t) =>
          t.dashboardHostId === saved.id
            ? {
                ...t,
                dashboardHost: saved,
                connectionLabel: `${saved.user}@${saved.hostname}:${saved.port}`,
              }
            : t
        )
      );
      window.dispatchEvent(new Event(HOSTS_CHANGED_EVENT));
      setEditingHostModal(null);
    } catch (err) {
      toast.error("Failed to save host", { description: String(err) });
    }
  };

  const closeTab = (id: string) => {
    const curr = tabsRef.current;
    const tgt = curr.find((t) => t.id === id);
    if (tgt && !tgt.closable) return;

    const currentWorkspaces = workspacesRef.current;
    const ownerWs = findWorkspaceByTab(currentWorkspaces, id);
    const nextTabs = curr.filter((t) => t.id !== id);
    setTabs(nextTabs);
    setHomaiSelections((prev) => {
      if (!(id in prev)) return prev;
      const updated = { ...prev };
      delete updated[id];
      return updated;
    });
    setHomaiPanels((prev) => removeHomaiTab(prev, id));

    if (ownerWs) {
      const remainingRoot = removeTabFromTree(ownerWs.root, id);
      if (remainingRoot) {
        const remainingIds = collectLeafTabIds(remainingRoot);
        const nextFocus = remainingIds.includes(ownerWs.focusedTabId) && ownerWs.focusedTabId !== id
          ? ownerWs.focusedTabId
          : remainingIds[remainingIds.length - 1];
        setRawWorkspaces((prev) =>
          reconcileWorkspaces(prev, nextTabs).map((ws) =>
            ws.id === ownerWs.id
              ? {
                  ...ws,
                  root: remainingRoot,
                  focusedTabId: nextFocus,
                  title: remainingIds.length === 1 ? undefined : ws.title,
                }
              : ws,
          ),
        );
        setZoomedTabByWorkspace((prev) =>
          prev[ownerWs.id] === id || remainingIds.length <= 1
            ? { ...prev, [ownerWs.id]: null }
            : prev,
        );
        if (id === activeTabRef.current) {
          setActiveWorkspaceId(ownerWs.id);
          setActiveTab(nextFocus);
        }
        return;
      }

      const ownerIdx = currentWorkspaces.findIndex((ws) => ws.id === ownerWs.id);
      const nextWorkspaces = currentWorkspaces.filter((ws) => ws.id !== ownerWs.id);
      setRawWorkspaces(nextWorkspaces);
      setZoomedTabByWorkspace((prev) => {
        if (!(ownerWs.id in prev)) return prev;
        const copy = { ...prev };
        delete copy[ownerWs.id];
        return copy;
      });
      if (ownerWs.id === activeWorkspaceIdRef.current && nextWorkspaces.length > 0) {
        const fallback = nextWorkspaces[ownerIdx - 1] ?? nextWorkspaces[nextWorkspaces.length - 1];
        setActiveWorkspaceId(fallback.id);
        setActiveTab(fallback.focusedTabId);
      }
      return;
    }

    if (id === activeTabRef.current && nextTabs.length) {
      const closedIndex = curr.findIndex((t) => t.id === id);
      const newActive = nextTabs[closedIndex - 1] ?? nextTabs[nextTabs.length - 1];
      setActiveTab(newActive.id);
    }
  };

  const closeWorkspace = (workspaceId: string) => {
    const currentWorkspaces = workspacesRef.current;
    const ws = currentWorkspaces.find((item) => item.id === workspaceId);
    if (!ws) return;
    const leafIds = collectLeafTabIds(ws.root);
    const closableIds = new Set(
      leafIds.filter((id) => tabsRef.current.find((t) => t.id === id)?.closable),
    );
    if (closableIds.size === 0) return;

    const nextTabs = tabsRef.current.filter((t) => !closableIds.has(t.id));
    setTabs(nextTabs);
    setHomaiSelections((prev) => {
      let changed = false;
      const updated = { ...prev };
      for (const id of closableIds) {
        if (id in updated) {
          delete updated[id];
          changed = true;
        }
      }
      return changed ? updated : prev;
    });
    setHomaiPanels((prev) => {
      let next = prev;
      for (const id of closableIds) next = removeHomaiTab(next, id);
      return next;
    });
    const nextWorkspaces = reconcileWorkspaces(
      currentWorkspaces.filter((item) => item.id !== workspaceId || closableIds.size < leafIds.length),
      nextTabs,
    );
    setRawWorkspaces(nextWorkspaces);
    setZoomedTabByWorkspace((prev) => {
      if (!(workspaceId in prev)) return prev;
      const copy = { ...prev };
      delete copy[workspaceId];
      return copy;
    });
    if (workspaceId === activeWorkspaceIdRef.current && nextWorkspaces.length > 0) {
      const closedIdx = currentWorkspaces.findIndex((item) => item.id === workspaceId);
      const fallback = nextWorkspaces[closedIdx - 1] ?? nextWorkspaces[nextWorkspaces.length - 1];
      setActiveWorkspaceId(fallback.id);
      setActiveTab(fallback.focusedTabId);
    }
  };

  const splitPane = async (targetTabId: string, zone: DropZone) => {
    const targetTab = tabsRef.current.find((t) => t.id === targetTabId);
    if (!canSplitTab(targetTab) || !targetTab) return;

    const ws = findWorkspaceByTab(workspacesRef.current, targetTabId);
    if (!ws) return;

    // Ensure the target workspace is visible and has a fresh size measurement.
    const measured = canvasViewportRef.current?.getBoundingClientRect();
    const bounds =
      measured && measured.width > 0 && measured.height > 0
        ? { width: Math.floor(measured.width), height: Math.floor(measured.height) }
        : workspaceSizeRef.current;

    const fit = canFitSplit(
      ws.root,
      targetTabId,
      "terminal",
      zone,
      bounds,
      tabKindByIdRef.current,
    );
    if (!fit.ok) {
      toast.warning("Not enough space to split", {
        description: `Minimum workspace size required: ${fit.requiredWidth}×${fit.requiredHeight}px.`,
      });
      return;
    }

    // Clear zoom so the newly split pane is immediately visible side-by-side.
    setZoomedTabByWorkspace((prev) =>
      prev[ws.id] ? { ...prev, [ws.id]: null } : prev,
    );

    const hostId = getTabHostId(targetTab);
    if (hostId) {
      try {
        const { hosts } = await listHosts();
        const host = hosts.find((h) => h.id === hostId);
        if (host) {
          await openSshTerminal(host, { splitTargetTabId: targetTabId, splitZone: zone });
          return;
        }
      } catch {
        /* Fallback to local terminal below. */
      }
    }

    const suffix = Math.random().toString(36).slice(2, 6);
    const id = `t-terminal-${Date.now()}-${suffix}`;
    const title = targetTab.cwd
      ? targetTab.cwd.split(/[/\\]/).filter(Boolean).pop() || targetTab.cwd
      : "Local Terminal";
    appendTab(
      { id, kind: "terminal", title, closable: true, cwd: targetTab.cwd },
      { splitTargetTabId: targetTabId, splitZone: zone },
    );
  };

  const detachPaneToTab = useCallback((tabId: string) => {
    const sourceWs = findWorkspaceByTab(workspacesRef.current, tabId);
    const result = detachTabToNewWorkspace(workspacesRef.current, tabId);
    if (!result.newWorkspaceId) return;
    setRawWorkspaces(result.workspaces);
    setActiveWorkspaceId(result.newWorkspaceId);
    setActiveTab(tabId);
    setZoomedTabByWorkspace((prev) => {
      if (!sourceWs || !prev[sourceWs.id]) return prev;
      return { ...prev, [sourceWs.id]: null };
    });
  }, []);

  const toggleZoomPane = useCallback((tabId: string) => {
    const ws = findWorkspaceByTab(workspacesRef.current, tabId);
    if (!ws || countLeaves(ws.root) <= 1) return;
    setZoomedTabByWorkspace((prev) => ({
      ...prev,
      [ws.id]: prev[ws.id] === tabId ? null : tabId,
    }));
    focusPane(tabId);
  }, [focusPane]);

  const renameWorkspaceOrTab = (workspaceId: string, title: string) => {
    const ws = workspacesRef.current.find((item) => item.id === workspaceId);
    if (!ws) return;
    const leafIds = collectLeafTabIds(ws.root);
    if (leafIds.length === 1) {
      setTabs((curr) => curr.map((t) => (t.id === leafIds[0] ? { ...t, title } : t)));
    } else {
      setRawWorkspaces((curr) =>
        curr.map((item) => (item.id === workspaceId ? { ...item, title } : item)),
      );
    }
  };

  const reorderWorkspace = (fromWsId: string, toWsId: string) => {
    setRawWorkspaces((curr) => {
      const reconciled = reconcileWorkspaces(curr, tabsRef.current);
      const from = reconciled.findIndex((ws) => ws.id === fromWsId);
      const to = reconciled.findIndex((ws) => ws.id === toWsId);
      if (from === -1 || to === -1 || from === to) return curr;
      const fromClosable = getWorkspaceClosable(reconciled[from], new Map(tabsRef.current.map((t) => [t.id, t])));
      if (!fromClosable) return curr;
      const pinnedCount = reconciled.filter((ws) => !getWorkspaceClosable(ws, new Map(tabsRef.current.map((t) => [t.id, t])))).length;
      if (to < pinnedCount) return curr;
      return arrayMove(reconciled, from, to);
    });
  };

  const computeSplitPreviewAt = useCallback(
    (sourceTabId: string, clientX: number, clientY: number): SplitDragPreview | null => {
      const ws = workspacesRef.current.find((item) => item.id === activeWorkspaceIdRef.current);
      const viewport = canvasViewportRef.current;
      const sourceTab = tabsRef.current.find((t) => t.id === sourceTabId);
      if (!ws || !viewport || !sourceTab || !canSplitTab(sourceTab)) return null;

      // Don't allow dropping onto the pinned Hosts workspace.
      const wsLeafIds = collectLeafTabIds(ws.root);
      if (wsLeafIds.length === 1) {
        const onlyTab = tabsRef.current.find((t) => t.id === wsLeafIds[0]);
        if (!canSplitTab(onlyTab)) return null;
      }

      const vpRect = viewport.getBoundingClientRect();
      if (
        clientX < vpRect.left ||
        clientX > vpRect.right ||
        clientY < vpRect.top ||
        clientY > vpRect.bottom
      ) {
        return null;
      }

      const relX = clientX - vpRect.left + viewport.scrollLeft;
      const relY = clientY - vpRect.top + viewport.scrollTop;

      const layout = activeLayoutRef.current;
      let targetTabId: string | null = null;
      let targetRect: { leafId: string; tabId: string; x: number; y: number; width: number; height: number; minWidth: number; minHeight: number } | null = null;

      if (layout && !activeZoomedTabIdRef.current) {
        for (const rect of layout.paneRects.values()) {
          if (
            relX >= rect.x &&
            relX <= rect.x + rect.width &&
            relY >= rect.y &&
            relY <= rect.y + rect.height
          ) {
            targetTabId = rect.tabId;
            targetRect = rect;
            break;
          }
        }
      } else {
        const singleId = activeZoomedTabIdRef.current ?? ws.focusedTabId ?? wsLeafIds[0];
        if (!singleId) return null;
        targetTabId = singleId;
        targetRect = {
          leafId: `leaf-${singleId}`,
          tabId: singleId,
          x: 0,
          y: 0,
          width: Math.floor(vpRect.width),
          height: Math.floor(vpRect.height),
          minWidth: 0,
          minHeight: 0,
        };
      }

      if (!targetTabId || !targetRect || targetTabId === sourceTabId) return null;

      const zone = resolveDropZone(
        {
          left: targetRect.x,
          top: targetRect.y,
          width: targetRect.width,
          height: targetRect.height,
        },
        relX,
        relY,
      );

      const bounds = { width: Math.floor(vpRect.width), height: Math.floor(vpRect.height) };
      const fit = canFitSplit(
        ws.root,
        targetTabId,
        sourceTab.kind,
        zone,
        bounds,
        tabKindByIdRef.current,
        sourceTabId,
      );

      return {
        sourceTabId,
        targetTabId,
        targetWorkspaceId: ws.id,
        zone,
        targetRect,
        canFit: fit.ok,
        requiredWidth: fit.requiredWidth,
        requiredHeight: fit.requiredHeight,
      };
    },
    [],
  );

  const commitSplitDrop = useCallback((preview: SplitDragPreview) => {
    if (!preview.canFit) {
      toast.warning("Not enough space to split", {
        description: `Minimum workspace size required: ${preview.requiredWidth}×${preview.requiredHeight}px.`,
      });
      return;
    }
    setRawWorkspaces((curr) =>
      moveTabIntoWorkspace(
        reconcileWorkspaces(curr, tabsRef.current),
        preview.sourceTabId,
        preview.targetWorkspaceId,
        preview.targetTabId,
        preview.zone,
      ),
    );
    setZoomedTabByWorkspace((prev) =>
      prev[preview.targetWorkspaceId] ? { ...prev, [preview.targetWorkspaceId]: null } : prev,
    );
    setActiveWorkspaceId(preview.targetWorkspaceId);
    setActiveTab(preview.sourceTabId);
  }, []);

  const handleDividerPointerDown = useCallback(
    (event: React.PointerEvent<HTMLDivElement>, divider: DividerRect) => {
      event.preventDefault();
      event.stopPropagation();
      const wsId = activeWorkspaceIdRef.current;
      const isHorizontal = divider.direction === "horizontal";
      const startPos = isHorizontal ? event.clientX : event.clientY;
      const available = Math.max(1, divider.containerSize - SPLIT_DIVIDER_SIZE);
      const startFirst = divider.firstSize;
      const minFirst = divider.firstMin;
      const maxFirst = Math.max(minFirst, available - divider.secondMin);

      setActiveDividerId(divider.branchId);
      document.body.style.cursor = isHorizontal ? "col-resize" : "row-resize";
      document.body.style.userSelect = "none";

      let rafId: number | null = null;
      let pendingRatio: number | null = null;

      const applyRatio = (ratio: number) => {
        setRawWorkspaces((curr) => {
          let changed = false;
          const next = curr.map((ws) => {
            if (ws.id !== wsId) return ws;
            const nextRoot = updateBranchRatio(ws.root, divider.branchId, ratio);
            if (nextRoot === ws.root) return ws;
            changed = true;
            return { ...ws, root: nextRoot };
          });
          return changed ? next : curr;
        });
      };

      const onMove = (mv: PointerEvent) => {
        const delta = (isHorizontal ? mv.clientX : mv.clientY) - startPos;
        const clampedFirst = Math.min(maxFirst, Math.max(minFirst, startFirst + delta));
        pendingRatio = clampedFirst / available;
        if (rafId === null) {
          rafId = requestAnimationFrame(() => {
            rafId = null;
            if (pendingRatio === null) return;
            const ratio = pendingRatio;
            pendingRatio = null;
            applyRatio(ratio);
          });
        }
      };

      const cleanup = (flushPending: boolean) => {
        if (rafId !== null) {
          cancelAnimationFrame(rafId);
          rafId = null;
        }
        if (flushPending && pendingRatio !== null) {
          const ratio = pendingRatio;
          pendingRatio = null;
          applyRatio(ratio);
        } else {
          pendingRatio = null;
        }
        setActiveDividerId(null);
        document.body.style.cursor = "";
        document.body.style.userSelect = "";
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        window.removeEventListener("pointercancel", onCancel);
        window.removeEventListener("blur", onCancel);
      };

      const onUp = () => cleanup(true);
      const onCancel = () => cleanup(false);

      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
      window.addEventListener("pointercancel", onCancel);
      window.addEventListener("blur", onCancel);
    },
    [],
  );

  const startPaneHeaderDrag = useCallback(
    (tabId: string, event: React.PointerEvent<HTMLDivElement>) => {
      const startX = event.clientX;
      const startY = event.clientY;
      let dragging = false;

      const cleanup = () => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        window.removeEventListener("pointercancel", onCancel);
        window.removeEventListener("blur", onCancel);
        window.removeEventListener("keydown", onKeyDown);
        updateSplitDragPreview(null);
        updateDragGhost(null);
        document.body.style.cursor = "";
        document.body.style.userSelect = "";
      };

      const onCancel = () => {
        cleanup();
      };

      const onKeyDown = (ke: KeyboardEvent) => {
        if (ke.key === "Escape") {
          cleanup();
        }
      };

      const onMove = (mv: PointerEvent) => {
        if (!dragging) {
          const dist = Math.hypot(mv.clientX - startX, mv.clientY - startY);
          if (dist < 6) return;
          dragging = true;
          document.body.style.cursor = "grabbing";
          document.body.style.userSelect = "none";
        }

        const tab = tabsRef.current.find((t) => t.id === tabId);
        const titleBarBottom = titleBarRef.current?.getBoundingClientRect().bottom ?? 44;

        if (mv.clientY <= titleBarBottom) {
          updateSplitDragPreview(null);
          updateDragGhost({
            tab,
            title: tab?.title ?? "Pane",
            x: mv.clientX,
            y: mv.clientY,
            hint: "Detach to tab",
            canFit: true,
          });
          return;
        }

        const preview = computeSplitPreviewAt(tabId, mv.clientX, mv.clientY);
        updateSplitDragPreview(preview);
        updateDragGhost({
          tab,
          title: tab?.title ?? "Pane",
          x: mv.clientX,
          y: mv.clientY,
          hint: preview
            ? preview.canFit
              ? `Split ${preview.zone}`
              : "Too small"
            : undefined,
          canFit: preview ? preview.canFit : true,
        });
      };

      const onUp = (up: PointerEvent) => {
        const preview = splitDragPreviewRef.current;
        const titleBarBottom = titleBarRef.current?.getBoundingClientRect().bottom ?? 44;
        const wasDragging = dragging;
        cleanup();
        if (!wasDragging) return;
        if (up.clientY <= titleBarBottom) {
          detachPaneToTab(tabId);
        } else if (preview) {
          commitSplitDrop(preview);
        }
      };

      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
      window.addEventListener("pointercancel", onCancel);
      window.addEventListener("blur", onCancel);
      window.addEventListener("keydown", onKeyDown);
    },
    [commitSplitDrop, computeSplitPreviewAt, detachPaneToTab, updateDragGhost, updateSplitDragPreview],
  );

  const updateTabSession = useCallback((tabId: string, sessionId: string) => {
    setTabs((curr) =>
      curr.map((t) =>
        t.id === tabId && t.sessionId !== sessionId ? { ...t, sessionId } : t
      )
    );
  }, []);

  useEffect(() => {
    const refreshVault = () =>
      vaultStatus()
        .then((status: VaultStatus) => {
          setVaultInfo({ initialized: status.initialized, unlocked: status.unlocked });
          if (status.unlocked) {
            pushSyncSettingsCache();
          }
        })
        .catch(console.error);

    void refreshVault();

    // Backend locks the vault on screen lock (per policy); re-gate immediately.
    const unlistenPromise = subscribe("vault-locked", () => {
      setVaultInfo((prev) => ({ initialized: prev?.initialized ?? true, unlocked: false }));
    });

    // Fallback: re-check status whenever the window regains focus, so returning
    // from a locked screen re-gates even if the event was missed.
    const onFocus = () => void refreshVault();
    window.addEventListener("focus", onFocus);

    return () => {
      void unlistenPromise.then((un) => un());
      window.removeEventListener("focus", onFocus);
    };
  }, []);

  const [mainWindowOpacity, setMainWindowOpacity] = useState(0.7);

  useEffect(() => {
    if (variant === "main") {
      const loadOpacity = () => {
        try {
          const stored = localStorage.getItem("termifai:main-window-opacity");
          setMainWindowOpacity(stored ? parseFloat(stored) : 0.7);
        } catch {
          setMainWindowOpacity(0.7);
        }
      };
      loadOpacity();

      const unlistenPromise = subscribe<number>("main-window:opacity-changed", (event) => {
        setMainWindowOpacity(event.payload);
      });

      const targets = [
        document.documentElement,
        document.body,
        document.getElementById("root"),
      ].filter((el): el is HTMLElement => el !== null);
      const previous = targets.map((el) => el.style.backgroundColor);
      targets.forEach((el) => (el.style.backgroundColor = "transparent"));

      return () => {
        void unlistenPromise.then((un) => un());
        targets.forEach((el, i) => (el.style.backgroundColor = previous[i]));
      };
    }
  }, [variant]);

  useEffect(() => {
    newTabRef.current = newTab;
    duplicateTabRef.current = duplicateTab;
    splitPaneRef.current = splitPane;
  });

  const activeTabRef = useRef(activeTab);
  const tabsRef = useRef(tabs);
  useEffect(() => {
    activeTabRef.current = activeTab;
    tabsRef.current = tabs;
  });

  useEffect(() => {
    let destroyed = false;
    let unlistenShortcuts: (() => void) | null = null;
    let unlistenMenuNewTerminal: (() => void) | null = null;

    const applyShortcuts = (next: ShortcutMap) => {
      shortcutsRef.current = next;
      setShortcuts(next);
    };
    const onStorageChanged = (event: StorageEvent) => {
      if (event.key === shortcutsStorageKey) {
        applyShortcuts(loadShortcuts());
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      const isEditable =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.isContentEditable;
      const isXtermInput = Boolean(target?.closest(".xterm"));

      if (isEditable && !isXtermInput) return;

      const shortcuts = shortcutsRef.current;

      if (isShortcutMatch(event, shortcuts["new-terminal"])) {
        event.preventDefault();
        newTabRef.current("terminal");
      } else if (isShortcutMatch(event, shortcuts["duplicate-tab"])) {
        event.preventDefault();
        if (!event.repeat) {
          void duplicateTabRef.current(activeTabRef.current);
        }
      } else if (isShortcutMatch(event, shortcuts["split-horizontal"])) {
        event.preventDefault();
        if (!event.repeat) {
          void splitPaneRef.current(activeTabRef.current, "right");
        }
      } else if (isShortcutMatch(event, shortcuts["split-vertical"])) {
        event.preventDefault();
        if (!event.repeat) {
          void splitPaneRef.current(activeTabRef.current, "bottom");
        }
      } else if (isShortcutMatch(event, shortcuts["close-tab"])) {
        event.preventDefault();
        closeTab(activeTabRef.current);
      } else if (isShortcutMatch(event, shortcuts["next-tab"])) {
        event.preventDefault();
        const wsList = workspacesRef.current;
        const index = wsList.findIndex((item) => item.id === activeWorkspaceIdRef.current);
        const next = wsList[(index + 1) % wsList.length];
        if (next) selectWorkspace(next.id);
      } else if (isShortcutMatch(event, shortcuts["previous-tab"])) {
        event.preventDefault();
        const wsList = workspacesRef.current;
        const index = wsList.findIndex((item) => item.id === activeWorkspaceIdRef.current);
        const previous = wsList[(index - 1 + wsList.length) % wsList.length];
        if (previous) selectWorkspace(previous.id);
      } else if (isShortcutMatch(event, shortcuts["open-settings"])) {
        event.preventDefault();
        openSettingsWindow().catch((err) =>
          console.error("open_settings_window failed:", err)
        );
      } else if (isShortcutMatch(event, shortcuts["lock-vault"])) {
        event.preventDefault();
        vaultLock().catch((err) => console.error("vault_lock failed:", err));
      } else if (
        // Skip while focus is inside the terminal: Ctrl+Q/Ctrl+S are XON/XOFF
        // flow-control bytes shells and TUI apps rely on, so we only treat
        // them as app shortcuts outside of xterm.
        platform === "linux" &&
        !isXtermInput &&
        event.ctrlKey &&
        !event.altKey &&
        !event.shiftKey &&
        !event.metaKey &&
        event.code === "KeyQ"
      ) {
        event.preventDefault();
        void quitApp();
      } else if (
        platform === "linux" &&
        !isXtermInput &&
        event.ctrlKey &&
        event.altKey &&
        !event.shiftKey &&
        !event.metaKey &&
        event.code === "KeyQ"
      ) {
        event.preventDefault();
        void forceQuitApp();
      }
    };

    window.addEventListener("storage", onStorageChanged);
    window.addEventListener("keydown", onKeyDown);

    subscribe<ShortcutMap>(shortcutsChangedEvent, (event) => {
      applyShortcuts(event.payload);
    })
      .then((unlisten) => {
        if (destroyed) { unlisten(); return; }
        unlistenShortcuts = unlisten;
      })
      .catch(() => {});

    // The macOS menu event broadcasts to every window; only the main shell
    // should react, or a quick-terminal shell would also grow a tab.
    if (variant === "main") {
      subscribe("menu-new-terminal", () => {
        newTabRef.current("terminal");
      })
        .then((unlisten) => {
          if (destroyed) { unlisten(); return; }
          unlistenMenuNewTerminal = unlisten;
        })
        .catch(() => {});
    }

    return () => {
      destroyed = true;
      window.removeEventListener("storage", onStorageChanged);
      window.removeEventListener("keydown", onKeyDown);
      unlistenShortcuts?.();
      unlistenMenuNewTerminal?.();
    };
  }, []);

  const activeTabObj = tabs.find((item) => item.id === activeTab);
  const canUseHomai = canTabUseHomai(activeTabObj);
  const activeHomaiOpen = canUseHomai && isHomaiTabOpen(homaiPanels, activeTab);
  const glassClasses = variant === "main" ? "qt-glass" : "";
  const alphaStyle = variant === "main" ? { ["--qt-alpha" as string]: mainWindowOpacity } : {};

  return (
    <div
      className={`flex flex-col bg-background text-foreground ${glassClasses} ${
        variant === "quick-terminal" ? "h-full w-full" : "h-screen w-screen"
      }`}
      style={alphaStyle}
    >
      <TitleBar
        barRef={titleBarRef}
        tabs={tabs}
        tabsById={tabsById}
        workspaces={workspaces}
        activeWorkspaceId={activeWorkspace?.id ?? activeWorkspaceId}
        activeTab={activeTab}
        homaiPanels={homaiPanels}
        onToggleAi={() => {
          if (!canUseHomai) return;
          if (activeHomaiOpen) closeHomaiForTab(activeTab);
          else openHomaiForTab(activeTab);
        }}
        aiOpen={activeHomaiOpen}
        canUseHomai={canUseHomai}
        onSelectWorkspace={selectWorkspace}
        onSelectTab={selectTabOrWorkspace}
        onCloseWorkspace={closeWorkspace}
        onCloseTab={closeTab}
        onNew={newTab}
        onDuplicate={(tabId) => void duplicateTab(tabId)}
        onSplitRight={(tabId) => void splitPane(tabId, "right")}
        onSplitDown={(tabId) => void splitPane(tabId, "bottom")}
        onOpenSftp={(tabId) => void openSftpForTab(tabId)}
        onOpenDashboard={(tabId) => void openDashboardForTab(tabId)}
        onOpenSettings={(tabId) => void openSettingsForTab(tabId)}
        shortcuts={shortcuts}
        onRenameWorkspace={renameWorkspaceOrTab}
        onReorderWorkspace={reorderWorkspace}
        computeSplitPreviewAt={computeSplitPreviewAt}
        onSplitPreviewChange={updateSplitDragPreview}
        onDragGhostChange={updateDragGhost}
        onCommitSplitDrop={commitSplitDrop}
        platform={platform}
        variant={variant}
        onRequestClose={onRequestClose}
        quickTerminalEdge={quickTerminalEdge}
        transparentBg={variant === "quick-terminal" || (variant === "main" && mainWindowOpacity < 1.0)}
        hasVisibleUpdate={hasVisibleUpdate}
        onCheckUpdates={() => {
          handleOpenUpdateDialog();
          handleCheckForUpdates(true);
        }}
      />


      <div className="flex min-h-0 flex-1">
        {/* Flat zero-remount workspace canvas: every tab stays mounted at the same React depth
            whether standalone, hidden, or nested inside an arbitrary split grid. */}
        <div
          ref={canvasViewportRef}
          className="relative min-h-0 min-w-0 flex-1 overflow-auto"
        >
          <div
            className="relative"
            style={{
              width:
                activeLayout && !activeZoomedTabId && activeLayout.canvasWidth > workspaceSize.width
                  ? `${activeLayout.canvasWidth}px`
                  : "100%",
              height:
                activeLayout && !activeZoomedTabId && activeLayout.canvasHeight > workspaceSize.height
                  ? `${activeLayout.canvasHeight}px`
                  : "100%",
              minWidth: "100%",
              minHeight: "100%",
            }}
          >
            {tabs.map((t) => {
              const isInActiveWs = activeWorkspaceLeafIds.has(t.id);
              const rect = activeLayout?.paneRects.get(t.id);
              const isZoomedThis = activeZoomedTabId === t.id;
              const isZoomedOther = Boolean(activeZoomedTabId && !isZoomedThis && isInActiveWs);
              const isSinglePane = activeWorkspacePaneCount <= 1;
              const isVisible =
                isInActiveWs && !isZoomedOther && (isSinglePane || isZoomedThis || Boolean(rect));
              const isFocused = isVisible && t.id === activeTab;
              const showPaneHeader = isVisible && !isSinglePane;

              const paneStyle: React.CSSProperties = !isVisible
                ? { display: "none" }
                : isSinglePane || isZoomedThis || !rect
                  ? { display: "flex", position: "absolute", inset: 0 }
                  : {
                      display: "flex",
                      position: "absolute",
                      left: rect.x,
                      top: rect.y,
                      width: rect.width,
                      height: rect.height,
                    };

              return (
                <div
                  key={t.id}
                  data-pane-tab-id={t.id}
                  style={paneStyle}
                  onMouseDownCapture={() => {
                    if (isVisible && t.id !== activeTab) focusPane(t.id);
                  }}
                  className={[
                    "@container min-h-0 min-w-0 flex-col overflow-hidden bg-background",
                    variant === "main" && mainWindowOpacity < 1.0 ? "bg-transparent" : "",
                    showPaneHeader && isFocused
                      ? "z-10 ring-1 ring-inset ring-primary/55"
                      : "",
                  ].join(" ")}
                >
                  {showPaneHeader && (
                    <SplitPaneHeader
                      key="pane-header"
                      tab={t}
                      focused={isFocused}
                      homaiOpen={canTabUseHomai(t) && isHomaiTabOpen(homaiPanels, t.id)}
                      zoomed={isZoomedThis}
                      onFocus={() => focusPane(t.id)}
                      onSplitRight={() => void splitPane(t.id, "right")}
                      onSplitDown={() => void splitPane(t.id, "bottom")}
                      onDetach={() => detachPaneToTab(t.id)}
                      onToggleZoom={() => toggleZoomPane(t.id)}
                      onClose={() => closeTab(t.id)}
                      onStartDrag={(event) => startPaneHeaderDrag(t.id, event)}
                    />
                  )}
                  <div key="pane-content" className="flex min-h-0 min-w-0 flex-1">
                    {t.kind === "terminal" && (
                      <TerminalWithFloatingSftp
                        tab={t}
                        suppressAutoFocus={isHomaiTabOpen(homaiPanels, t.id)}
                        focusRequest={terminalFocusRequest}
                        onAskHomai={(text) => {
                          setHomaiSelections((value) => ({
                            ...value,
                            [t.id]:
                              text.length > 16384
                                ? `${text.slice(0, 16384)}\n[Selection truncated to 16384 characters]`
                                : text,
                          }));
                          openHomaiForTab(t.id);
                        }}
                        isActive={isFocused}
                        isVisible={isVisible}
                        onClose={() => closeTab(t.id)}
                        onSessionCreated={(sid) => updateTabSession(t.id, sid)}
                        owner={variant}
                        transparentBackground={
                          variant === "quick-terminal" ||
                          (variant === "main" && mainWindowOpacity < 1.0)
                        }
                      />
                    )}
                    {t.kind === "vaults" &&
                      (vaultInfo && !vaultInfo.unlocked ? (
                        <VaultGate
                          initialized={vaultInfo.initialized}
                          active={isVisible}
                          onUnlocked={() => setVaultInfo({ initialized: true, unlocked: true })}
                        />
                      ) : (
                        <>
                          <Sidebar
                            active={activeSidebar}
                            onChange={setActiveSidebar}
                            variant={variant}
                            updaterStatus={updaterStatus}
                            onOpenUpdateDialog={handleOpenUpdateDialog}
                          />
                          <main className="flex min-w-0 flex-1 flex-col">
                            {activeSidebar === "dashboard" && (
                              <DashboardView onOpenHostTab={openHostDashboardTab} />
                            )}
                            {activeSidebar === "hosts" && (
                              <HostsView
                                onNewTerminal={() => newTab("terminal")}
                                onNewSftp={(host?) => openSftpSession(host)}
                                onConnectHost={(host) => void openSshTerminal(host)}
                                onOpenDashboard={openHostDashboardTab}
                                onOpenProviders={() => setActiveSidebar("providers")}
                              />
                            )}
                            {activeSidebar === "providers" && <ProvidersView />}
                            {activeSidebar === "port-forwarding" && <PortForwardingView />}
                            {activeSidebar === "snippets" && <SnippetsView />}
                            {activeSidebar === "ssh-keys" && <SshKeysView />}
                            {activeSidebar === "logs" && (
                              <EmptyState
                                icon={ClipboardList}
                                title="Connection logs"
                                subtitle="Audit of recent sessions, transfers and tunnels."
                              />
                            )}
                          </main>
                        </>
                      ))}
                    {t.kind === "sftp" && (
                      <SftpView tab={t} isActive={isFocused} isVisible={isVisible} owner={variant} />
                    )}
                    {t.kind === "dashboard" && t.dashboardHostId && (
                      <HostDashboardTabView
                        hostId={t.dashboardHostId}
                        initialHost={t.dashboardHost}
                        onClose={() => closeTab(t.id)}
                      />
                    )}
                  </div>
                </div>
              );
            })}

            {/* Interactive split resize dividers */}
            {!activeZoomedTabId &&
              activeLayout?.dividers.map((divider) => (
                <SplitDivider
                  key={divider.branchId}
                  divider={divider}
                  active={activeDividerId === divider.branchId}
                  onPointerDown={handleDividerPointerDown}
                />
              ))}

            {/* Drop zone preview while dragging a tab or pane */}
            {splitDragPreview && <SplitDropOverlay preview={splitDragPreview} />}
          </div>
        </div>

        {/* Homai assistant docks beside the active workspace so narrow split panes stay usable */}
        {tabs.map((t) =>
          canTabUseHomai(t) && isHomaiTabMounted(homaiPanels, t.id) ? (
            <HomaiMemoryPanel
              key={`homai-${t.id}`}
              isVisible={
                isHomaiTabOpen(homaiPanels, t.id) &&
                activeWorkspaceLeafIds.has(t.id) &&
                t.id === activeTab
              }
              sessionId={t.kind === "terminal" ? t.sessionId : undefined}
              selection={t.kind === "terminal" ? homaiSelections[t.id] : undefined}
              onClearSelection={() => {
                if (t.kind !== "terminal") return;
                setHomaiSelections((value) => {
                  if (value[t.id] !== homaiSelections[t.id]) return value;
                  const updated = { ...value };
                  delete updated[t.id];
                  return updated;
                });
              }}
              hostId={t.kind === "terminal" ? t.hostId : undefined}
              label={
                t.kind === "terminal"
                  ? t.connectionTitle || t.title || "Local terminal"
                  : t.title || "Termifai"
              }
              onClosePanel={() => closeHomaiForTab(t.id)}
              onOpenSettings={() => void openSettingsWindow("ai")}
            />
          ) : null,
        )}
      </div>

      {dragGhost && (
        <TabDragGhost
          ghostRef={dragGhostElRef}
          tab={dragGhost.tab}
          title={dragGhost.title}
          x={dragGhostPosRef.current.x}
          y={dragGhostPosRef.current.y}
          hint={dragGhost.hint}
          canFit={dragGhost.canFit}
          isGrid={dragGhost.isGrid}
        />
      )}

      {editingHostModal && (
        <HostModal
          groups={editingHostModal.groups}
          existingTags={editingHostModal.existingTags}
          defaultGroupId={editingHostModal.host.groupId ?? null}
          host={editingHostModal.host}
          onClose={() => setEditingHostModal(null)}
          onSubmit={(h) => void handleSaveEditedHost(h)}
        />
      )}

      <OtpChallengeModal />
      {variant === "main" && (
        <UpdateDialog
          open={updateDialogOpen}
          status={updaterStatus}
          onClose={() => setUpdateDialogOpen(false)}
          onCheckAgain={() => handleCheckForUpdates(true)}
          onInstallAndRestart={handleInstallAndRestart}
          onDownload={handleDownloadUpdate}
          onSkipVersion={handleSkipVersion}
          onOpenReleasePage={handleOpenReleasePage}
        />
      )}
    </div>
  );
}

/* ---------------- Title bar with tabs ---------------- */

function TitleBar({
  barRef,
  onToggleAi,
  aiOpen,
  canUseHomai,
  tabs,
  tabsById,
  workspaces,
  activeWorkspaceId,
  activeTab,
  homaiPanels,
  shortcuts,
  onSelectWorkspace,
  onSelectTab,
  onCloseWorkspace,
  onCloseTab,
  onNew,
  onDuplicate,
  onSplitRight,
  onSplitDown,
  onOpenSftp,
  onOpenDashboard,
  onOpenSettings,
  onRenameWorkspace,
  onReorderWorkspace,
  computeSplitPreviewAt,
  onSplitPreviewChange,
  onDragGhostChange,
  onCommitSplitDrop,
  platform,
  variant,
  onRequestClose,
  quickTerminalEdge,
  transparentBg,
  hasVisibleUpdate,
  onCheckUpdates,
}: {
  barRef: React.RefObject<HTMLDivElement | null>;
  onToggleAi: () => void;
  aiOpen: boolean;
  canUseHomai: boolean;
  tabs: AppTab[];
  tabsById: ReadonlyMap<string, AppTab>;
  workspaces: Workspace[];
  activeWorkspaceId: string;
  activeTab: string;
  homaiPanels: HomaiTabPanels;
  shortcuts: ShortcutMap;
  onSelectWorkspace: (workspaceId: string) => void;
  onSelectTab: (tabId: string) => void;
  onCloseWorkspace: (workspaceId: string) => void;
  onCloseTab: (tabId: string) => void;
  onNew: (kind: TabKind) => void;
  onDuplicate: (tabId: string) => void;
  onSplitRight: (tabId: string) => void;
  onSplitDown: (tabId: string) => void;
  onOpenSftp: (tabId: string) => void;
  onOpenDashboard: (tabId: string) => void;
  onOpenSettings: (tabId: string) => void;
  onRenameWorkspace: (workspaceId: string, title: string) => void;
  onReorderWorkspace: (fromWsId: string, toWsId: string) => void;
  computeSplitPreviewAt: (
    sourceTabId: string,
    clientX: number,
    clientY: number,
  ) => SplitDragPreview | null;
  onSplitPreviewChange: (preview: SplitDragPreview | null) => void;
  onDragGhostChange: (
    ghost: {
      tab?: AppTab;
      title: string;
      x: number;
      y: number;
      hint?: string;
      canFit?: boolean;
      isGrid?: boolean;
    } | null,
  ) => void;
  onCommitSplitDrop: (preview: SplitDragPreview) => void;
  platform: string;
  variant: "main" | "quick-terminal";
  onRequestClose?: () => void;
  quickTerminalEdge?: QuickTerminalEdge;
  transparentBg?: boolean;
  hasVisibleUpdate?: boolean;
  onCheckUpdates?: () => void;
}) {
  const isQuickTerminal = variant === "quick-terminal";
  const win = getCurrentWindow();
  const [isQuickTerminalPinned, setIsQuickTerminalPinned] = useState(true);
  const QuickTerminalHideIcon = {
    top: PanelTopClose,
    bottom: PanelBottomClose,
    left: PanelLeftClose,
    right: PanelRightClose,
  }[quickTerminalEdge ?? "top"];
  const dragRegion = isQuickTerminal ? {} : { "data-tauri-drag-region": true };

  const sensors = useSensors(
    useSensor(PointerSensor, TAB_POINTER_SENSOR_OPTIONS),
  );

  // Track pointer position during an active tab drag so dragging a single tab
  // downward out of the tab bar turns into a split drop into the active workspace.
  const activeDragCleanupRef = useRef<(() => void) | null>(null);
  const lastPreviewRef = useRef<SplitDragPreview | null>(null);
  const pointerOutsideBarRef = useRef(false);
  const workspacesRef = useRef(workspaces);
  const tabsByIdRef = useRef(tabsById);
  const computeSplitPreviewAtRef = useRef(computeSplitPreviewAt);
  const onCommitSplitDropRef = useRef(onCommitSplitDrop);
  const onReorderWorkspaceRef = useRef(onReorderWorkspace);
  useEffect(() => {
    workspacesRef.current = workspaces;
    tabsByIdRef.current = tabsById;
    computeSplitPreviewAtRef.current = computeSplitPreviewAt;
    onCommitSplitDropRef.current = onCommitSplitDrop;
    onReorderWorkspaceRef.current = onReorderWorkspace;
  });

  const clearActiveDragTracking = useCallback(() => {
    activeDragCleanupRef.current?.();
    activeDragCleanupRef.current = null;
    lastPreviewRef.current = null;
    pointerOutsideBarRef.current = false;
    onSplitPreviewChange(null);
    onDragGhostChange(null);
  }, [onDragGhostChange, onSplitPreviewChange]);

  useEffect(() => () => clearActiveDragTracking(), [clearActiveDragTracking]);

  // On macOS the green zoom button also enters native fullscreen, which hides the
  // traffic lights — collapse their reserved space then so tabs don't sit in a gap.
  const [isFullscreen, setIsFullscreen] = useState(false);
  useEffect(() => {
    if (platform !== "macos") return;
    const win = getCurrentWindow();
    void win.isFullscreen().then(setIsFullscreen);
    let unlisten: (() => void) | undefined;
    void win.onResized(() => { void win.isFullscreen().then(setIsFullscreen); }).then((fn) => { unlisten = fn; });
    return () => unlisten?.();
  }, [platform]);

  useEffect(() => {
    if (!isQuickTerminal) return;
    void win.isAlwaysOnTop().then(setIsQuickTerminalPinned).catch((error) => {
      console.error("Failed to read Quick Terminal pin state", error);
    });
  }, [isQuickTerminal, win]);

  const toggleQuickTerminalPin = () => {
    const next = !isQuickTerminalPinned;
    void win.setAlwaysOnTop(next).then(() => {
      setIsQuickTerminalPinned(next);
    }).catch((error) => {
      console.error("Failed to change Quick Terminal pin state", error);
    });
  };

  const handleDragStart = useCallback(
    (event: { active: { id: string | number } }) => {
      clearActiveDragTracking();
      const wsId = String(event.active.id);
      const ws = workspacesRef.current.find((item) => item.id === wsId);
      if (!ws) return;
      const leafIds = collectLeafTabIds(ws.root);
      if (leafIds.length !== 1) return;
      const sourceTabId = leafIds[0];
      const sourceTab = tabsByIdRef.current.get(sourceTabId);
      if (!canSplitTab(sourceTab)) return;

      const onMove = (mv: PointerEvent) => {
        const barBottom = barRef.current?.getBoundingClientRect().bottom ?? 44;
        const outside = mv.clientY > barBottom + 6;
        pointerOutsideBarRef.current = outside;
        if (!outside) {
          lastPreviewRef.current = null;
          onSplitPreviewChange(null);
          onDragGhostChange(null);
          return;
        }

        const preview = computeSplitPreviewAtRef.current(sourceTabId, mv.clientX, mv.clientY);
        lastPreviewRef.current = preview;
        onSplitPreviewChange(preview);
        onDragGhostChange({
          tab: sourceTab,
          title: sourceTab?.title ?? "Tab",
          x: mv.clientX,
          y: mv.clientY,
          hint: preview
            ? preview.canFit
              ? `Split ${preview.zone}`
              : "Too small"
            : undefined,
          canFit: preview ? preview.canFit : true,
        });
      };

      const onAbort = () => {
        clearActiveDragTracking();
      };

      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointercancel", onAbort);
      window.addEventListener("blur", onAbort);
      activeDragCleanupRef.current = () => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointercancel", onAbort);
        window.removeEventListener("blur", onAbort);
      };
    },
    [barRef, clearActiveDragTracking, onDragGhostChange, onSplitPreviewChange],
  );

  const handleDragEnd = useCallback(
    (e: DragEndEvent) => {
      const preview = lastPreviewRef.current;
      const wasOutsideBar = pointerOutsideBarRef.current;
      clearActiveDragTracking();

      if (wasOutsideBar) {
        if (preview) onCommitSplitDropRef.current(preview);
        return;
      }

      const { active, over } = e;
      if (!over || active.id === over.id) return;
      onReorderWorkspaceRef.current(String(active.id), String(over.id));
    },
    [clearActiveDragTracking],
  );

  const handleDragCancel = useCallback(() => {
    clearActiveDragTracking();
  }, [clearActiveDragTracking]);

  const pinnedWorkspaces = useMemo(
    () => workspaces.filter((ws) => !getWorkspaceClosable(ws, tabsById)),
    [workspaces, tabsById],
  );
  const closableWorkspaces = useMemo(
    () => workspaces.filter((ws) => getWorkspaceClosable(ws, tabsById)),
    [workspaces, tabsById],
  );
  const closableWorkspaceIds = useMemo(
    () => closableWorkspaces.map((ws) => ws.id),
    [closableWorkspaces],
  );
  const carouselRef = useRef<HTMLDivElement | null>(null);
  const carouselTrackRef = useRef<HTMLDivElement | null>(null);
  const [tabsOverflow, setTabsOverflow] = useState(false);
  const [canScrollLeft, setCanScrollLeft] = useState(false);
  const [canScrollRight, setCanScrollRight] = useState(false);

  const updateCarouselState = useCallback(() => {
    const viewport = carouselRef.current;
    if (!viewport) return;
    const overflowing = viewport.scrollWidth > viewport.clientWidth + 1;
    const maxScroll = Math.max(0, viewport.scrollWidth - viewport.clientWidth);
    setTabsOverflow(overflowing);
    setCanScrollLeft(overflowing && viewport.scrollLeft > 1);
    setCanScrollRight(overflowing && viewport.scrollLeft < maxScroll - 1);
  }, []);

  useEffect(() => {
    const viewport = carouselRef.current;
    const track = carouselTrackRef.current;
    if (!viewport || !track) return;

    const observer = new ResizeObserver(updateCarouselState);
    observer.observe(viewport);
    observer.observe(track);
    updateCarouselState();
    return () => observer.disconnect();
  }, [updateCarouselState]);

  useEffect(() => {
    const frame = requestAnimationFrame(() => {
      updateCarouselState();
      const viewport = carouselRef.current;
      const active = carouselTrackRef.current?.querySelector(
        `[data-tab-id="${activeWorkspaceId}"]`
      ) as HTMLElement | null;
      if (!viewport || !active) return;

      // تب فعال همیشه باید داخل قاب carousel دیده بشه، حتی اگه با shortcut عوض شده.
      const viewportRect = viewport.getBoundingClientRect();
      const activeRect = active.getBoundingClientRect();
      if (activeRect.left < viewportRect.left) {
        viewport.scrollBy({ left: activeRect.left - viewportRect.left - 4, behavior: "smooth" });
      } else if (activeRect.right > viewportRect.right) {
        viewport.scrollBy({ left: activeRect.right - viewportRect.right + 4, behavior: "smooth" });
      }
    });
    return () => cancelAnimationFrame(frame);
  }, [activeWorkspaceId, workspaces, tabs, updateCarouselState]);

  const scrollTabs = (direction: -1 | 1) => {
    const viewport = carouselRef.current;
    if (!viewport) return;
    viewport.scrollBy({
      left: direction * Math.max(160, Math.round(viewport.clientWidth * 0.7)),
      behavior: "smooth",
    });
  };

  return (
    <div
      ref={barRef}
      className={`flex h-11 shrink-0 items-center border-b border-border select-none ${
        transparentBg ? "bg-transparent" : "bg-[var(--color-surface)]"
      }`}
      {...dragRegion}
    >
      {/* Space for native macOS traffic lights — collapses in fullscreen, where they hide */}
      {!isQuickTerminal && platform === "macos" && (
        <div
          className="h-full shrink-0 flex items-center overflow-hidden transition-[width] duration-200"
          style={{ width: isFullscreen ? 0 : 80 }}
        />
      )}
      {(isQuickTerminal || platform !== "macos") && <div className="w-3 h-full shrink-0" />}

      {isQuickTerminal && (
        <button
          type="button"
          onClick={toggleQuickTerminalPin}
          title={isQuickTerminalPinned ? "Unpin Quick Terminal" : "Pin Quick Terminal"}
          aria-label={isQuickTerminalPinned ? "Unpin Quick Terminal" : "Pin Quick Terminal"}
          className={`mr-1 flex h-8 w-8 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-[var(--color-surface-2)] hover:text-foreground ${
            isQuickTerminalPinned ? "text-[var(--color-brand-green)]" : ""
          }`}
        >
          {isQuickTerminalPinned ? <Pin className="h-4 w-4" /> : <PinOff className="h-4 w-4" />}
        </button>
      )}

      <div className="flex h-full min-w-0 flex-1 items-end gap-0.5 pl-1" {...dragRegion}>
        {tabsOverflow && (
          <button
            type="button"
            onClick={() => scrollTabs(-1)}
            disabled={!canScrollLeft}
            className="self-center flex h-8 w-7 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-[var(--color-surface-2)] hover:text-foreground disabled:opacity-30 disabled:hover:bg-transparent"
            aria-label="Scroll tabs left"
          >
            <ChevronLeft className="h-4 w-4" />
          </button>
        )}

        <div
          ref={carouselRef}
          onScroll={updateCarouselState}
          onWheel={(event) => {
            if (!tabsOverflow) return;
            const viewport = carouselRef.current;
            if (!viewport) return;
            const delta = Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY;
            if (delta) viewport.scrollLeft += delta;
          }}
          className="h-full min-w-0 flex-1 overflow-hidden"
          aria-label="Open tabs carousel"
        >
          <div
            ref={carouselTrackRef}
            className="flex h-full w-max min-w-full items-end gap-1"
            {...dragRegion}
          >
            {/* تب Hosts پین شده و وارد drag-and-drop نمی‌شه */}
            {pinnedWorkspaces.map((ws) => {
              const leafIds = collectLeafTabIds(ws.root);
              const focusTab = tabsById.get(ws.focusedTabId) ?? tabsById.get(leafIds[0]);
              if (!focusTab) return null;
              return (
                <BaseTabChip
                  key={ws.id}
                  chipId={ws.id}
                  tab={focusTab}
                  displayTitle={getWorkspaceDisplayTitle(ws, tabsById)}
                  paneCount={leafIds.length}
                  splitSummary={getWorkspaceSplitSummary(ws)}
                  closable={false}
                  active={ws.id === activeWorkspaceId}
                  homaiOpen={leafIds.some(
                    (id) => canTabUseHomai(tabsById.get(id)) && isHomaiTabOpen(homaiPanels, id),
                  )}
                  shortcuts={shortcuts}
                  onClick={() => onSelectWorkspace(ws.id)}
                  onDuplicate={() => onDuplicate(focusTab.id)}
                  onSplitRight={() => onSplitRight(focusTab.id)}
                  onSplitDown={() => onSplitDown(focusTab.id)}
                  onOpenSftp={() => onOpenSftp(focusTab.id)}
                  onOpenDashboard={() => onOpenDashboard(focusTab.id)}
                  onOpenSettings={() => onOpenSettings(focusTab.id)}
                  onClose={() => onCloseWorkspace(ws.id)}
                  onClosePane={() => onCloseTab(focusTab.id)}
                  onRename={(title) => onRenameWorkspace(ws.id, title)}
                />
              );
            })}

            {/* تب‌های قابل‌بستن داخل carousel قابل جابه‌جایی و درگ به داخل پنل برای split هستن */}
            <div className="flex items-end gap-1" {...dragRegion}>
              <DndContext
                sensors={sensors}
                collisionDetection={closestCenter}
                modifiers={TAB_DND_MODIFIERS}
                autoScroll={false}
                onDragStart={handleDragStart}
                onDragEnd={handleDragEnd}
                onDragCancel={handleDragCancel}
              >
                <SortableContext
                  items={closableWorkspaceIds}
                  strategy={horizontalListSortingStrategy}
                >
                  {closableWorkspaces.map((ws) => {
                    const leafIds = collectLeafTabIds(ws.root);
                    const focusTab = tabsById.get(ws.focusedTabId) ?? tabsById.get(leafIds[0]);
                    if (!focusTab) return null;
                    return (
                      <SortableTabChip
                        key={ws.id}
                        chipId={ws.id}
                        tab={focusTab}
                        displayTitle={getWorkspaceDisplayTitle(ws, tabsById)}
                        paneCount={leafIds.length}
                        splitSummary={getWorkspaceSplitSummary(ws)}
                        closable={true}
                        active={ws.id === activeWorkspaceId}
                        homaiOpen={leafIds.some(
                          (id) => canTabUseHomai(tabsById.get(id)) && isHomaiTabOpen(homaiPanels, id),
                        )}
                        shortcuts={shortcuts}
                        onClick={() => onSelectWorkspace(ws.id)}
                        onDuplicate={() => onDuplicate(focusTab.id)}
                        onSplitRight={() => onSplitRight(focusTab.id)}
                        onSplitDown={() => onSplitDown(focusTab.id)}
                        onOpenSftp={() => onOpenSftp(focusTab.id)}
                        onOpenDashboard={() => onOpenDashboard(focusTab.id)}
                        onOpenSettings={() => onOpenSettings(focusTab.id)}
                        onClose={() => onCloseWorkspace(ws.id)}
                        onClosePane={() => onCloseTab(focusTab.id)}
                        onRename={(title) => onRenameWorkspace(ws.id, title)}
                      />
                    );
                  })}
                </SortableContext>
              </DndContext>
            </div>
          </div>
        </div>

        {tabsOverflow && (
          <button
            type="button"
            onClick={() => scrollTabs(1)}
            disabled={!canScrollRight}
            className="self-center flex h-8 w-7 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-[var(--color-surface-2)] hover:text-foreground disabled:opacity-30 disabled:hover:bg-transparent"
            aria-label="Scroll tabs right"
          >
            <ChevronRight className="h-4 w-4" />
          </button>
        )}

        <button
          type="button"
          onClick={() => onNew("terminal")}
          className={`self-center flex h-8 w-8 shrink-0 items-center justify-center rounded-md text-muted-foreground hover:bg-[var(--color-surface-2)] hover:text-foreground ${
            tabsOverflow ? "" : "mr-2"
          }`}
          aria-label="New Local Terminal"
        >
          <Plus className="h-4 w-4" />
        </button>

        {canUseHomai && (
          <button
            type="button"
            onClick={onToggleAi}
            aria-label={aiOpen ? "Close DevOps assistant" : "Open DevOps assistant"}
            title={aiOpen ? "Close Homai" : "Open Homai"}
            aria-expanded={aiOpen}
            className={`homai-toggle self-center mr-2 flex h-8 w-8 shrink-0 items-center justify-center rounded-md text-[var(--color-brand-yellow)] transition-colors hover:bg-[var(--color-surface-2)] ${
              aiOpen ? "bg-[var(--color-brand-yellow)]/15 ring-1 ring-inset ring-[var(--color-brand-yellow)]/35" : ""
            }`}
          >
            <HomaiIcon className="h-4 w-4" />
          </button>
        )}

        {tabsOverflow && (
          <TabListMenu tabs={tabs} activeTab={activeTab} homaiPanels={homaiPanels} onSelect={onSelectTab} onClose={onCloseTab} />
        )}
      </div>

      {/* Linux/Windows: hamburger app menu + window controls */}
      {isQuickTerminal ? (
        <button
          onClick={() => onRequestClose?.()}
          title="Hide Quick Terminal"
          className="mr-2 flex h-8 w-8 shrink-0 items-center justify-center self-center rounded-md text-muted-foreground outline-none hover:bg-[var(--color-surface-2)] hover:text-foreground focus:outline-none transition-colors"
          aria-label="Hide Quick Terminal"
        >
          <QuickTerminalHideIcon className="h-4 w-4" />
        </button>
      ) : (
        platform !== "macos" && (
          <>
            <AppHamburgerMenu
              onNew={onNew}
              hasVisibleUpdate={hasVisibleUpdate}
              onCheckUpdates={onCheckUpdates}
            />
            <WindowControls />
          </>
        )
      )}
    </div>
  );
}

function TabListMenu({
  tabs,
  activeTab,
  homaiPanels,
  onSelect,
  onClose,
}: {
  tabs: AppTab[];
  activeTab: string;
  homaiPanels: HomaiTabPanels;
  onSelect: (id: string) => void;
  onClose: (id: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const searchRef = useRef<HTMLInputElement | null>(null);
  const normalizedQuery = query.trim().toLocaleLowerCase();
  const filteredTabs = normalizedQuery
    ? tabs.filter((tab) =>
        `${tab.title} ${tab.connectionLabel ?? ""}`.toLocaleLowerCase().includes(normalizedQuery)
      )
    : tabs;

  useEffect(() => {
    if (!open) return;
    const frame = requestAnimationFrame(() => searchRef.current?.focus());
    return () => cancelAnimationFrame(frame);
  }, [open]);

  return (
    <DropdownMenu
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) setQuery("");
      }}
    >
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          className="self-center mr-2 flex h-8 w-8 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-[var(--color-surface-2)] hover:text-foreground data-[state=open]:bg-[var(--color-surface-2)] data-[state=open]:text-foreground"
          aria-label="Show all tabs"
          title="All tabs"
        >
          <ListFilter className="h-4 w-4" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        sideOffset={6}
        className="flex max-h-[min(420px,var(--radix-dropdown-menu-content-available-height))] w-72 flex-col overflow-hidden p-0"
        onCloseAutoFocus={(event) => event.preventDefault()}
      >
        <div className="shrink-0 border-b border-border p-2">
          <div className="flex h-8 items-center gap-2 rounded-md border border-input bg-background px-2 focus-within:ring-1 focus-within:ring-ring">
            <Search className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
            <input
              ref={searchRef}
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onKeyDown={(event) => event.stopPropagation()}
              onPointerDown={(event) => event.stopPropagation()}
              placeholder="Search tabs…"
              aria-label="Search tabs"
              className="min-w-0 flex-1 bg-transparent text-xs text-foreground outline-none placeholder:text-muted-foreground"
            />
          </div>
        </div>

        <div className="min-h-0 overflow-y-auto p-1">
          {filteredTabs.length ? (
            filteredTabs.map((tab) => (
              <DropdownMenuItem
                key={tab.id}
                onSelect={() => onSelect(tab.id)}
                onPointerDown={(event) => {
                  // میدل‌کلیک نباید autoscroll مرورگر رو فعال کنه
                  if (event.button === 1) event.preventDefault();
                }}
                onPointerUp={(event) => {
                  // با preventDefault، هندلر داخلی Radix اجرا نمی‌شه و
                  // میدل‌کلیک باعث select شدن آیتم و بسته شدن منو نمی‌شه
                  if (event.button === 1) event.preventDefault();
                }}
                onAuxClick={(event) => {
                  // میدل‌کلیک روی گزینه = بستن همون تب، بدون این که منو بسته شه
                  if (event.button === 1 && tab.closable) {
                    event.preventDefault();
                    event.stopPropagation();
                    onClose(tab.id);
                  }
                }}
                className="group min-w-0 cursor-pointer py-2"
              >
                <TabIcon tab={tab} homaiOpen={canTabUseHomai(tab) && isHomaiTabOpen(homaiPanels, tab.id)} />
                <span className="min-w-0 flex-1 truncate">{tab.title}</span>
                {tab.id === activeTab && (
                  <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-primary" aria-label="Active tab" />
                )}
                {tab.closable && (
                  <button
                    type="button"
                    onPointerDown={(event) => {
                      // جلوی select شدن آیتم توسط Radix رو می‌گیریم
                      event.stopPropagation();
                      event.preventDefault();
                    }}
                    onPointerUp={(event) => {
                      // Radix روی pointerup آیتم، click مصنوعی می‌زنه و منو رو می‌بنده؛
                      // نباید این رویداد از دکمه X به آیتم برسه
                      event.stopPropagation();
                    }}
                    onClick={(event) => {
                      event.stopPropagation();
                      onClose(tab.id);
                    }}
                    className="flex h-5 w-5 shrink-0 items-center justify-center rounded text-muted-foreground opacity-0 transition-opacity hover:bg-[var(--color-surface-2)] hover:text-foreground group-hover:opacity-100 group-data-[highlighted]:opacity-100"
                    aria-label={`Close ${tab.title}`}
                  >
                    <X className="h-3.5 w-3.5" />
                  </button>
                )}
              </DropdownMenuItem>
            ))
          ) : (
            <div className="px-3 py-6 text-center text-xs text-muted-foreground">
              No tabs found
            </div>
          )}
        </div>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function AppHamburgerMenu({
  onNew,
  hasVisibleUpdate,
  onCheckUpdates,
}: {
  onNew: (kind: TabKind) => void;
  hasVisibleUpdate?: boolean;
  onCheckUpdates?: () => void;
}) {
  const win = getCurrentWindow();
  const [isFullscreen, setIsFullscreen] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    win.isFullscreen().then(setIsFullscreen).catch(() => {});
    win.onResized(() => {
      win.isFullscreen().then(setIsFullscreen).catch(() => {});
    }).then((fn) => { unlisten = fn; }).catch(() => {});
    return () => { unlisten?.(); };
  }, []);

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          className="flex h-8 w-8 items-center justify-center rounded-md text-muted-foreground hover:bg-[var(--color-surface-2)] hover:text-foreground self-center mr-1"
          aria-label="App menu"
        >
          <Menu className="h-4 w-4" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        className="w-48"
        // On Linux, a fullscreen webview can emit a spurious focus-outside event right after
        // the menu opens (GTK/wry focus quirk), which Radix's dismissable layer otherwise reads
        // as "user focused something else" and closes the menu within a frame of opening it.
        // Ignore focus-outside; real outside clicks (pointerDownOutside) still close it.
        onFocusOutside={(e) => e.preventDefault()}
      >
        <DropdownMenuItem onSelect={() => onNew("terminal")}>
          New Terminal
          <span className="ml-auto text-xs text-muted-foreground">Ctrl+T</span>
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => void openSettingsWindow()}>
          Settings
          <span className="ml-auto text-xs text-muted-foreground">Ctrl+,</span>
        </DropdownMenuItem>
        {onCheckUpdates && (
          <DropdownMenuItem onSelect={() => onCheckUpdates()}>
            Check for Updates
            {hasVisibleUpdate && (
              <span
                className="ml-auto h-2 w-2 rounded-full bg-[var(--color-brand-green)]"
                aria-label="Update available"
              />
            )}
          </DropdownMenuItem>
        )}
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => void vaultLock()}>
          Lock Vault
          <span className="ml-auto text-xs text-muted-foreground">Ctrl+Shift+L</span>
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => void win.setFullscreen(!isFullscreen)}>
          {isFullscreen ? "Exit Full Screen" : "Full Screen"}
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => void quitApp()}>
          Quit
          <span className="ml-auto text-xs text-muted-foreground">
            {platform === "linux" ? "Ctrl+Q" : "Alt+F4"}
          </span>
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => void forceQuitApp()}>
          Force Quit
          {platform === "linux" && (
            <span className="ml-auto text-xs text-muted-foreground">Ctrl+Alt+Q</span>
          )}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function WindowControls() {
  const win = getCurrentWindow();
  // Fullscreen and "maximized" are separate window states (most visible on Linux/X11+Wayland).
  // toggleMaximize() while fullscreen produces an inconsistent state — e.g. the window ends up
  // maximized underneath but still rendered fullscreen, or fullscreen won't exit cleanly. So
  // this button exits fullscreen first when active, instead of toggling maximize on top of it.
  const [isFullscreen, setIsFullscreen] = useState(false);
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void win.isFullscreen().then(setIsFullscreen).catch(() => {});
    void win.onResized(() => {
      void win.isFullscreen().then(setIsFullscreen).catch(() => {});
    }).then((fn) => { unlisten = fn; }).catch(() => {});
    return () => { unlisten?.(); };
  }, [win]);

  return (
    <div className="flex items-center h-full shrink-0">
      <button
        onClick={() => void win.minimize()}
        className="flex h-full w-11 items-center justify-center text-muted-foreground outline-none hover:bg-[var(--color-surface-2)] hover:text-foreground focus:outline-none focus-visible:outline-none transition-colors"
        aria-label="Minimize"
      >
        <Minus className="h-3.5 w-3.5" />
      </button>
      <button
        onClick={() => void (isFullscreen ? win.setFullscreen(false) : win.toggleMaximize())}
        className="flex h-full w-11 items-center justify-center text-muted-foreground outline-none hover:bg-[var(--color-surface-2)] hover:text-foreground focus:outline-none focus-visible:outline-none transition-colors"
        aria-label="Maximize"
      >
        <Square className="h-3 w-3" />
      </button>
      <button
        onClick={() => void win.close()}
        className="flex h-full w-11 items-center justify-center text-muted-foreground outline-none hover:bg-red-500 hover:text-white focus:outline-none focus-visible:outline-none transition-colors"
        aria-label="Close"
      >
        <X className="h-3.5 w-3.5" />
      </button>
    </div>
  );
}

/* ---------- Base tab chip (no DnD) ---------- */
const tabMenuItemCls =
  "flex cursor-pointer select-none items-center gap-2 rounded px-2.5 py-1.5 text-xs text-foreground outline-none data-[highlighted]:bg-[var(--color-surface-2)] data-[disabled]:pointer-events-none data-[disabled]:opacity-40";

interface BaseTabChipProps {
  chipId: string;
  tab: AppTab;
  displayTitle: string;
  paneCount: number;
  splitSummary: "none" | "horizontal" | "vertical" | "grid";
  closable: boolean;
  active: boolean;
  homaiOpen?: boolean;
  shortcuts: ShortcutMap;
  onClick: () => void;
  onDuplicate: () => void;
  onSplitRight: () => void;
  onSplitDown: () => void;
  onOpenSftp: () => void;
  onOpenDashboard: () => void;
  onOpenSettings: () => void;
  onClose: () => void;
  onClosePane: () => void;
  onRename: (title: string) => void;
  style?: React.CSSProperties;
  dragAttributes?: any;
  dragListeners?: any;
  setNodeRef?: (node: HTMLElement | null) => void;
}

const BaseTabChip = forwardRef<HTMLDivElement, BaseTabChipProps>(function BaseTabChip(
  {
    chipId,
    tab,
    displayTitle,
    paneCount,
    splitSummary,
    closable,
    active,
    homaiOpen = false,
    shortcuts,
    onClick,
    onDuplicate,
    onSplitRight,
    onSplitDown,
    onOpenSftp,
    onOpenDashboard,
    onOpenSettings,
    onClose,
    onClosePane,
    onRename,
    style,
    dragAttributes,
    dragListeners,
    setNodeRef,
  },
  ref
) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(displayTitle);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (editing) {
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [editing]);

  const commit = () => {
    const v = draft.trim();
    if (v) onRename(v);
    else setDraft(displayTitle);
    setEditing(false);
  };

  const canSplit = canSplitTab(tab);

  const composedChipRef = useCallback(
    (node: HTMLDivElement | null) => {
      setNodeRef?.(node);
      if (typeof ref === "function") ref(node);
      else if (ref) (ref as React.MutableRefObject<HTMLDivElement | null>).current = node;
    },
    [setNodeRef, ref],
  );

  const renderIcon = () => {
    if (splitSummary === "grid") {
      return <LayoutGrid className="h-3.5 w-3.5 shrink-0 text-primary" />;
    }
    if (splitSummary === "horizontal") {
      return <Columns2 className="h-3.5 w-3.5 shrink-0 text-primary" />;
    }
    if (splitSummary === "vertical") {
      return <Rows2 className="h-3.5 w-3.5 shrink-0 text-primary" />;
    }
    return <TabIcon tab={tab} homaiOpen={homaiOpen} />;
  };

  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger asChild disabled={editing}>
        <div
          data-tab-id={chipId}
          data-homai-open={homaiOpen ? "true" : undefined}
          ref={composedChipRef}
          style={style}
          {...(dragAttributes ?? {})}
          {...(closable && !editing ? dragListeners : {})}
          onClick={onClick}
          onDoubleClick={(e) => {
            e.stopPropagation();
            if (!closable) return;
            setDraft(displayTitle);
            setEditing(true);
          }}
          onAuxClick={(e) => {
            if (e.button === 1 && closable) {
              e.preventDefault();
              onClose();
            }
          }}
          className={[
            "group relative flex h-9 shrink-0 cursor-pointer items-center gap-2 rounded-t-md px-3 text-xs font-medium outline-none border-t-2 transition-colors",
            active
              ? "bg-[var(--color-tab-active)] text-foreground border-primary"
              : "bg-[var(--color-tab-inactive)] text-muted-foreground hover:text-foreground border-transparent",
          ].join(" ")}
        >
          {renderIcon()}
          {editing ? (
            <input
              ref={inputRef}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onBlur={commit}
              onKeyDown={(e) => {
                if (e.key === "Enter") commit();
                else if (e.key === "Escape") {
                  setDraft(displayTitle);
                  setEditing(false);
                }
              }}
              onClick={(e) => e.stopPropagation()}
              onDoubleClick={(e) => e.stopPropagation()}
              onPointerDown={(e) => e.stopPropagation()}
              className="h-5 w-24 rounded bg-[var(--color-surface-2)] px-1 text-xs text-foreground outline-none ring-1 ring-ring/40"
            />
          ) : (
            <span className="whitespace-nowrap">{displayTitle}</span>
          )}
          {paneCount >= 3 && !editing && (
            <span className="rounded bg-[var(--color-surface-2)] px-1 py-0.5 font-mono text-[9px] leading-none text-muted-foreground">
              {paneCount}
            </span>
          )}
          {closable && (
            <button
              onPointerDown={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                onClose();
              }}
              className="flex h-4 w-4 items-center justify-center rounded text-muted-foreground opacity-0 group-hover:opacity-100 hover:bg-[var(--color-surface-2)] hover:text-foreground"
            >
              <X className="h-3 w-3" />
            </button>
          )}
        </div>
      </ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Content
          className="z-50 min-w-[200px] overflow-hidden rounded-lg border border-border bg-popover p-1 shadow-xl"
          onFocusOutside={(e) => e.preventDefault()}
          onCloseAutoFocus={(e) => e.preventDefault()}
          onClick={(e) => e.stopPropagation()}
        >
          <ContextMenu.Item
            className={tabMenuItemCls}
            disabled={!canDuplicateTab(tab)}
            onSelect={onDuplicate}
          >
            <Copy className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
            <span className="flex-1">Duplicate</span>
            {canDuplicateTab(tab) && (
              <span className="text-[10px] text-muted-foreground">
                {formatShortcutLabel(shortcuts["duplicate-tab"])}
              </span>
            )}
          </ContextMenu.Item>
          <ContextMenu.Item
            className={tabMenuItemCls}
            disabled={!canSplit}
            onSelect={onSplitRight}
          >
            <Columns2 className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
            <span className="flex-1">Split Right</span>
            {canSplit && (
              <span className="text-[10px] text-muted-foreground">
                {formatShortcutLabel(shortcuts["split-horizontal"])}
              </span>
            )}
          </ContextMenu.Item>
          <ContextMenu.Item
            className={tabMenuItemCls}
            disabled={!canSplit}
            onSelect={onSplitDown}
          >
            <Rows2 className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
            <span className="flex-1">Split Down</span>
            {canSplit && (
              <span className="text-[10px] text-muted-foreground">
                {formatShortcutLabel(shortcuts["split-vertical"])}
              </span>
            )}
          </ContextMenu.Item>
          <ContextMenu.Separator className="my-1 h-px bg-border" />
          {canOpenTabSftp(tab) && (
            <ContextMenu.Item
              className={tabMenuItemCls}
              onSelect={onOpenSftp}
            >
              <Folder className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
              <span className="flex-1">SFTP</span>
            </ContextMenu.Item>
          )}
          <ContextMenu.Item
            className={tabMenuItemCls}
            disabled={!canOpenTabDashboard(tab)}
            onSelect={onOpenDashboard}
          >
            <LayoutDashboard className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
            <span className="flex-1">Dashboard</span>
          </ContextMenu.Item>
          <ContextMenu.Item
            className={tabMenuItemCls}
            onSelect={onOpenSettings}
          >
            <Settings className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
            <span className="flex-1">Settings</span>
          </ContextMenu.Item>
          <ContextMenu.Separator className="my-1 h-px bg-border" />
          {paneCount > 1 && (
            <ContextMenu.Item
              className={tabMenuItemCls}
              disabled={!tab.closable}
              onSelect={onClosePane}
            >
              <X className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
              <span className="flex-1">Close Active Pane</span>
              {tab.closable && (
                <span className="text-[10px] text-muted-foreground">
                  {formatShortcutLabel(shortcuts["close-tab"])}
                </span>
              )}
            </ContextMenu.Item>
          )}
          <ContextMenu.Item
            className={tabMenuItemCls}
            disabled={!closable}
            onSelect={onClose}
          >
            <X className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
            <span className="flex-1">{paneCount > 1 ? "Close Workspace" : "Close"}</span>
            {paneCount === 1 && closable && (
              <span className="text-[10px] text-muted-foreground">
                {formatShortcutLabel(shortcuts["close-tab"])}
              </span>
            )}
          </ContextMenu.Item>
        </ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
});

/* ---------- Sortable tab chip ---------- */
function SortableTabChip(props: Omit<BaseTabChipProps, "style" | "dragAttributes" | "dragListeners" | "setNodeRef">) {
  const {
    attributes,
    listeners,
    setNodeRef,
    transform,
    transition,
    isDragging,
  } = useSortable({
    id: props.chipId,
    disabled: !props.closable,
  });

  const style: React.CSSProperties = {
    transform: CSS.Transform.toString(transform ? { ...transform, y: 0, scaleX: 1, scaleY: 1 } : null),
    transition,
    opacity: isDragging ? 0.6 : 1,
    zIndex: isDragging ? 10 : undefined,
  };

  return (
    <BaseTabChip
      {...props}
      style={style}
      dragAttributes={attributes}
      dragListeners={listeners}
      setNodeRef={setNodeRef}
    />
  );
}


/* ---------------- Sidebar ---------------- */

function Sidebar({
  active,
  onChange,
  variant,
  updaterStatus,
  onOpenUpdateDialog,
}: {
  active: SidebarKey;
  onChange: (k: SidebarKey) => void;
  variant?: "main" | "quick-terminal";
  updaterStatus?: UpdaterStatusSnapshot | null;
  onOpenUpdateDialog?: () => void;
}) {
  const isQuickTerminal = variant === "quick-terminal";
  const [collapsed, setCollapsed] = useState(() => {
    if (isQuickTerminal) return true;
    return localStorage.getItem("sidebar-collapsed") === "true";
  });

  const isCurrentlyCollapsed = isQuickTerminal || collapsed;

  const toggleCollapsed = () => {
    if (isQuickTerminal) return;
    const next = !collapsed;
    setCollapsed(next);
    localStorage.setItem("sidebar-collapsed", String(next));
  };

  return (
    <aside className={`relative flex shrink-0 flex-col border-r border-border bg-sidebar py-3 text-sidebar-foreground transition-all duration-200 ${isCurrentlyCollapsed ? "w-14" : "w-56"}`}>
      {!isQuickTerminal && (
        <button
          onClick={toggleCollapsed}
          className="absolute top-6 right-0 translate-x-1/2 z-40 flex h-5 w-5 items-center justify-center rounded-full border border-border bg-[var(--color-surface)] text-sidebar-foreground hover:bg-[var(--color-sidebar-active)] hover:text-foreground shadow-sm transition-all"
          title={collapsed ? "Expand sidebar" : "Collapse sidebar"}
        >
          {collapsed ? <ChevronRight className="h-3 w-3" /> : <ChevronLeft className="h-3 w-3" />}
        </button>
      )}

      <nav className="flex-1 space-y-0.5 px-2">
        {sidebarItems.map((item) => {
          const Icon = item.icon;
          const isActive = active === item.key;
          return (
            <button
              key={item.key}
              onClick={() => onChange(item.key)}
              title={isCurrentlyCollapsed ? item.label : undefined}
              className={[
                "flex items-center rounded-md py-2 transition-colors",
                isCurrentlyCollapsed ? "w-10 h-10 justify-center px-0 mx-auto" : "w-full gap-3 px-3 text-sm",
                isActive
                  ? "bg-[var(--color-sidebar-active)] text-foreground"
                  : "text-sidebar-foreground hover:bg-[var(--color-sidebar-active)]/60 hover:text-foreground",
              ].join(" ")}
            >
              <Icon className="h-4 w-4" />
              {!isCurrentlyCollapsed && <span>{item.label}</span>}
            </button>
          );
        })}
      </nav>
      {!isQuickTerminal &&
        updaterStatus?.update &&
        !updaterStatus.skipped &&
        (updaterStatus.phase === "ready" ||
          updaterStatus.phase === "downloading" ||
          updaterStatus.phase === "available") && (
          <div className="px-2 pb-1">
            <button
              type="button"
              onClick={onOpenUpdateDialog}
              title={
                updaterStatus.phase === "ready"
                  ? `Update ready: v${updaterStatus.update.version}`
                  : updaterStatus.phase === "downloading"
                    ? `Downloading v${updaterStatus.update.version}`
                    : `Update available: v${updaterStatus.update.version}`
              }
              className={[
                "flex w-full items-center justify-center rounded-md border border-[var(--color-brand-green)]/35 bg-[var(--color-brand-green)]/10 text-[11px] font-medium text-[var(--color-brand-green)] transition-colors hover:bg-[var(--color-brand-green)]/20",
                isCurrentlyCollapsed ? "mx-auto h-8 w-8 px-0" : "gap-1.5 px-2 py-1.5",
              ].join(" ")}
            >
              {updaterStatus.phase === "downloading" ? (
                <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin" />
              ) : updaterStatus.phase === "ready" ? (
                <CheckCircle2 className="h-3.5 w-3.5 shrink-0" />
              ) : (
                <Download className="h-3.5 w-3.5 shrink-0" />
              )}
              {!isCurrentlyCollapsed && (
                <span className="truncate">
                  {updaterStatus.phase === "ready"
                    ? `Restart · v${updaterStatus.update.version}`
                    : updaterStatus.phase === "downloading"
                      ? `Downloading v${updaterStatus.update.version}`
                      : `Update v${updaterStatus.update.version}`}
                </span>
              )}
            </button>
          </div>
        )}
      <div className="px-3 pt-3 text-[10px] tracking-wider text-muted-foreground text-center truncate">
        {isCurrentlyCollapsed ? "v1.3.5" : "v1.3.5 · Termifai"}
      </div>
    </aside>
  );
}

