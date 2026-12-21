// End-to-end test of the symbol editor, the footprint editor, the footprint
// assignment and the libraries: a footprint with 3D model and a symbol drawn
// with the pin table are saved into the own library folder, replaced after
// asking, used in a project, assigned in three columns and removed; a new
// library is made from the symbol editor and shows in the settings.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, projectFolder, selectLanguage, statusIs, useIsolatedData, wait } from "./lib.mjs";

const results = [];
const problems = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-designer-"));
const dataDir = useIsolatedData();
mkdirSync(artifacts, { recursive: true });
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
const projectPath = join(root, "Eigen", "Eigen.tronic");
// With an isolated data folder, the own library lies inside it.
const ownLibrary = join(dataDir, "Bibliotheken", "Eigene");
const teamLibrary = join(root, "Team-Bibliothek");
const model = join(root, "sensor.stl");
writeFileSync(model, "solid t\nvertex -1 -1 0\nvertex 1 -1 0\nvertex 0 1 2\nendsolid t\n");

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
  app = await launch(9380, problems);
  const { page } = app;
  await selectLanguage(page, "de-DE");
  const menu = async (title, entry) => {
    await page.getByRole("menubar").getByRole("menuitem", { name: title, exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: entry, exact: true }).click();
  };
  const openModule = (name) => page.locator("nav.rail").getByRole("button", { name, exact: true }).click();

  const props = () => page.getByRole("complementary", { name: "Eigenschaften" });
  const notice = () => page.getByRole("status");

  await step("the footprint editor opens from the Tools menu and draws on the canvas", async () => {
    await menu("Werkzeuge", "Footprinteditor");
    await page.getByRole("heading", { name: "Footprinteditor" }).waitFor();
    await props().getByLabel("Name", { exact: true }).fill("Mein Sensor");
    const tools = page.getByRole("toolbar", { name: "Zeichenwerkzeuge" });
    const canvas = page.getByTestId("footprint-canvas").locator("canvas");
    await tools.getByRole("button", { name: "Pad", exact: true }).click();
    let box = await canvas.boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await page.getByRole("group", { name: "Pad" }).waitFor();
    // Three more pads below the first, from the pad table.
    await page.getByText(/^Pad-Tabelle/).click();
    for (let i = 0; i < 3; i++) await page.getByRole("button", { name: "Pad hinzufügen" }).click();
    assert((await page.getByTestId("footprint-pad-table").locator("tbody tr").count()) === 4, "four pads");
    // A rectangle on the silkscreen around them.
    await tools.getByRole("button", { name: "Rechteck", exact: true }).click();
    box = await canvas.boundingBox();
    await page.mouse.click(box.x + box.width / 2 - 120, box.y + 20);
    await page.mouse.click(box.x + box.width / 2 + 120, box.y + box.height - 20);
    await page.getByRole("group", { name: "Zeichnung" }).waitFor();
    // The package group follows from the pads by itself.
    await page.waitForFunction(() => !/: –$/.test(document.querySelector("[data-testid=footprint-group]")?.textContent ?? ""));
    await page.screenshot({ path: join(artifacts, "designer-footprint.png") });
  });

  await step("switching to through-hole asks before it converts the pads", async () => {
    await props().getByRole("radio", { name: "THT" }).click();
    const dialog = page.getByRole("dialog", { name: "Pads umstellen?" });
    await dialog.waitFor();
    await dialog.getByRole("button", { name: "Abbrechen" }).click();
    await dialog.waitFor({ state: "detached" });
    assert(await props().getByRole("radio", { name: "SMD" }).isChecked(), "still SMD");
  });

  await step("pads get rounded corners, sloping sides and any angle", async () => {
    const choose = async (index, look) => {
      await page.getByTestId("footprint-pad-table").locator("tbody tr").nth(index).locator("input").first().click();
      await page.getByTestId("pad-look").selectOption(look);
    };
    const set = async (label, value) => {
      const field = page.getByRole("group", { name: "Pad", exact: true }).getByLabel(label, { exact: true });
      await field.fill(value);
      await field.press("Enter");
    };
    await choose(0, "rounded");
    await set("Eckenradius", "0,3");
    await choose(1, "trapezoid");
    await set("Unten breiter", "0,4");
    await choose(2, "oblong");
    await set("Winkel (°)", "15,5");
    await page.screenshot({ path: join(artifacts, "designer-pad-forms.png") });
  });

  await step("the footprint is saved with its 3D model", async () => {
    await answerDialogsWith(page, model);
    await props().getByRole("button", { name: "Auswählen …" }).click();
    await page.waitForFunction(() => (document.querySelector("[data-testid=footprint-model-path]")?.value ?? "").endsWith("sensor.stl"));
    await props().getByRole("button", { name: "Footprint speichern" }).click();
    await notice().filter({ hasText: "Footprint „Mein Sensor“ ist in „Eigene Bibliothek“ gespeichert." }).waitFor();
    await page.getByTestId("footprint-list").getByText("Mein Sensor", { exact: true }).waitFor();
    assert(existsSync(join(ownLibrary, "footprints", "Mein Sensor.tronicfp")), "footprint file");
    assert(readdirSync(join(ownLibrary, "3dmodels")).length === 1, "the model is copied into the library");
    const stored = JSON.parse(readFileSync(join(ownLibrary, "footprints", "Mein Sensor.tronicfp"), "utf8"));
    const footprint = stored.footprint ?? stored;
    assert(footprint.pads.length === 4 && footprint.pads.every((pad) => pad.drill === null), "four SMD pads");
    const forms = footprint.pads.map((pad) => [pad.shape, pad.corner ?? 0, pad.taper_x ?? 0, pad.angle ?? 0].join());
    assert(forms[0] === "rect,300000,0,0" && forms[1] === "rect,0,400000,0" && forms[2] === "oblong,0,0,15500", JSON.stringify(forms));
    assert((footprint.graphics ?? []).some((g) => g.layer === "silk" && g.shape.type === "rect"), JSON.stringify(footprint.graphics));
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `footprint editor ${language}`);
    }
  });

  await step("the symbol editor opens from the Tools menu", async () => {
    await menu("Werkzeuge", "Symboleditor");
    await page.getByRole("heading", { name: "Symboleditor" }).waitFor();
    await page.getByText("Noch keine eigenen Bauteile.").waitFor();
  });

  await step("the pins come from the pin table and a circle is drawn by hand", async () => {
    await props().getByLabel("Name", { exact: true }).fill("Mein Sensor");
    await page.getByTestId("open-pin-table").click();
    const table = page.getByRole("dialog", { name: "Pin-Tabelle" });
    for (let i = 0; i < 4; i++) await table.getByRole("button", { name: "Pin hinzufügen" }).click();
    const names = ["VCC", "GND", "SDA", "SCL"];
    for (const [index, name] of names.entries()) await table.getByLabel(`Name ${index + 1}`, { exact: true }).fill(name);
    await table.getByLabel("Art 1", { exact: true }).selectOption("power_in");
    await table.getByLabel("Grafikstil 4", { exact: true }).selectOption("clock");
    await table.getByRole("button", { name: "Übernehmen" }).click();
    await table.waitFor({ state: "detached" });
    const editor = page.getByTestId("symbol-editor");
    const canvas = editor.getByLabel("Symbol zeichnen");
    await editor.getByRole("button", { name: "Als Kasten anordnen" }).click();
    await editor.getByRole("toolbar", { name: "Zeichenwerkzeuge" }).getByRole("button", { name: "Kreis", exact: true }).click();
    const box = await canvas.boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.click(box.x + box.width / 2 + 30, box.y + box.height / 2);
    assert((await editor.getByTestId("symbol-problem").count()) === 0, "a valid symbol");
    await props().getByPlaceholder("Kennung, z. B. chip:0805 oder own:Name").fill("own:Mein Sensor");
    await page.getByTestId("footprint-paths").getByText(/Mein Sensor\.tronicfp$/).waitFor();
    await page.screenshot({ path: join(artifacts, "designer-symbol.png") });
  });

  await step("the symbol is saved with its footprint", async () => {
    await props().getByRole("button", { name: "In Bibliothek speichern" }).click();
    await notice().filter({ hasText: "„Mein Sensor“ ist in der Bibliothek „Eigene Bibliothek“ gespeichert." }).waitFor();
    await page.getByTestId("symbol-list").getByText("Mein Sensor", { exact: true }).waitFor();
    for (const file of ["tronic-library.json", "symbols/Mein Sensor.tronicsym", "footprints/Mein Sensor.tronicfp", "datasheets"]) {
      assert(existsSync(join(ownLibrary, file)), `${file} in the own library`);
    }
    const stored = JSON.parse(readFileSync(join(ownLibrary, "symbols/Mein Sensor.tronicsym"), "utf8"));
    const symbolOf = stored.symbol ?? stored;
    assert((symbolOf.graphics ?? []).some((g) => g.type === "circle"), "the drawn circle is stored");
    assert(symbolOf.pins.length === 4 && symbolOf.pins.some((pin) => pin.name === "SCL" && pin.style === "clock"), JSON.stringify(symbolOf.pins));
    assert(!existsSync(join(dataDir, "library", "own-library.troniclib")), "no old library file");
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `symbol editor ${language}`);
    }
  });

  await step("saving the same name again asks before it replaces the symbol", async () => {
    await props().getByRole("button", { name: "In Bibliothek speichern" }).click();
    const dialog = page.getByRole("dialog", { name: "Bauteil ersetzen?" });
    await dialog.waitFor();
    await dialog.getByRole("button", { name: "Abbrechen" }).click();
    await dialog.waitFor({ state: "detached" });
    await props().getByRole("button", { name: "In Bibliothek speichern" }).click();
    await dialog.getByRole("button", { name: "Ersetzen" }).click();
    await notice().filter({ hasText: "„Mein Sensor“ ist in der Bibliothek „Eigene Bibliothek“ gespeichert." }).waitFor();
    assert((await invoke(page, "own_library_list")).length === 1, "still one part");
  });

  await step("the part editor exports a library file and imports it, replacing nothing", async () => {
    const file = join(root, "Austausch.troniclib");
    await answerDialogsWith(page, file);
    await page.getByRole("button", { name: "Exportieren …", exact: true }).click();
    await notice().filter({ hasText: `Exportierte Bauteile: 1, Datei „${file}“.` }).waitFor();
    const exported = JSON.parse(readFileSync(file, "utf8"));
    assert(exported.format === "troniclibrary", "a TronicCAD library file");
    assert(exported.symbols.length === 1 && exported.footprints.length === 1, "the part with its footprint");
    assert(exported.footprints[0].model, "and its 3D model");

    // The same file again: the part is there already and stays as it is.
    await page.getByRole("button", { name: "Importieren …", exact: true }).click();
    await notice().filter({ hasText: "Übernommene Bauteile in „Eigene Bibliothek“: 0. Schon vorhanden, nicht ersetzt: Mein Sensor." }).waitFor();

    // A part under another name comes in with its footprint.
    exported.symbols[0].name = "Sensor aus Datei";
    const renamed = join(root, "Umbenannt.troniclib");
    writeFileSync(renamed, JSON.stringify(exported));
    await answerDialogsWith(page, renamed);
    await page.getByRole("button", { name: "Importieren …", exact: true }).click();
    await notice().filter({ hasText: "Übernommene Bauteile in „Eigene Bibliothek“: 1." }).waitFor();
    await page.getByTestId("symbol-list").getByText("Sensor aus Datei", { exact: true }).waitFor();
    assert(existsSync(join(ownLibrary, "symbols", "Sensor aus Datei.tronicsym")), "the symbol is in the own library");
    assert(existsSync(join(ownLibrary, "footprints", "Sensor aus Datei.tronicfp")), "and its footprint");
    await page.screenshot({ path: join(artifacts, "designer-02a-import.png") });
    // Not needed below, where the own library is counted.
    await invoke(page, "own_library_delete", { id: "own:Sensor aus Datei", library: "own" });
  });

  await step("a new library is made from the symbol editor and chosen at once", async () => {
    await answerDialogsWith(page, teamLibrary);
    await page.getByTestId("designer-library").selectOption({ label: "Neue Bibliothek …" });
    await page.getByText(`Bibliothek angelegt und unter Einstellungen → Bibliotheken eingetragen: ${teamLibrary}`).waitFor();
    assert((await page.getByTestId("designer-library").locator("option:checked").textContent()) === "Team-Bibliothek", "the new one is chosen");
    for (const file of ["tronic-library.json", "symbols", "footprints", "3dmodels", "datasheets"]) {
      assert(existsSync(join(teamLibrary, file)), `${file} in the new library`);
    }
    // The name is taken in the own library already.
    await props().getByRole("button", { name: "In Bibliothek speichern" }).click();
    await page.getByRole("alert").filter({ hasText: "gibt es schon in der Bibliothek" }).waitFor();
    await props().getByLabel("Name", { exact: true }).fill("Team-Sensor");
    await props().getByRole("button", { name: "In Bibliothek speichern" }).click();
    await notice().filter({ hasText: "„Team-Sensor“ ist in der Bibliothek „Team-Bibliothek“ gespeichert." }).waitFor();
    assert(existsSync(join(teamLibrary, "symbols", "Team-Sensor.tronicsym")), "saved in the new library");
    await page.screenshot({ path: join(artifacts, "designer-02-library.png") });
  });

  await step("the settings show the own library on top and the new one as a TronicCAD library", async () => {
    await menu("Werkzeuge", "Einstellungen …");
    await page.getByRole("button", { name: "Bibliotheken", exact: true }).click();
    await page.getByTestId("own-library-path").filter({ hasText: ownLibrary }).waitFor();
    await page.getByTestId("own-library").getByText("Symbole: 1 · Footprints: 1").waitFor();
    const team = page.getByTestId("library-source").filter({ hasText: "Team-Bibliothek" });
    await team.getByText("TronicCAD-Bibliothek").waitFor();
    await team.getByText(/Symbole: 1/).waitFor();
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `libraries ${language}`);
    }
    await page.screenshot({ path: join(artifacts, "designer-03-settings.png") });
    // The team part is not needed below.
    await invoke(page, "own_library_delete", { id: "own:Team-Sensor", library: (await invoke(page, "libraries_writable")).last });
    await page.keyboard.press("Escape");
  });

  await step("a new project uses the part, and it reaches the board with its pads", async () => {
    await answerDialogsWith(page, projectFolder(projectPath));
    await page.getByRole("button", { name: /Neu/ }).first().click();
    await page.getByRole("dialog").getByLabel("Projektname").fill("Eigen");
    await page.getByRole("dialog").getByRole("button", { name: "Auswählen …" }).click();
    await page.getByText(projectFolder(projectPath), { exact: true }).waitFor();
    await page.getByRole("dialog").getByLabel("Leiterplatte", { exact: true }).selectOption({ label: "Später zeichnen" });
    await page.getByRole("dialog").getByRole("button", { name: "Anlegen", exact: true }).click();
    await statusIs(page, "Projekt angelegt");
    await openModule("Schaltplan");
    await page.locator(".editor-canvas").waitFor();
    await page.getByRole("button", { name: "Mein Sensor", exact: true }).click();
    const box = await page.locator(".editor-canvas").boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await page.waitForFunction(async () => {
      const view = await window.__TAURI_INTERNALS__.invoke("schematic_view", { sheet: 1 });
      return view.sheet.components.length === 1;
    });
  });

  await step("the assignment shows three columns, assigns by double-click and takes it back, one step each", async () => {
    await openModule("Footprints zuweisen");
    const parts = page.getByTestId("assign-parts");
    const row = parts.getByRole("row").filter({ hasText: "U1" });
    // Placed from the library, the part uses the footprint of its symbol.
    await row.getByText("own:Mein Sensor").waitFor();
    assert((await invoke(page, "assign_parts"))[0]?.footprint === null, "no own assignment yet");
    await page.getByTestId("assign-libraries").waitFor();
    await row.click();
    await page.getByRole("searchbox", { name: "Suchen …" }).fill("Mein Sensor");
    await page.getByTestId("assign-footprints").getByText("Mein Sensor", { exact: true }).dblclick();
    await page.getByTestId("assign-details").waitFor();
    await page.getByRole("button", { name: "Übernehmen (1)" }).click();
    await notice().filter({ hasText: "1 Zuweisungen" }).waitFor();
    assert((await invoke(page, "assign_parts"))[0]?.footprint === "own:Mein Sensor", "assigned");
    await page.screenshot({ path: join(artifacts, "designer-04-assign.png") });
    await row.click();
    await page.getByRole("button", { name: "Zuweisung entfernen" }).click();
    await page.getByRole("button", { name: "Übernehmen (1)" }).click();
    await notice().filter({ hasText: "1 Zuweisungen" }).waitFor();
    assert((await invoke(page, "assign_parts"))[0]?.footprint === null, "taken back to the symbol's footprint");
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `assign ${language}`);
    }
    await selectLanguage(page, "de-DE");
  });

  await step("the board takes the footprint with its pads and 3D model", async () => {
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    await page.getByRole("button", { name: "Aus Schaltplan aktualisieren" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Schließen" }).click();
    const board = (await invoke(page, "pcb_view")).board;
    const part = board.footprints.find((f) => f.reference === "U1");
    assert(part?.footprint === "Mein Sensor", JSON.stringify(board.footprints));
    assert(board.pads.filter((pad) => pad.reference === "U1").length === 4, "four pads on the board");
    const pads = board.pads.filter((pad) => pad.reference === "U1");
    assert(pads[0].corner === 300_000 && pads[1].taper_x === 400_000 && pads[2].angle === 15_500, JSON.stringify(pads));
    await page.screenshot({ path: join(artifacts, "designer-board-forms.png") });
    const scene = await invoke(page, "view3d_scene");
    assert(JSON.stringify(scene).includes("sensor") || JSON.stringify(scene).includes("Mein Sensor"), "the 3D model is used");
  });

  await step("a footprint in use is kept, and removing the symbol leaves the project's copy", async () => {
    const library = (await invoke(page, "own_library_list"))[0].library;
    const refused = await page.evaluate(
      ([lib]) => window.__TAURI_INTERNALS__.invoke("footprint_editor_delete", { id: "own:Mein Sensor", library: lib }).catch((error) => error),
      [library],
    );
    assert(refused?.code === "designer.footprintInUse", JSON.stringify(refused));
    await menu("Werkzeuge", "Symboleditor");
    await page.getByRole("button", { name: "„Mein Sensor“ löschen" }).click();
    await page.waitForFunction(async () => (await window.__TAURI_INTERNALS__.invoke("own_library_list")).length === 0);
    await page.getByText("Noch keine eigenen Bauteile.").waitFor();
    const board = (await invoke(page, "pcb_view")).board;
    assert(board.footprints.some((f) => f.footprint === "Mein Sensor"), "the project keeps it");
  });

  await step("the application reported no errors", () => {
    assert(problems.length === 0, problems.join("; "));
  });
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
  await app?.page.screenshot({ path: join(artifacts, "designer-failure.png") }).catch(() => undefined);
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
writeFileSync(join(artifacts, "designer-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
