/** Only the user's request can enable the snippet handoff, never model code. */
export function requestsSnippet(prompt: string): boolean {
  const text = prompt.toLowerCase();
  if (!/(\bsnippets?\b|اسن[یي][پب]ت)/u.test(text)) return false;
  if (/\b(?:don't|do not)\s+(?:create|make|build|generate|write|save)\s+(?:(?:a|the)\s+)?snippets?\b|without\s+(?:a\s+)?snippet|not a snippet|اسن[یي][پب]ت[^.!؟\n]{0,20}(?:نساز|نمی[‌ ]?خواهم|نمي[‌ ]?خواهم)|اسن[یي][پب]ت[^.!؟\n]{0,12}(?:ایجاد|ذخیره) نکن|لا تنشئ.*اسن[یي][پب]ت/u.test(text)) return false;
  return /\b(create|make|build|generate|write|save)\b|بساز|ساخت|ایجاد|بنویس|درست کن|أنشئ|انشئ|اكتب|احفظ/u.test(text);
}
