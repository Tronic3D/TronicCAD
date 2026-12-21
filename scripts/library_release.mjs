#!/usr/bin/env node
// Makes the files of a new library version for the download (docs/specs/library-download.md).
// Publishes nothing and needs no key: signing is a step of its own, see docs/RELEASE.md.
//
//   node scripts/library_release.mjs --library <folder> --version 2
//     --previous <library-1.index.gz or none> --url <address of the packs> --out <folder>
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { checkLibrary, stageLibrary } from "./base_library.mjs";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
/** The library as the setup carries it; the download holds the same files. */
export const STAGE = join(repo, "target", "base-library");

/** Runs the release tool, built when needed. */
export function releaseTool(...args) {
  execFileSync("cargo", ["run", "--quiet", "--profile", "fast-test", "-p", "tronic-update", "--bin", "tronic-release", "--", ...args], {
    cwd: repo,
    stdio: "inherit",
  });
}

/** The options by name; every one is needed, none may be unknown. */
export function readOptions(argv, names) {
  const options = {};
  for (let i = 0; i < argv.length; i += 2) {
    const name = argv[i].replace(/^--/, "");
    if (!names.includes(name)) throw new Error(`unknown option ${argv[i]}`);
    if (argv[i + 1] === undefined) throw new Error(`--${name} needs a value`);
    options[name] = argv[i + 1];
  }
  for (const name of names) if (!options[name]) throw new Error(`--${name} is missing`);
  return options;
}

function main() {
  const options = readOptions(process.argv.slice(2), ["library", "version", "previous", "url", "out"]);
  const library = checkLibrary(options.library);
  const out = resolve(options.out);
  if (existsSync(out) && readdirSync(out).length > 0) throw new Error(`${out} is not empty; published packs must not be overwritten`);
  mkdirSync(out, { recursive: true });
  console.log(`${library.name}: ${library.symbols} symbols, ${library.footprints} footprints`);
  console.log(`${stageLibrary(library.root, STAGE)} files staged in ${STAGE}`);
  const previous = options.previous === "none" ? "none" : resolve(options.previous);
  releaseTool("pack-library", "--library", STAGE, "--version", options.version, "--previous", previous, "--url", options.url, "--out", out);
  console.log(`Next: sign ${join(out, `library-${options.version}.index.gz`)} with tronic-release sign-library (docs/RELEASE.md).`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  try {
    main();
  } catch (error) {
    console.error(`library release: ${error.message}`);
    process.exit(1);
  }
}
