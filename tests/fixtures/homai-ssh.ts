// Authenticated loopback-only SSH fixture; requires ssh2 in an isolated npm root.
// HOMAI_SSH_FIXTURE_ROOT=/tmp/termifai-ssh-validation bun tests/fixtures/homai-ssh.ts
import { createRequire } from "node:module";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
const root = process.env.HOMAI_SSH_FIXTURE_ROOT;
if (!root) throw new Error("Set HOMAI_SSH_FIXTURE_ROOT to the isolated fixture directory");
const { Server, utils } = createRequire(join(root, "package.json"))("ssh2");
const publicKey = utils.parseKey(readFileSync(join(root, "client_key.pub")));
if (publicKey instanceof Error) throw publicKey;
const port = 18762;
const hostPublic = readFileSync(join(root, "host_key.pub"), "utf8").trim();
writeFileSync(join(root, "known_hosts"), `[127.0.0.1]:${port} ${hostPublic}\n`, { mode: 0o600 });
const clients = new Set<any>();
const server = new Server({ hostKeys: [readFileSync(join(root, "host_key"))] }, (client: any) => {
  clients.add(client);
  client.on("error", () => {}).on("close", () => clients.delete(client));
  client.on("authentication", (ctx: any) => {
    if (ctx.username !== "homai" || ctx.method !== "publickey" || ctx.key.algo !== publicKey.type || !ctx.key.data.equals(publicKey.getPublicSSH())) return ctx.reject();
    if (ctx.signature && publicKey.verify(ctx.blob, ctx.signature, ctx.hashAlgo) !== true) return ctx.reject();
    ctx.accept();
  });
  client.on("ready", () => client.on("session", (accept: any) => {
    const session = accept();
    let cols = 100, rows = 30;
    let proc: any;
    session.on("pty", (accept: any, _reject: any, info: any) => { cols = info.cols; rows = info.rows; accept(); });
    session.on("window-change", (_accept: any, _reject: any, info: any) => proc?.terminal?.resize(info.cols, info.rows));
    function start(accept: any, command?: string) {
      const stream = accept();
      proc = Bun.spawn(command ? ["/bin/sh", "-c", command] : ["/bin/sh", "-i"], {
        cwd: join(root!, "remote"), env: { ...process.env, TERM: "xterm-256color", HOMAI_SSH_SIDE: "server" },
        terminal: { cols, rows, data(_terminal, data) { stream.write(data); } },
      });
      stream.on("data", (data: Buffer) => proc.terminal?.write(data));
      stream.on("close", () => { proc.kill(); proc.terminal?.close(); });
      void proc.exited.then((code: number) => { stream.exit(code); stream.end(); proc.terminal?.close(); });
      console.log(JSON.stringify({ event: "ssh-shell-started", pty: true }));
    }
    session.on("shell", (accept: any) => start(accept));
    session.on("exec", (accept: any, _reject: any, info: any) => start(accept, info.command));
  }));
});
server.listen(port, "127.0.0.1", () => console.log(`Homai SSH fixture ready on 127.0.0.1:${port}`));
function stop() { for (const client of clients) client.end(); server.close(() => process.exit(0)); }
process.on("SIGTERM", stop); process.on("SIGINT", stop);
