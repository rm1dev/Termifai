export interface ActionResult { text: string; exitCode?: number; truncated?: boolean; redactedCount?: number; envValuesMasked?: boolean }
/** Keep result metadata out of the command/output transcript. */
export function actionResult(result: string | null): ActionResult {
  if (!result) return { text: "" };
  const compact = (text: string) => text.replace(/(?:\r?\n)+$/u, "");
  try {
    const value: unknown = JSON.parse(result);
    if (!value || typeof value !== "object" || Array.isArray(value)) return { text: compact(result) };
    const data = value as Record<string, unknown>;
    if (typeof data.output === "string" || typeof data.error === "string") {
      const parts = [typeof data.output === "string" ? compact(data.output) : "", typeof data.error === "string" ? `Error: ${data.error}` : ""].filter(Boolean);
      const parsed: ActionResult = { text: parts.join("\n"), exitCode: typeof data.exitCode === "number" ? data.exitCode : undefined, truncated: data.truncated === true };
      if (typeof data.redactedCount === "number" && data.redactedCount > 0) parsed.redactedCount = data.redactedCount;
      if (data.envValuesMasked === true) parsed.envValuesMasked = true;
      return parsed;
    }
    return { text: JSON.stringify(value, null, 2) };
  } catch { return { text: compact(result) }; }
}
