#!/usr/bin/env node
import path from "node:path";
import { fileURLToPath } from "node:url";
import { DEFAULT_REPO, generateLatestJson } from "./lib/latest-json.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");

function parseArgs(argv) {
  const opts = {
    repo: DEFAULT_REPO,
    extraDirs: [],
    dryRun: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    const next = () => {
      i += 1;
      if (i >= argv.length) throw new Error(`Missing value for ${arg}`);
      return argv[i];
    };
    switch (arg) {
      case "--version":
        opts.version = next();
        break;
      case "--tag":
        opts.tag = next();
        break;
      case "--repo":
        opts.repo = next();
        break;
      case "--notes-file":
        opts.notesFile = next();
        break;
      case "--out":
        opts.outDir = next();
        break;
      case "--extra-dir":
        opts.extraDirs.push(next());
        break;
      case "--dry-run":
        opts.dryRun = true;
        break;
      case "--help":
      case "-h":
        printHelp();
        process.exit(0);
        break;
      default:
        throw new Error(`Unknown option: ${arg}`);
    }
  }
  return opts;
}

function printHelp() {
  console.log(`Usage: node scripts/generate-latest-json.mjs [options]

Options:
  --version <semver>     Release version (defaults to src-tauri/tauri.conf.json)
  --tag <tag>            GitHub Release tag (defaults to <version>)
  --repo <owner/repo>    GitHub repository (default: ${DEFAULT_REPO})
  --notes-file <path>    Markdown release notes file (defaults to releases/<version>-release-notes.md)
  --out <dir>            Output directory (defaults to releases/<version>)
  --extra-dir <dir>      Additional directory to scan for build artifacts (repeatable)
  --dry-run              Preview manifest without copying files or writing latest.json
  -h, --help             Show this help message`);
}

try {
  const opts = parseArgs(process.argv.slice(2));
  const result = generateLatestJson({
    rootDir: ROOT,
    version: opts.version,
    tag: opts.tag,
    repo: opts.repo,
    notesFile: opts.notesFile,
    outDir: opts.outDir,
    extraDirs: opts.extraDirs,
    dryRun: opts.dryRun,
  });

  console.log(`Version: ${result.version} (tag: ${result.tag})`);
  console.log(`Output:  ${result.outDir}`);
  console.log(
    `Signed targets (${result.includedTargets.length}): ${
      result.includedTargets.length > 0 ? result.includedTargets.join(", ") : "none"
    }`,
  );
  if (result.missingTargets.length > 0) {
    console.log(`Missing targets (${result.missingTargets.length}): ${result.missingTargets.join(", ")}`);
  }
  if (result.unsignedSkipped.length > 0) {
    console.log(`Unsigned artifacts skipped from latest.json (${result.unsignedSkipped.length}):`);
    for (const file of result.unsignedSkipped) {
      console.log(`  - ${file}`);
    }
  }
  if (opts.dryRun) {
    console.log("\n--- latest.json (dry run) ---");
    console.log(JSON.stringify(result.manifest, null, 2));
  } else {
    console.log(`\nWrote ${result.manifestPath}`);
    if (result.includedTargets.length > 0) {
      const notesHint = opts.notesFile
        ? ` --notes-file "${opts.notesFile}"`
        : "";
      console.log(`\nNext step (upload release assets to GitHub):`);
      console.log(`  gh release create "${result.tag}" "${result.outDir}"/*${notesHint} --title "Termifai ${result.version}"`);
    }
  }
} catch (err) {
  console.error(`Error: ${err instanceof Error ? err.message : String(err)}`);
  process.exit(1);
}
