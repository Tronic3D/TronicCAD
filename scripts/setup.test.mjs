// node --test scripts/setup.test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import { setupName, subsystem } from "./setup.mjs";

test("the setup is named after the version", () => {
  assert.equal(setupName("0.2.0"), "TronicCAD-Setup-0.2.0.exe");
  assert.equal(setupName("1.0.0-beta.3"), "TronicCAD-Setup-1.0.0-beta.3.exe");
  for (const bad of ["", "1.0", "1.0.0/../x", "v1.0.0"]) assert.throws(() => setupName(bad));
});

function program(kind) {
  const bytes = Buffer.alloc(0x200);
  bytes.writeUInt16LE(0x5a4d, 0);
  bytes.writeUInt32LE(0x80, 0x3c);
  bytes.writeUInt32LE(0x4550, 0x80);
  bytes.writeUInt16LE(kind, 0x80 + 0x5c);
  return bytes;
}

test("window and console programs are told apart", () => {
  assert.equal(subsystem(program(2)), 2);
  assert.equal(subsystem(program(3)), 3);
  assert.throws(() => subsystem(Buffer.from("not a program")));
});

import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { checkLibrary, resourceConfig } from "./base_library.mjs";
import { chosenLibrary } from "./setup.mjs";

function library({ manifest = true, licence = true, parts = true } = {}) {
  const root = mkdtempSync(join(tmpdir(), "basis-"));
  if (manifest) {
    writeFileSync(
      join(root, "tronic-library.json"),
      JSON.stringify({ format: "troniclibraryfolder", format_version: 1, name: "Basisbibliothek 9.0.9", license: "CC BY-SA 4.0" }),
    );
  }
  if (licence) {
    mkdirSync(join(root, "LIZENZEN"));
    writeFileSync(join(root, "LIZENZEN", "HERKUNFT.md"), "KiCad Libraries Team");
  }
  mkdirSync(join(root, "symbols"));
  if (parts) writeFileSync(join(root, "symbols", "R.tronicsym"), "{}");
  return root;
}

test("a base library is carried only with its manifest, licence texts and parts", () => {
  const found = checkLibrary(library());
  assert.equal(found.name, "Basisbibliothek 9.0.9");
  assert.equal(found.license, "CC BY-SA 4.0");
  assert.equal(found.symbols, 1);
  assert.throws(() => checkLibrary(library({ manifest: false })), /tronic-library.json/);
  assert.throws(() => checkLibrary(library({ licence: false })), /licence/);
  assert.throws(() => checkLibrary(library({ parts: false })), /no parts/);
});

test("the library goes into the resources as a whole folder", () => {
  assert.deepEqual(resourceConfig("C:\\Bib\\Basis"), { bundle: { resources: { "C:/Bib/Basis/": "Basisbibliothek/" } } });
  assert.deepEqual(resourceConfig("/x/Basis/"), { bundle: { resources: { "/x/Basis/": "Basisbibliothek/" } } });
});

test("a setup without the base library must be asked for", () => {
  const nowhere = join(tmpdir(), "keine-basisbibliothek");
  assert.throws(() => chosenLibrary([], {}, nowhere), /--library/);
  assert.equal(chosenLibrary([], {}, library()).name, "Basisbibliothek 9.0.9");
  assert.equal(chosenLibrary(["--without-library"], {}, library()), null);
  assert.equal(chosenLibrary(["--without-library"], {}), null);
  assert.throws(() => chosenLibrary(["--without-library", "--library", "x"], {}), /together/);
  const root = library();
  assert.equal(chosenLibrary(["--library", root], {}).root.length > 0, true);
  assert.equal(chosenLibrary([], { TRONICCAD_BASE_LIBRARY_SRC: root }).name, "Basisbibliothek 9.0.9");
});

test("a library release needs every option and knows no other", async () => {
  const { readOptions } = await import("./library_release.mjs");
  assert.deepEqual(readOptions(["--url", "x", "--version", "2"], ["version", "url"]), { url: "x", version: "2" });
  assert.throws(() => readOptions(["--version", "2"], ["version", "url"]), /--url is missing/);
  assert.throws(() => readOptions(["--version"], ["version"]), /needs a value/);
  assert.throws(() => readOptions(["--key", "x"], ["version"]), /unknown option/);
});

test("the staged library packs its models and follows the library", async () => {
  const { existsSync, readFileSync, rmSync } = await import("node:fs");
  const { gunzipSync } = await import("node:zlib");
  const { stageLibrary } = await import("./base_library.mjs");
  const root = library();
  mkdirSync(join(root, "3dmodels"));
  const step = "ISO-10303-21;\n".repeat(200);
  writeFileSync(join(root, "3dmodels", "R_0805.step"), step);
  writeFileSync(join(root, ".tronic-wandler"), "");
  const stage = join(mkdtempSync(join(tmpdir(), "stufe-")), "Basisbibliothek");
  assert.equal(stageLibrary(root, stage), 4);
  assert.equal(gunzipSync(readFileSync(join(stage, "3dmodels", "R_0805.step.gz"))).toString(), step);
  assert.ok(!existsSync(join(stage, "3dmodels", "R_0805.step")));
  assert.equal(readFileSync(join(stage, "symbols", "R.tronicsym"), "utf8"), "{}");
  assert.ok(!existsSync(join(stage, ".tronic-wandler")), "marker files stay behind");
  assert.equal(stageLibrary(root, stage), 0, "nothing changed, nothing written");
  rmSync(join(root, "symbols", "R.tronicsym"));
  assert.equal(stageLibrary(root, stage), 0);
  assert.ok(!existsSync(join(stage, "symbols", "R.tronicsym")), "a removed part leaves the stage");
});
