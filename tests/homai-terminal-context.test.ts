import { expect, test } from "bun:test";
import { terminalContext } from "../src/features/homai/terminal-context";
import { chatHistory, finishResponse, type ChatEntry } from "../src/features/homai/response-state";

test("Full access and Supervised bind tools to the current revision", async () => {
  for (const mode of ["supervised", "fullAccess"] as const) {
    expect(await terminalContext("terminal", mode, async () => 7)).toEqual({ sessionId: "terminal", shellReady: true, permissionMode: mode, inputRevision: 7 });
  }
});
test("terminal failures cannot silently turn an action request into chat only", async () => {
  for (const mode of ["supervised", "fullAccess"] as const) {
    await expect(terminalContext("terminal", mode, async () => { throw Error("disconnected"); })).rejects.toThrow("Terminal actions unavailable");
    await expect(terminalContext(undefined, mode, async () => 0)).rejects.toThrow("No connected terminal");
  }
});
test("Chat only does not request an action revision or grant tools", async () => {
  const forbidden = async () => { throw Error("must not run"); };
  expect(await terminalContext("terminal", "chatOnly", forbidden)).toMatchObject({ shellReady: false, permissionMode: "chatOnly" });
  expect(await terminalContext(undefined, "chatOnly", forbidden)).toBeUndefined();
});
test("failed replies keep the actual error and cannot teach a retry that tools are unavailable", () => {
  const partial: ChatEntry = { role: "assistant", requestId: "one", content: "I have no tools" };
  const failed = finishResponse(partial, undefined, "Provider connection failed");
  expect(failed.error).toBe("Provider connection failed");
  expect(chatHistory([{ role: "user", content: "بررسی کن" }, failed])).toEqual([{ role: "user", content: "بررسی کن" }]);
});
