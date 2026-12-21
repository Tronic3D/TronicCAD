// End-to-end test of new versions of the TronicCAD library: the real packing and
// signing tool, a local server that misbehaves, and the development build (only it
// takes a test address and test keys). A small folder stands in for the library of
// the setup. See docs/specs/library-download.md.
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, openSettings, repo, selectLanguage, useIsolatedData, wait } from "./lib.mjs";

const results = [];
const problems = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-library-"));
const dataDir = useIsolatedData();
mkdirSync(artifacts, { recursive: true });
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
const library = join(root, "Basisbibliothek");
process.env.TRONICCAD_BASE_LIBRARY = library;
const tool = join(repo, "target/debug/tronic-release.exe");
const run = (...args) => execFileSync(tool, args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });

function writeSymbol(folder, name, prefix) {
  const pin = (number, y) => ({ number, name: "", kind: "passive", at: { x: 0, y }, direction: y < 0 ? "down" : "up", length: 2540000 });
  const symbol = {
    id: `own:${name}`,
    name,
    category: "custom",
    kind: "part",
    reference_prefix: prefix,
    default_value: name,
    description: `Testteil ${name}`,
    graphics: [],
    pins: [pin("1", -5080000), pin("2", 5080000)],
    part: { footprint: null, model_3d: null, manufacturer: "", part_number: "", datasheet: null, limits: [], keywords: "", footprint_filters: [] },
    provenance: { source: `KiCad-Bibliothek Device:${name}, Tag 9.0.9, umgewandelt`, author: "KiCad Libraries Team", license: "CC BY-SA 4.0", reviewed: false },
  };
  writeFileSync(join(folder, "symbols", `${name}.tronicsym`), JSON.stringify({ format: "tronicsymbol", format_version: 1, symbol }));
}

for (const sub of ["symbols", "footprints", "3dmodels", "LIZENZEN"]) mkdirSync(join(library, sub), { recursive: true });
writeFileSync(
  join(library, "tronic-library.json"),
  JSON.stringify({ format: "troniclibraryfolder", format_version: 1, name: "Basisbibliothek Test", description: "", license: "CC BY-SA 4.0" }),
);
writeFileSync(join(library, "LIZENZEN", "HERKUNFT.md"), "KiCad Libraries Team\n");
writeSymbol(library, "R_Test", "R");

// What the server hands out; `behave` lets a test change how a pack is sent.
const files = {};
let asked = [];
let behave = null;
const http = createServer((request, response) => {
  const name = request.url.slice(1);
  asked.push(name);
  const body = files[name];
  if (body === undefined) return void response.writeHead(404).end();
  if (behave && name.endsWith(".pack")) return void behave(body, response);
  response.writeHead(200, { "content-length": body.length }).end(body);
});
await new Promise((done) => http.listen(0, "127.0.0.1", done));
const SERVER = `http://127.0.0.1:${http.address().port}`;
process.env.TRONICCAD_TEST_LIBRARY_URL = SERVER;

const keyFile = join(root, "release.key");
process.env.TRONICCAD_TEST_UPDATE_KEYS = run("generate-key", keyFile).match(/public key: ([0-9a-f]{64})/)[1];
const foreignKey = join(root, "foreign.key");
run("generate-key", foreignKey);
const notes = join(root, "notes.json");
writeFileSync(notes, JSON.stringify({ "de-DE": "Ein neuer Kondensator.", "en-US": "A new capacitor.", "zh-CN": "新增一个电容器。", "fr-FR": "Un nouveau condensateur." }));

const out = join(root, "paket");
/** Packs the folder as this version and puts everything but the manifest on the server. */
function pack(folder, version) {
  const previous = version === 1 ? "none" : join(out, `library-${version - 1}.index.gz`);
  run("pack-library", "--library", folder, "--version", String(version), "--previous", previous, "--url", SERVER, "--out", out);
  for (const name of readdirSync(out)) files[name] = readFileSync(join(out, name));
}
let lastManifest = "none";
function sign(version, { key = keyFile, minApp = "0.1.0", keep = true } = {}) {
  const manifest = join(root, `manifest-${Math.random().toString(16).slice(2)}.json`);
  run("sign-library", "--key", key, "--index", join(out, `library-${version}.index.gz`), "--url", SERVER, "--name", "Basisbibliothek Test", "--min-app", minApp, "--previous", lastManifest, "--notes", notes, "--out", manifest);
  if (keep) lastManifest = manifest;
  return readFileSync(manifest);
}

async function step(name, action) {
  try {
    await action();
    results.push({ name, ok: true });
    console.log(`ok    ${name}`);
  } catch (error) {
    results.push({ name, ok: false, error: String(error) });
    console.error(`FAIL  ${name}\n      ${String(error).split("\n").slice(0, 8).join("\n      ")}`);
    throw error;
  }
}

let app;
let page;
let exitCode = 0;
const card = () => page.getByTestId("library-download");
const press = (name) => card().getByRole("button", { name, exact: true }).click();
const symbols = async () => (await invoke(page, "base_library_view")).symbols;
const version = async () => (await invoke(page, "library_download_status")).version;
const refused = async (text) => card().getByRole("alert").filter({ hasText: text }).waitFor({ timeout: 20000 });

async function start() {
  app = await launch(9396, problems);
  page = app.page;
  await selectLanguage(page, "de-DE");
  await openSettings(page, "Bibliotheken");
}
async function stop() {
  if (!app) return;
  await app.browser.close().catch(() => undefined);
  try {
    execFileSync("taskkill", ["/PID", String(app.child.pid), "/T", "/F"], { stdio: "ignore" });
  } catch {
    // Already ended.
  }
  app = undefined;
  await wait(800);
}

try {
  pack(library, 1);
  const newer = join(root, "neuer");
  cpSync(library, newer, { recursive: true });
  writeSymbol(newer, "C_Neu", "C");
  pack(newer, 2);

  await start();
  await page.locator('[data-testid="base-library"][data-status="ready"]').waitFor({ timeout: 30000 });

  await step("a library signed with another key is refused", async () => {
    files["library.json"] = sign(2, { key: foreignKey, keep: false });
    await press("Nach neuer Fassung suchen");
    await refused("Signatur");
    assert((await card().getByRole("button", { name: "Laden und verwenden" }).count()) === 0, "nothing is offered");
  });

  await step("a library for a newer TronicCAD is named, not offered", async () => {
    files["library.json"] = sign(2, { minApp: "99.0.0" });
    await press("Nach neuer Fassung suchen");
    await card().getByText("braucht TronicCAD 99.0.0").waitFor({ timeout: 10000 });
    assert((await card().getByRole("button", { name: "Laden und verwenden" }).count()) === 0, "nothing is offered");
  });

  await step("a new version is offered with what it brings, in every language", async () => {
    files["library.json"] = sign(2);
    await press("Nach neuer Fassung suchen");
    await card().getByText("Ein neuer Kondensator.").waitFor({ timeout: 10000 });
    await page.getByRole("button", { name: "Neue TronicCAD-Bibliothek verfügbar" }).waitFor();
    assert(!asked.some((name) => name.endsWith(".pack")), "looking fetches no library");
    await card().scrollIntoViewIfNeeded();
    await page.screenshot({ path: join(artifacts, "library-download-01-offer.png") });
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await assertNoOverflow(page, `library download ${language}`);
    }
  });

  await step("a changed download is thrown away and the library stays", async () => {
    const good = files["library-2-001.pack"];
    const bad = Buffer.from(good);
    bad[Math.floor(bad.length / 2)] ^= 0xff;
    files["library-2-001.pack"] = bad;
    await press("Laden und verwenden");
    await refused("entspricht nicht dem Signierten");
    files["library-2-001.pack"] = good;
    assert((await symbols()) === 1 && (await version()) === 0, "the library of the setup is in use");
  });

  await step("a download can be stopped", async () => {
    behave = (body, response) => {
      response.writeHead(200, { "content-length": body.length });
      let at = 0;
      const drip = setInterval(() => {
        response.write(body.subarray(at, at + 10));
        at += 10;
        if (at >= body.length) response.end();
        if (at >= body.length || response.destroyed) clearInterval(drip);
      }, 50);
    };
    await press("Laden und verwenden");
    await wait(500);
    await press("Anhalten");
    await refused("Angehalten");
    behave = null;
    assert((await symbols()) === 1 && (await version()) === 0, "the library of the setup is in use");
  });

  await step("only the package with the change is fetched, and the library is used at once", async () => {
    asked = [];
    await press("Laden und verwenden");
    await card().getByText("Die Bibliothek ist jetzt auf Fassung 2.").waitFor({ timeout: 30000 });
    const packs = asked.filter((name) => name.endsWith(".pack"));
    assert(packs.join() === "library-2-001.pack", `fetched: ${packs.join()}`);
    assert((await symbols()) === 2 && (await version()) === 2, "both symbols");
    await page.getByTestId("base-library").getByText("Symbole: 2").waitFor();
    assert((await page.getByRole("button", { name: "Neue TronicCAD-Bibliothek verfügbar" }).count()) === 0, "no hint any more");
    assert(readdirSync(join(library, "symbols")).length === 1, "the library of the setup is untouched");
    await page.screenshot({ path: join(artifacts, "library-download-02-done.png") });
  });

  await step("an older statement is refused", async () => {
    const current = files["library.json"];
    const before = lastManifest;
    lastManifest = "none";
    files["library.json"] = sign(1);
    await press("Nach neuer Fassung suchen");
    await refused("ältere Angaben");
    files["library.json"] = current;
    lastManifest = before;
  });

  await step("after a restart the fetched version is still used, and replaced ones are removed", async () => {
    writeSymbol(newer, "L_Neu", "L");
    pack(newer, 3);
    files["library.json"] = sign(3);
    await stop();
    await start();
    await page.locator('[data-testid="base-library"][data-status="ready"]').waitFor({ timeout: 30000 });
    assert((await version()) === 2, "version 2 after the restart");
    await press("Nach neuer Fassung suchen");
    await press("Laden und verwenden");
    await card().getByText("Die Bibliothek ist jetzt auf Fassung 3.").waitFor({ timeout: 30000 });
    await stop();
    await start();
    await page.getByTestId("base-library").getByText("Symbole: 3").waitFor({ timeout: 30000 });
    const versions = join(dataDir, "library-versions");
    for (let i = 0; i < 20 && existsSync(join(versions, "2")); i += 1) await wait(250);
    assert(readdirSync(versions).join() === "3", `left: ${readdirSync(versions).join()}`);
  });

  await step("an installation without a library fetches it once completely", async () => {
    await stop();
    process.env.TRONICCAD_BASE_LIBRARY = join(root, "keine");
    process.env.TRONICCAD_DATA_DIR = join(root, "daten");
    mkdirSync(process.env.TRONICCAD_DATA_DIR);
    await start();
    await page.locator('[data-testid="base-library"][data-status="missing"]').waitFor({ timeout: 30000 });
    await press("Nach neuer Fassung suchen");
    await card().getByText("Basisbibliothek Test, Fassung 3, zum Laden").waitFor({ timeout: 10000 });
    await press("Laden und verwenden");
    await card().getByText("Die Bibliothek ist jetzt auf Fassung 3.").waitFor({ timeout: 30000 });
    assert((await symbols()) === 3, "all three symbols");
    assert(existsSync(join(process.env.TRONICCAD_DATA_DIR, "library-versions/3/LIZENZEN/HERKUNFT.md")), "with its licence texts");
  });

  await step("the application reported no errors", () => {
    assert(problems.length === 0, problems.join("; "));
  });
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
  await app?.page.screenshot({ path: join(artifacts, "library-download-failure.png") }).catch(() => undefined);
} finally {
  await stop();
  http.close();
  cleanUp(root);
  cleanUp(dataDir);
}
const passed = results.filter((result) => result.ok).length;
writeFileSync(join(artifacts, "library-download-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
