import { messageBlocks } from "./message-blocks";
import { useState } from "react";
import { SnippetModal } from "@/features/snippets/SnippetsView";
import { listSnippets, saveSnippet } from "@/lib/api/snippets";
import { notifySnippetsChanged } from "@/lib/snippets-events";
import type { Snippet, SnippetGroup } from "@/components/app/types";

export function HomaiSnippetAction({ content }: { content: string }) {
  const [draft, setDraft] = useState<Snippet>();
  const [groups, setGroups] = useState<SnippetGroup[]>([]);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const blocks = messageBlocks(content).filter(block => block.kind === "code" && block.complete && block.content.trim()).map(block => block.content);
  async function open(script: string) {
    setBusy(true); setError(""); setSaved(false);
    try {
      const result = await listSnippets(); setGroups(result.groups);
      setDraft({ id: crypto.randomUUID(), name: "Homai snippet", kind: "script", script, osTargets: ["all"], runAsSudo: false });
    } catch (err) { setError(String(err)); } finally { setBusy(false); }
  }
  async function save(snippet: Snippet) {
    setBusy(true); setError("");
    try { await saveSnippet(snippet); notifySnippetsChanged(); setDraft(undefined); setSaved(true); }
    catch (err) { setError(String(err)); }
    finally { setBusy(false); }
  }
  if (!blocks.length) return null;
  return <div className="mt-2 space-y-2">
    <div className="flex flex-wrap gap-2">{blocks.map((script, index) => <button key={index} disabled={busy} className="rounded border border-border px-2 py-1 text-xs hover:bg-accent disabled:opacity-50" onClick={() => void open(script)}>Save code {blocks.length > 1 ? index + 1 : ""} as snippet</button>)}</div>
    {saved && <p role="status" className="text-xs text-muted-foreground">Snippet saved. Nothing was executed.</p>}
    {error && <p role="alert" className="text-xs text-destructive">{error}</p>}
    {draft && <SnippetModal creating snippet={draft} groups={groups} onClose={() => { if (!busy) setDraft(undefined); }} onSubmit={snippet => { if (!busy) void save(snippet); }} />}
  </div>;
}
