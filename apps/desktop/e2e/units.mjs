// End-to-end test of symbols in several units: placed one by one from the
// TronicCAD library (U1A, U1B, the supply), one part in the netlist and the
// footprint assignment, the check of missing units, the second form, and a
// symbol drawn in units with the symbol editor.
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, projectFolder, selectLanguage, statusIs, useIsolatedData, useTestLibrary, wait } from "./lib.mjs";

const PORT = 9410;
const dataDir = useIsolatedData();
const GRID = 1_270_000;
const SCALE = 14;
const problems = [];
const results = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-units-"));
mkdirSync(artifacts, { recursive: true });
const projectPath = join(root, "Teile", "Teile.tronic");
useTestLibrary(
  join(root, "TronicCAD-Bibliothek"),
  [
    {
      name: "AMP2",
      prefix: "U",
      library: "Amplifier_Operational",
      value: "AMP2",
      footprint: "PKG5",
      units: [
        { name: "A", pins: [["1", "OUT", -4], ["2", "IN", 4]], alternate: true },
        { name: "B", pins: [["3", "OUT", -4], ["4", "IN", 4]], alternate: true },
        { name: "C", pins: [["5", "VCC", -4], ["6", "GND", 4]], kind: "power_in" },
      ],
    },
    { name: "R", prefix: "R", library: "Device", value: "R", pins: [["1", "", -4], ["2", "", 4]] },
  ],
  [{ name: "PKG5", library: "Package_SO", pads: ["1", "2", "3", "4", "5", "6"].map((number, index) => [number, index * 2]) }],
);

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

const app = await launch(PORT, problems);
const { page } = app;
const shot = (name) => page.screenshot({ path: join(artifacts, `units-${name}.png`) });
const settled = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => setTimeout(done, 30))));
async function click(x, y) {
  const box = await page.locator(".editor-canvas").boundingBox();
  const at = { x: box.x + box.width / 2 + x * SCALE, y: box.y + box.height / 2 + y * SCALE };
  await page.mouse.move(at.x, at.y);
  await page.mouse.click(at.x, at.y);
}
const components = async () => (await invoke(page, "schematic_view", { sheet: 1 })).sheet.components;
const names = async () => (await components()).map((part) => `${part.reference}${part.unit ?? ""}`).sort();
const placed = (count) => page.waitForFunction(async (n) => (await window.__TAURI_INTERNALS__.invoke("schematic_view", { sheet: 1 })).sheet.components.length === n, count);
const choice = () => page.getByTestId("unit-choice").locator("select");
const offered = () => choice().evaluate((select) => select.options[select.selectedIndex].text);
const offers = (text) =>
  page.waitForFunction((wanted) => {
    const select = document.querySelector("[data-testid=unit-choice] select");
    return select?.options[select.selectedIndex]?.text === wanted;
  }, text);
async function pick(name) {
  const search = page.getByLabel("Bauteile suchen");
  await search.fill(name);
  await page.getByRole("button", { name: new RegExp(`^${name}`) }).first().click();
  await search.fill("");
  await search.blur();
}
const menu = async (title, entry) => {
  await page.getByRole("menubar").getByRole("menuitem", { name: title, exact: true }).click();
  await page.getByRole("menu").getByRole("menuitem", { name: entry, exact: true }).click();
};

let exitCode = 0;
try {
  await step("a new project opens its schematic", async () => {
    await selectLanguage(page, "de-DE");
    await invoke(page, "frame_default_set", { frame: null });
    await answerDialogsWith(page, projectFolder(projectPath));
    await page.getByRole("button", { name: /Neues Projekt/ }).click();
    await page.getByLabel("Projektname").fill("Teile");
    await page.getByRole("button", { name: "Auswählen …" }).click();
    await page.getByText(projectFolder(projectPath), { exact: true }).waitFor();
    await page.getByRole("dialog").getByLabel("Leiterplatte", { exact: true }).selectOption({ label: "Später zeichnen" });
    await page.getByRole("button", { name: "Anlegen" }).click();
    await statusIs(page, "Projekt angelegt");
    await page.getByRole("button", { name: "Schaltplan öffnen" }).click();
    await page.locator(".editor-canvas").waitFor();
    await settled();
  });

  await step("the units of a part are placed one after the other", async () => {
    await pick("AMP2");
    await offers("Neues Bauteil, Teil A");
    await click(-20, 0);
    await offers("U1B");
    await shot("placing");
    await click(-10, 0);
    await offers("U1C");
    await click(0, 0);
    // The part is complete; the next click begins another one.
    await offers("Neues Bauteil, Teil A");
    await click(10, 0);
    await offers("U2B");
    await page.keyboard.press("Escape");
    assert((await names()).join() === "U1A,U1B,U1C,U2A", (await names()).join());
  });

  await step("the free units of started parts come first, and another can be chosen", async () => {
    await pick("AMP2");
    await offers("U2B");
    await choice().selectOption({ label: "U2C" });
    assert((await offered()) === "U2C", await offered());
    await page.keyboard.press("Escape");
  });

  await step("netlist and footprint assignment know one part, not four", async () => {
    const { text } = await invoke(page, "schematic_netlist");
    const parts = text.split("[nets]")[0].split("\n").filter((line) => /^U\d/.test(line));
    assert(parts.length === 2 && parts[0].startsWith("U1\t") && parts[1].startsWith("U2\t"), parts.join(" | "));
  });

  await step("the check calls a missing supply an error and other missing units a note", async () => {
    await page.getByRole("button", { name: "ERC ausführen" }).click();
    await page.getByText("Der Teil mit der Versorgung ist nicht gesetzt: U2C.").waitFor();
    const note = page.locator(".erc-note", { hasText: "Noch nicht gesetzt: U2B." });
    await note.waitFor();
    assert((await page.getByText(/Versorgung ist nicht gesetzt.*U1/).count()) === 0, "U1 is complete");
    await shot("check");
  });

  await step("the second form is switched in the properties and undone", async () => {
    await page.getByRole("tab", { name: "Eigenschaften" }).click();
    await click(-20, 0);
    const properties = page.getByTestId("unit-properties");
    await properties.getByLabel("Zweite Form (De Morgan)").click();
    await page.waitForFunction(async () => (await window.__TAURI_INTERNALS__.invoke("schematic_view", { sheet: 1 })).sheet.components.some((part) => part.alternate));
    await settled();
    await shot("second-form");
    await page.keyboard.press("Control+z");
    await page.waitForFunction(async () => !(await window.__TAURI_INTERNALS__.invoke("schematic_view", { sheet: 1 })).sheet.components.some((part) => part.alternate));
  });

  await step("a unit changes places with one of another part", async () => {
    await click(-20, 0);
    const before = (await components()).find((part) => part.reference === "U1" && part.unit === "A").id;
    await page.getByTestId("unit-properties").locator("select").selectOption({ label: "Tauschen mit U2A" });
    await page.waitForFunction(async (id) => (await window.__TAURI_INTERNALS__.invoke("schematic_view", { sheet: 1 })).sheet.components.find((part) => part.id === id).reference === "U2", before);
    assert((await names()).join() === "U1A,U1B,U1C,U2A", "every place is taken once");
    await page.keyboard.press("Control+z");
    await settled();
  });

  await step("a missing unit is placed from the properties of its part", async () => {
    await click(10, 0);
    await page.getByTestId("unit-properties").getByRole("button", { name: "U2C", exact: true }).click();
    await offers("U2C");
    await click(20, 0);
    await placed(5);
    await page.keyboard.press("Escape");
    assert((await names()).includes("U2C"), (await names()).join());
    await page.getByRole("button", { name: "ERC ausführen" }).click();
    await page.locator(".erc-note", { hasText: "Noch nicht gesetzt: U2B." }).waitFor();
    assert((await page.getByText(/Der Teil mit der Versorgung/).count()) === 0, "the supply is there");
  });

  await step("a value set at one unit holds for the whole part", async () => {
    await page.getByRole("tab", { name: "Eigenschaften" }).click();
    await click(-20, 0);
    const value = page.locator(".side-content").getByLabel("Wert", { exact: true });
    await value.fill("TL072");
    await value.press("Enter");
    await page.waitForFunction(async () => (await window.__TAURI_INTERNALS__.invoke("schematic_view", { sheet: 1 })).sheet.components.filter((part) => part.reference === "U1").every((part) => part.value === "TL072"));
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await settled();
      await assertNoOverflow(page, `unit properties ${language}`);
    }
  });

  await step("the project file keeps the units", async () => {
    await page.keyboard.press("Control+s");
    await page.waitForFunction(async () => !(await window.__TAURI_INTERNALS__.invoke("schematic_view", { sheet: 1 })).dirty);
    const file = JSON.parse(readFileSync(projectPath, "utf8"));
    const stored = JSON.stringify(file).match(/"unit":"[ABC]"/g) ?? [];
    assert(stored.length === 5, `five placed units in the file, found ${stored.length}`);
  });

  await step("the symbol editor draws a symbol in units", async () => {
    await menu("Werkzeuge", "Symboleditor");
    await page.getByRole("heading", { name: "Symboleditor" }).waitFor();
    const props = page.getByRole("complementary", { name: "Eigenschaften" });
    await props.getByLabel("Name", { exact: true }).fill("Zwei Gatter");
    const pins = async (count) => {
      await page.getByTestId("open-pin-table").click();
      const table = page.getByRole("dialog", { name: "Pin-Tabelle" });
      for (let i = 0; i < count; i++) await table.getByRole("button", { name: "Pin hinzufügen" }).click();
      await table.getByRole("button", { name: "Übernehmen" }).click();
      await table.waitFor({ state: "detached" });
    };
    await pins(3);
    const bar = page.getByTestId("unit-bar");
    await bar.getByRole("button", { name: "In Teile aufteilen" }).click();
    // Unit B is empty; a copy of A takes its place.
    await bar.getByRole("button", { name: "Teil B entfernen" }).click();
    await bar.getByRole("button", { name: "In Teile aufteilen" }).click();
    await bar.getByRole("tab", { name: "A", exact: true }).click();
    await bar.getByRole("button", { name: "Teil kopieren" }).click();
    await bar.getByRole("tab", { name: "B", exact: true }).click();
    await props.getByRole("button", { name: "In Bibliothek speichern" }).click();
    await page.getByText("Teil B: Das Symbol braucht mindestens einen Pin.").waitFor();
    await bar.getByRole("button", { name: "Teil B entfernen" }).click();
    await bar.getByRole("tab", { name: "C", exact: true }).click();
    await bar.getByLabel("Name", { exact: true }).fill("B");
    await bar.getByRole("button", { name: "Zweite Form anlegen" }).click();
    await shot("symbol-editor");
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await settled();
      await assertNoOverflow(page, `symbol editor units ${language}`);
    }
    await props.getByRole("button", { name: "In Bibliothek speichern" }).click();
    await page.getByRole("status").filter({ hasText: "Zwei Gatter" }).waitFor();
    const { symbol } = JSON.parse(readFileSync(join(dataDir, "Bibliotheken", "Eigene", "symbols", "Zwei Gatter.tronicsym"), "utf8"));
    assert(symbol.units.map((unit) => `${unit.name}${unit.pins.map((pin) => pin.number).join("")}`).join() === "A123,B456", JSON.stringify(symbol.units.map((unit) => unit.name)));
    assert(symbol.units[1].alternate && !symbol.units[0].alternate, "only B has a second form");
    assert(symbol.pins.length === 6 && symbol.pins.every((pin) => pin.at.x % GRID === 0), "the whole symbol has all pins on the grid");
  });

  await step("the own symbol is placed in units, too", async () => {
    await page.locator("nav.rail").getByRole("button", { name: "Schaltplan", exact: true }).click();
    await page.locator(".editor-canvas").waitFor();
    await settled();
    await pick("Zwei Gatter");
    await offers("Neues Bauteil, Teil A");
    await page.keyboard.press("Escape");
  });

  assert(problems.length === 0, `console: ${problems.join("\n")}`);
} catch (error) {
  exitCode = 1;
  await shot("failed").catch(() => undefined);
  console.error(String(error).split("\n").slice(0, 12).join("\n"));
} finally {
  await app.browser.close().catch(() => undefined);
  try {
    execFileSync("taskkill", ["/PID", String(app.child.pid), "/T", "/F"], { stdio: "ignore" });
  } catch {
    // Already ended.
  }
  await wait(500);
  cleanUp(root);
  cleanUp(dataDir);
}
const passed = results.filter((result) => result.ok).length;
writeFileSync(join(artifacts, "units-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
