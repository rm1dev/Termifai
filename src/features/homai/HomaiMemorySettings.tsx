import { Brain } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { listHosts } from "@/lib/api/hosts";
import type { Host } from "@/components/app/types";
import { useEffect, useId, useState } from "react";
import { listHomaiMemories, saveHomaiMemory, removeHomaiMemory, type HomaiMemory } from "@/lib/api/homai";
export function HomaiMemorySettings() {
  const memoryInputId = useId();
  const [items, setItems] = useState<HomaiMemory[]>([]);
  const [content, setContent] = useState("");
  const [editing, setEditing] = useState<string>();
  const [hostId, setHostId] = useState("");
  const [hosts, setHosts] = useState<Host[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    const refresh = () => {
      void listHosts().then(value => { if (current) setHosts(value.hosts); }).catch(() => {});
      void listHomaiMemories().then(value => { if (current) setItems(value); }).catch(err => { if (current) setError(String(err)); });
    };
    refresh();
    window.addEventListener("focus", refresh);
    return () => { current = false; window.removeEventListener("focus", refresh); };
  }, []);
  async function save() {
    setBusy(true); setError("");
    try {
      await saveHomaiMemory({ id: editing, content, hostId: editing ? items.find(item => item.id === editing)?.hostId : hostId || undefined });
      setItems(await listHomaiMemories()); setContent(""); setEditing(undefined);
    } catch (err) { setError(String(err)); } finally { setBusy(false); }
  }
  async function remove(id: string) {
    setBusy(true); setError("");
    try {
      await removeHomaiMemory(id); setItems(await listHomaiMemories());
      if (editing === id) { setEditing(undefined); setContent(""); }
    } catch (err) { setError(String(err)); } finally { setBusy(false); }
  }
  const button = "rounded-md border border-border px-2 py-1 text-xs hover:bg-accent disabled:opacity-50";
  return <Card><CardHeader><CardTitle className="flex items-center gap-2 text-base"><Brain className="h-4 w-4 text-[var(--color-brand-green)]" />Memory</CardTitle><CardDescription>Independent notes included in encrypted sync. Keep credentials in the vault.</CardDescription></CardHeader><CardContent className="space-y-4">
      <section aria-label="Homai memory">
      {error && <p role="alert" className="mb-3 text-sm text-destructive">{error}</p>}
      {!items.length && <p className="text-sm text-muted-foreground">No memories yet.</p>}
      {items.map(item => <article key={item.id} className="mb-2 rounded-lg border border-border p-3">
        <p dir="auto" className="whitespace-pre-wrap break-words text-sm">{item.content}</p>
        <p className="mt-2 truncate text-xs text-muted-foreground">{item.hostId ? `Host: ${hosts.find(host => host.id === item.hostId)?.name ?? item.hostId}` : "All hosts"}</p>
        <div className="mt-2 flex gap-2">
          <button disabled={busy} className={button} onClick={() => { setEditing(item.id); setContent(item.content); setHostId(item.hostId ?? ""); }}>Edit</button>
          <button disabled={busy} className={button} onClick={() => void remove(item.id)}>Delete</button>
        </div>
      </article>)}
      </section>
    <form className="space-y-3 border-t border-border pt-4" onSubmit={event => { event.preventDefault(); void save(); }}>
      <label className="block text-xs" htmlFor={memoryInputId}>{editing ? "Edit memory" : "New memory"}</label>
      <textarea id={memoryInputId} dir="auto" value={content} onChange={event => setContent(event.target.value)} disabled={busy} rows={4} className="w-full resize-y rounded-md border border-border bg-background p-2 text-sm" />
      <label className="block text-xs">Scope<select aria-label="Memory host scope" value={hostId} disabled={busy || Boolean(editing)} onChange={event => setHostId(event.target.value)} className="ml-2 rounded-md border border-border bg-background p-2"><option value="">All hosts</option>{hosts.map(host => <option key={host.id} value={host.id}>{host.name}</option>)}{hostId && !hosts.some(host => host.id === hostId) && <option value={hostId}>Saved host · {hostId}</option>}</select></label>
      <div className="flex gap-2"><Button disabled={busy || !content.trim()} size="sm" type="submit">{busy ? "Saving…" : "Save memory"}</Button>
      {editing && <button type="button" disabled={busy} className={button} onClick={() => { setEditing(undefined); setContent(""); setHostId(""); }}>Cancel edit</button>}</div>
    </form></CardContent></Card>;
}
