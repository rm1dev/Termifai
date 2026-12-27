import { afterEach, describe, expect, test } from "bun:test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { buildDownloadUrl, generateLatestJson } from "../scripts/lib/latest-json.mjs";

const tempDirs: string[] = [];

function makeTempRoot() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "termifai-manifest-test-"));
  tempDirs.push(dir);
  fs.mkdirSync(path.join(dir, "src-tauri"), { recursive: true });
  fs.writeFileSync(
    path.join(dir, "src-tauri", "tauri.conf.json"),
    JSON.stringify({ version: "1.3.4" }),
  );
  return dir;
}

function writeFile(filePath: string, content: string) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, content);
}

afterEach(() => {
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop()!;
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

describe("generateLatestJson", () => {
  test("discovers signed artifacts, renames macOS archives per arch, and loads release notes", () => {
    const root = makeTempRoot();
    writeFile(path.join(root, "releases", "1.3.4-release-notes.md"), "## Highlights\n- Auto updates");

    // macOS ARM64 & x64
    writeFile(path.join(root, "src-tauri/target/aarch64-apple-darwin/release/bundle/macos/Termifai.app.tar.gz"), "mac-arm");
    writeFile(path.join(root, "src-tauri/target/aarch64-apple-darwin/release/bundle/macos/Termifai.app.tar.gz.sig"), "SIG_MAC_ARM\n");
    writeFile(path.join(root, "src-tauri/target/aarch64-apple-darwin/release/bundle/dmg/Termifai_1.3.4_aarch64.dmg"), "dmg-arm");
    writeFile(path.join(root, "src-tauri/target/x86_64-apple-darwin/release/bundle/macos/Termifai.app.tar.gz"), "mac-x64");
    writeFile(path.join(root, "src-tauri/target/x86_64-apple-darwin/release/bundle/macos/Termifai.app.tar.gz.sig"), "SIG_MAC_X64");

    // Windows NSIS (x64 signed, arm64 unsigned should be excluded from platforms)
    writeFile(path.join(root, "src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/Termifai_1.3.4_x64-setup.exe"), "win-x64");
    writeFile(path.join(root, "src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/Termifai_1.3.4_x64-setup.exe.sig"), "SIG_WIN_X64");
    writeFile(path.join(root, "src-tauri/target/aarch64-pc-windows-msvc/release/bundle/nsis/Termifai_1.3.4_arm64-setup.exe"), "win-arm");

    // Linux deb & rpm
    writeFile(path.join(root, "releases/linux/x64/deb/Termifai_1.3.4_amd64.deb"), "deb-x64");
    writeFile(path.join(root, "releases/linux/x64/deb/Termifai_1.3.4_amd64.deb.sig"), "SIG_DEB_X64");
    writeFile(path.join(root, "releases/linux/arm64/rpm/Termifai-1.3.4-1.aarch64.rpm"), "rpm-arm");
    writeFile(path.join(root, "releases/linux/arm64/rpm/Termifai-1.3.4-1.aarch64.rpm.sig"), "SIG_RPM_ARM");

    // Stale version should be ignored
    writeFile(path.join(root, "releases/linux/x64/deb/Termifai_1.2.0_amd64.deb"), "old-deb");
    writeFile(path.join(root, "releases/linux/x64/deb/Termifai_1.2.0_amd64.deb.sig"), "SIG_OLD");

    const result = generateLatestJson({
      rootDir: root,
      version: "1.3.4",
      tag: "1.3.4",
      pubDate: "2026-12-27T08:00:00Z",
    });

    expect(result.manifest.version).toBe("1.3.4");
    expect(result.manifest.notes).toBe("## Highlights\n- Auto updates");
    expect(result.manifest.pub_date).toBe("2026-12-27T08:00:00Z");

    expect(result.manifest.platforms["darwin-aarch64"]).toEqual({
      signature: "SIG_MAC_ARM",
      url: buildDownloadUrl("rm1dev/termifai", "1.3.4", "Termifai_1.3.4_aarch64.app.tar.gz"),
    });
    expect(result.manifest.platforms["darwin-x86_64"]).toEqual({
      signature: "SIG_MAC_X64",
      url: buildDownloadUrl("rm1dev/termifai", "1.3.4", "Termifai_1.3.4_x64.app.tar.gz"),
    });
    expect(result.manifest.platforms["windows-x86_64-nsis"]?.signature).toBe("SIG_WIN_X64");
    expect(result.manifest.platforms["windows-x86_64"]?.signature).toBe("SIG_WIN_X64");
    expect(result.manifest.platforms["windows-aarch64-nsis"]).toBeUndefined();
    expect(result.manifest.platforms["linux-x86_64-deb"]?.signature).toBe("SIG_DEB_X64");
    expect(result.manifest.platforms["linux-aarch64-rpm"]?.signature).toBe("SIG_RPM_ARM");

    expect(result.unsignedSkipped.length).toBe(1);
    expect(result.missingTargets).toEqual([
      "windows-aarch64-nsis",
      "linux-x86_64-rpm",
      "linux-aarch64-deb",
    ]);

    const outDir = path.join(root, "releases", "1.3.4");
    expect(fs.existsSync(path.join(outDir, "Termifai_1.3.4_aarch64.app.tar.gz"))).toBe(true);
    expect(fs.existsSync(path.join(outDir, "Termifai_1.3.4_aarch64.app.tar.gz.sig"))).toBe(true);
    expect(fs.existsSync(path.join(outDir, "Termifai_1.3.4_x64.app.tar.gz"))).toBe(true);
    expect(fs.existsSync(path.join(outDir, "Termifai_1.3.4_aarch64.dmg"))).toBe(true);
    expect(fs.existsSync(path.join(outDir, "Termifai_1.3.4_arm64-setup.exe"))).toBe(true);
    expect(fs.existsSync(path.join(outDir, "latest.json"))).toBe(true);
  });

  test("prefers .exe over .nsis.zip when both signed Windows artifacts exist", () => {
    const root = makeTempRoot();
    writeFile(path.join(root, "src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/Termifai_1.3.4_x64-setup.nsis.zip"), "zip");
    writeFile(path.join(root, "src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/Termifai_1.3.4_x64-setup.nsis.zip.sig"), "SIG_ZIP");
    writeFile(path.join(root, "src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/Termifai_1.3.4_x64-setup.exe"), "exe");
    writeFile(path.join(root, "src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/Termifai_1.3.4_x64-setup.exe.sig"), "SIG_EXE");

    const result = generateLatestJson({ rootDir: root, version: "1.3.4", dryRun: true });
    expect(result.manifest.platforms["windows-x86_64-nsis"]?.signature).toBe("SIG_EXE");
    expect(result.manifest.platforms["windows-x86_64-nsis"]?.url).toContain("Termifai_1.3.4_x64-setup.exe");
    expect(fs.existsSync(path.join(root, "releases", "1.3.4", "latest.json"))).toBe(false);
  });
});
