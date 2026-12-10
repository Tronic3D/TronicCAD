// End-to-end test of KiCad library sources: a folder is added and indexed,
// a part is found, placed, carries its origin, licence and changes, and its
// footprint reaches the board. With KiCad installed, its libraries are tried too.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, projectFolder, repo, selectLanguage, statusIs, useIsolatedData, wait } from "./lib.mjs";

const results = [];
const problems = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-kicad-"));
const dataDir = useIsolatedData();
mkdirSync(artifacts, { recursive: true });
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
const projectPath = join(root, "Quellen", "Quellen.tronic");
const fixture = join(repo, "crates", "tronic-kicad", "tests", "fixtures", "library");
const installed = process.env.TRONICCAD_KICAD_DIR ?? "C:\\Program Files\\KiCad\\10.0\\share\\kicad";

/** How many pixels of a preview differ from its background. */
const drawnPixels = (page, testId) =>
  page.evaluate((id) => {
    const canvas = document.querySelector(`[data-testid=${id}]`);
    const data = canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height).data;
    let count = 0;
    for (let i = 0; i < data.length; i += 4) {
      if (Math.abs(data[i] - data[0]) + Math.abs(data[i + 1] - data[1]) + Math.abs(data[i + 2] - data[2]) > 60) count++;
    }
    return count;
  }, testId);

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
let exitCode = 0;
try {
  app = await launch(9390, problems);
  const { page } = app;
  await selectLanguage(page, "de-DE");
  const menu = async (title, entry) => {
    await page.getByRole("menubar").getByRole("menuitem", { name: title, exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: entry, exact: true }).click();
  };
  const openModule = (name) => page.locator("nav.rail").getByRole("button", { name, exact: true }).click();
  const source = (name) => page.getByTestId("library-source").filter({ hasText: name });

  await step("a folder with KiCad libraries is added and read", async () => {
    await menu("Werkzeuge", "Einstellungen …");
    await page.getByRole("button", { name: "Bibliotheken", exact: true }).click();
    await page.getByText("Noch keine Bibliotheksquellen.").waitFor();
    await answerDialogsWith(page, fixture);
    await page.getByRole("button", { name: "Ordner hinzufügen …" }).click();
    await source("library").getByText("Bereit").waitFor({ timeout: 30000 });
    await source("library").getByText("4 von 4 Symbolen und 1 von 2 Footprints nutzbar.").waitFor();
    // The logo without pads is readable, so it is not reported as unreadable.
    await source("library").getByText(/Nicht nutzbar sind vorerst Teile ohne Pins oder Pads/).waitFor();
    assert(!(await source("library").innerText()).includes("nicht lesbar"), "no file is reported as unreadable");
    await page.screenshot({ path: join(artifacts, "kicad-01-sources.png") });
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `sources ${language}`);
    }
  });

  await step("a project finds the part through the search and places it", async () => {
    await answerDialogsWith(page, projectFolder(projectPath));
    await page.getByRole("button", { name: "Neu", exact: true }).click();
    await page.getByRole("dialog").getByLabel("Projektname").fill("Quellen");
    await page.getByRole("dialog").getByRole("button", { name: "Auswählen …" }).click();
    await page.getByRole("dialog").getByText(projectFolder(projectPath), { exact: true }).waitFor();
    await page.getByRole("dialog").getByLabel("Leiterplatte", { exact: true }).selectOption({ label: "Später zeichnen" });
    await page.getByRole("dialog").getByRole("button", { name: "Anlegen" }).click();
    await statusIs(page, "Projekt angelegt");
    await openModule("Schaltplan");
    await page.locator(".editor-canvas").waitFor();
    // Without a search, the panel says that the sources are there and how to reach them.
    await page.getByRole("note").filter({ hasText: "4 Teile aus library" }).waitFor();
    await page.screenshot({ path: join(artifacts, "kicad-02-hint.png") });
    await page.getByLabel("Bauteile suchen").fill("zzqq");
    await page.getByText("Keine Treffer in den Bibliotheksquellen.").waitFor();
    await page.getByLabel("Bauteile suchen").fill("test");
    const hits = page.getByRole("region", { name: "Aus Bibliotheksquellen" });
    await hits.getByRole("button", { name: /R_Test/ }).waitFor();
    assert(await hits.getByRole("button", { name: /VCC_Test/ }).isEnabled(), "a power symbol can be placed");
    // Pointing at a part shows its symbol before it is placed.
    await hits.getByRole("button", { name: /^R_Test/ }).hover();
    await page.getByTestId("symbol-preview").waitFor();
    assert((await drawnPixels(page, "symbol-preview")) > 200, "the symbol preview shows the part");
    await page.screenshot({ path: join(artifacts, "kicad-02-search.png") });
    await hits.getByRole("button", { name: /R_Test/ }).click();
    const box = await page.locator(".editor-canvas").boundingBox();
    // Before the click, the part hangs on the pointer as a preview: what is
    // drawn changes when only the pointer moves.
    const pixels = () =>
      page.evaluate(() => {
        const canvas = document.querySelector("canvas.editor-canvas") ?? document.querySelector(".editor-canvas canvas");
        return Array.from(canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height).data);
      });
    const changed = (a, b) => a.reduce((count, value, i) => count + (Math.abs(value - b[i]) > 24 ? 1 : 0), 0);
    let moved = 0;
    for (let i = 0; i < 20 && moved < 200; i++) {
      await page.mouse.move(box.x + box.width / 3, box.y + box.height / 3, { steps: 2 });
      await wait(150);
      const first = await pixels();
      await page.mouse.move(box.x + (2 * box.width) / 3, box.y + (2 * box.height) / 3, { steps: 2 });
      await wait(150);
      moved = changed(first, await pixels());
    }
    assert(moved >= 200, `the part shows on the pointer before it is placed (${moved} values changed)`);
    await page.screenshot({ path: join(artifacts, "kicad-02-preview.png") });
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await page.waitForFunction(async () => {
      const view = await window.__TAURI_INTERNALS__.invoke("schematic_view", { sheet: 1 });
      return view.sheet.components.length === 1;
    });
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    const symbol = view.symbols["kicad:TestParts:R_Test"];
    assert(symbol?.provenance.license === "See the library's own notes", JSON.stringify(symbol?.provenance));
    assert(view.sheet.components[0].reference === "R1", view.sheet.components[0].reference);
  });

  await step("the part shows its origin, licence and the changes", async () => {
    await page.keyboard.press("Escape");
    const box = await page.locator(".editor-canvas").boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    const changes = page.getByTestId("part-changes");
    await changes.getByText("Einheiten und Y-Richtung umgerechnet").waitFor();
    await page.getByText("library TestParts").first().waitFor();
    await page.screenshot({ path: join(artifacts, "kicad-03-properties.png") });
  });

  await step("its KiCad footprint reaches the board", async () => {
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    await page.getByRole("button", { name: "Aus Schaltplan aktualisieren" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Schließen" }).click();
    const board = (await invoke(page, "pcb_view")).board;
    const part = board.footprints.find((f) => f.reference === "R1");
    assert(part?.footprint === "TestFootprints:R_0805_Test", JSON.stringify(board.footprints));
    assert(board.pads.filter((pad) => pad.reference === "R1").length === 2, "two pads");
  });

  await step("a part that names no footprint gets one its library calls fitting", async () => {
    await openModule("Schaltplan");
    await page.locator(".editor-canvas").waitFor();
    await page.getByLabel("Bauteile suchen").fill("C_Test");
    const hits = page.getByRole("region", { name: "Aus Bibliotheksquellen" });
    await hits.getByRole("button", { name: /^C_Test/ }).click();
    const box = await page.locator(".editor-canvas").boundingBox();
    await page.mouse.move(box.x + box.width / 4, box.y + box.height / 4, { steps: 2 });
    await page.mouse.click(box.x + box.width / 4, box.y + box.height / 4);
    await page.waitForFunction(async () => {
      const view = await window.__TAURI_INTERNALS__.invoke("schematic_view", { sheet: 1 });
      return view.sheet.components.length === 2;
    });
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    const symbol = view.symbols["kicad:TestParts:C_Test"];
    assert(symbol?.part.footprint === "kicad:TestFootprints:R_0805_Test", JSON.stringify(symbol?.part));
    // The properties offer the footprints that fit.
    await page.keyboard.press("Escape");
    await page.mouse.click(box.x + box.width / 4, box.y + box.height / 4);
    const fitting = await invoke(page, "library_source_footprints", { symbol: "kicad:TestParts:C_Test" });
    assert(
      JSON.stringify(fitting) === JSON.stringify([{ id: "kicad:TestFootprints:R_0805_Test", library: "TestFootprints", name: "R_0805_Test", fits: true, mount: null }]),
      JSON.stringify(fitting),
    );
    const current = page.getByTestId("footprint-current");
    await current.filter({ hasText: "TestFootprints:R_0805_Test" }).waitFor();
    // The chooser lists it under the fitting ones and finds it by searching.
    await current.click();
    const list = page.getByRole("listbox", { name: "Footprint" });
    await list.locator("li.footprint-group", { hasText: "Passend laut Bibliothek" }).waitFor();
    await page.getByRole("searchbox", { name: "Footprint suchen" }).fill("r_0805");
    await list.locator('li[data-id="kicad:TestFootprints:R_0805_Test"]').waitFor();
    const footprintHits = await invoke(page, "library_footprint_search", { query: "r_0805" });
    assert(footprintHits.some((hit) => hit.id === "kicad:TestFootprints:R_0805_Test" && hit.pads === 2), JSON.stringify(footprintHits));
    await page.keyboard.press("Escape");
    await list.waitFor({ state: "detached" });
    // Under the choice, a picture of the footprint.
    await page.getByTestId("footprint-preview").waitFor();
    assert((await drawnPixels(page, "footprint-preview")) > 200, "the footprint preview shows the pads");
    await page.screenshot({ path: join(artifacts, "kicad-03-fitting.png") });
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    await page.getByRole("button", { name: "Aus Schaltplan aktualisieren" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Schließen" }).click();
    const board = (await invoke(page, "pcb_view")).board;
    const part = board.footprints.find((f) => f.reference === "C1");
    assert(part?.footprint === "TestFootprints:R_0805_Test", JSON.stringify(board.footprints));
  });

  await step("the 3D view shows the parts on a plate even without an outline", async () => {
    await openModule("3D-Ansicht");
    await page.locator(".view3d-canvas").waitFor();
    await page.getByTestId("provisional-outline").waitFor();
    const scene = await invoke(page, "view3d_scene");
    assert(scene.provisional_outline && scene.board.positions.length > 0, "a provisional plate is drawn");
    assert(scene.parts.length === 2 && scene.parts.every((part) => part.meshes.length > 0), JSON.stringify(scene.parts.map((p) => p.reference)));
    await wait(500);
    await page.screenshot({ path: join(artifacts, "kicad-03-3d.png") });
  });

  await step("the KiCad footprint brings its 3D model, placed as KiCad places it", async () => {
    const extent = (part) => {
      const p = part.meshes.flatMap((m) => m.mesh.positions);
      const axis = (i) => p.filter((_, k) => k % 3 === i);
      return [0, 1, 2].map((i) => Math.max(...axis(i)) - Math.min(...axis(i)));
    };
    const r1 = () => invoke(page, "view3d_scene").then((scene) => scene.parts.find((part) => part.reference === "R1"));
    const placed = await r1();
    // The footprint names a WRL that only exists as STEP: a 2 × 1.25 × 0.5 mm box, turned by 90°.
    assert(placed.model_name === "R_0805_Test.step", JSON.stringify(placed.model_name));
    const [x, y, z] = extent(placed);
    assert(Math.abs(x - 1.25) < 0.01 && Math.abs(y - 2) < 0.01 && Math.abs(z - 0.5) < 0.01, `extent ${x} ${y} ${z}`);
    // Taken away, the button brings it back.
    await invoke(page, "pcb_apply", { command: { type: "set_footprint_model", footprint: placed.footprint, model: null } });
    await openModule("Leiterplatte");
    await openModule("3D-Ansicht");
    await page.getByRole("tab", { name: "Bauteile", exact: true }).click();
    await page.getByRole("button", { name: "3D-Modelle aus KiCad laden" }).click();
    assert((await page.getByTestId("kicad-models").textContent()).includes("Geladen: 1"), "one model loaded");
    assert((await r1()).model_name === "R_0805_Test.step", "the model is back");
  });

  await step("the licence page lists the source", async () => {
    await menu("Hilfe", "Lizenzen und Open-Source-Komponenten");
    await page.getByTestId("library-licenses").getByText("See the library's own notes").waitFor();
  });

  if (existsSync(join(installed, "symbols", "Device.kicad_sym"))) {
    await step("KiCad's own libraries are found, read and searched", async () => {
      await menu("Werkzeuge", "Einstellungen …");
      await page.getByRole("button", { name: "Bibliotheken", exact: true }).click();
      await page.getByText("KiCad gefunden:").first().waitFor();
      await page.getByRole("button", { name: "Als Quelle hinzufügen" }).first().click();
      const kicad = page.getByTestId("library-source").filter({ has: page.getByText(/^KiCad [0-9]/) });
      // The debug build reads all of KiCad: about 22 s when the files are in
      // the disk cache, over two minutes when they are not.
      await kicad.getByText("Bereit").waitFor({ timeout: 300000 });
      await kicad.getByText(/CC-BY-SA-4.0/).waitFor();
      const hits = await invoke(page, "library_search", { query: "resistor" });
      const first = hits.find((hit) => hit.source.startsWith("KiCad"));
      assert(first?.id === "kicad:Device:R", JSON.stringify(hits.slice(0, 3)));
      await page.screenshot({ path: join(artifacts, "kicad-04-installed.png") });
    });
  } else {
    console.log("      skipped: no KiCad installation to read");
  }

  await step("a source is removed again", async () => {
    await menu("Werkzeuge", "Einstellungen …");
    await page.getByRole("button", { name: "Bibliotheken", exact: true }).click();
    await source("fixtures").getByRole("button", { name: "Entfernen" }).click();
    await page.waitForFunction(() => ![...document.querySelectorAll("[data-testid=library-source]")].some((item) => item.textContent?.includes("fixtures")));
  });

  await step("a KiCad schematic becomes a new project with a report", async () => {
    // Into the test folder, never into the real documents folder.
    await menu("Werkzeuge", "Einstellungen …");
    await page.getByRole("navigation", { name: "Einstellungen" }).getByRole("button", { name: "Projekte", exact: true }).click();
    await answerDialogsWith(page, root);
    await page.getByRole("button", { name: "Auswählen …" }).click();
    await page.getByTestId("projects-directory").filter({ hasText: root }).waitFor();
    await answerDialogsWith(page, join(repo, "crates", "tronic-kicad", "tests", "fixtures", "project", "Test.kicad_sch"));
    await menu("Datei", "KiCad-Projekt importieren …");
    const dialog = page.getByRole("dialog", { name: "KiCad-Projekt importiert" });
    await dialog.getByTestId("import-summary").filter({ hasText: "Die KiCad-Dateien wurden nicht verändert." }).waitFor();
    await dialog.getByTestId("import-notes").getByText("Texte und Zeichnungen weggelassen: 1").waitFor();
    await dialog.getByTestId("import-board").getByText("Leiterplatte: 4 Bauteile", { exact: false }).waitFor();
    await dialog.getByTestId("import-notes").getByText("Aus Schaltplan aktualisieren", { exact: false }).waitFor();
    await page.screenshot({ path: join(artifacts, "kicad-05-import.png") });
    await dialog.getByRole("button", { name: "OK" }).click();
    assert(existsSync(join(root, "Test", "Test.tronic")), "the project file is in a folder of its own");
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    const references = view.sheet.components.map((c) => c.reference).sort();
    assert(JSON.stringify(references) === JSON.stringify(["#PWR01", "R1", "R2", "R3"]), references.join());
    const netlist = await invoke(page, "schematic_netlist");
    assert(/OUT/.test(netlist.text), "the label names its net");
  });

  await step("the KiCad board next to it comes along", async () => {
    const board = (await invoke(page, "pcb_view")).board;
    const references = board.footprints.map((f) => f.reference).sort();
    assert(JSON.stringify(references) === JSON.stringify(["J1", "R1", "R2", "R3"]), references.join());
    assert(board.outline.length > 6, "the outline with its rounded corner");
    assert(board.vias.length === 1 && board.zones.length === 2, JSON.stringify({ vias: board.vias.length, zones: board.zones.length }));
    const r3 = board.footprints.find((f) => f.reference === "R3");
    assert(r3.bottom, "R3 is on the bottom");
    const track = board.tracks.find((t) => t.net.endsWith("OUT"));
    assert(track, "a track carries the schematic's net name");
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    await page.screenshot({ path: join(artifacts, "kicad-06-board.png") });
    // Nothing left to update: the board matches the schematic.
    await page.getByRole("button", { name: "Aus Schaltplan aktualisieren" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("button", { name: "Schließen" }).waitFor();
    const after = (await invoke(page, "pcb_view")).board;
    assert(after.footprints.length === 3, "J1, only on the board, is removed as the report warned");
    await dialog.getByRole("button", { name: "Schließen" }).click();
  });

  await step("the application reported no errors", () => {
    assert(problems.length === 0, problems.join("; "));
  });
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
  await app?.page.screenshot({ path: join(artifacts, "kicad-failure.png") }).catch(() => undefined);
} finally {
  if (app) {
    await app.browser.close().catch(() => undefined);
    try {
      execFileSync("taskkill", ["/PID", String(app.child.pid), "/T", "/F"], { stdio: "ignore" });
    } catch {
      // Already ended.
    }
    await wait(500);
  }
  cleanUp(root);
  cleanUp(dataDir);
}
const passed = results.filter((result) => result.ok).length;
writeFileSync(join(artifacts, "kicad-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
