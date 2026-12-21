#!/usr/bin/env node
// Builds the Windows setup as a release build (scripts/release_build.mjs) and names it
// TronicCAD-Setup-<version>.exe in dist-setup/. Publishes nothing.
//
//   node scripts/setup.mjs --library <folder> [--library-index <index>] [--no-build] [--out <folder>]
//   node scripts/setup.mjs --without-library [--no-build] [--out <folder>]
//
// The base library (docs/specs/basisbibliothek.md) lives outside the repository;
// --library names its folder (or TRONICCAD_BASE_LIBRARY_SRC); without either, the
// folder TronicCAD-Basisbibliothek next to the repository is taken. A setup without it
// must be asked for, so that none goes out without the library by mistake.
// --library-index names the index of the published version this library is
// (docs/specs/library-download.md); every file is checked against it.
//
// Refuses a program built as a console application (a debug build opens a
// console window next to TronicCAD).
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, createReadStream, existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { checkLibrary, resourceConfig, stageLibrary } from "./base_library.mjs";
import { releaseTool } from "./library_release.mjs";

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

/** Where the base library is kept next to the repository, outside of it. */
export const DEFAULT_LIBRARY = join(repo, "..", "TronicCAD-Basisbibliothek");

/** The base library to carry, or null when asked for a setup without it. */
export function chosenLibrary(argv, env, fallback = DEFAULT_LIBRARY) {
  const index = argv.indexOf("--library");
  const named = index === -1 ? env.TRONICCAD_BASE_LIBRARY_SRC : argv[index + 1];
  const folder = named ?? (!argv.includes("--without-library") && existsSync(join(fallback, "tronic-library.json")) ? fallback : undefined);
  if (argv.includes("--without-library")) {
    if (folder) throw new Error("--library and --without-library together");
    return null;
  }
  if (!folder) throw new Error("name the base library with --library <folder>, or build --without-library");
  return checkLibrary(folder);
}

function sha256(file) {
  return new Promise((done, fail) => {
    const hash = createHash("sha256");
    createReadStream(file)
      .on("data", (chunk) => hash.update(chunk))
      .on("end", () => done(hash.digest("hex")))
      .on("error", fail);
  });
}

async function main() {
  const version = JSON.parse(readFileSync(join(repo, "apps/desktop/src-tauri/tauri.conf.json"), "utf8")).version;
  const name = setupName(version);
  const library = chosenLibrary(process.argv, process.env);
  console.log(library ? `base library: ${library.name}, ${library.symbols} symbols, ${library.footprints} footprints` : "setup without the base library");
  if (!process.argv.includes("--no-build")) {
    const env = { ...process.env, TRONICCAD_RELEASE_BUNDLES: "nsis" };
    if (library) {
      mkdirSync(join(repo, "target"), { recursive: true });
      const config = join(repo, "target", "base-library.conf.json");
      const stage = join(repo, "target", "base-library");
      console.log(`staging the base library in ${stage} (models packed) …`);
      console.log(`${stageLibrary(library.root, stage)} files written`);
      const index = option("library-index");
      if (index) releaseTool("mark-library", "--library", stage, "--index", resolve(index));
      else console.log("the library carries no version: every published one will be offered");
      writeFileSync(config, JSON.stringify(resourceConfig(stage)));
      env.TRONICCAD_RELEASE_CONFIG = config;
    }
    execFileSync(process.execPath, [join(repo, "scripts/release_build.mjs")], { stdio: "inherit", env });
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
  // A setup with the library is larger than one buffer may be.
  console.log(`${target}\n${statSync(target).size} bytes\nSHA-256 ${await sha256(target)}`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  main().catch((error) => {
    console.error(`setup: ${error.message}`);
    process.exit(1);
  });
}
