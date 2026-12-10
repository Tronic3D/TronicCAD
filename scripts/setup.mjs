#!/usr/bin/env node
// Builds the Windows setup as a release build (scripts/release_build.mjs) and names it
// TronicCAD-Setup-<version>.exe in dist-setup/. Publishes nothing.
//
//   node scripts/setup.mjs [--no-build] [--out <folder>]
//
// Refuses a program built as a console application (a debug build opens a
// console window next to TronicCAD).
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");

/** The file name of the setup for a version, as offered for download. */
export function setupName(version) {
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) throw new Error(`not a version: ${version}`);
  return `TronicCAD-Setup-${version}.exe`;
}

/** Windows subsystem of a PE program: 2 window, 3 console. */
export function subsystem(bytes) {
  if (bytes.length < 0x40 || bytes.readUInt16LE(0) !== 0x5a4d) throw new Error("not a Windows program");
  const pe = bytes.readUInt32LE(0x3c);
  if (bytes.length < pe + 0x5e || bytes.readUInt32LE(pe) !== 0x4550) throw new Error("not a Windows program");
  return bytes.readUInt16LE(pe + 0x5c);
}

function option(name) {
  const index = process.argv.indexOf(`--${name}`);
  return index === -1 ? undefined : process.argv[index + 1];
}

function main() {
  const version = JSON.parse(readFileSync(join(repo, "apps/desktop/src-tauri/tauri.conf.json"), "utf8")).version;
  const name = setupName(version);
  if (!process.argv.includes("--no-build")) {
    execFileSync(process.execPath, [join(repo, "scripts/release_build.mjs")], {
      stdio: "inherit",
      env: { ...process.env, TRONICCAD_RELEASE_BUNDLES: "nsis" },
    });
  }
  const program = readFileSync(join(repo, "target/release/troniccad.exe"));
  if (subsystem(program) !== 2) throw new Error("target/release/troniccad.exe is a console program; build it as a release");
  const built = join(repo, "target/release/bundle/nsis");
  const source = existsSync(built) && readdirSync(built).find((file) => file.includes(`_${version}_`) && file.endsWith("-setup.exe"));
  if (!source) throw new Error(`no setup for ${version} in ${built}`);
  const out = resolve(option("out") ?? join(repo, "dist-setup"));
  mkdirSync(out, { recursive: true });
  const target = join(out, name);
  copyFileSync(join(built, source), target);
  const bytes = readFileSync(target);
  console.log(`${target}\n${bytes.length} bytes\nSHA-256 ${createHash("sha256").update(bytes).digest("hex")}`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  try {
    main();
  } catch (error) {
    console.error(`setup: ${error.message}`);
    process.exit(1);
  }
}
