export interface ChatDraft { text: string; revision: number }

export function editChatDraft(current: ChatDraft, text: string): ChatDraft {
  return { text, revision: current.revision + 1 };
}

export function submitChatDraft(current: ChatDraft): ChatDraft {
  return { ...current, text: "" };
}

/** Restore a failed submission only if the user has not edited the next draft. */
export function restoreFailedChatDraft(current: ChatDraft, submitted: ChatDraft): ChatDraft {
  return current.revision === submitted.revision ? submitted : current;
}
