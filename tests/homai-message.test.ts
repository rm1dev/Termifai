import { describe, expect, test } from "bun:test";
import { messageBlocks } from "../src/features/homai/message-blocks";

describe("Homai code and snippet boundaries", () => {
  test("keeps quotes, fence literals, whitespace and Unicode in a script", () => {
    const script = 'printf "``` همای"\n  printf \'%s\' "$HOME"\n';
    expect(messageBlocks(`پاسخ\n\`\`\`sh\n${script}\`\`\`\n`)).toEqual([
      { kind: "text", content: "پاسخ\n" },
      { kind: "code", language: "sh", content: script, complete: true },
    ]);
  });
  test("requires the same fence character and adequate closing length", () => {
    expect(messageBlocks("~~~~bash\necho hi\n~~~\n```\n~~~~\n")).toEqual([
      { kind: "code", language: "bash", content: "echo hi\n~~~\n```\n", complete: true },
    ]);
  });
  test("marks unfinished code so truncated output cannot become a saved snippet", () => {
    expect(messageBlocks("```sh\necho unfinished")).toEqual([
      { kind: "code", language: "sh", content: "echo unfinished", complete: false },
    ]);
  });
  test("preserves HTML as text without interpreting it", () => {
    expect(messageBlocks('<img src=x onerror="alert(1)">')).toEqual([
      { kind: "text", content: '<img src=x onerror="alert(1)">' },
    ]);
  });
});
