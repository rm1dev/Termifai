import fs from "node:fs";
import path from "node:path";

export const DEFAULT_REPO = "rm1dev/termifai";

export const DEFAULT_SEARCH_DIRS = [
  "src-tauri/target/release/bundle",
  "src-tauri/target/aarch64-apple-darwin/release/bundle",
  "src-tauri/target/x86_64-apple-darwin/release/bundle",
  "src-tauri/target/x86_64-pc-windows-gnu/release/bundle",
  "src-tauri/target/aarch64-pc-windows-msvc/release/bundle",
  "releases/linux/x64",
  "releases/linux/arm64",
];

export const EXPECTED_TARGETS = [
  "darwin-aarch64",
  "darwin-x86_64",
  "windows-x86_64-nsis",
  "windows-aarch64-nsis",
  "linux-x86_64-deb",
  "linux-x86_64-rpm",
  "linux-aarch64-deb",
  "linux-aarch64-rpm",
];

export function normalizeVersion(raw) {
  return String(raw).trim().replace(/^[vV]/, "");
}

export function buildDownloadUrl(repo, tag, fileName) {
  return `https://github.com/${repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(fileName)}`;
}

function walkFiles(dir) {
  if (!fs.existsSync(dir)) return [];
  const results = [];
  const stack = [dir];
  while (stack.length > 0) {
    const current = stack.pop();
    const entries = fs.readdirSync(current, { withFileTypes: true });
    for (const entry of entries) {
      const fullPath = path.join(current, entry.name);
      if (entry.isDirectory()) {
        // Do not descend into .app bundles.
        if (!entry.name.endsWith(".app")) {
          stack.push(fullPath);
        }
      } else if (entry.isFile()) {
        results.push(fullPath);
      }
    }
  }
  return results.sort();
}

function readSignatureIfValid(filePath) {
  const sigPath = `${filePath}.sig`;
  if (!fs.existsSync(sigPath)) return null;
  const signature = fs.readFileSync(sigPath, "utf8").trim();
  if (!signature) return null;
  return { sigPath, signature };
}

function detectMacArch(filePath, fileName, hostArch = process.arch) {
  const normalizedPath = filePath.replace(/\\/g, "/");
  if (fileName.includes("_aarch64") || fileName.includes("_arm64") || normalizedPath.includes("aarch64-apple-darwin")) {
    return "aarch64";
  }
  if (fileName.includes("_x64") || fileName.includes("_x86_64") || normalizedPath.includes("x86_64-apple-darwin")) {
    return "x64";
  }
  return hostArch === "arm64" ? "aarch64" : "x64";
}

function matchesVersion(fileName, version) {
  return fileName.includes(`_${version}_`) || fileName.includes(`-${version}-`) || fileName.includes(`_${version}.`) || fileName.includes(`-${version}.`);
}

function classifyArtifact(filePath, version, hostArch) {
  const fileName = path.basename(filePath);
  if (fileName.endsWith(".sig")) return null;

  // macOS updater archive (.app.tar.gz)
  if (fileName.endsWith(".app.tar.gz")) {
    const arch = detectMacArch(filePath, fileName, hostArch);
    const outName = `Termifai_${version}_${arch}.app.tar.gz`;
    const targetKey = arch === "aarch64" ? "darwin-aarch64" : "darwin-x86_64";
    return {
      kind: "updater",
      outName,
      targetKeys: [targetKey],
      primaryTarget: targetKey,
      priority: 1,
    };
  }

  // macOS DMG installer (copied for GitHub Release downloads; not used as updater payload)
  if (fileName.endsWith(".dmg") && matchesVersion(fileName, version)) {
    return {
      kind: "installer",
      outName: fileName,
      targetKeys: [],
      primaryTarget: null,
      priority: 0,
    };
  }

  // Windows NSIS (.exe preferred in Tauri v2, .nsis.zip fallback)
  if (fileName.endsWith("-setup.exe") && matchesVersion(fileName, version)) {
    if (fileName.includes("_x64-setup.exe")) {
      return {
        kind: "updater",
        outName: fileName,
        targetKeys: ["windows-x86_64", "windows-x86_64-nsis"],
        primaryTarget: "windows-x86_64-nsis",
        priority: 2,
      };
    }
    if (fileName.includes("_arm64-setup.exe")) {
      return {
        kind: "updater",
        outName: fileName,
        targetKeys: ["windows-aarch64", "windows-aarch64-nsis"],
        primaryTarget: "windows-aarch64-nsis",
        priority: 2,
      };
    }
  }
  if (fileName.endsWith("-setup.nsis.zip") && matchesVersion(fileName, version)) {
    if (fileName.includes("_x64-setup.nsis.zip")) {
      return {
        kind: "updater",
        outName: fileName,
        targetKeys: ["windows-x86_64", "windows-x86_64-nsis"],
        primaryTarget: "windows-x86_64-nsis",
        priority: 1,
      };
    }
    if (fileName.includes("_arm64-setup.nsis.zip")) {
      return {
        kind: "updater",
        outName: fileName,
        targetKeys: ["windows-aarch64", "windows-aarch64-nsis"],
        primaryTarget: "windows-aarch64-nsis",
        priority: 1,
      };
    }
  }

  // Linux DEB
  if (fileName.endsWith(".deb") && matchesVersion(fileName, version)) {
    if (fileName.includes("_amd64.deb")) {
      return {
        kind: "updater",
        outName: fileName,
        targetKeys: ["linux-x86_64-deb"],
        primaryTarget: "linux-x86_64-deb",
        priority: 1,
      };
    }
    if (fileName.includes("_arm64.deb")) {
      return {
        kind: "updater",
        outName: fileName,
        targetKeys: ["linux-aarch64-deb"],
        primaryTarget: "linux-aarch64-deb",
        priority: 1,
      };
    }
  }

  // Linux RPM
  if (fileName.endsWith(".rpm") && matchesVersion(fileName, version)) {
    if (fileName.includes(".x86_64.rpm")) {
      return {
        kind: "updater",
        outName: fileName,
        targetKeys: ["linux-x86_64-rpm"],
        primaryTarget: "linux-x86_64-rpm",
        priority: 1,
      };
    }
    if (fileName.includes(".aarch64.rpm")) {
      return {
        kind: "updater",
        outName: fileName,
        targetKeys: ["linux-aarch64-rpm"],
        primaryTarget: "linux-aarch64-rpm",
        priority: 1,
      };
    }
  }

  return null;
}

export function loadReleaseNotes(rootDir, version, notesFile) {
  if (notesFile) {
    const resolved = path.resolve(rootDir, notesFile);
    if (!fs.existsSync(resolved)) {
      throw new Error(`Release notes file not found: ${resolved}`);
    }
    return fs.readFileSync(resolved, "utf8").trim();
  }
  const defaultNotes = path.join(rootDir, "releases", `${version}-release-notes.md`);
  if (fs.existsSync(defaultNotes)) {
    return fs.readFileSync(defaultNotes, "utf8").trim();
  }
  return "";
}

export function generateLatestJson({
  rootDir,
  version,
  tag,
  repo = DEFAULT_REPO,
  extraDirs = [],
  searchDirs = DEFAULT_SEARCH_DIRS,
  outDir,
  notesFile,
  pubDate = new Date().toISOString(),
  dryRun = false,
  hostArch = process.arch,
}) {
  const pkgPath = path.join(rootDir, "src-tauri", "tauri.conf.json");
  const resolvedVersion = normalizeVersion(
    version ?? JSON.parse(fs.readFileSync(pkgPath, "utf8")).version,
  );
  const resolvedTag = tag ? String(tag).trim() : resolvedVersion;
  const resolvedOutDir = path.resolve(
    rootDir,
    outDir ?? path.join("releases", resolvedVersion),
  );
  const notes = loadReleaseNotes(rootDir, resolvedVersion, notesFile);

  const dirsToScan = [
    ...searchDirs.map((d) => path.resolve(rootDir, d)),
    ...extraDirs.map((d) => path.resolve(rootDir, d)),
  ];

  // Track best signed artifact per primaryTarget (so .exe overrides .nsis.zip).
  const selectedUpdaters = new Map();
  const installerFiles = new Map();
  const unsignedSkipped = [];

  for (const dir of dirsToScan) {
    for (const filePath of walkFiles(dir)) {
      const info = classifyArtifact(filePath, resolvedVersion, hostArch);
      if (!info) continue;

      if (info.kind === "installer") {
        if (!installerFiles.has(info.outName)) {
          installerFiles.set(info.outName, { source: filePath, outName: info.outName });
        }
        continue;
      }

      const sigInfo = readSignatureIfValid(filePath);
      if (!sigInfo) {
        unsignedSkipped.push(filePath);
        if (!installerFiles.has(info.outName)) {
          installerFiles.set(info.outName, { source: filePath, outName: info.outName });
        }
        continue;
      }

      const existing = selectedUpdaters.get(info.primaryTarget);
      if (!existing || info.priority > existing.priority) {
        selectedUpdaters.set(info.primaryTarget, {
          ...info,
          source: filePath,
          sigPath: sigInfo.sigPath,
          signature: sigInfo.signature,
        });
      }
    }
  }

  const platforms = {};
  const copiedFiles = [];

  if (!dryRun) {
    fs.mkdirSync(resolvedOutDir, { recursive: true });
  }

  const copyIfNeeded = (source, outName) => {
    const dest = path.join(resolvedOutDir, outName);
    copiedFiles.push(dest);
    if (!dryRun && path.resolve(source) !== path.resolve(dest)) {
      fs.copyFileSync(source, dest);
    }
  };

  for (const item of installerFiles.values()) {
    copyIfNeeded(item.source, item.outName);
  }

  const includedTargets = [];
  for (const target of EXPECTED_TARGETS) {
    const item = selectedUpdaters.get(target);
    if (!item) continue;
    includedTargets.push(target);
    copyIfNeeded(item.source, item.outName);
    copyIfNeeded(item.sigPath, `${item.outName}.sig`);
    const url = buildDownloadUrl(repo, resolvedTag, item.outName);
    for (const key of item.targetKeys) {
      platforms[key] = {
        signature: item.signature,
        url,
      };
    }
  }

  const missingTargets = EXPECTED_TARGETS.filter((t) => !selectedUpdaters.has(t));
  const manifest = {
    version: resolvedVersion,
    notes,
    pub_date: pubDate,
    platforms,
  };

  const manifestPath = path.join(resolvedOutDir, "latest.json");
  if (!dryRun) {
    fs.writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`, "utf8");
  }

  return {
    version: resolvedVersion,
    tag: resolvedTag,
    repo,
    outDir: resolvedOutDir,
    manifestPath,
    manifest,
    includedTargets,
    missingTargets,
    unsignedSkipped,
    copiedFiles: copiedFiles.sort(),
  };
}
