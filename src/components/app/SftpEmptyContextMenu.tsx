import React from "react";
import type { JSX } from "react";
import * as ContextMenu from "@radix-ui/react-context-menu";
import { FolderPlus, RefreshCw, TerminalSquare, Upload } from "lucide-react";
import { formatShortcutLabel, type ShortcutBinding } from "@/lib/shortcuts";

interface SftpEmptyContextMenuProps {
  children: React.ReactNode;
  onOpenTerminal?: () => void;
  openTerminalShortcut?: ShortcutBinding;
  onUploadFiles?: () => void;
  onNewFolder: () => void;
  onRefresh: () => void;
}

const itemCls =
  "flex cursor-pointer select-none items-center gap-2 rounded px-2.5 py-1.5 text-xs text-foreground outline-none data-[highlighted]:bg-[var(--color-surface-2)] data-[disabled]:pointer-events-none data-[disabled]:opacity-40";
const sepCls = "my-1 h-px bg-border";

export function SftpEmptyContextMenu({
  children,
  onOpenTerminal,
  openTerminalShortcut,
  onUploadFiles,
  onNewFolder,
  onRefresh,
}: SftpEmptyContextMenuProps): JSX.Element {
  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger asChild>{children}</ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Content
          className="z-50 min-w-[190px] overflow-hidden rounded-lg border border-border bg-popover p-1 shadow-xl"
          onCloseAutoFocus={(e) => e.preventDefault()}
        >
          {onOpenTerminal && (
            <>
              <ContextMenu.Item className={itemCls} onSelect={onOpenTerminal}>
                <TerminalSquare className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
                <span className="flex-1">Open Terminal Here</span>
                {openTerminalShortcut && (
                  <span className="text-[10px] text-muted-foreground">
                    {formatShortcutLabel(openTerminalShortcut)}
                  </span>
                )}
              </ContextMenu.Item>
              <ContextMenu.Separator className={sepCls} />
            </>
          )}
          {onUploadFiles && (
            <ContextMenu.Item className={itemCls} onSelect={onUploadFiles}>
              <Upload className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
              <span className="flex-1">Upload Files…</span>
            </ContextMenu.Item>
          )}
          <ContextMenu.Item className={itemCls} onSelect={onNewFolder}>
            <FolderPlus className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
            <span className="flex-1">New Folder</span>
          </ContextMenu.Item>
          <ContextMenu.Item className={itemCls} onSelect={onRefresh}>
            <RefreshCw className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
            <span className="flex-1">Refresh</span>
          </ContextMenu.Item>
        </ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
}
