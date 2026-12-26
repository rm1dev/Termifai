import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Folder, RefreshCw, Upload } from "lucide-react";
import type { AppTab } from "./types";
import { XTerminal } from "./XTerminal";
import { FloatingBottomPanel } from "./FloatingBottomPanel";
import { SftpView } from "@/features/sftp/SftpView";
import type { TerminalCwdRequestPayload } from "@/lib/api/sftp";
import { subscribe } from "@/lib/api/transport";
import {
  isShortcutMatch,
  loadShortcuts,
  shortcutsChangedEvent,
  shortcutsStorageKey,
  type ShortcutMap,
} from "@/lib/shortcuts";
import type { TerminalCwdHint } from "@/lib/terminal-cwd";

export interface TerminalWithFloatingSftpProps {
  tab: AppTab;
  isActive: boolean;
  isVisible: boolean;
  owner: "main" | "quick-terminal";
  transparentBackground?: boolean;
  suppressAutoFocus?: boolean;
  focusRequest?: number;
  onAskHomai?: (text: string) => void;
  onClose: () => void;
  onSessionCreated: (sessionId: string) => void;
}

interface FloatingSftpState {
  mounted: boolean;
  isOpen: boolean;
  instanceSeq: number;
  initialCwdRequest: TerminalCwdRequestPayload | null;
  syncCwdRequest: { request: TerminalCwdRequestPayload; seq: number } | null;
  uploadTriggerSeq: number;
}

const initialFloatingSftpState: FloatingSftpState = {
  mounted: false,
  isOpen: false,
  instanceSeq: 0,
  initialCwdRequest: null,
  syncCwdRequest: null,
  uploadTriggerSeq: 0,
};

export function TerminalWithFloatingSftp({
  tab,
  isActive,
  isVisible,
  owner,
  transparentBackground,
  suppressAutoFocus,
  focusRequest,
  onAskHomai,
  onClose,
  onSessionCreated,
}: TerminalWithFloatingSftpProps) {
  const [shortcuts, setShortcuts] = useState<ShortcutMap>(() => loadShortcuts());
  const shortcutsRef = useRef<ShortcutMap>(shortcuts);
  shortcutsRef.current = shortcuts;
  const isActiveRef = useRef(isActive);
  isActiveRef.current = isActive;

  const cwdReaderRef = useRef<(() => TerminalCwdHint | null) | null>(null);
  const latestHintRef = useRef<TerminalCwdHint | null>(null);
  const syncSeqRef = useRef(0);

  const [floatingSftp, setFloatingSftp] = useState<FloatingSftpState>(initialFloatingSftpState);
  const floatingSftpRef = useRef(floatingSftp);
  floatingSftpRef.current = floatingSftp;
  const [remotePath, setRemotePath] = useState<string>("");
  const [terminalFocusBump, setTerminalFocusBump] = useState(0);

  const buildCwdRequest = useCallback(
    (hint?: TerminalCwdHint | null): TerminalCwdRequestPayload => {
      const effectiveHint = hint ?? latestHintRef.current ?? cwdReaderRef.current?.() ?? null;
      return {
        clientHintPath: effectiveHint?.path ?? null,
        clientHintAuthoritative: effectiveHint?.authoritative ?? false,
        remoteShellSid: tab.remoteShellSid ?? null,
        tmuxSession: tab.tmuxSession ?? null,
      };
    },
    [tab.remoteShellSid, tab.tmuxSession],
  );

  const openOrSyncSftp = useCallback(
    (hint?: TerminalCwdHint | null) => {
      if (!tab.hostId) return;
      const payload = buildCwdRequest(hint);
      setFloatingSftp((prev) => {
        if (!prev.mounted) {
          return {
            ...prev,
            mounted: true,
            isOpen: true,
            instanceSeq: prev.instanceSeq + 1,
            initialCwdRequest: payload,
            syncCwdRequest: null,
          };
        }
        const nextSeq = ++syncSeqRef.current;
        return {
          ...prev,
          isOpen: true,
          syncCwdRequest: { request: payload, seq: nextSeq },
        };
      });
    },
    [buildCwdRequest, tab.hostId],
  );

  const showFloatingSftp = useCallback(() => {
    setFloatingSftp((prev) => (prev.mounted ? { ...prev, isOpen: true } : prev));
  }, []);

  const hideFloatingSftp = useCallback(() => {
    setFloatingSftp((prev) => (prev.mounted ? { ...prev, isOpen: false } : prev));
    setTerminalFocusBump((v) => v + 1);
  }, []);

  const closeFloatingSftp = useCallback(() => {
    setFloatingSftp((prev) => ({
      ...initialFloatingSftpState,
      instanceSeq: prev.instanceSeq,
    }));
    setRemotePath("");
    setTerminalFocusBump((v) => v + 1);
  }, []);

  useEffect(() => {
    if (!tab.hostId) return;
    const applyShortcuts = (next: ShortcutMap) => {
      shortcutsRef.current = next;
      setShortcuts(next);
    };
    const onStorage = (event: StorageEvent) => {
      if (event.key === shortcutsStorageKey) applyShortcuts(loadShortcuts());
    };
    const onCustom = (event: Event) => {
      applyShortcuts((event as CustomEvent<ShortcutMap>).detail);
    };
    window.addEventListener("storage", onStorage);
    window.addEventListener(shortcutsChangedEvent, onCustom);
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void subscribe<ShortcutMap>(shortcutsChangedEvent, (event) => {
      applyShortcuts(event.payload);
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      window.removeEventListener("storage", onStorage);
      window.removeEventListener(shortcutsChangedEvent, onCustom);
      unlisten?.();
    };
  }, [tab.hostId]);

  useEffect(() => {
    if (!tab.hostId) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (!isActiveRef.current || event.repeat) return;
      const target = event.target as HTMLElement | null;
      const isEditable =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.isContentEditable;
      const isXtermInput = Boolean(target?.closest(".xterm"));
      if (isEditable && !isXtermInput) return;

      if (!isShortcutMatch(event, shortcutsRef.current["toggle-floating-panel"])) return;
      event.preventDefault();
      event.stopPropagation();

      const current = floatingSftpRef.current;
      if (current.mounted && current.isOpen) {
        hideFloatingSftp();
      } else if (current.mounted) {
        showFloatingSftp();
      } else {
        openOrSyncSftp(cwdReaderRef.current?.() ?? null);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [hideFloatingSftp, openOrSyncSftp, showFloatingSftp, tab.hostId]);

  const syntheticSftpTab = useMemo<AppTab>(
    () => ({
      id: `float-sftp-${tab.id}-${floatingSftp.instanceSeq}`,
      kind: "sftp",
      title: tab.connectionTitle || tab.title || "SFTP",
      closable: true,
      sftpHostId: tab.hostId,
    }),
    [floatingSftp.instanceSeq, tab.connectionTitle, tab.hostId, tab.id, tab.title],
  );

  const combinedFocusRequest = (focusRequest ?? 0) + terminalFocusBump;

  if (!tab.hostId) {
    return (
      <XTerminal
        suppressAutoFocus={suppressAutoFocus}
        focusRequest={focusRequest}
        onAskHomai={onAskHomai}
        sessionId={tab.sessionId}
        initialCommand={tab.initialCommand}
        cwd={tab.cwd}
        hostId={tab.hostId}
        readyMarker={tab.readyMarker}
        connectionLabel={tab.connectionLabel}
        connectionTitle={tab.connectionTitle}
        isBastion={tab.isBastion}
        isActive={isActive}
        isVisible={isVisible}
        onClose={onClose}
        onSessionCreated={onSessionCreated}
        owner={owner}
        transparentBackground={transparentBackground}
      />
    );
  }

  return (
    <div className="relative flex h-full w-full min-h-0 min-w-0 flex-1 overflow-hidden">
      <XTerminal
        suppressAutoFocus={suppressAutoFocus || floatingSftp.isOpen}
        focusRequest={combinedFocusRequest}
        onAskHomai={onAskHomai}
        sessionId={tab.sessionId}
        initialCommand={tab.initialCommand}
        cwd={tab.cwd}
        hostId={tab.hostId}
        readyMarker={tab.readyMarker}
        connectionLabel={tab.connectionLabel}
        connectionTitle={tab.connectionTitle}
        isBastion={tab.isBastion}
        isActive={isActive}
        isVisible={isVisible}
        onClose={onClose}
        onSessionCreated={onSessionCreated}
        owner={owner}
        transparentBackground={transparentBackground}
        cwdReaderRef={cwdReaderRef}
        onCwdHintChange={(hint) => {
          latestHintRef.current = hint;
        }}
        onOpenSftpHere={openOrSyncSftp}
      />

      {floatingSftp.mounted && (
        <FloatingBottomPanel
          panelKind="sftp"
          isOpen={floatingSftp.isOpen}
          storageKey="termifai:float-sftp-height"
          title={tab.connectionTitle || tab.title || "SFTP"}
          subtitle={remotePath || undefined}
          icon={<Folder className="h-3.5 w-3.5 text-[oklch(0.65_0.12_145)]" />}
          shortcut={shortcuts["toggle-floating-panel"]}
          headerActions={
            <>
              <button
                type="button"
                onClick={() => openOrSyncSftp(cwdReaderRef.current?.() ?? null)}
                title="Sync to terminal folder"
                aria-label="Sync to terminal folder"
                className="flex h-6 w-6 items-center justify-center rounded text-muted-foreground transition-colors hover:bg-[var(--color-surface-2)] hover:text-foreground"
              >
                <RefreshCw className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() =>
                  setFloatingSftp((prev) => ({
                    ...prev,
                    uploadTriggerSeq: prev.uploadTriggerSeq + 1,
                  }))
                }
                title="Upload files…"
                aria-label="Upload files"
                className="flex h-6 w-6 items-center justify-center rounded text-muted-foreground transition-colors hover:bg-[var(--color-surface-2)] hover:text-foreground"
              >
                <Upload className="h-3.5 w-3.5" />
              </button>
            </>
          }
          onHide={hideFloatingSftp}
          onClose={closeFloatingSftp}
        >
          <SftpView
            key={syntheticSftpTab.id}
            tab={syntheticSftpTab}
            remoteOnly={true}
            isActive={isActive && floatingSftp.isOpen}
            isVisible={isVisible && floatingSftp.isOpen}
            owner={owner}
            initialCwdRequest={floatingSftp.initialCwdRequest}
            syncCwdRequest={floatingSftp.syncCwdRequest}
            uploadTriggerSeq={floatingSftp.uploadTriggerSeq}
            onRemotePathChange={setRemotePath}
          />
        </FloatingBottomPanel>
      )}
    </div>
  );
}
