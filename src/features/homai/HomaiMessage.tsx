import { Copy, Check } from "lucide-react";
import { useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { writeClipboardText } from "@/lib/api/clipboard";
import { messageBlocks } from "./message-blocks";
import { messageDirection } from "./message-direction";

export function HomaiMessage({ content, variant = "assistant" }: { content: string; variant?: "user" | "assistant" }) {
  const [copied, setCopied] = useState<number>();
  const [error, setError] = useState("");
  async function copy(code: string, index: number) {
    try { await writeClipboardText(code); setCopied(index); setError(""); }
    catch { setError("Could not copy code to clipboard."); }
  }
  return <div dir={messageDirection(content)} className={`homai-message group/message min-w-0 ${variant === "assistant" ? "relative pr-6" : ""}`}>
    <div className="space-y-3 leading-relaxed">
    {messageBlocks(content).map((block, index) => block.kind === "text"
      ? <ReactMarkdown key={index} remarkPlugins={[remarkGfm]} components={{ a: ({ children, ...props }) => <a {...props} target="_blank" rel="noopener noreferrer">{children}</a>, code: ({ children }) => <code dir="ltr">{children}</code> }}>{block.content}</ReactMarkdown>
      : <div key={index} dir="ltr" className="overflow-hidden rounded-lg border border-border bg-muted/40 text-left">
        <div className="flex items-center justify-between gap-2 border-b border-border px-3 py-1.5 text-xs text-muted-foreground"><span>{block.language || "Code"}{!block.complete && " · incomplete"}</span><button type="button" className="rounded px-1 hover:bg-accent" onClick={() => void copy(block.content, index)}>{copied === index ? "Copied" : "Copy"}</button></div>
        <pre dir="ltr" className="max-h-80 overflow-auto p-3"><code>{block.content}</code></pre>
      </div>)}
    </div>
    <button type="button" aria-label="Copy message" title={copied === -1 ? "Copied" : "Copy message"} className={`absolute rounded p-1 text-muted-foreground opacity-0 pointer-events-none transition-opacity group-hover/message:pointer-events-auto group-hover/message:opacity-100 focus-visible:pointer-events-auto focus-visible:opacity-100 hover:bg-accent hover:text-foreground ${variant === "user" ? "right-[calc(100%+4px)] bottom-0 before:absolute before:inset-y-0 before:-right-1 before:w-1" : "right-0 bottom-0"}`} onClick={() => void copy(content, -1)}>{copied === -1 ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}</button>
    {error && <p role="alert" className="text-xs text-destructive">{error}</p>}
  </div>;
}
