/** Choose by letter weight, ignoring fenced/inline code and neutral characters. */
export function messageDirection(content: string): "rtl" | "ltr" {
  const prose = content.replace(/(```|~~~)[\s\S]*?\1/g, "").replace(/`[^`]*`/g, "");
  let rtl = 0, ltr = 0;
  for (const letter of prose) {
    if (!/\p{L}/u.test(letter)) continue;
    if (/[\p{Script=Arabic}\p{Script=Hebrew}]/u.test(letter)) rtl++; else ltr++;
  }
  return rtl > ltr ? "rtl" : "ltr";
}
