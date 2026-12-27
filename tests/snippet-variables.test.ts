import { expect, test } from "bun:test";
import type { Host, HostGroup, SnippetVariable, SshKey } from "../src/components/app/types";
import {
  buildInitialVariableValues,
  filterHostsForPicker,
  formatHostField,
  hostGroupPath,
  resolveSnippetVariables,
} from "../src/features/snippets/variables";

const prodHost: Host = {
  id: "h-prod",
  name: "Prod API",
  user: "deploy",
  hostname: "10.0.1.50",
  port: 2222,
  os: "ubuntu",
  tags: ["prod", "api"],
  groupId: "g-child",
  authMethod: "key",
  password: "super-secret-password",
  sshKeyId: "k-prod",
  workingDirectory: "/srv/app",
  defaultSftpPath: "/var/backups",
};

const bastionHost: Host = {
  id: "h-jump",
  name: "Bastion EU",
  user: "ops",
  hostname: "bastion.example.com",
  port: 22,
  os: "debian",
  tags: ["jump"],
  groupId: "g-root",
};

const ipv6Host: Host = {
  id: "h-v6",
  name: "IPv6 Node",
  user: "root",
  hostname: "2001:db8::1",
  port: 22,
  os: "alpine",
};

const sshKeys: SshKey[] = [
  {
    id: "k-prod",
    name: "Prod Key",
    type: "ed25519",
    fingerprint: "SHA256:abc",
    createdAt: "2026-01-01T00:00:00Z",
    privateKeyPath: "/Users/admin/Library/Application Support/termifai/keys/prod's key",
  },
];

const groups: HostGroup[] = [
  { id: "g-root", name: "Production", parentId: null },
  { id: "g-child", name: "Backend", parentId: "g-root" },
  { id: "c-1", name: "Cycle A", parentId: "c-2" },
  { id: "c-2", name: "Cycle B", parentId: "c-1" },
];

test("formatHostField formats all 9 host field variants, ports, IPv6, and local vs remote sshCommand", () => {
  const sshKeysById = new Map(sshKeys.map((k) => [k.id, k]));

  expect(formatHostField(prodHost, "userAtHost")).toBe("deploy@10.0.1.50");
  expect(formatHostField(prodHost, "hostname")).toBe("10.0.1.50");
  expect(formatHostField(prodHost, "hostPort")).toBe("10.0.1.50:2222");
  expect(formatHostField(prodHost, "userAtHostPort")).toBe("deploy@10.0.1.50:2222");
  expect(formatHostField(prodHost, "sshUri")).toBe("ssh://deploy@10.0.1.50:2222");
  expect(formatHostField(prodHost, "user")).toBe("deploy");
  expect(formatHostField(prodHost, "port")).toBe("2222");
  expect(formatHostField(prodHost, "name")).toBe("Prod API");

  // Local terminal includes -p (when != 22) and POSIX-quoted -i key path
  expect(
    formatHostField(prodHost, "sshCommand", { sshKeysById, isLocal: true }),
  ).toBe(
    "ssh -p 2222 -i '/Users/admin/Library/Application Support/termifai/keys/prod'\\''s key'",
  );

  // Remote SSH terminal omits local -i key path so remote-to-remote doesn't fail
  expect(
    formatHostField(prodHost, "sshCommand", { sshKeysById, isLocal: false }),
  ).toBe("ssh -p 2222");

  // Default port 22 omits -p in sshCommand
  expect(
    formatHostField(bastionHost, "sshCommand", { sshKeysById, isLocal: true }),
  ).toBe("ssh");
  expect(formatHostField(bastionHost, "port")).toBe("22");

  // IPv6 hostnames are bracketed in port/URI formats
  expect(formatHostField(ipv6Host, "hostPort")).toBe("[2001:db8::1]:22");
  expect(formatHostField(ipv6Host, "userAtHostPort")).toBe("root@[2001:db8::1]:22");
  expect(formatHostField(ipv6Host, "sshUri")).toBe("ssh://root@[2001:db8::1]:22");
  expect(
    formatHostField({ ...ipv6Host, hostname: "[2001:db8::1]" }, "hostPort"),
  ).toBe("[2001:db8::1]:22");
});

test("resolveSnippetVariables handles rsync, scp, multi-host, dot properties, and legacy syntax", () => {
  const hostsById = new Map([prodHost, bastionHost].map((h) => [h.id, h]));
  const sshKeysById = new Map(sshKeys.map((k) => [k.id, k]));

  const rsyncVars: SnippetVariable[] = [
    { name: "localpath", type: "text" },
    { name: "dstserver", type: "host", hostField: "userAtHost" },
    { name: "dstpath", type: "text" },
  ];

  expect(
    resolveSnippetVariables(
      "rsync -az {{localpath}} {{dstserver}}:{{dstpath}}",
      rsyncVars,
      { localpath: "./dist/", dstserver: "h-prod", dstpath: "/var/www/" },
      { hostsById, sshKeysById, isLocal: true },
    ),
  ).toBe("rsync -az ./dist/ deploy@10.0.1.50:/var/www/");

  expect(
    resolveSnippetVariables(
      'rsync -az -e "{{dstserver.ssh}}" {{localpath}} {{dstserver}}:{{dstpath}}',
      rsyncVars,
      { localpath: "./dist/", dstserver: "h-prod", dstpath: "/var/www/" },
      { hostsById, sshKeysById, isLocal: true },
    ),
  ).toBe(
    `rsync -az -e "ssh -p 2222 -i '/Users/admin/Library/Application Support/termifai/keys/prod'\\''s key'" ./dist/ deploy@10.0.1.50:/var/www/`,
  );

  expect(
    resolveSnippetVariables(
      'rsync -az -e "{{dstserver.ssh}}" {{localpath}} {{dstserver}}:{{dstpath}}',
      rsyncVars,
      { localpath: "./dist/", dstserver: "h-prod", dstpath: "/var/www/" },
      { hostsById, sshKeysById, isLocal: false },
    ),
  ).toBe('rsync -az -e "ssh -p 2222" ./dist/ deploy@10.0.1.50:/var/www/');

  expect(
    resolveSnippetVariables(
      "scp -P {{dstserver.port}} {{file}} {{dstserver}}:{{dstserver.sftpPath}}",
      [
        { name: "file", type: "text" },
        { name: "dstserver", type: "host" },
      ],
      { file: "archive.tar.gz", dstserver: "h-prod" },
      { hostsById, sshKeysById, isLocal: true },
    ),
  ).toBe("scp -P 2222 archive.tar.gz deploy@10.0.1.50:/var/backups");

  // Multi-host snippet
  expect(
    resolveSnippetVariables(
      "ssh -J {{jump}} {{target}}",
      [
        { name: "jump", type: "host" },
        { name: "target", type: "host" },
      ],
      { jump: "h-jump", target: "h-prod" },
      { hostsById, sshKeysById, isLocal: true },
    ),
  ).toBe("ssh -J ops@bastion.example.com deploy@10.0.1.50");

  // All dot properties
  expect(
    resolveSnippetVariables(
      [
        "{{s.target}}",
        "{{s.userAtHost}}",
        "{{s.hostname}}",
        "{{s.host}}",
        "{{s.user}}",
        "{{s.port}}",
        "{{s.hostPort}}",
        "{{s.userAtHostPort}}",
        "{{s.sshUri}}",
        "{{s.ssh}}",
        "{{s.sshCommand}}",
        "{{s.keyPath}}",
        "{{s.name}}",
        "{{s.workingDir}}",
        "{{s.sftpPath}}",
      ].join("|"),
      [{ name: "s", type: "host" }],
      { s: "h-prod" },
      { hostsById, sshKeysById, isLocal: false },
    ),
  ).toBe(
    [
      "deploy@10.0.1.50",
      "deploy@10.0.1.50",
      "10.0.1.50",
      "10.0.1.50",
      "deploy",
      "2222",
      "10.0.1.50:2222",
      "deploy@10.0.1.50:2222",
      "ssh://deploy@10.0.1.50:2222",
      "ssh -p 2222",
      "ssh -p 2222",
      "/Users/admin/Library/Application Support/termifai/keys/prod's key",
      "Prod API",
      "/srv/app",
      "/var/backups",
    ].join("|"),
  );

  // Legacy {var} and ${var} syntax
  expect(
    resolveSnippetVariables(
      "ping {dst} && echo ${dst.hostname}",
      [{ name: "dst", type: "host", hostField: "hostname" }],
      { dst: "h-prod" },
      { hostsById },
    ),
  ).toBe("ping 10.0.1.50 && echo 10.0.1.50");
});

test("resolveSnippetVariables handles missing hosts, never leaks passwords, and is single-pass", () => {
  const hostsById = new Map([prodHost].map((h) => [h.id, h]));

  // Deleted/missing host ID resolves to empty string without leaking internal ID
  expect(
    resolveSnippetVariables(
      "ssh {{dstserver}} && echo {{dstserver.hostname}}",
      [{ name: "dstserver", type: "host", defaultValue: "h-deleted" }],
      { dstserver: "h-deleted" },
      { hostsById },
    ),
  ).toBe("ssh  && echo ");

  // Password dot-property is never exposed
  const passwordResult = resolveSnippetVariables(
    "echo {{dstserver.password}} {{dstserver}}",
    [{ name: "dstserver", type: "host" }],
    { dstserver: "h-prod" },
    { hostsById },
  );
  expect(passwordResult).toBe("echo {{dstserver.password}} deploy@10.0.1.50");
  expect(passwordResult).not.toContain("super-secret-password");

  // Single-pass safety & Bash/Go template preservation
  expect(
    resolveSnippetVariables(
      "echo '{{msg}}' ${HOME} '{{.Names}}' -> {{dstserver}}",
      [
        { name: "msg", type: "text" },
        { name: "dstserver", type: "host" },
      ],
      { msg: "{{dstserver}}", dstserver: "h-prod" },
      { hostsById },
    ),
  ).toBe("echo '{{dstserver}}' ${HOME} '{{.Names}}' -> deploy@10.0.1.50");
});

test("buildInitialVariableValues resolves defaults and fallbacks for text, enum, and host", () => {
  const vars: SnippetVariable[] = [
    { name: "path", type: "text", defaultValue: "/tmp" },
    { name: "mode_valid", type: "enum", options: ["fast", "full"], defaultValue: "full" },
    { name: "mode_fallback", type: "enum", options: ["fast", "full"], defaultValue: "stale" },
    { name: "host_valid", type: "host", defaultValue: "h-jump" },
    { name: "host_deleted", type: "host", defaultValue: "h-missing" },
    { name: "host_empty_def", type: "host" },
  ];

  expect(buildInitialVariableValues(vars, [prodHost, bastionHost])).toEqual({
    path: "/tmp",
    mode_valid: "full",
    mode_fallback: "fast",
    host_valid: "h-jump",
    host_deleted: "h-prod",
    host_empty_def: "h-prod",
  });

  expect(buildInitialVariableValues([{ name: "srv", type: "host" }], [])).toEqual({
    srv: "",
  });
});

test("filterHostsForPicker and hostGroupPath match nested groups, tags, ports, OS, and cyclic groups", () => {
  const hosts = [prodHost, bastionHost, ipv6Host];

  expect(hostGroupPath(groups, "g-child")).toBe("Production › Backend");
  expect(hostGroupPath(groups, "c-1")).toBe("Cycle B › Cycle A");
  expect(hostGroupPath(groups, null)).toBeNull();

  expect(filterHostsForPicker(hosts, groups, "")).toEqual(hosts);
  expect(filterHostsForPicker(hosts, groups, "deploy@10.0.1.50")).toEqual([prodHost]);
  expect(filterHostsForPicker(hosts, groups, "2222")).toEqual([prodHost]);
  expect(filterHostsForPicker(hosts, groups, "production › backend")).toEqual([prodHost]);
  expect(filterHostsForPicker(hosts, groups, "jump")).toEqual([bastionHost]);
  expect(filterHostsForPicker(hosts, groups, "alpine")).toEqual([ipv6Host]);
  expect(filterHostsForPicker(hosts, groups, "nonexistent")).toEqual([]);
});
