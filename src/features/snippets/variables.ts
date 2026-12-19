import type {
  Host,
  HostGroup,
  SnippetHostField,
  SnippetVariable,
  SshKey,
} from "@/components/app/types";
import { posixShellQuote } from "@/lib/shell-quote";

export interface SnippetHostFieldOption {
  value: SnippetHostField;
  label: string;
  example: string;
  description: string;
}

export const SNIPPET_HOST_FIELD_OPTIONS: readonly SnippetHostFieldOption[] = [
  {
    value: "userAtHost",
    label: "user@host",
    example: "deploy@10.0.1.50",
    description: "SSH/rsync/scp destination target (default)",
  },
  {
    value: "hostname",
    label: "hostname",
    example: "10.0.1.50",
    description: "Hostname or IP address only",
  },
  {
    value: "hostPort",
    label: "host:port",
    example: "10.0.1.50:2222",
    description: "Hostname and port",
  },
  {
    value: "userAtHostPort",
    label: "user@host:port",
    example: "deploy@10.0.1.50:2222",
    description: "User, hostname, and port",
  },
  {
    value: "sshUri",
    label: "ssh:// URI",
    example: "ssh://deploy@10.0.1.50:2222",
    description: "Full SSH URI (Docker -H, git, etc.)",
  },
  {
    value: "sshCommand",
    label: "ssh cmd",
    example: "ssh -p 2222 -i ~/.ssh/id",
    description: "SSH command flags for rsync -e or ssh",
  },
  {
    value: "user",
    label: "user",
    example: "deploy",
    description: "SSH username only",
  },
  {
    value: "port",
    label: "port",
    example: "2222",
    description: "SSH port number (defaults to 22)",
  },
  {
    value: "name",
    label: "name",
    example: "Prod API",
    description: "Saved host display name",
  },
] as const;

export const HOST_DOT_PROPERTY_HINTS = [
  "hostname",
  "user",
  "port",
  "ssh",
  "workingDir",
  "sftpPath",
  "keyPath",
  "name",
] as const;

export interface HostResolutionContext {
  hostsById: ReadonlyMap<string, Host>;
  sshKeysById?: ReadonlyMap<string, SshKey>;
  isLocal?: boolean;
}

/** Cycle-safe nested group path for a host's `groupId`, or null when ungrouped. */
export function hostGroupPath(
  groups: readonly HostGroup[],
  groupId: string | null | undefined,
): string | null {
  if (!groupId) return null;
  const parts: string[] = [];
  const seen = new Set<string>();
  let cur: HostGroup | undefined = groups.find((g) => g.id === groupId);
  while (cur) {
    if (seen.has(cur.id)) break;
    seen.add(cur.id);
    parts.unshift(cur.name);
    cur = cur.parentId ? groups.find((g) => g.id === cur!.parentId) : undefined;
  }
  return parts.length > 0 ? parts.join(" › ") : null;
}

function bracketIpv6Host(hostname: string): string {
  return hostname.includes(":") && !hostname.startsWith("[") ? `[${hostname}]` : hostname;
}

/** Formats a saved `Host` according to the requested snippet field. */
export function formatHostField(
  host: Host,
  field: SnippetHostField = "userAtHost",
  ctx?: Pick<HostResolutionContext, "sshKeysById" | "isLocal">,
): string {
  const port = host.port || 22;
  const bracketedHost = bracketIpv6Host(host.hostname);

  switch (field) {
    case "userAtHost":
      return host.user ? `${host.user}@${host.hostname}` : host.hostname;
    case "hostname":
      return host.hostname;
    case "hostPort":
      return `${bracketedHost}:${port}`;
    case "userAtHostPort":
      return host.user ? `${host.user}@${bracketedHost}:${port}` : `${bracketedHost}:${port}`;
    case "sshUri":
      return `ssh://${host.user ? `${host.user}@` : ""}${bracketedHost}:${port}`;
    case "sshCommand": {
      const parts = ["ssh"];
      if (port !== 22) {
        parts.push("-p", String(port));
      }
      if (ctx?.isLocal && host.sshKeyId) {
        const keyPath = ctx.sshKeysById?.get(host.sshKeyId)?.privateKeyPath?.trim();
        if (keyPath) {
          parts.push("-i", posixShellQuote(keyPath));
        }
      }
      return parts.join(" ");
    }
    case "user":
      return host.user;
    case "port":
      return String(port);
    case "name":
      return host.name;
  }
}

/** Builds initial wizard variable values from variable definitions and available hosts. */
export function buildInitialVariableValues(
  variables: readonly SnippetVariable[],
  hosts: readonly Host[],
): Record<string, string> {
  const hostIds = new Set(hosts.map((h) => h.id));
  const defaults: Record<string, string> = {};

  for (const v of variables) {
    if (v.type === "enum") {
      defaults[v.name] =
        v.defaultValue && v.options?.includes(v.defaultValue)
          ? v.defaultValue
          : (v.options?.[0] ?? "");
    } else if (v.type === "host") {
      defaults[v.name] =
        v.defaultValue && hostIds.has(v.defaultValue)
          ? v.defaultValue
          : (hosts[0]?.id ?? "");
    } else {
      defaults[v.name] = v.defaultValue ?? "";
    }
  }

  return defaults;
}

/** Filters hosts for the interactive picker across name, address, user, port, OS, tags, and group path. */
export function filterHostsForPicker(
  hosts: readonly Host[],
  groups: readonly HostGroup[],
  query: string,
): Host[] {
  const q = query.trim().toLowerCase();
  if (!q) return [...hosts];

  return hosts.filter((host) => {
    const groupPath = hostGroupPath(groups, host.groupId)?.toLowerCase() ?? "";
    const target = host.user ? `${host.user}@${host.hostname}` : host.hostname;
    const fields = [
      host.name,
      host.hostname,
      host.user,
      target,
      String(host.port || 22),
      host.os,
      groupPath,
      ...(host.tags ?? []),
    ];
    return fields.some((field) => field.toLowerCase().includes(q));
  });
}

const HOST_DOT_KEYS = [
  "target",
  "userAtHost",
  "hostname",
  "host",
  "user",
  "port",
  "hostPort",
  "userAtHostPort",
  "sshUri",
  "ssh",
  "sshCommand",
  "keyPath",
  "name",
  "workingDir",
  "sftpPath",
] as const;

/**
 * Resolves `{{var}}`, `${var}`, and `{var}` placeholders in a single pass.
 *
 * Host variables expand according to `v.hostField` (defaulting to `userAtHost`)
 * and expose dot-notation properties (`{{var.hostname}}`, `{{var.port}}`,
 * `{{var.ssh}}`, `{{var.workingDir}}`, etc.) without ever exposing passwords
 * or leaking internal host IDs when a host is missing.
 */
export function resolveSnippetVariables(
  text: string,
  variables: readonly SnippetVariable[] | undefined,
  varValues: Record<string, string> | undefined,
  hostCtx?: HostResolutionContext,
): string {
  if (!variables?.length) return text;

  const replacements = new Map<string, string>();

  // Populate host dot-properties first so explicit variable names take precedence if colliding.
  for (const v of variables) {
    if (v.type !== "host" || !v.name) continue;
    const selectedId = varValues?.[v.name] ?? v.defaultValue ?? "";
    const host = selectedId ? hostCtx?.hostsById.get(selectedId) : undefined;

    if (!host) {
      for (const prop of HOST_DOT_KEYS) {
        replacements.set(`${v.name}.${prop}`, "");
      }
      continue;
    }

    const keyPath =
      (host.sshKeyId ? hostCtx?.sshKeysById?.get(host.sshKeyId)?.privateKeyPath?.trim() : undefined) ??
      "";
    const sshCmd = formatHostField(host, "sshCommand", hostCtx);
    const userAtHost = formatHostField(host, "userAtHost", hostCtx);

    replacements.set(`${v.name}.target`, userAtHost);
    replacements.set(`${v.name}.userAtHost`, userAtHost);
    replacements.set(`${v.name}.hostname`, host.hostname);
    replacements.set(`${v.name}.host`, host.hostname);
    replacements.set(`${v.name}.user`, host.user);
    replacements.set(`${v.name}.port`, String(host.port || 22));
    replacements.set(`${v.name}.hostPort`, formatHostField(host, "hostPort", hostCtx));
    replacements.set(`${v.name}.userAtHostPort`, formatHostField(host, "userAtHostPort", hostCtx));
    replacements.set(`${v.name}.sshUri`, formatHostField(host, "sshUri", hostCtx));
    replacements.set(`${v.name}.ssh`, sshCmd);
    replacements.set(`${v.name}.sshCommand`, sshCmd);
    replacements.set(`${v.name}.keyPath`, keyPath);
    replacements.set(`${v.name}.name`, host.name);
    replacements.set(`${v.name}.workingDir`, host.workingDirectory?.trim() ?? "");
    replacements.set(`${v.name}.sftpPath`, host.defaultSftpPath?.trim() ?? "");
  }

  for (const v of variables) {
    if (!v.name) continue;
    if (v.type === "host") {
      const selectedId = varValues?.[v.name] ?? v.defaultValue ?? "";
      const host = selectedId ? hostCtx?.hostsById.get(selectedId) : undefined;
      replacements.set(
        v.name,
        host ? formatHostField(host, v.hostField ?? "userAtHost", hostCtx) : "",
      );
    } else {
      replacements.set(v.name, varValues?.[v.name] ?? v.defaultValue ?? "");
    }
  }

  return text.replace(
    /\{\{([^{}]+)\}\}|\$\{([^{}]+)\}|\{([^{}]+)\}/g,
    (match, g1?: string, g2?: string, g3?: string) => {
      const key = g1 ?? g2 ?? g3;
      if (key !== undefined && replacements.has(key)) {
        return replacements.get(key)!;
      }
      return match;
    },
  );
}
