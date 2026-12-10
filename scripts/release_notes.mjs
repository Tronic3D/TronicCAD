#!/usr/bin/env node
// Fills .github/RELEASE_TEMPLATE.md for the release page in Tronic3D/TronicCAD:
// version, highlights, and per file its size and SHA-256, computed from the file
// itself. Publishes nothing; see docs/RELEASE.md.
//
// node scripts/release_notes.mjs --version 0.2.0 --highlights notes.md \
//   [--known known.md] [--out release.md] <setup.exe> [more files …]
import { createHash } from "node:crypto";
import { readFileSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "..");

export function parseArgs(argv) {
  const options = { files: [] };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg.startsWith("--")) {
      const value = argv[i + 1];
      if (value === undefined || value.startsWith("--")) throw new Error(`${arg} needs a value`);
      options[arg.slice(2)] = value;
      i++;
    } else options.files.push(arg);
  }
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(options.version ?? "")) throw new Error("--version x.y.z is required");
  if (!options.highlights) throw new Error("--highlights <markdown file> is required");
  if (!options.files.length) throw new Error("name at least one file to offer");
  return options;
}

/** "Windows (x64)" and the like, from the name the build gives the file. */
export function systemOf(name) {
  if (/\.(exe|msi)$/i.test(name)) return `Windows${/arm64|aarch64/i.test(name) ? " (ARM64)" : " (x64)"}`;
  if (/\.deb$/i.test(name)) return "Linux (Debian/Ubuntu)";
  if (/\.(dmg|app\.tar\.gz)$/i.test(name)) return "macOS";
  return "–";
}

export function size(bytes) {
  return bytes >= 1024 * 1024 ? `${(bytes / 1024 / 1024).toFixed(1)} MB` : `${Math.ceil(bytes / 1024)} KB`;
}

export function fill(template, values) {
  const text = template.replace(/^<!--[\s\S]*?-->\n/, "");
  return text.replace(/\{\{(\w+)\}\}/g, (whole, key) => {
    if (!(key in values)) throw new Error(`no value for ${whole}`);
    return values[key];
  });
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  const rows = options.files.map((path) => {
    const bytes = readFileSync(path);
    const name = basename(path);
    const sha = createHash("sha256").update(bytes).digest("hex");
    return `| ${systemOf(name)} | \`${name}\` | ${size(statSync(path).size)} | \`${sha}\` |`;
  });
  const known = options.known
    ? readFileSync(options.known, "utf8").trim()
    : "- The Windows setup is not code-signed yet, so Windows warns on the first start.\n- The macOS app is not signed or notarized yet, so macOS blocks the first start.";
  const notes = fill(readFileSync(join(repo, ".github/RELEASE_TEMPLATE.md"), "utf8"), {
    version: options.version,
    tag: options.tag ?? `v${options.version}`,
    highlights: readFileSync(options.highlights, "utf8").trim(),
    files: rows.join("\n"),
    known_issues: known,
  });
  if (options.out) writeFileSync(options.out, notes);
  else process.stdout.write(notes);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  try {
    main();
  } catch (error) {
    console.error(`release_notes: ${error.message}`);
    process.exit(1);
  }
}
