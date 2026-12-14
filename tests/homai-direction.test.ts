import { describe, expect, test } from "bun:test";
import { messageDirection } from "../src/features/homai/message-direction";
describe("Homai prose direction", () => {
  test("uses majority letters rather than the first strong character", () => {
    expect(messageDirection("Docker این پاسخ کوتاه فارسی دربارهٔ کانتینرها است")).toBe("rtl");
    expect(messageDirection("سلام This is a much longer technical explanation of the host configuration")).toBe("ltr");
  });
  test("code does not skew prose direction", () => {
    expect(messageDirection("این دستور را اجرا کنید\n```sh\nprintf very_long_english_command_with_many_letters\n``` ")).toBe("rtl");
    expect(messageDirection("این پاسخ فارسی است\n```bash\nsudo systemctl restart nginx && docker compose up -d --build")).toBe("rtl");
    expect(messageDirection("این متن فارسی `sudo systemctl status nginx` دارد")).toBe("rtl");
    expect(messageDirection("Use `متن_فارسی_طولانی` here.")).toBe("ltr");
    expect(messageDirection("1234 + !")).toBe("ltr");
  });
  test("short Persian messages with technical identifiers stay rtl", () => {
    expect(messageDirection("تست کلید seacupdev")).toBe("rtl");
    expect(messageDirection("بررسی postgresql")).toBe("rtl");
    expect(messageDirection("بررسی فایل /etc/ssh/sshd_config و سرویس sshd")).toBe("rtl");
    expect(messageDirection("اتصال به user77@2.188.243.250 با کلید id_ed25519_seacupdev")).toBe("rtl");
    expect(messageDirection("This English explanation mentions تست once")).toBe("ltr");
  });
});
