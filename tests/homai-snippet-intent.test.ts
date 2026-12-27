import { expect, test } from "bun:test";
import { requestsSnippet } from "../src/features/homai/snippet-intent";
test("snippet handoff requires an explicit creation request", () => {
  for (const text of ["یک اسنیپت برای داکر بساز", "Create a snippet to list containers", "برای من اسنیپت بنویس", "Create a snippet but do not execute it", "اسنیپت بنویس ولی اجرا نکن"]) expect(requestsSnippet(text)).toBe(true);
  for (const text of ["در شاخه جاری یک فایل html ایجاد کن", "What is a snippet?", "Do not create a snippet", "اسنیپت نساز، فایل را ذخیره کن"]) expect(requestsSnippet(text)).toBe(false);
});
