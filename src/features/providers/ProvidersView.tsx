import { useCallback, useEffect, useState } from "react";
import { flushSync } from "react-dom";
import {
  AlertTriangle,
  CheckCircle2,
  Eye,
  EyeOff,
  KeyRound,
  Plus,
  RefreshCw,
  Server,
  Settings,
  Shield,
  ShieldAlert,
  Trash2,
  X,
} from "lucide-react";
import { toast } from "sonner";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import {
  HostModalInput,
  HostModalRow,
  HostModalSectionTitle,
  HostModalToggle,
} from "@/components/shared/modal-primitives";
import type {
  BastionProviderKind,
  BastionProviderView,
  JumpServerAuthMethod,
  KokoUsernameFormat,
  ProviderDescriptor,
  SaveBastionProviderRequest,
  SshKey,
} from "@/components/app/types";
import {
  emitHostsChanged,
  listBastionProviderDescriptors,
  listBastionProviders,
  removeBastionProvider,
  saveBastionProvider,
  syncBastionProvider,
  testBastionProviderConnection,
} from "@/lib/api/bastion";
import { listSshKeys } from "@/lib/api/ssh-keys";

const AUTH_METHOD_LABELS: Record<JumpServerAuthMethod, string> = {
  access_key: "Access Key (HMAC-SHA256)",
  private_token: "Private Token",
  password: "Username & Password (MFA)",
};

export function ProvidersView() {
  const [descriptors, setDescriptors] = useState<ProviderDescriptor[]>([]);
  const [providers, setProviders] = useState<BastionProviderView[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [syncingId, setSyncingId] = useState<string | null>(null);
  const [testingId, setTestingId] = useState<string | null>(null);
  const [modalOpen, setModalOpen] = useState(false);
  const [editingProvider, setEditingProvider] = useState<BastionProviderView | null>(null);
  const [removingProvider, setRemovingProvider] = useState<BastionProviderView | null>(null);

  const loadAll = useCallback(async () => {
    try {
      const [descs, items] = await Promise.all([
        listBastionProviderDescriptors(),
        listBastionProviders(),
      ]);
      setDescriptors(descs);
      setProviders(items);
      setError(null);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const handleSync = async (provider: BastionProviderView) => {
    if (syncingId) return;
    setSyncingId(provider.id);
    try {
      const res = await syncBastionProvider(provider.id);
      emitHostsChanged();
      await loadAll();
      toast.success(`Synced ${provider.name}`, {
        description: `${res.syncedHostCount} total (+${res.diff.added} added, ~${res.diff.updated} updated, -${res.diff.removed} removed)`,
      });
      if (res.warnings.length > 0) {
        toast.warning(`${res.warnings.length} sync warning(s)`, {
          description: res.warnings[0],
        });
      }
    } catch (err) {
      await loadAll();
      toast.error(`Sync failed for ${provider.name}`, { description: String(err) });
    } finally {
      setSyncingId(null);
    }
  };

  const handleQuickTest = async (provider: BastionProviderView) => {
    if (testingId) return;
    setTestingId(provider.id);
    try {
      const res = await testBastionProviderConnection({ providerId: provider.id });
      if (res.ok && res.sshGatewayReachable !== false) {
        toast.success(`${provider.name}: Connection passed`, { description: res.message });
      } else {
        toast.warning(`${provider.name}: Partial check`, { description: res.message });
      }
    } catch (err) {
      toast.error(`${provider.name}: Connection failed`, { description: String(err) });
    } finally {
      setTestingId(null);
    }
  };

  const handleSave = async (req: SaveBastionProviderRequest) => {
    try {
      const saved = await saveBastionProvider(req);
      setProviders((curr) => [saved, ...curr.filter((p) => p.id !== saved.id)]);
      setModalOpen(false);
      setEditingProvider(null);
      toast.success(req.id ? "Provider updated" : "Provider added");
    } catch (err) {
      toast.error("Failed to save provider", { description: String(err) });
    }
  };

  const handleRemove = async (id: string, removeSyncedHosts: boolean) => {
    try {
      await removeBastionProvider(id, removeSyncedHosts);
      setProviders((curr) => curr.filter((p) => p.id !== id));
      setRemovingProvider(null);
      if (removeSyncedHosts) emitHostsChanged();
      toast.success("Provider removed");
    } catch (err) {
      toast.error("Failed to remove provider", { description: String(err) });
    }
  };

  const descriptorFor = (kind: BastionProviderKind) =>
    descriptors.find((d) => d.kind === kind);

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col">
      {/* Header Toolbar */}
      <div className="flex items-center justify-between border-b border-border px-4 py-2.5">
        <div className="flex items-center gap-2">
          <button
            onClick={() => {
              setEditingProvider(null);
              setModalOpen(true);
            }}
            className="flex h-7 items-center gap-1.5 rounded-md bg-[var(--color-brand-orange)] px-3 text-xs font-semibold text-[var(--color-primary-foreground)] hover:opacity-90"
          >
            <Plus className="h-3.5 w-3.5" />
            Add Provider
          </button>
          <button
            onClick={() => void loadAll()}
            className="flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs font-medium text-foreground/90 hover:bg-[var(--color-surface-2)]"
          >
            <RefreshCw className="h-3.5 w-3.5" />
            Refresh
          </button>
        </div>
        <div className="flex items-center gap-2 text-xs text-muted-foreground">
          <Shield className="h-3.5 w-3.5 text-[var(--color-brand-cyan)]" />
          <span>PAM & Bastion Integrations</span>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto px-4 py-4">
        {error && (
          <div className="mb-3 rounded-md border border-[oklch(0.55_0.2_25)]/40 bg-[oklch(0.55_0.2_25)]/10 px-3 py-2 text-xs text-[oklch(0.72_0.18_25)]">
            {error}
          </div>
        )}

        <div className="mb-4 flex items-center justify-between">
          <div>
            <h2 className="text-sm font-semibold text-foreground">Bastion & PAM Providers</h2>
            <p className="text-xs text-muted-foreground">
              Sync authorized assets into Hosts and route SSH, Dual-Pane SFTP, and OTP challenges through your bastion.
            </p>
          </div>
        </div>

        {loading ? (
          <div className="flex min-h-40 items-center justify-center text-sm text-muted-foreground">
            Loading providers…
          </div>
        ) : providers.length === 0 ? (
          <div className="flex min-h-80 flex-col items-center justify-center px-6 text-center">
            <div className="flex h-16 w-16 items-center justify-center rounded-2xl bg-[var(--color-surface-2)]">
              <Shield className="h-8 w-8 text-[var(--color-brand-cyan)]" strokeWidth={1.5} />
            </div>
            <h3 className="mt-5 text-base font-semibold text-foreground">
              Connect a PAM or Bastion Provider
            </h3>
            <p className="mt-1 max-w-md text-sm text-muted-foreground">
              Sync authorized assets from JumpServer and connect via KoKo SSH/SFTP with built-in OTP/MFA support.
            </p>
            <div className="mt-4 flex flex-wrap justify-center gap-1.5">
              {descriptors.map((d) => (
                <span
                  key={d.kind}
                  className={[
                    "rounded-full border px-2.5 py-0.5 text-[11px]",
                    d.status === "available"
                      ? "border-[var(--color-brand-cyan)]/40 bg-[var(--color-brand-cyan)]/10 text-[var(--color-brand-cyan)]"
                      : "border-border bg-[var(--color-surface)] text-muted-foreground",
                  ].join(" ")}
                >
                  {d.displayName} {d.status === "planned" ? "· Planned" : ""}
                </span>
              ))}
            </div>
            <button
              onClick={() => {
                setEditingProvider(null);
                setModalOpen(true);
              }}
              className="mt-5 flex items-center gap-1.5 rounded-md bg-[var(--color-brand-orange)] px-4 py-2 text-xs font-semibold text-[var(--color-primary-foreground)] hover:opacity-90"
            >
              <Plus className="h-3.5 w-3.5" />
              Add JumpServer Provider
            </button>
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
            {providers.map((p) => {
              const desc = descriptorFor(p.kind);
              const isSyncing = syncingId === p.id;
              const isTesting = testingId === p.id;
              return (
                <div
                  key={p.id}
                  className="flex flex-col justify-between rounded-xl border border-border bg-[var(--color-surface)] p-4 transition hover:border-border/80"
                >
                  <div>
                    <div className="flex items-start justify-between gap-3">
                      <div className="flex min-w-0 items-center gap-2.5">
                        <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[var(--color-surface-2)] text-xs font-bold text-[var(--color-brand-cyan)]">
                          {desc?.shortBadge ?? "PAM"}
                        </div>
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-semibold text-foreground">
                              {p.name}
                            </span>
                            <span className="rounded border border-[var(--color-brand-cyan)]/35 bg-[var(--color-brand-cyan)]/10 px-1.5 py-0.5 text-[10px] font-medium text-[var(--color-brand-cyan)]">
                              {desc?.displayName ?? p.kind}
                            </span>
                            {!p.enabled && (
                              <span className="rounded border border-border px-1.5 py-0.5 text-[10px] text-muted-foreground">
                                Disabled
                              </span>
                            )}
                          </div>
                          {p.config.kind === "jumpserver" && (
                            <p className="mt-0.5 truncate text-xs text-muted-foreground">
                              {p.config.baseUrl}
                            </p>
                          )}
                        </div>
                      </div>
                    </div>

                    {p.config.kind === "jumpserver" && (
                      <div className="mt-3 grid grid-cols-2 gap-2 rounded-lg border border-border/60 bg-[var(--color-surface-2)]/40 px-3 py-2 text-xs">
                        <div>
                          <span className="text-muted-foreground">User: </span>
                          <span className="font-mono text-foreground">{p.config.username}</span>
                        </div>
                        <div>
                          <span className="text-muted-foreground">KoKo SSH: </span>
                          <span className="font-mono text-foreground">
                            {p.config.sshHost || "(from URL)"}:{p.config.sshPort}
                          </span>
                        </div>
                        <div>
                          <span className="text-muted-foreground">Auth: </span>
                          <span className="text-foreground">
                            {AUTH_METHOD_LABELS[p.config.authMethod]}
                          </span>
                        </div>
                        <div>
                          <span className="text-muted-foreground">Synced hosts: </span>
                          <span className="text-foreground">
                            {p.lastSyncedHostCount ?? 0}
                          </span>
                        </div>
                      </div>
                    )}

                    {p.lastSyncError && (
                      <div className="mt-2.5 flex items-start gap-2 rounded-md border border-[oklch(0.55_0.2_25)]/40 bg-[oklch(0.55_0.2_25)]/10 px-2.5 py-1.5 text-[11px] text-[oklch(0.75_0.16_25)]">
                        <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                        <span className="break-words">{p.lastSyncError}</span>
                      </div>
                    )}
                  </div>

                  <div className="mt-3 flex items-center justify-between border-t border-border/60 pt-3">
                    <span className="text-[11px] text-muted-foreground">
                      {p.lastSyncedAt
                        ? `Last synced ${new Date(p.lastSyncedAt).toLocaleString()}`
                        : "Never synced"}
                    </span>
                    <div className="flex items-center gap-1.5">
                      <button
                        disabled={!p.enabled || isSyncing}
                        onClick={() => void handleSync(p)}
                        className="flex h-7 items-center gap-1.5 rounded-md bg-[var(--color-surface-2)] px-2.5 text-xs font-medium text-foreground hover:enabled:bg-white/10 disabled:cursor-not-allowed disabled:opacity-50"
                      >
                        <RefreshCw className={`h-3 w-3 ${isSyncing ? "animate-spin" : ""}`} />
                        {isSyncing ? "Syncing..." : "Sync Now"}
                      </button>
                      <button
                        disabled={isTesting}
                        onClick={() => void handleQuickTest(p)}
                        className="flex h-7 items-center gap-1 rounded-md border border-border px-2.5 text-xs text-muted-foreground hover:enabled:bg-[var(--color-surface-2)] hover:enabled:text-foreground disabled:opacity-50"
                      >
                        <CheckCircle2 className="h-3 w-3" />
                        {isTesting ? "Testing..." : "Test"}
                      </button>
                      <button
                        title="Edit provider"
                        onClick={() => {
                          setEditingProvider(p);
                          setModalOpen(true);
                        }}
                        className="flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-[var(--color-surface-2)] hover:text-foreground"
                      >
                        <Settings className="h-3.5 w-3.5" />
                      </button>
                      <button
                        title="Remove provider"
                        onClick={() => setRemovingProvider(p)}
                        className="flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-[var(--color-surface-2)] hover:text-[oklch(0.72_0.18_25)]"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {modalOpen && (
        <ProviderModal
          descriptors={descriptors}
          provider={editingProvider}
          onClose={() => {
            setModalOpen(false);
            setEditingProvider(null);
          }}
          onSubmit={(req) => void handleSave(req)}
        />
      )}

      {removingProvider && (
        <RemoveProviderModal
          provider={removingProvider}
          onClose={() => setRemovingProvider(null)}
          onConfirm={(removeHosts) => void handleRemove(removingProvider.id, removeHosts)}
        />
      )}
    </div>
  );
}

function ProviderModal({
  descriptors,
  provider,
  onClose,
  onSubmit,
}: {
  descriptors: ProviderDescriptor[];
  provider: BastionProviderView | null;
  onClose: () => void;
  onSubmit: (req: SaveBastionProviderRequest) => void;
}) {
  const jms = provider?.config.kind === "jumpserver" ? provider.config : null;
  const [selectedKind, setSelectedKind] = useState<BastionProviderKind>(
    provider?.kind ?? "jumpserver",
  );
  const [name, setName] = useState(provider?.name ?? "JumpServer");
  const [enabled, setEnabled] = useState(provider?.enabled ?? true);
  const [baseUrl, setBaseUrl] = useState(jms?.baseUrl ?? "https://");
  const [sshHost, setSshHost] = useState(jms?.sshHost ?? "");
  const [sshPort, setSshPort] = useState(jms?.sshPort ?? 2222);
  const [username, setUsername] = useState(jms?.username ?? "");
  const [authMethod, setAuthMethod] = useState<JumpServerAuthMethod>(
    jms?.authMethod ?? "access_key",
  );
  const [accessKeyId, setAccessKeyId] = useState(jms?.accessKeyId ?? "");
  const [accessKeySecret, setAccessKeySecret] = useState("");
  const [privateToken, setPrivateToken] = useState("");
  const [password, setPassword] = useState("");
  const [sshPassword, setSshPassword] = useState("");
  const [sshKeyId, setSshKeyId] = useState<string | null>(jms?.sshKeyId ?? null);
  const [orgId, setOrgId] = useState(jms?.orgId ?? "");
  const [kokoFormat, setKokoFormat] = useState<KokoUsernameFormat>(
    jms?.kokoFormat ?? "auto",
  );
  const [useAssetIdForLogin, setUseAssetIdForLogin] = useState(
    jms?.useAssetIdForLogin ?? false,
  );
  const [insecureSkipTlsVerify, setInsecureSkipTlsVerify] = useState(
    jms?.insecureSkipTlsVerify ?? false,
  );
  const [showSecrets, setShowSecrets] = useState(false);
  const [sshKeys, setSshKeys] = useState<SshKey[]>([]);
  const [testing, setTesting] = useState(false);
  const [testDetails, setTestDetails] = useState<{ ok: boolean; message: string; details: string[] } | null>(null);

  useEffect(() => {
    let cancelled = false;
    listSshKeys()
      .then((keys) => {
        if (!cancelled) setSshKeys(keys);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, []);

  const activeDescriptor = descriptors.find((d) => d.kind === selectedKind);
  const isAvailable = activeDescriptor?.status === "available" || selectedKind === "jumpserver";

  const hasRequiredAuth = (() => {
    if (selectedKind !== "jumpserver") return false;
    switch (authMethod) {
      case "access_key":
        return Boolean(
          accessKeyId.trim() && (accessKeySecret.trim() || provider?.hasAccessKeySecret),
        );
      case "private_token":
        return Boolean(privateToken.trim() || provider?.hasPrivateToken);
      case "password":
        return Boolean(password.trim() || provider?.hasPassword);
    }
  })();

  const valid =
    isAvailable &&
    Boolean(name.trim() && baseUrl.trim() && username.trim() && hasRequiredAuth);

  const buildRequest = (): SaveBastionProviderRequest => ({
    id: provider?.id ?? null,
    name: name.trim(),
    enabled,
    config: {
      kind: "jumpserver",
      baseUrl: baseUrl.trim(),
      sshHost: sshHost.trim() || null,
      sshPort: sshPort || 2222,
      username: username.trim(),
      authMethod,
      accessKeyId: accessKeyId.trim() || null,
      accessKeySecret: accessKeySecret || null,
      privateToken: privateToken || null,
      password: password || null,
      sshPassword: sshPassword || null,
      sshKeyId,
      insecureSkipTlsVerify,
      orgId: orgId.trim() || null,
      kokoFormat,
      useAssetIdForLogin,
    },
  });

  const handleTest = async () => {
    if (!valid || testing) return;
    flushSync(() => {
      setTesting(true);
      setTestDetails(null);
    });
    try {
      const res = await testBastionProviderConnection({ draft: buildRequest() });
      const ok = res.ok && res.sshGatewayReachable !== false;
      setTestDetails({ ok, message: res.message, details: res.details });
      if (ok) toast.success("Connection test passed", { description: res.message });
      else toast.warning("Connection check warning", { description: res.message });
    } catch (err) {
      const message = String(err);
      setTestDetails({ ok: false, message, details: [] });
      toast.error("Connection test failed", { description: message });
    } finally {
      setTesting(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm"
      onClick={onClose}
    >
      <div
        className="flex max-h-[82vh] w-[580px] max-w-[94vw] flex-col overflow-hidden rounded-xl border border-border bg-[var(--color-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-border bg-[var(--color-sidebar)] px-5 py-3">
          <div className="flex items-center gap-2">
            <Shield className="h-4 w-4 text-[var(--color-brand-cyan)]" />
            <h3 className="text-sm font-semibold text-foreground">
              {provider ? "Edit PAM / Bastion Provider" : "Add PAM / Bastion Provider"}
            </h3>
          </div>
          <button
            onClick={onClose}
            className="flex h-6 w-6 items-center justify-center rounded text-muted-foreground transition hover:bg-[var(--color-surface-2)] hover:text-foreground"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>

        {/* Body */}
        <div className="flex-1 overflow-y-auto">
          {/* Provider Type Picker */}
          {!provider && (
            <div className="border-b border-border px-4 py-3">
              <span className="mb-2 block text-[11px] font-medium uppercase tracking-wider text-muted-foreground">
                Provider Type
              </span>
              <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
                {descriptors.map((desc) => {
                  const active = selectedKind === desc.kind;
                  const planned = desc.status === "planned";
                  return (
                    <button
                      key={desc.kind}
                      type="button"
                      onClick={() => setSelectedKind(desc.kind)}
                      className={[
                        "flex flex-col items-start rounded-lg border px-2.5 py-2 text-left transition",
                        active
                          ? "border-[var(--color-brand-orange)] bg-[var(--color-brand-orange)]/10"
                          : "border-border bg-[var(--color-surface-2)]/40 hover:bg-[var(--color-surface-2)]",
                        planned ? "opacity-75" : "",
                      ].join(" ")}
                    >
                      <div className="flex w-full items-center justify-between gap-1">
                        <span className="text-xs font-semibold text-foreground">
                          {desc.displayName}
                        </span>
                        <span
                          className={[
                            "rounded px-1 py-0.5 text-[9px] font-medium",
                            planned
                              ? "bg-[var(--color-surface)] text-muted-foreground"
                              : "bg-[var(--color-brand-cyan)]/15 text-[var(--color-brand-cyan)]",
                          ].join(" ")}
                        >
                          {planned ? "Planned" : "Native"}
                        </span>
                      </div>
                      <span className="mt-1 line-clamp-2 text-[10px] text-muted-foreground">
                        {desc.description}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {!isAvailable ? (
            <div className="m-4 rounded-xl border border-border bg-[var(--color-surface-2)]/50 p-5 text-center">
              <ShieldAlert className="mx-auto h-8 w-8 text-muted-foreground" />
              <h4 className="mt-3 text-sm font-semibold text-foreground">
                {activeDescriptor?.displayName} Adapter Planned
              </h4>
              <p className="mt-1 text-xs text-muted-foreground">
                {activeDescriptor?.description} The Termifai PAM core trait & registry already reserve this adapter kind; select <strong>JumpServer</strong> to configure a live provider now.
              </p>
            </div>
          ) : (
            <>
              {/* Connection Details */}
              <HostModalSectionTitle icon={<Server className="h-4 w-4" />} title="JumpServer Instance" />
              <div className="border-t border-border">
                <HostModalRow label="Provider Name">
                  <HostModalInput
                    className="w-56"
                    autoFocus
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    placeholder="e.g. Corp JumpServer"
                  />
                </HostModalRow>
                <HostModalRow label="Enabled">
                  <HostModalToggle checked={enabled} onChange={setEnabled} />
                </HostModalRow>
                <HostModalRow label="Core API Base URL">
                  <HostModalInput
                    className="w-56"
                    value={baseUrl}
                    onChange={(e) => setBaseUrl(e.target.value)}
                    placeholder="https://jumpserver.example.com"
                  />
                </HostModalRow>
                <HostModalRow label="KoKo SSH Host" rightText="optional">
                  <HostModalInput
                    className="w-48"
                    value={sshHost}
                    onChange={(e) => setSshHost(e.target.value)}
                    placeholder="Defaults to URL host"
                  />
                </HostModalRow>
                <HostModalRow label="KoKo SSH Port" rightText="2222">
                  <input
                    type="number"
                    value={sshPort}
                    onChange={(e) => setSshPort(Number(e.target.value) || 2222)}
                    dir="ltr"
                    className="h-8 w-24 rounded-md border border-border bg-[var(--color-surface-2)] px-2.5 text-left text-sm text-foreground focus:outline-none focus:ring-1 focus:ring-[var(--color-brand-orange)]/40"
                  />
                </HostModalRow>
                <HostModalRow label="Organization ID" rightText="optional">
                  <HostModalInput
                    className="w-48"
                    value={orgId}
                    onChange={(e) => setOrgId(e.target.value)}
                    placeholder="X-JMS-ORG UUID"
                  />
                </HostModalRow>
              </div>

              {/* Credentials */}
              <HostModalSectionTitle icon={<KeyRound className="h-4 w-4" />} title="Authentication & Vault Secrets" />
              <div className="border-t border-border">
                <HostModalRow label="JumpServer Username">
                  <HostModalInput
                    className="w-56"
                    value={username}
                    onChange={(e) => setUsername(e.target.value)}
                    placeholder="e.g. alice"
                  />
                </HostModalRow>
                <HostModalRow label="Auth Method">
                  <Select
                    value={authMethod}
                    onValueChange={(val) => setAuthMethod(val as JumpServerAuthMethod)}
                  >
                    <SelectTrigger className="h-8 w-56">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="access_key">Access Key (Recommended)</SelectItem>
                      <SelectItem value="private_token">Private Token</SelectItem>
                      <SelectItem value="password">Username & Password (+ MFA)</SelectItem>
                    </SelectContent>
                  </Select>
                </HostModalRow>

                {authMethod === "access_key" && (
                  <>
                    <HostModalRow label="Access Key ID">
                      <HostModalInput
                        className="w-56"
                        value={accessKeyId}
                        onChange={(e) => setAccessKeyId(e.target.value)}
                        placeholder="Access Key ID"
                      />
                    </HostModalRow>
                    <HostModalRow label="Access Key Secret">
                      <div className="relative">
                        <HostModalInput
                          className="w-56 pr-7"
                          type={showSecrets ? "text" : "password"}
                          value={accessKeySecret}
                          onChange={(e) => setAccessKeySecret(e.target.value)}
                          placeholder={
                            provider?.hasAccessKeySecret
                              ? "Saved in vault (leave blank to keep)"
                              : "Access Key Secret"
                          }
                        />
                        <button
                          type="button"
                          onClick={() => setShowSecrets((s) => !s)}
                          className="absolute right-2 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground"
                        >
                          {showSecrets ? <EyeOff className="h-3 w-3" /> : <Eye className="h-3 w-3" />}
                        </button>
                      </div>
                    </HostModalRow>
                  </>
                )}

                {authMethod === "private_token" && (
                  <HostModalRow label="Private Token">
                    <div className="relative">
                      <HostModalInput
                        className="w-56 pr-7"
                        type={showSecrets ? "text" : "password"}
                        value={privateToken}
                        onChange={(e) => setPrivateToken(e.target.value)}
                        placeholder={
                          provider?.hasPrivateToken
                            ? "Saved in vault (leave blank to keep)"
                            : "JumpServer API Token"
                        }
                      />
                      <button
                        type="button"
                        onClick={() => setShowSecrets((s) => !s)}
                        className="absolute right-2 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground"
                      >
                        {showSecrets ? <EyeOff className="h-3 w-3" /> : <Eye className="h-3 w-3" />}
                      </button>
                    </div>
                  </HostModalRow>
                )}

                {authMethod === "password" && (
                  <HostModalRow label="JumpServer Password">
                    <div className="relative">
                      <HostModalInput
                        className="w-56 pr-7"
                        type={showSecrets ? "text" : "password"}
                        value={password}
                        onChange={(e) => setPassword(e.target.value)}
                        placeholder={
                          provider?.hasPassword
                            ? "Saved in vault (leave blank to keep)"
                            : "Password"
                        }
                      />
                      <button
                        type="button"
                        onClick={() => setShowSecrets((s) => !s)}
                        className="absolute right-2 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground"
                      >
                        {showSecrets ? <EyeOff className="h-3 w-3" /> : <Eye className="h-3 w-3" />}
                      </button>
                    </div>
                  </HostModalRow>
                )}

                <HostModalRow label="KoKo SSH Password" rightText="optional">
                  <div className="relative">
                    <HostModalInput
                      className="w-48 pr-7"
                      type={showSecrets ? "text" : "password"}
                      value={sshPassword}
                      onChange={(e) => setSshPassword(e.target.value)}
                      placeholder={
                        provider?.hasSshPassword
                          ? "Saved in vault"
                          : "If using SSH password"
                      }
                    />
                    <button
                      type="button"
                      onClick={() => setShowSecrets((s) => !s)}
                      className="absolute right-2 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground"
                    >
                      {showSecrets ? <EyeOff className="h-3 w-3" /> : <Eye className="h-3 w-3" />}
                    </button>
                  </div>
                </HostModalRow>

                <HostModalRow label="KoKo SSH Key">
                  <Select
                    value={sshKeyId ?? "__none__"}
                    onValueChange={(val) => setSshKeyId(val === "__none__" ? null : val)}
                  >
                    <SelectTrigger className="h-8 w-56">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="__none__">No key (password / agent / OTP)</SelectItem>
                      {sshKeys.map((key) => (
                        <SelectItem key={key.id} value={key.id}>
                          {key.name}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </HostModalRow>
              </div>

              {/* Advanced Options */}
              <HostModalSectionTitle icon={<Settings className="h-4 w-4" />} title="KoKo & TLS Options" />
              <div className="border-t border-border">
                <HostModalRow label="KoKo Login Format">
                  <Select
                    value={kokoFormat}
                    onValueChange={(val) => setKokoFormat(val as KokoUsernameFormat)}
                  >
                    <SelectTrigger className="h-8 w-56">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="auto">Auto (@ or # fallback)</SelectItem>
                      <SelectItem value="at">@ Format (user@account@host)</SelectItem>
                      <SelectItem value="hash"># Format (user#ssh#account#host)</SelectItem>
                    </SelectContent>
                  </Select>
                </HostModalRow>
                <HostModalRow label="Use Asset UUID for Login">
                  <HostModalToggle
                    checked={useAssetIdForLogin}
                    onChange={setUseAssetIdForLogin}
                  />
                </HostModalRow>
                <HostModalRow label="Skip TLS Cert Verification">
                  <HostModalToggle
                    checked={insecureSkipTlsVerify}
                    onChange={setInsecureSkipTlsVerify}
                  />
                </HostModalRow>
              </div>
              <div className="px-4 pb-3 pt-1.5">
                <p className="text-[11px] text-muted-foreground">
                  Secrets are encrypted inside your Argon2id + ChaCha20-Poly1305 vault. Enable TLS skip only for self-signed lab instances.
                </p>
              </div>

              {testDetails && (
                <div
                  className={[
                    "mx-4 mb-4 rounded-lg border px-3 py-2 text-xs",
                    testDetails.ok
                      ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-300"
                      : "border-[oklch(0.55_0.2_25)]/40 bg-[oklch(0.55_0.2_25)]/10 text-[oklch(0.78_0.15_25)]",
                  ].join(" ")}
                >
                  <div className="font-medium">{testDetails.message}</div>
                  {testDetails.details.map((d, i) => (
                    <div key={i} className="mt-0.5 text-[11px] opacity-90">
                      • {d}
                    </div>
                  ))}
                </div>
              )}
            </>
          )}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end gap-2 border-t border-border bg-[var(--color-sidebar)] px-5 py-3">
          <button
            type="button"
            onClick={onClose}
            className="rounded-md px-4 py-1.5 text-sm font-medium text-muted-foreground transition hover:bg-[var(--color-surface-2)] hover:text-foreground"
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={!valid || testing}
            onClick={() => void handleTest()}
            className="rounded-md border border-border bg-[var(--color-surface)] px-4 py-1.5 text-sm font-medium text-foreground disabled:cursor-not-allowed disabled:opacity-50 hover:enabled:bg-[var(--color-surface-2)]"
          >
            {testing ? "Testing..." : "Test Connection"}
          </button>
          <button
            type="button"
            disabled={!valid}
            onClick={() => valid && onSubmit(buildRequest())}
            className="rounded-md bg-[var(--color-brand-orange)] px-4 py-1.5 text-sm font-semibold text-[var(--color-primary-foreground)] disabled:cursor-not-allowed disabled:opacity-50 hover:enabled:opacity-90"
          >
            {provider ? "Save Provider" : "Create Provider"}
          </button>
        </div>
      </div>
    </div>
  );
}

function RemoveProviderModal({
  provider,
  onClose,
  onConfirm,
}: {
  provider: BastionProviderView;
  onClose: () => void;
  onConfirm: (removeSyncedHosts: boolean) => void;
}) {
  const [removeHosts, setRemoveHosts] = useState(true);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm"
      onClick={onClose}
    >
      <div
        className="w-[460px] max-w-[92vw] overflow-hidden rounded-lg border border-border bg-[var(--color-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-border bg-[var(--color-sidebar)] px-5 py-3">
          <h3 className="text-sm font-semibold text-foreground">Remove Provider</h3>
          <button
            onClick={onClose}
            className="flex h-6 w-6 items-center justify-center rounded text-muted-foreground hover:bg-[var(--color-surface-2)] hover:text-foreground"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
        <div className="px-5 py-5">
          <p className="text-sm text-foreground">
            Remove <span className="font-semibold">{provider.name}</span>?
          </p>
          <label className="mt-4 flex cursor-pointer items-center gap-2 text-xs text-muted-foreground">
            <input
              type="checkbox"
              checked={removeHosts}
              onChange={(e) => setRemoveHosts(e.target.checked)}
              className="rounded border-border"
            />
            <span>Also remove hosts and groups synced from this provider</span>
          </label>
          <div className="mt-6 flex items-center justify-end gap-2">
            <button
              onClick={onClose}
              className="rounded-md px-3.5 py-1.5 text-sm text-muted-foreground hover:bg-[var(--color-surface-2)] hover:text-foreground"
            >
              Cancel
            </button>
            <button
              onClick={() => onConfirm(removeHosts)}
              className="rounded-md bg-[oklch(0.68_0.17_25)] px-4 py-1.5 text-sm font-semibold text-white hover:opacity-90"
            >
              Remove
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
