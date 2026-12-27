/** Choose by prose word and letter weight, ignoring code, paths, endpoints, flags, and technical tokens. */
export function messageDirection(content: string): "rtl" | "ltr" {
  const prose = content
    .replace(/(```|~~~)[\s\S]*?(?:\1|$)/g, " ")
    .replace(/`[^`]*(?:`|$)/g, " ")
    .replace(/https?:\/\/\S+/gi, " ")
    .replace(/(?:^|[\s(])(?:~|\.{0,2})\/[^\s)]+/g, " ")
    .replace(/\S+@\S+/g, " ")
    .replace(/(?:^|\s)--?[A-Za-z0-9][\w-]*/g, " ")
    .replace(/\b[A-Za-z0-9_.:-]*[0-9_.:-][A-Za-z0-9_.:-]*\b/g, " ");
  let rtlLetters = 0, ltrLetters = 0, rtlWords = 0, ltrWords = 0;
  let firstStrong: "rtl" | "ltr" | undefined;
  const words = prose.match(/[\p{L}\p{Mn}\u200c]+/gu) ?? [];
  for (const word of words) {
    let wordRtl = 0, wordLtr = 0;
    for (const ch of word) {
      if (!/\p{L}/u.test(ch)) continue;
      if (/[\p{Script=Arabic}\p{Script=Hebrew}]/u.test(ch)) {
        rtlLetters++;
        wordRtl++;
      } else {
        ltrLetters++;
        wordLtr++;
      }
    }
    if (wordRtl > 0 && wordRtl >= wordLtr) {
      rtlWords++;
      firstStrong ??= "rtl";
    } else if (wordLtr > 0) {
      ltrWords++;
      firstStrong ??= "ltr";
    }
  }
  if (rtlLetters === 0) return "ltr";
  if (ltrLetters === 0 || rtlLetters > ltrLetters) return "rtl";
  if ((rtlWords > ltrWords || (rtlWords === ltrWords && firstStrong === "rtl")) && ltrLetters <= rtlLetters * 4) {
    return "rtl";
  }
  return "ltr";
}
