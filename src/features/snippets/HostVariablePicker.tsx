import { useEffect, useMemo, useRef, useState } from "react";
import { Search, Server, Shield } from "lucide-react";
import { OsBadge } from "@/components/app/icons";
import type { Host, HostGroup, SnippetHostField, SshKey } from "@/components/app/types";
import {
  SNIPPET_HOST_FIELD_OPTIONS,
  filterHostsForPicker,
  formatHostField,
  hostGroupPath,
} from "./variables";

export interface HostVariablePickerProps {
  hosts: Host[];
  groups: HostGroup[];
  sshKeys: SshKey[];
  value: string;
  hostField?: SnippetHostField;
  isLocal: boolean;
  currentHostId?: string;
  onChange: (hostId: string) => void;
  onConfirm: (hostId: string) => void;
  onCancel?: () => void;
  autoFocus?: boolean;
}

export function HostVariablePicker({
  hosts,
  groups,
  sshKeys,
  value,
  hostField = "userAtHost",
  isLocal,
  currentHostId,
  onChange,
  onConfirm,
  onCancel,
  autoFocus,
}: HostVariablePickerProps) {
  const [query, setQuery] = useState("");
  const [activeIdx, setActiveIdx] = useState(() => {
    const idx = hosts.findIndex((h) => h.id === value);
    return idx >= 0 ? idx : 0;
  });
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const filtered = useMemo(
    () => filterHostsForPicker(hosts, groups, query),
    [hosts, groups, query],
  );

  const sshKeysById = useMemo(
    () => new Map(sshKeys.map((k) => [k.id, k])),
    [sshKeys],
  );

  useEffect(() => {
    if (autoFocus) searchRef.current?.focus();
  }, [autoFocus]);

  useEffect(() => {
    const el = listRef.current?.children[activeIdx] as HTMLElement | undefined;
    el?.scrollIntoView({ block: "nearest" });
  }, [activeIdx, filtered.length]);

  const confirm = (hostId: string) => {
    onChange(hostId);
    onConfirm(hostId);
  };

  const handleQueryChange = (nextQuery: string) => {
    const nextFiltered = filterHostsForPicker(hosts, groups, nextQuery);
    setQuery(nextQuery);
    setActiveIdx(0);
    onChange(nextFiltered[0]?.id ?? "");
  };

  const highlightedHost = filtered[activeIdx];
  const fieldMeta =
    SNIPPET_HOST_FIELD_OPTIONS.find((opt) => opt.value === hostField) ??
    SNIPPET_HOST_FIELD_OPTIONS[0];
  const resolvedPreview = highlightedHost
    ? formatHostField(highlightedHost, hostField, { sshKeysById, isLocal })
    : "";

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center gap-1.5 rounded-md border border-border bg-[var(--color-surface)] px-2">
        <Search className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
        <input
          ref={searchRef}
          value={query}
          onChange={(e) => handleQueryChange(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              if (filtered.length === 0) return;
              const nextIdx = Math.min(activeIdx + 1, filtered.length - 1);
              setActiveIdx(nextIdx);
              onChange(filtered[nextIdx].id);
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              if (filtered.length === 0) return;
              const nextIdx = Math.max(activeIdx - 1, 0);
              setActiveIdx(nextIdx);
              onChange(filtered[nextIdx].id);
            } else if (e.key === "Enter") {
              e.preventDefault();
              if (highlightedHost) confirm(highlightedHost.id);
            } else if (e.key === "Escape") {
              e.preventDefault();
              onCancel?.();
            }
          }}
          placeholder="Search hosts by name, IP, user, group, tag…"
          className="h-7 flex-1 bg-transparent text-xs text-foreground placeholder:text-muted-foreground focus:outline-none"
        />
      </div>

      <div
        ref={listRef}
        className="max-h-52 overflow-y-auto rounded-md border border-border bg-[var(--color-surface)]"
      >
        {hosts.length === 0 ? (
          <div className="flex items-center gap-2 px-3 py-3 text-xs text-muted-foreground">
            <Server className="h-3.5 w-3.5 shrink-0" />
            <span>No saved hosts yet. Add a host in the Hosts view first.</span>
          </div>
        ) : filtered.length === 0 ? (
          <div className="px-3 py-2.5 text-xs text-muted-foreground">
            No hosts match your search
          </div>
        ) : (
          filtered.map((host, i) => {
            const groupLabel = hostGroupPath(groups, host.groupId);
            const isActive = i === activeIdx;
            const isSelected = host.id === value;
            const portSuffix = host.port && host.port !== 22 ? `:${host.port}` : "";
            const targetText = `${host.user ? `${host.user}@` : ""}${host.hostname}${portSuffix}`;
            const visibleTags = (host.tags ?? []).slice(0, 2);

            return (
              <button
                key={host.id}
                type="button"
                onClick={() => confirm(host.id)}
                className={[
                  "flex w-full items-center gap-2.5 px-2.5 py-2 text-left transition",
                  i > 0 ? "border-t border-border/50" : "",
                  isActive
                    ? "bg-[var(--color-surface-2)] text-foreground"
                    : "text-foreground hover:bg-[var(--color-surface-2)]/60",
                ].join(" ")}
              >
                <OsBadge os={host.os} size={22} />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex min-w-0 items-center gap-1.5">
                      <span
                        className={[
                          "truncate text-xs",
                          isSelected ? "font-semibold" : "font-medium",
                        ].join(" ")}
                      >
                        {host.name}
                      </span>
                      {host.id === currentHostId && (
                        <span className="shrink-0 rounded bg-[var(--color-brand-orange)]/15 px-1.5 py-0.5 text-[9px] font-medium text-[var(--color-brand-orange)]">
                          current
                        </span>
                      )}
                      {host.bastion && (
                        <span
                          title={`Bastion (${host.bastion.providerKind})`}
                          className="inline-flex shrink-0 items-center gap-0.5 rounded bg-[var(--color-surface-2)] px-1 py-0.5 text-[9px] text-muted-foreground"
                        >
                          <Shield className="h-2.5 w-2.5" />
                        </span>
                      )}
                    </div>
                    {groupLabel && (
                      <span className="max-w-[140px] shrink-0 truncate text-[10px] text-muted-foreground">
                        {groupLabel}
                      </span>
                    )}
                  </div>
                  <div className="mt-0.5 flex items-center gap-1.5">
                    <span className="truncate font-mono text-[11px] text-muted-foreground">
                      {targetText}
                    </span>
                    {visibleTags.map((tag) => (
                      <span
                        key={tag}
                        className="shrink-0 rounded bg-[var(--color-surface-2)] px-1 py-0.2 text-[9px] text-muted-foreground"
                      >
                        {tag}
                      </span>
                    ))}
                  </div>
                </div>
                {isSelected && (
                  <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--color-brand-orange)]" />
                )}
              </button>
            );
          })
        )}
      </div>

      {highlightedHost && (
        <div className="flex items-center gap-1.5 rounded border border-border/70 bg-[var(--color-surface)] px-2.5 py-1 text-[11px] text-muted-foreground">
          <span className="shrink-0 font-mono text-[10px]">{fieldMeta.label}</span>
          <span aria-hidden>→</span>
          <span className="min-w-0 flex-1 truncate font-mono text-foreground">
            {resolvedPreview || "(empty)"}
          </span>
        </div>
      )}
    </div>
  );
}
