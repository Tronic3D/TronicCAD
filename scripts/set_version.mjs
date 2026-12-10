#!/usr/bin/env node
// Sets the version of the program, the installer and the interface at once,
// in the three places scripts/check_versions.mjs compares. Cargo.lock follows
// on the next build.
//
//   node scripts/set_version.mjs 0.2.0
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const version = process.argv[2];
if (!version || !/^\d+\.\d+\.\d+$/.test(version)) {
  console.error("usage: node scripts/set_version.mjs <major.minor.patch>");
  process.exit(1);
}

function change(path, from, to) {
  const file = join(repo, path);
  const text = readFileSync(file, "utf8");
  if (!from.test(text)) {
    console.error(`no version found in ${path}`);
    process.exit(1);
  }
  writeFileSync(file, text.replace(from, to));
  console.log(`${version}  ${path}`);
}

change("Cargo.toml", /(\[workspace\.package\][^[]*?\nversion\s*=\s*)"[^"]+"/, `$1"${version}"`);
change("apps/desktop/src-tauri/tauri.conf.json", /("version":\s*)"[^"]+"/, `$1"${version}"`);
change("apps/desktop/package.json", /("version":\s*)"[^"]+"/, `$1"${version}"`);

// The lock file names the interface's own version twice.
const lockPath = join(repo, "apps/desktop/package-lock.json");
const lock = JSON.parse(readFileSync(lockPath, "utf8"));
lock.version = version;
if (lock.packages?.[""]) lock.packages[""].version = version;
writeFileSync(lockPath, `${JSON.stringify(lock, null, 2)}
`);
console.log(`${version}  apps/desktop/package-lock.json`);
