export type MessageBlock =
  | { kind: "text"; content: string }
  | { kind: "code"; content: string; language: string; complete: boolean };

/** Keep code exact; only a standalone matching fence can close a block. */
export function messageBlocks(text: string): MessageBlock[] {
  const blocks: MessageBlock[] = [];
  const lines = text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
  let prose = "";
  let code: { fence: string; language: string; content: string } | undefined;
  for (const line of lines) {
    const trimmed = line.replace(/\r?\n$/, "");
    if (code) {
      const closing = trimmed.match(/^ {0,3}(`{3,}|~{3,})[\t ]*$/);
      if (closing && closing[1][0] === code.fence[0] && closing[1].length >= code.fence.length) {
        blocks.push({ kind: "code", content: code.content, language: code.language, complete: true });
        code = undefined;
      } else code.content += line;
    } else {
      const opening = trimmed.match(/^ {0,3}(`{3,}|~{3,})([^\n]*)$/);
      if (opening && !(opening[1][0] === "`" && opening[2].includes("`"))) {
        if (prose) blocks.push({ kind: "text", content: prose });
        prose = "";
        code = { fence: opening[1], language: opening[2].trim().split(/\s+/)[0] ?? "", content: "" };
      } else prose += line;
    }
  }
  if (code) blocks.push({ kind: "code", content: code.content, language: code.language, complete: false });
  if (prose) blocks.push({ kind: "text", content: prose });
  return blocks;
}
