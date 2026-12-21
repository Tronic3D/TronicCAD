// The base library that the setup carries: a TronicCAD library folder kept outside
// the repository (it is large and generated, see docs/specs/basisbibliothek.md).
// It is checked here and handed to the build as an extra resource, so nothing is
// copied into the source tree. Its 3D models are packed on the way (.step.gz):
// the installer builder takes at most about 2 GB, the STEP files alone are more.
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, utimesSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { gzipSync } from "node:zlib";

/** Where the installed program finds it, next to its other resources. */
export const RESOURCE_FOLDER = "Basisbibliothek";
const PARTS = ["symbols", "footprints"];
/** Files that must come along: the licence texts and where the parts came from. */
const LICENCE_FOLDER = "LIZENZEN";

/**
 * Checks a base library folder and returns what the setup says about it. Throws
 * with the reason if it is not one the setup may carry.
 */
export function checkLibrary(folder) {
  const root = resolve(folder);
  const manifestFile = join(root, "tronic-library.json");
  if (!existsSync(manifestFile)) throw new Error(`no TronicCAD library in ${root} (tronic-library.json missing)`);
  const manifest = JSON.parse(readFileSync(manifestFile, "utf8"));
  if (manifest.format !== "troniclibraryfolder") throw new Error(`${manifestFile}: not a library manifest`);
  if (!manifest.name) throw new Error(`${manifestFile}: the library has no name`);
  if (!manifest.license) throw new Error(`${manifestFile}: the library names no licence`);
  const licences = join(root, LICENCE_FOLDER);
  if (!existsSync(licences) || readdirSync(licences).length === 0) {
    throw new Error(`${licences}: the licence texts and the origin must come with the library`);
  }
  const counts = {};
  for (const part of PARTS) {
    const dir = join(root, part);
    counts[part] = existsSync(dir) && statSync(dir).isDirectory() ? readdirSync(dir).length : 0;
  }
  if (counts.symbols === 0 && counts.footprints === 0) throw new Error(`${root}: the library holds no parts`);
  return { root, name: manifest.name, license: manifest.license, ...counts };
}

/** Folders whose files are packed when staged; TronicCAD reads `<file>.gz` as `<file>`. */
const PACKED_FOLDERS = ["3dmodels"];

/**
 * Brings `stage` to the state of the library in `root`, the models packed. Files
 * that are already there and not older than their source are kept, files the
 * library no longer has are removed. Returns how many files were written.
 */
export function stageLibrary(root, stage) {
  let written = 0;
  const sync = (from, to, packed) => {
    mkdirSync(to, { recursive: true });
    const wanted = new Set();
    for (const entry of readdirSync(from, { withFileTypes: true })) {
      const source = join(from, entry.name);
      if (entry.isDirectory()) {
        wanted.add(entry.name);
        sync(source, join(to, entry.name), packed || PACKED_FOLDERS.includes(entry.name));
        continue;
      }
      if (!entry.isFile() || entry.name.startsWith(".")) continue;
      const name = packed ? `${entry.name}.gz` : entry.name;
      wanted.add(name);
      const target = join(to, name);
      const made = statSync(source);
      // Times are set to the millisecond, the file system may keep finer ones.
      if (existsSync(target) && Math.abs(statSync(target).mtimeMs - made.mtimeMs) < 2) continue;
      if (packed) writeFileSync(target, gzipSync(readFileSync(source), { level: 6 }));
      else copyFileSync(source, target);
      // The same time as the source marks the file as up to date.
      utimesSync(target, made.atime, made.mtime);
      written += 1;
    }
    for (const entry of readdirSync(to)) {
      if (!wanted.has(entry)) rmSync(join(to, entry), { recursive: true, force: true });
    }
  };
  sync(resolve(root), resolve(stage), false);
  return written;
}

/** The build setting that puts the library into the program's resources. */
export function resourceConfig(root) {
  // A trailing separator copies the folder with everything in it.
  const source = root.replaceAll("\\", "/").replace(/\/?$/, "/");
  return { bundle: { resources: { [source]: `${RESOURCE_FOLDER}/` } } };
}
