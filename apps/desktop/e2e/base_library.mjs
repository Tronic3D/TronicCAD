// End-to-end test of the base library: a small library folder stands in for the
// one the setup carries. It is indexed at start, shown in the settings with its
// licence, searched, placed with a lib: footprint, and that footprint reaches
// the board with its 3D model. A placed part's symbol and footprint are then
// edited as one's own, and the project moves onto the copies. When these change
// in the library, the project takes them over on request; the check of the own
// library names what is missing. A PDF in its folder is suggested for a part by
// its first page and linked on request.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, projectFolder, selectLanguage, statusIs, useIsolatedData, wait } from "./lib.mjs";

const results = [];
const problems = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-base-"));
const dataDir = useIsolatedData();
mkdirSync(artifacts, { recursive: true });
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
const projectPath = join(root, "Basis", "Basis.tronic");
const library = join(root, "Basisbibliothek");
process.env.TRONICCAD_BASE_LIBRARY = library;

const provenance = (library, name) => ({
  source: `KiCad-Bibliothek ${library}:${name}, Tag 9.0.9, umgewandelt`,
  author: "KiCad Libraries Team",
  license: "CC BY-SA 4.0",
  reviewed: false,
});

function writeLibrary() {
  for (const sub of ["symbols", "footprints", "3dmodels", "datasheets", "LIZENZEN"]) mkdirSync(join(library, sub), { recursive: true });
  const json = (path, value) => writeFileSync(join(library, path), JSON.stringify(value));
  json("tronic-library.json", { format: "troniclibraryfolder", format_version: 1, name: "Basisbibliothek Test", description: "", license: "CC BY-SA 4.0" });
  writeFileSync(join(library, "LIZENZEN", "HERKUNFT.md"), "KiCad Libraries Team\n");
  const pin = (number, y) => ({ number, name: "", kind: "passive", at: { x: 0, y }, direction: y < 0 ? "down" : "up", length: 2540000 });
  json("symbols/R_Basis.tronicsym", {
    format: "tronicsymbol",
    format_version: 1,
    symbol: {
      id: "own:R_Basis",
      name: "R_Basis",
      category: "custom",
      kind: "part",
      reference_prefix: "R",
      default_value: "10k",
      description: "Widerstand aus der Basisbibliothek",
      graphics: [{ type: "rect", a: { x: -1016000, y: -2540000 }, b: { x: 1016000, y: 2540000 } }],
      pins: [pin("1", -5080000), pin("2", 5080000)],
      part: {
        footprint: "own:R_0805_Basis",
        model_3d: null,
        manufacturer: "",
        part_number: "",
        datasheet: null,
        limits: [],
        keywords: "resistor basis",
        footprint_filters: ["R_*"],
      },
      provenance: provenance("Device", "R_Basis"),
    },
  });
  const pad = (number, x) => ({ number, at: { x, y: 0 }, size: { x: 1000000, y: 1300000 }, shape: "rect", drill: null, plated: true });
  json("footprints/R_0805_Basis.tronicfp", {
    format: "tronicfootprint",
    format_version: 1,
    footprint: {
      id: "own:R_0805_Basis",
      name: "R_0805_Basis",
      pads: [pad("1", -950000), pad("2", 950000)],
      silk: [],
      courtyard: [{ x: -1700000, y: -1000000 }, { x: 1700000, y: 1000000 }],
      provenance: provenance("Resistor_SMD", "R_0805_Basis"),
      body: [],
      graphics: [],
    },
    model: { file: "R_0805_Basis.stl", scale: 1.0, z_offset: 0.0, offset: [0.5, 0.0, 0.0] },
  });
  // Pad 2 of the 1206 is composed: a rounded rectangle with a hook of further
  // copper, and a second pad of the same number beside it.
  const hook = [[0, -300000], [1500000, -300000], [1500000, 1400000], [1100000, 1400000], [1100000, 100000], [0, 100000]].map(([x, y]) => ({ x, y }));
  const composed = [pad("1", -1500000), { ...pad("2", 1500000), corner: 250000, extra: [hook] }, { ...pad("2", 1500000), at: { x: 1500000, y: -2000000 } }];
  // Two more with two pads: one the resistor's filter (R_*) allows, one it does not.
  for (const [name, library] of [["R_1206_Basis", "Resistor_SMD"], ["C_0805_Basis", "Capacitor_SMD"]]) {
    json(`footprints/${name}.tronicfp`, {
      format: "tronicfootprint",
      format_version: 1,
      footprint: {
        id: `own:${name}`,
        name,
        pads: name === "R_1206_Basis" ? composed : [pad("1", -1500000), pad("2", 1500000)],
        silk: [],
        courtyard: [{ x: -2300000, y: -1100000 }, { x: 2300000, y: 1100000 }],
        provenance: provenance(library, name),
        body: [],
        graphics: [],
      },
    });
  }
  // A box of 2 × 1.25 × 0.5 mm as twelve triangles.
  const [x, y, z] = [1, 0.625, 0.5];
  const corners = [
    [-x, -y, 0], [x, -y, 0], [x, y, 0], [-x, y, 0],
    [-x, -y, z], [x, -y, z], [x, y, z], [-x, y, z],
  ];
  const faces = [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
  const stl = Buffer.alloc(84 + faces.length * 50);
  stl.writeUInt32LE(faces.length, 80);
  faces.forEach((face, i) => {
    const at = 84 + i * 50 + 12;
    face.forEach((corner, k) => corners[corner].forEach((value, axis) => stl.writeFloatLE(value, at + k * 12 + axis * 4)));
  });
  writeFileSync(join(library, "3dmodels", "R_0805_Basis.stl"), stl);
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
let exitCode = 0;
try {
  writeLibrary();
  app = await launch(9395, problems);
  const { page } = app;
  await selectLanguage(page, "de-DE");
  const menu = async (title, entry) => {
    await page.getByRole("menubar").getByRole("menuitem", { name: title, exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: entry, exact: true }).click();
  };
  const openModule = (name) => page.locator("nav.rail").getByRole("button", { name, exact: true }).click();

  await step("the base library is read at start and shown with its licence", async () => {
    await menu("Werkzeuge", "Einstellungen …");
    await page.getByRole("button", { name: "Bibliotheken", exact: true }).click();
    const base = page.getByTestId("base-library");
    await page.locator('[data-testid="base-library"][data-status="ready"]').waitFor({ timeout: 30000 });
    const text = await base.innerText();
    for (const expected of ["Basisbibliothek Test", "CC BY-SA 4.0", "Nur lesbar"]) assert(text.includes(expected), `${expected} in ${text}`);
    await page.screenshot({ path: join(artifacts, "base-01-settings.png") });
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `base library ${language}`);
    }
    const licences = await invoke(page, "sources_licenses");
    assert(licences[0]?.name === "Basisbibliothek Test" && licences[0].license === "CC BY-SA 4.0", JSON.stringify(licences));
  });

  await step("a part of the base library is found and placed with its footprint", async () => {
    await answerDialogsWith(page, projectFolder(projectPath));
    await page.getByRole("button", { name: "Neu", exact: true }).click();
    await page.getByRole("dialog").getByLabel("Projektname").fill("Basis");
    await page.getByRole("dialog").getByRole("button", { name: "Auswählen …" }).click();
    await page.getByRole("dialog").getByText(projectFolder(projectPath), { exact: true }).waitFor();
    await page.getByRole("dialog").getByLabel("Leiterplatte", { exact: true }).selectOption({ label: "Später zeichnen" });
    await page.getByRole("dialog").getByRole("button", { name: "Anlegen" }).click();
    await statusIs(page, "Projekt angelegt");
    await openModule("Schaltplan");
    await page.locator(".editor-canvas").waitFor();
    // The part list shows the TronicCAD library by designator; the generic
    // built-in parts are gone, supply symbols and sources stay under Simulation.
    const group = page.getByRole("region", { name: /^R – Widerstände \(1\)/ });
    await group.getByRole("button", { expanded: false }).click();
    await group.getByRole("button", { name: "R_Basis", exact: true }).waitFor();
    await group.getByRole("button", { expanded: true }).click();
    assert((await page.getByRole("button", { name: "Widerstand", exact: true }).count()) === 0, "built-in resistor still listed");
    await page.getByRole("region", { name: "Simulation" }).waitFor();
    await page.getByLabel("Bauteile suchen").fill("basis");
    // Its parts are hits of the TronicCAD library, not of a library source.
    const hits = page.getByRole("region", { name: "TronicCAD-Bibliothek" });
    await hits.getByRole("button", { name: /R_Basis/ }).click();
    const box = await page.locator(".editor-canvas").boundingBox();
    await page.mouse.move(box.x + box.width / 2 - 20, box.y + box.height / 2, { steps: 3 });
    await wait(300);
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await page.waitForFunction(async () => {
      const view = await window.__TAURI_INTERNALS__.invoke("schematic_view", { sheet: 1 });
      return view.sheet.components.length === 1;
    });
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    const symbol = view.symbols["lib:R_Basis"];
    assert(symbol?.part.footprint === "lib:R_0805_Basis", JSON.stringify(symbol?.part));
    assert(symbol.provenance.license === "CC BY-SA 4.0", JSON.stringify(symbol.provenance));
    await page.screenshot({ path: join(artifacts, "base-02-placed.png") });
  });

  await step("the footprint reaches the board and brings its 3D model", async () => {
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    await page.getByRole("button", { name: "Aus Schaltplan aktualisieren" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Schließen" }).click();
    const board = (await invoke(page, "pcb_view")).board;
    const part = board.footprints.find((f) => f.reference === "R1");
    assert(part?.footprint === "R_0805_Basis", JSON.stringify(board.footprints));
    assert(board.pads.filter((pad) => pad.reference === "R1").length === 2, "two pads");
    await openModule("3D-Ansicht");
    await page.locator(".view3d-canvas").waitFor();
    let r1 = (await invoke(page, "view3d_scene")).parts.find((p) => p.reference === "R1");
    if (!r1?.model_name) {
      await invoke(page, "view3d_load_kicad_models");
      r1 = (await invoke(page, "view3d_scene")).parts.find((p) => p.reference === "R1");
    }
    assert(r1?.model_name === "R_0805_Basis.stl", JSON.stringify(r1?.model_name));
    const p = r1.meshes.flatMap((m) => m.mesh.positions);
    const xs = p.filter((_, k) => k % 3 === 0);
    // 2 mm wide and moved by its 0.5 mm offset.
    assert(Math.abs(Math.max(...xs) - Math.min(...xs) - 2) < 0.01, `width ${Math.max(...xs) - Math.min(...xs)}`);
    await wait(500);
    await page.screenshot({ path: join(artifacts, "base-03-3d.png") });
  });

  await step("a placed part changes to another footprint of the library its filter allows", async () => {
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    const choices = await invoke(page, "pcb_footprint_alternatives", { reference: "R1" });
    const ids = choices.map((choice) => choice.id);
    assert(JSON.stringify(ids) === JSON.stringify(["lib:R_0805_Basis", "lib:R_1206_Basis"]), JSON.stringify(ids));
    await invoke(page, "pcb_swap_footprint", { reference: "R1", footprint: "lib:R_1206_Basis" });
    const board = (await invoke(page, "pcb_view")).board;
    const part = board.footprints.find((f) => f.reference === "R1");
    assert(part?.footprint === "R_1206_Basis", JSON.stringify(part));
    const pads = board.pads.filter((pad) => pad.reference === "R1");
    assert(pads.filter((pad) => pad.number === "2").length === 2, `pads of one number: ${JSON.stringify(pads)}`);
    assert(pads.some((pad) => pad.extra?.[0]?.length === 6 && pad.corner === 250000), `composed pad: ${JSON.stringify(pads)}`);
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    const component = view.sheet.components.find((c) => c.reference === "R1");
    // The schematic keeps the choice: R1 overrides the footprint its symbol names.
    assert(component?.footprint === "lib:R_1206_Basis", JSON.stringify(component));
  });

  await step("a part's symbol is edited as one's own and the project uses the copy", async () => {
    await openModule("Schaltplan");
    const canvas = page.locator(".editor-canvas");
    await canvas.waitFor();
    await canvas.click({ position: { x: 5, y: 5 } });
    await page.keyboard.press("Home");
    await wait(300);
    const box = await canvas.boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2, { button: "right" });
    await page.getByTestId("edit-own-symbol").click();
    await page.getByTestId("adopt-hint").waitFor();
    // The hint is there at once, the name with the loaded symbol.
    const name = page.getByLabel("Name", { exact: true }).first();
    for (let attempt = 0; attempt < 40 && (await name.inputValue()) === ""; attempt++) await wait(250);
    assert((await name.inputValue()) === "R_Basis (eigen)", "copy name");
    await page.getByRole("button", { name: "In Bibliothek speichern", exact: true }).click();
    await page.getByText("Das Projekt nutzt jetzt die Kopie (R1).").waitFor({ timeout: 15000 });
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    const component = view.sheet.components.find((c) => c.reference === "R1");
    assert(component?.symbol === "own:R_Basis (eigen)", JSON.stringify(component));
    // Its footprint stays the one chosen on the board.
    assert(component.footprint === "lib:R_1206_Basis", JSON.stringify(component));
    await page.screenshot({ path: join(artifacts, "base-04-own-symbol.png") });
  });

  await step("a part's footprint is edited as one's own from the assignment and reaches the board", async () => {
    await openModule("Footprints zuweisen");
    await page.getByTestId("edit-own-footprint").click();
    await page.getByTestId("adopt-hint").waitFor();
    await wait(500);
    await page.screenshot({ path: join(artifacts, "base-05a-footprint-editor.png") });
    await page.getByRole("button", { name: "Footprint speichern", exact: true }).click();
    await page.getByText("Das Projekt nutzt jetzt die Kopie (R1).", { exact: false }).waitFor({ timeout: 15000 });
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    const component = view.sheet.components.find((c) => c.reference === "R1");
    assert(component?.footprint === "own:R_1206_Basis (eigen)", JSON.stringify(component));
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    await page.getByRole("button", { name: "Aus Schaltplan aktualisieren" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Schließen" }).click();
    const board = (await invoke(page, "pcb_view")).board;
    const part = board.footprints.find((f) => f.reference === "R1");
    assert(part?.footprint_id === "own:R_1206_Basis (eigen)", JSON.stringify(part?.footprint_id));
    // The editor kept the further copper and both pads of one number.
    const pads = board.pads.filter((pad) => pad.reference === "R1");
    assert(pads.length === 3 && pads.some((pad) => pad.extra?.[0]?.length === 6), JSON.stringify(pads));
    await page.screenshot({ path: join(artifacts, "base-05-own-footprint.png") });
  });

  await step("parts changed in the library are shown old and new and updated on request", async () => {
    await openModule("Schaltplan");
    await menu("Werkzeuge", "Bibliotheksteile aktualisieren …");
    const dialog = page.getByRole("dialog");
    // Fresh copies match the library: nothing to do.
    await page.getByTestId("library-update-nothing").waitFor({ timeout: 15000 });
    await dialog.getByRole("button", { name: "Schließen" }).click();

    const own = (await invoke(page, "own_library_info")).path;
    const change = (folder, name, edit) => {
      const file = join(own, folder, readdirSync(join(own, folder)).find((entry) => entry.includes(name)));
      const content = JSON.parse(readFileSync(file, "utf8"));
      edit(content);
      writeFileSync(file, JSON.stringify(content));
    };
    change("symbols", "R_Basis", ({ symbol }) => symbol.graphics.push({ type: "circle", center: { x: 0, y: 0 }, radius: 508000, filled: false }));
    change("footprints", "R_1206_Basis", ({ footprint }) => {
      footprint.pads[0].at.x -= 200000;
    });
    const before = await invoke(page, "schematic_view", { sheet: 1 });
    await menu("Werkzeuge", "Bibliotheksteile aktualisieren …");
    const rows = page.getByTestId("library-update-part");
    await rows.first().waitFor({ timeout: 15000 });
    assert((await rows.count()) === 2, `${await rows.count()} changed parts`);
    const boxes = rows.getByRole("checkbox");
    // Changed pads need a look at the tracks, so they are not ticked at first.
    assert((await boxes.nth(0).isChecked()) && !(await boxes.nth(1).isChecked()), "ticks");
    await page.screenshot({ path: join(artifacts, "base-06-update.png") });
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `library update ${language}`);
    }
    const unchanged = await invoke(page, "schematic_view", { sheet: 1 });
    assert(JSON.stringify(unchanged.symbols) === JSON.stringify(before.symbols), "changed before the user agreed");
    await boxes.nth(1).check();
    await dialog.getByRole("button", { name: "Aktualisieren (2)" }).click();
    await dialog.getByText("Neues Symbol: R1.").waitFor({ timeout: 15000 });
    await dialog.getByText("Neuer Footprint: R1.").waitFor();
    await dialog.getByRole("button", { name: "Schließen" }).click();
    const after = await invoke(page, "schematic_view", { sheet: 1 });
    const id = "own:R_Basis (eigen)";
    assert(after.symbols[id].graphics.length === before.symbols[id].graphics.length + 1, "new drawing");
    assert(JSON.stringify(after.sheet.components) === JSON.stringify(before.sheet.components), "the part itself stays");
    assert((await invoke(page, "library_changes")).parts.length === 0, "still different");
    const undone = await invoke(page, "schematic_undo", { sheet: 1 });
    assert(undone.symbols[id].graphics.length === before.symbols[id].graphics.length, "one step to undo");
    await invoke(page, "schematic_redo", { sheet: 1 });
  });

  await step("the check of the own library names the gaps and opens the editor", async () => {
    await menu("Werkzeuge", "Bibliothek prüfen …");
    const gap = page.getByTestId("finding-noModel");
    await gap.waitFor({ timeout: 15000 });
    await page.getByTestId("finding-noLicense").waitFor();
    await page.screenshot({ path: join(artifacts, "base-07-check.png") });
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `library check ${language}`);
    }
    await gap.getByRole("button", { name: "R_1206_Basis (eigen) bearbeiten" }).click();
    const name = page.getByLabel("Name", { exact: true }).first();
    for (let attempt = 0; attempt < 40 && (await name.inputValue()) === ""; attempt++) await wait(250);
    assert((await name.inputValue()) === "R_1206_Basis (eigen)", "the part itself, not a copy");
  });

  await step("a PDF in the own library is suggested by its first page and assigned on request", async () => {
    const own = (await invoke(page, "own_library_info")).path;
    const file = join(own, "symbols", readdirSync(join(own, "symbols")).find((entry) => entry.includes("R_Basis")));
    const stored = () => JSON.parse(readFileSync(file, "utf8")).symbol;
    const content = JSON.parse(readFileSync(file, "utf8"));
    // The test PDF names TST358 on its first page, its file name says nothing.
    content.symbol.part.part_number = "TST358";
    writeFileSync(file, JSON.stringify(content));
    copyFileSync(new URL("../../../crates/tronic-ai/tests/fixtures/test-datasheet.pdf", import.meta.url), join(own, "datasheets", "DS12345678B.pdf"));
    await menu("Werkzeuge", "Datenblätter zuordnen …");
    const row = page.getByTestId("datasheet-part").first();
    await row.waitFor({ timeout: 30000 });
    assert((await row.innerText()).includes("Typ steht auf der ersten Seite"), await row.innerText());
    assert(!(await row.getByRole("checkbox").isChecked()), "ticked by itself");
    assert(!stored().part.datasheet, "stored before the user agreed");
    await page.screenshot({ path: join(artifacts, "base-08-datasheets.png") });
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `datasheets ${language}`);
    }
    await row.getByRole("checkbox").check();
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("button", { name: "Zuordnen (1)" }).click();
    await page.getByTestId("datasheets-done").waitFor({ timeout: 15000 });
    assert(stored().part.datasheet === "datasheets/DS12345678B.pdf", stored().part.datasheet);
    await dialog.getByRole("button", { name: "Schließen" }).click();
  });

  await step("a placed part is offered the PDF and links it with one step to undo", async () => {
    const { sheet } = await invoke(page, "schematic_view", { sheet: 1 });
    const part = sheet.components.find((component) => component.reference === "R1");
    await invoke(page, "schematic_apply", { viewSheet: 1, command: { type: "set_component", sheet: 1, id: part.id, reference: "R1", value: "TST358" } });
    const offers = await invoke(page, "datasheet_suggestions", { names: ["TST358"] });
    assert(offers.length === 1 && offers[0].name === "DS12345678B.pdf", JSON.stringify(offers));
    await openModule("Schaltplan");
    const canvas = page.locator(".editor-canvas");
    await canvas.waitFor();
    await canvas.click({ position: { x: 5, y: 5 } });
    await page.keyboard.press("Home");
    await wait(300);
    const box = await canvas.boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    const offer = page.getByTestId("datasheet-offer");
    await offer.waitFor({ timeout: 15000 });
    await page.screenshot({ path: join(artifacts, "base-09-datasheet-offer.png") });
    await offer.getByRole("button").click();
    await offer.waitFor({ state: "detached", timeout: 15000 });
    const linked = async () => (await invoke(page, "schematic_view", { sheet: 1 })).sheet.components.find((component) => component.reference === "R1").datasheet;
    assert((await linked())?.endsWith("DS12345678B.pdf"), String(await linked()));
    await invoke(page, "schematic_undo", { sheet: 1 });
    assert(!(await linked()), "one step to undo");
  });

  await step("the application reported no errors", () => {
    assert(problems.length === 0, problems.join("; "));
  });
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
  await app?.page.screenshot({ path: join(artifacts, "base-failure.png") }).catch(() => undefined);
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
writeFileSync(join(artifacts, "base-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
