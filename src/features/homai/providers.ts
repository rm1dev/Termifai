import { Bot, Code2, Command, Ghost, Server } from "lucide-react";
import type { HomaiApiConfig, HomaiProvider } from "@/lib/api/homai";

export const homaiProviders = [
  { id: "openAiCompatible", name: "OpenAI-compatible API", short: "API", executable: null, icon: Server },
  { id: "claude", name: "Claude CLI", short: "Claude", executable: "claude", icon: Bot },
  { id: "codex", name: "Codex", short: "Codex", executable: "codex", icon: Command },
  { id: "kiroCli", name: "Kiro CLI", short: "Kiro", executable: "kiro-cli", icon: Ghost },
  { id: "openCode", name: "OpenCode", short: "OpenCode", executable: "opencode", icon: Code2 },
] as const;

export function chatModel(config: HomaiApiConfig | null, provider: HomaiProvider, selected: string): string {
  return provider === "openAiCompatible" ? (config?.models.includes(selected) ? selected : config?.model ?? "") : selected;
}
