import { Server } from "lucide-react";
import type { ComponentType } from "react";
import type { HomaiApiConfig, HomaiProvider } from "@/lib/api/homai";
import { ClaudeIcon, OpenAiIcon, KiroIcon, OpenCodeIcon, AntigravityIcon } from "./HomaiProviderIcons";

export interface HomaiProviderMeta {
  readonly id: HomaiProvider;
  readonly name: string;
  readonly short: string;
  readonly executable: string | null;
  readonly icon: ComponentType<{ className?: string }>;
}

export const homaiProviders: readonly HomaiProviderMeta[] = [
  { id: "openAiCompatible", name: "OpenAI-compatible API", short: "API", executable: null, icon: Server },
  { id: "claude", name: "Claude CLI", short: "Claude", executable: "claude", icon: ClaudeIcon },
  { id: "codex", name: "Codex", short: "Codex", executable: "codex", icon: OpenAiIcon },
  { id: "kiroCli", name: "Kiro CLI", short: "Kiro", executable: "kiro-cli", icon: KiroIcon },
  { id: "openCode", name: "OpenCode", short: "OpenCode", executable: "opencode", icon: OpenCodeIcon },
  { id: "antigravity", name: "Antigravity CLI", short: "Antigravity", executable: "agy", icon: AntigravityIcon },
];

export function chatModel(config: HomaiApiConfig | null, provider: HomaiProvider, selected: string): string {
  return provider === "openAiCompatible" ? (config?.models.includes(selected) ? selected : config?.model ?? "") : selected;
}
