#!/usr/bin/env node
// Checks that the program, the installer and the interface carry one version.
// The program reports the version of the Rust workspace, the installer and the
// list of installed programs that of tauri.conf.json. If they differ, Windows
// lists a version that is not installed, and updates compare the wrong one.
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const read = (path) => readFileSync(join(repo, path), "utf8");

const workspace = read("Cargo.toml").match(/\[workspace\.package\][^[]*?\nversion\s*=\s*"([^"]+)"/)?.[1];
const versions = {
  "Cargo.toml (workspace)": workspace,
  "apps/desktop/src-tauri/tauri.conf.json": JSON.parse(read("apps/desktop/src-tauri/tauri.conf.json")).version,
  "apps/desktop/package.json": JSON.parse(read("apps/desktop/package.json")).version,
};
const distinct = new Set(Object.values(versions));
for (const [file, version] of Object.entries(versions)) console.log(`${version ?? "(none)"}  ${file}`);
if (distinct.size !== 1 || distinct.has(undefined)) {
  console.error("The versions differ. Set the same version in all three files.");
  process.exit(1);
}
console.log(`one version: ${[...distinct][0]}`);
