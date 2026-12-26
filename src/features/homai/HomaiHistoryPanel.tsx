import { useEffect, useRef, useState } from "react";
import { Ellipsis } from "lucide-react";
import { toast } from "sonner";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuItem,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import {
  listHomaiChats,
  renameHomaiChat,
  type HomaiChatScope,
  type HomaiChatSummary,
  type HomaiHistoryStatus,
} from "@/lib/api/homai";
import { ConfirmHistoryRemoval } from "./HomaiHistorySettings";
import { useHistoryEvents } from "./use-homai-history";

export function hostLabel(hosts: Map<string, string>, id?: string) {
  return id ? hosts.get(id) || id : "Local terminal";
}
function relativeTime(date: string) {
  const minutes = Math.floor((Date.now() - Date.parse(date)) / 60000);
  if (minutes < 1) return "now";
  if (minutes < 60) return minutes + "m";
  if (minutes < 1440) return Math.floor(minutes / 60) + "h";
  return Math.floor(minutes / 1440) + "d";
}

export function HomaiHistoryPanel({
  hostId,
  hosts,
  status,
  loaded,
  onSelect,
}: {
  hostId?: string;
  hosts: Map<string, string>;
  status: HomaiHistoryStatus;
  loaded: boolean;
  onSelect: (id: string) => void;
}) {
  const [scope, setScope] = useState<HomaiChatScope>("current");
  const [query, setQuery] = useState("");
  const [rows, setRows] = useState<HomaiChatSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [version, refresh] = useState(0);
  const [editing, edit] = useState<HomaiChatSummary>();
  const [remove, confirm] = useState<{ id?: string }>();
  const generation = useRef(0);
  useHistoryEvents(
    () => refresh((v) => v + 1),
    () => {
      generation.current++;
      setRows([]);
      edit(undefined);
      confirm(undefined);
      setQuery("");
    },
  );
  useEffect(() => {
    if (!status.unlocked) return;
    const token = ++generation.current;
    setLoading(true);
    setError("");
    const timer = window.setTimeout(async () => {
      try {
        const chats = await listHomaiChats({ scope, hostId, query });
        if (token === generation.current) setRows(chats);
      } catch (err) {
        if (token === generation.current) {
          setRows([]);
          setError(String(err));
        }
      } finally {
        if (token === generation.current) setLoading(false);
      }
    }, 175);
    return () => {
      generation.current++;
      clearTimeout(timer);
    };
  }, [scope, hostId, query, status.unlocked, version]);

  if (!loaded)
    return (
      <p role="status" className="p-4 text-xs text-muted-foreground">
        Loading chats…
      </p>
    );
  if (!status.unlocked)
    return (
      <p className="p-4 text-sm text-muted-foreground">
        Unlock the vault from the Hosts tab to browse and save chat history.
      </p>
    );
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  const groups: Record<string, HomaiChatSummary[]> = { Today: [], Yesterday: [], Older: [] };
  for (const chat of rows) {
    const date = new Date(chat.updatedAt);
    groups[date >= today ? "Today" : date >= yesterday ? "Yesterday" : "Older"].push(chat);
  }
  function menu(chat?: HomaiChatSummary) {
    return (
      <DropdownMenu>
        <DropdownMenuTrigger
          aria-label={chat ? "Actions for " + chat.title : "History actions"}
          className="rounded p-1.5 hover:bg-accent"
        >
          <Ellipsis size={16} />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          {chat && <DropdownMenuItem onSelect={() => edit(chat)}>Rename</DropdownMenuItem>}
          <DropdownMenuItem className="text-destructive" onSelect={() => confirm({ id: chat?.id })}>
            {chat ? "Delete" : "Clear history"}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    );
  }
  return (
    <section className="flex min-h-0 flex-1 flex-col gap-3 p-3 text-xs">
      <div className="flex items-center justify-between">
        <h2 className="text-sm font-semibold">Chat history</h2>
        {menu()}
      </div>
      {!status.enabled && (
        <p className="text-muted-foreground">
          Saving is paused. You can still browse and manage saved chats.
        </p>
      )}
      <Input
        autoFocus
        type="search"
        aria-label="Search chats"
        placeholder="Search chats"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      <div className="flex rounded-lg bg-muted p-1">
        {(["current", "all"] as const).map((value) => (
          <button
            key={value}
            type="button"
            aria-pressed={scope === value}
            className="flex-1 rounded-md py-1.5 text-muted-foreground aria-pressed:bg-background aria-pressed:text-foreground aria-pressed:shadow-sm"
            onClick={() => setScope(value)}
          >
            {value === "all" ? "All chats" : hostId ? "This host" : "Local terminal"}
          </button>
        ))}
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {loading && !rows.length ? (
          <p role="status">Loading chats…</p>
        ) : error ? (
          <p role="alert">
            {error}{" "}
            <button className="underline" onClick={() => refresh((v) => v + 1)}>
              Retry
            </button>
          </p>
        ) : !rows.length ? (
          <p className="py-6 text-center text-muted-foreground">
            {query ? "No matching chats." : "No saved chats yet."}
          </p>
        ) : (
          Object.entries(groups).map(
            ([name, chats]) =>
              chats.length > 0 && (
                <div key={name}>
                  <h3 className="px-2 py-2 font-medium text-muted-foreground">{name}</h3>
                  {chats.map((chat) => (
                    <div key={chat.id} className="flex items-center gap-1 rounded-lg px-2 hover:bg-muted/60">
                      {editing?.id === chat.id ? (
                        <form
                          className="flex min-w-0 flex-1 items-center gap-2 py-2"
                          onSubmit={async (e) => {
                            e.preventDefault();
                            const title = String(new FormData(e.currentTarget).get("title")).trim();
                            if (!title) return;
                            edit(undefined);
                            try {
                              await renameHomaiChat(chat.id, title, editing.updatedAt);
                            } catch (err) {
                              toast.error(String(err));
                            }
                          }}
                        >
                          <Input
                            autoFocus
                            dir="auto"
                            aria-label="Chat title"
                            name="title"
                            defaultValue={editing.title}
                            onKeyDown={(e) => {
                              if (e.key === "Escape") edit(undefined);
                            }}
                          />
                          <button
                            type="submit"
                            className="shrink-0 rounded-md bg-primary px-2 py-1 text-xs font-medium text-primary-foreground hover:opacity-90"
                          >
                            Save
                          </button>
                          <button
                            type="button"
                            className="shrink-0 rounded-md border border-border px-2 py-1 text-xs text-muted-foreground hover:bg-accent hover:text-foreground"
                            onClick={() => edit(undefined)}
                          >
                            Cancel
                          </button>
                        </form>
                      ) : (
                        <>
                          <button
                            type="button"
                            className="min-w-0 flex-1 space-y-1 py-2 text-start"
                            onClick={() => onSelect(chat.id)}
                          >
                            <span className="flex items-center gap-2">
                              <span dir="auto" className="flex-1 truncate font-medium">
                                {chat.title}
                              </span>
                              <time dateTime={chat.updatedAt} className="text-muted-foreground">
                                {relativeTime(chat.updatedAt)}
                              </time>
                            </span>
                            <span dir="auto" className="block truncate text-muted-foreground">
                              {chat.preview}
                            </span>
                            {scope === "all" && (
                              <span className="block w-fit max-w-full truncate rounded bg-muted px-1.5 py-0.5 text-[11px]">
                                {hostLabel(hosts, chat.hostId)}
                              </span>
                            )}
                          </button>
                          {menu(chat)}
                        </>
                      )}
                    </div>
                  ))}
                </div>
              ),
          )
        )}
      </div>
      {remove && <ConfirmHistoryRemoval id={remove.id} onClose={() => confirm(undefined)} />}
    </section>
  );
}
