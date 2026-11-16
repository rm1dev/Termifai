import type { HomaiPermissionMode, HomaiTerminalContext } from "@/lib/api/homai";

/** Never silently downgrade a request to chat-only after a terminal failure. */
export async function terminalContext(sessionId: string | undefined, mode: HomaiPermissionMode, revision: (id: string) => Promise<number>): Promise<HomaiTerminalContext | undefined> {
  if (!sessionId) {
    if (mode !== "chatOnly") throw new Error("No connected terminal is available. Connect a terminal or select Chat only.");
    return undefined;
  }
  if (mode === "chatOnly") return { sessionId, shellReady: false, inputRevision: 0, permissionMode: mode };
  try { return { sessionId, shellReady: true, inputRevision: await revision(sessionId), permissionMode: mode }; }
  catch (error) { throw new Error(`Terminal actions unavailable: ${String(error)}`); }
}
