export type OsKind = "ubuntu" | "debian" | "centos" | "alpine" | "macos" | "windows" | "other";

export type BastionProviderKind =
  | "jumpserver"
  | "boundary"
  | "teleport"
  | "cyberark"
  | "ssh_jump_host";

export type ProviderImplementationStatus = "available" | "planned";

export interface ProviderCapabilities {
  syncHosts: boolean;
  ssh: boolean;
  sftp: boolean;
  portForward: boolean;
  interactiveOtp: boolean;
  proxyJump: boolean;
  ephemeralSessions: boolean;
}

export interface ProviderDescriptor {
  kind: BastionProviderKind;
  displayName: string;
  shortBadge: string;
  description: string;
  status: ProviderImplementationStatus;
  capabilities: ProviderCapabilities;
}

export type HostSyncState = "synced" | "stale" | "error";

export interface HostBastionMeta {
  providerKind: BastionProviderKind;
  providerId: string;
  externalAssetId: string;
  remoteTargetHint?: string;
  accountName?: string;
  accountAlias?: string | null;
  orgId?: string;
  orgName?: string;
  protocols?: string[];
  sftpAllowed?: boolean;
  portForwardAllowed?: boolean;
  disambiguateById?: boolean;
  syncState: HostSyncState;
  lastSyncedAt?: string;
  localNameOverride?: boolean;
  localGroupOverride?: boolean;
  syncedTags?: string[];
}

export interface GroupBastionMeta {
  providerKind: BastionProviderKind;
  providerId: string;
  externalNodeId: string;
  externalNodeKey?: string;
}

export type JumpServerAuthMethod = "access_key" | "private_token" | "password";
export type KokoUsernameFormat = "auto" | "at" | "hash";

export type BastionProviderViewConfig =
  | {
      kind: "jumpserver";
      baseUrl: string;
      sshHost?: string | null;
      sshPort: number;
      username: string;
      authMethod: JumpServerAuthMethod;
      accessKeyId?: string | null;
      sshKeyId?: string | null;
      insecureSkipTlsVerify: boolean;
      orgId?: string | null;
      kokoFormat: KokoUsernameFormat;
      useAssetIdForLogin: boolean;
    }
  | { kind: "boundary"; addr: string; authMethodId?: string | null }
  | { kind: "teleport"; proxyAddr: string; cluster?: string | null }
  | { kind: "cyberark"; baseUrl: string; psmSshHost?: string | null }
  | { kind: "ssh_jump_host"; jumpHostId: string };

export interface BastionProviderView {
  id: string;
  name: string;
  enabled: boolean;
  kind: BastionProviderKind;
  config: BastionProviderViewConfig;
  hasAccessKeySecret: boolean;
  hasPrivateToken: boolean;
  hasPassword: boolean;
  hasSshPassword: boolean;
  lastSyncedAt?: string | null;
  lastSyncError?: string | null;
  lastSyncedHostCount?: number | null;
  createdAt: string;
  updatedAt: string;
}

export type SaveBastionProviderConfigInput =
  | {
      kind: "jumpserver";
      baseUrl: string;
      sshHost?: string | null;
      sshPort?: number | null;
      username: string;
      authMethod: JumpServerAuthMethod;
      accessKeyId?: string | null;
      accessKeySecret?: string | null;
      clearAccessKeySecret?: boolean;
      privateToken?: string | null;
      clearPrivateToken?: boolean;
      password?: string | null;
      clearPassword?: boolean;
      sshPassword?: string | null;
      clearSshPassword?: boolean;
      sshKeyId?: string | null;
      insecureSkipTlsVerify?: boolean;
      orgId?: string | null;
      kokoFormat?: KokoUsernameFormat;
      useAssetIdForLogin?: boolean;
    }
  | { kind: "boundary"; addr: string; authMethodId?: string | null }
  | { kind: "teleport"; proxyAddr: string; cluster?: string | null }
  | { kind: "cyberark"; baseUrl: string; psmSshHost?: string | null }
  | { kind: "ssh_jump_host"; jumpHostId: string };

export interface SaveBastionProviderRequest {
  id?: string | null;
  name: string;
  enabled: boolean;
  config: SaveBastionProviderConfigInput;
}

export interface TestProviderConnectionResult {
  ok: boolean;
  message: string;
  username?: string | null;
  sshGatewayReachable?: boolean | null;
  details: string[];
}

export interface SyncDiffSummary {
  added: number;
  updated: number;
  removed: number;
  unchanged: number;
  groupsAdded: number;
  groupsUpdated: number;
  groupsRemoved: number;
  removedHostIds: string[];
  removedGroupIds: string[];
}

export interface BastionSyncResult {
  providerId: string;
  diff: SyncDiffSummary;
  warnings: string[];
  syncedHostCount: number;
  syncedAt: string;
}

export interface PreparedSshLaunch {
  command: string;
  connectionLabel: string;
  connectionTitle: string;
  displayTarget: string;
}

export type InteractiveChallengeKind = "otp" | "password" | "confirmation";

export interface OtpChallengeEvent {
  challengeId: string;
  providerKind: BastionProviderKind;
  providerName: string;
  title: string;
  prompt: string;
  hint?: string | null;
  echo: boolean;
  kind: InteractiveChallengeKind;
  sessionId?: string | null;
}

export interface Host {
  id: string;
  name: string;
  user: string;
  hostname: string;
  port: number;
  os: OsKind;
  tags?: string[];
  lastUsed?: string; // ISO date string
  groupId?: string | null;
  authMethod?: "password" | "key";
  password?: string;
  sshKeyId?: string | null;
  showStatusInDashboard?: boolean;
  workingDirectory?: string;
  defaultSftpPath?: string;
  /** Marks this host as the SFTP sync target (Settings → Sync → My Server). At most one host can have this set. */
  syncServer?: boolean;
  // ترمینال SSH داخل tmux باز بشه که سشن بعد از قطعی زنده بمونه؟
  // پیش‌فرض خاموش، چون tmux خروجی‌های پرحجم رو کامل به اسکرول‌بک لوکال نمی‌رسونه.
  resilientSession?: boolean;
  bastion?: HostBastionMeta;
}

export interface HostGroup {
  id: string;
  name: string;
  parentId: string | null;
  bastion?: GroupBastionMeta;
}

export type SidebarKey =
  | "dashboard"
  | "hosts"
  | "providers"
  | "keychain"
  | "port-forwarding"
  | "snippets"
  | "ssh-keys"
  | "logs";

export type TabKind = "vaults" | "sftp" | "terminal" | "dashboard";

export interface AppTab {
  id: string;
  kind: TabKind;
  title: string;
  closable: boolean;
  sessionId?: string; // for terminal tabs to preserve session across switches
  initialCommand?: string;
  cwd?: string; // starting directory for local terminal tabs

  readyMarker?: string;
  connectionLabel?: string;
  connectionTitle?: string;
  hostId?: string; // present for SSH host tabs — used to distinguish from local terminal
  isBastion?: boolean;
  remoteShellSid?: string;
  tmuxSession?: string;
  // SFTP-specific fields
  sftpSessionId?: string;     // backend SFTP session ID once connected
  sftpHostId?: string;        // which host this SFTP tab is for
  // Dashboard-specific fields
  dashboardHostId?: string;   // which host this dashboard tab is for
  dashboardHost?: Host;       // initial host snapshot for instant render
}

export type SnippetKind = "text" | "command" | "script";

export type SnippetOsTarget =
  | "all"
  | "local"
  | "linux"
  | "windows"
  | "ubuntu"
  | "debian"
  | "centos"
  | "alpine";

export interface SnippetGroup {
  id: string;
  name: string;
  parentId: string | null;
}

export type SnippetVariableType = "text" | "enum" | "host";

export type SnippetHostField =
  | "userAtHost"
  | "hostname"
  | "hostPort"
  | "userAtHostPort"
  | "sshUri"
  | "sshCommand"
  | "user"
  | "port"
  | "name";

export interface SnippetVariable {
  _id?: string; // unique ID for drag-and-drop tracking
  name: string;
  label?: string;
  type: SnippetVariableType;
  defaultValue?: string;
  options?: string[]; // for enum type
  hostField?: SnippetHostField; // for host type (defaults to "userAtHost")
}

export interface Snippet {
  id: string;
  kind: SnippetKind;
  name: string;
  /** For "text" kind — the inline template body */
  body?: string;
  /** For "command" kind — a single executable command */
  command?: string;
  /** For "script" kind — a full bash script */
  script?: string;
  variables?: SnippetVariable[];
  groupId?: string | null;
  /** For "text" kind only — typing this word in the terminal auto-expands it to `body`. */
  keyword?: string;
  /** Restricts which hosts this snippet is offered on. Empty/absent = all OS. */
  osTargets?: SnippetOsTarget[];
  createdAt?: string; // ISO date string
  runAsSudo?: boolean;
}

export type SshKeyType = "ed25519" | "rsa";

export interface SshKey {
  id: string;
  name: string;
  type: SshKeyType;
  size?: number; // for RSA
  fingerprint: string;
  remark?: string;
  hasPassphrase?: boolean;
  createdAt: string; // ISO date string
  publicKey?: string;
  publicKeyPath?: string;
  privateKeyPath?: string;
}

export type TunnelDirection = "local" | "remote" | "dynamic";

export interface PortForwardRule {
  id: string;
  name: string;
  hostId: string;
  direction: TunnelDirection;
  localHost: string;
  localPort: number;
  remoteHost: string;
  remotePort: number;
  autoConnect: boolean;
  createdAt: string;
}

export interface TunnelStatus {
  ruleId: string;
  active: boolean;
  pid?: number | null;
  error?: string | null;
}

export interface LocalFileEntry {
  name: string;
  path: string;
  is_dir: boolean;
  size: number | null;
  modified: string | null;
}

export interface RemoteFileEntry {
  name: string;
  path: string;
  is_dir: boolean;
  is_symlink: boolean;
  size: number | null;
  permissions: number | null;
  modified: string | null;
}

export interface TransferProgress {
  session_id: string;
  file_name: string;
  bytes_transferred: number;
  total_bytes: number;
}

export type SftpTransferStatusKind =
  | "idle"
  | "transferring"
  | "reconnecting"
  | "resuming"
  | "paused";

export interface SftpTransferStatus {
  status: SftpTransferStatusKind;
  message: string;
  attempt?: number | null;
  max_attempts?: number | null;
}

export interface SftpConflictInfo {
  session_id: string;
  file_name: string;
  dest_path: string;
  kind: "file" | "dir";
  direction: "upload" | "download";
  existing_size: number | null;
  existing_modified: string | null;
  incoming_size: number | null;
  incoming_modified: string | null;
}

