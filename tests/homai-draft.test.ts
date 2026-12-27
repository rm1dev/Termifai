import { describe, expect, test } from "bun:test";
import { editChatDraft, submitChatDraft, restoreFailedChatDraft } from "../src/features/homai/chat-draft";

describe("Homai failed submissions", () => {
  const submitted = editChatDraft({ text: "", revision: 0 }, "پرسش نخست");

  test("restores an untouched failed prompt", () => {
    expect(restoreFailedChatDraft(submitChatDraft(submitted), submitted).text).toBe("پرسش نخست");
  });

  test("preserves a new draft typed while the request was pending", () => {
    const next = editChatDraft(submitChatDraft(submitted), "پرسش بعدی");
    expect(restoreFailedChatDraft(next, submitted)).toEqual(next);
  });

  test("preserves an intentionally cleared new draft", () => {
    const next = editChatDraft(editChatDraft(submitChatDraft(submitted), "next"), "");
    expect(restoreFailedChatDraft(next, submitted)).toEqual(next);
  });
});
