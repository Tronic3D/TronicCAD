// End-to-end test of the drawing frame, the title block editor, the PDF and
// printing of the schematic, in the real application (docs/specs/drawing-frame.md).
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, openSettings, projectFolder, selectLanguage, statusIs, useIsolatedData, wait } from "./lib.mjs";

const PORT = 9397;
const dataDir = useIsolatedData();
const problems = [];
const results = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-frame-"));
mkdirSync(artifacts, { recursive: true });
const projectPath = join(root, "Netzteil", "Netzteil.tronic");
const pdfPath = join(root, "Netzteil.pdf");
const templatePath = join(root, "Firma.tronicframe");
const MM = 1_000_000;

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
const shot = (name) => page.screenshot({ path: join(artifacts, `frame-${name}.png`) });
const menu = async (title, entry) => {
  await page.getByRole("menubar").getByRole("menuitem", { name: title, exact: true }).click();
  await page.getByRole("menu").getByRole("menuitem", { name: entry, exact: true }).click();
};
const settled = () => wait(250);

let exitCode = 0;
try {
  await step("a new project opens its schematic with a part on it", async () => {
    await selectLanguage(page, "de-DE");
    await invoke(page, "profile_set", {
      profile: { company: "Muster GmbH", department: "Entwicklung", firstName: "Erika", lastName: "Muster", street: "", postalCode: "", city: "", country: "", email: "", phone: "" },
    });
    await answerDialogsWith(page, projectFolder(projectPath));
    await page.getByRole("button", { name: /Neues Projekt/ }).click();
    await page.getByLabel("Projektname").fill("Netzteil");
    await page.getByRole("button", { name: "Auswählen …" }).click();
    await page.getByText(projectFolder(projectPath), { exact: true }).waitFor();
    await page.getByRole("dialog").getByLabel("Leiterplatte", { exact: true }).selectOption({ label: "Später zeichnen" });
    await page.getByRole("button", { name: "Anlegen" }).click();
    await statusIs(page, "Projekt angelegt");
    await page.getByRole("button", { name: "Schaltplan öffnen" }).click();
    await page.locator(".editor-canvas").waitFor();
    const symbols = await invoke(page, "library_list");
    const resistor = symbols.find((symbol) => symbol.id === "device:resistor") ?? symbols.find((symbol) => /resistor/i.test(symbol.id));
    await invoke(page, "schematic_apply", {
      viewSheet: 1,
      command: { type: "place_component", sheet: 1, symbol: resistor.id, at: { x: 100 * 1_270_000, y: 80 * 1_270_000 }, rotation: 0, mirror: false },
    });
    const { sheet } = await invoke(page, "schematic_view", { sheet: 1 });
    assert(sheet.components.length === 1, "one part");
  });

  await step("the new project starts in the frame of the settings, filled from the user's details", async () => {
    const frame = await invoke(page, "schematic_frame_settings");
    assert(frame && frame.format.size === "a4" && frame.template.name === "ISO 7200", JSON.stringify(frame?.format));
    assert(frame.values.owner === "Muster GmbH" && frame.values.creator === "Erika Muster" && frame.values.department === "Entwicklung", JSON.stringify(frame.values));
    assert(frame.values.title === "{project}" && /^\d{4}-\d{2}-\d{2}$/.test(frame.values.date), JSON.stringify(frame.values));
    const drawn = await invoke(page, "schematic_frame", { sheet: 1, labels: { created_with: "Erstellt mit" } });
    assert(drawn.drawing.texts.some((t) => t.text === "Netzteil"), "the project's name as title");
    assert(drawn.drawing.texts.some((t) => /^Erstellt mit TronicCAD V\d+\.\d+\.\d+/.test(t.text)), "the note of the program");
    await settled();
    await shot("new-project");
  });

  await step("grid and crosshair of the settings reach the schematic", async () => {
    await openSettings(page, "Schaltplaneditor");
    const section = page.getByTestId("schematic-settings");
    await section.getByLabel("Rastergröße").selectOption({ label: "25 mil" });
    await section.getByLabel("Fensterfüllendes Fadenkreuz").check();
    await section.getByRole("combobox", { name: /^Zeichnungsrahmen/ }).waitFor();
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(150);
      await assertNoOverflow(page, `editor settings ${language}`);
    }
    await shot("settings");
    const stored = await invoke(page, "settings_get");
    assert(stored.schematic.grid === 635_000 && stored.schematic.crosshair === "full", JSON.stringify(stored.schematic));
    await page.getByRole("navigation", { name: "Module" }).getByRole("button", { name: "Schaltplan", exact: true }).click();
    const canvas = page.locator(".editor-canvas");
    await canvas.waitFor();
    const box = await canvas.boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.move(box.x + box.width / 2 + 7, box.y + box.height / 2 + 3);
    await page.getByTestId("schematic-coords").getByText(/^Raster 25 mil · X -?[\d.]+ mil · Y -?[\d.]+ mil$/).waitFor();
    await shot("crosshair");
    // Back to 50 mil for the rest.
    await invoke(page, "settings_set", { key: "schematic_grid", value: "1270000" });
    await invoke(page, "settings_set", { key: "schematic_crosshair", value: "small" });
  });

  await step("the project details show the frame and open its dialog", async () => {
    await menu("Datei", "Projektdetails");
    const details = page.getByTestId("project-frame");
    await details.getByText("Muster GmbH").waitFor();
    await details.getByText("Entwicklung").waitFor();
    await details.getByRole("button", { name: "Zeichnungsrahmen bearbeiten …" }).click();
    await page.getByTestId("frame-dialog").getByLabel("Titel *").waitFor();
    await page.getByTestId("frame-dialog").getByRole("button", { name: "Abbrechen" }).click();
  });

  await step("the frame dialog sets paper, title block and a format of one sheet", async () => {
    await menu("Werkzeuge", "Zeichnungsrahmen …");
    const dialog = page.getByTestId("frame-dialog");
    await dialog.getByLabel("Titel *").waitFor();
    await dialog.getByTestId("frame-preview").waitFor();
    assert(/^\d{4}-\d{2}-\d{2}$/.test(await dialog.getByLabel("Ausgabedatum *").inputValue()), "today as ISO date");
    await dialog.getByLabel("Blattformat", { exact: true }).selectOption("a4");
    await dialog.getByLabel("Titel *").fill("Netzteil 5 V");
    await dialog.getByLabel("Rechtlicher Eigentümer *").fill("Muster GmbH");
    await dialog.getByLabel("Sachnummer *").fill("TC-0001");
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(150);
      await assertNoOverflow(page, `frame dialog ${language}`);
    }
    await shot("dialog");
    await dialog.getByRole("button", { name: "Übernehmen" }).click();
    await dialog.waitFor({ state: "detached" });
    const settings = await invoke(page, "schematic_frame_settings");
    assert(settings.format.size === "a4" && settings.values.title === "Netzteil 5 V", JSON.stringify(settings.values));
    const frame = await invoke(page, "schematic_frame", { sheet: 1, labels: { title: "Titel" } });
    assert(frame.drawing.paper.x === 297 * MM && frame.drawing.paper.y === 210 * MM, "A4 landscape");
    assert(frame.drawing.texts.some((t) => t.text === "Netzteil 5 V"), "title in the block");
    await settled();
    await shot("schematic");
    // One undo step takes the frame away again, and redo brings it back.
    await page.locator(".editor-canvas").click({ position: { x: 5, y: 5 } });
    await page.keyboard.press("Control+z");
    await settled();
    assert((await invoke(page, "schematic_frame_settings")).values.title === "{project}", "undone: the frame of the start");
    await page.keyboard.press("Control+y");
    await settled();
    assert((await invoke(page, "schematic_frame_settings")).values.title === "Netzteil 5 V", "redone");
  });

  await step("the template editor adds a line and a text and saves the template as a file", async () => {
    await menu("Werkzeuge", "Zeichnungsrahmen …");
    const dialog = page.getByTestId("frame-dialog");
    await dialog.getByRole("button", { name: "Vorlage bearbeiten …" }).click();
    const editor = page.getByTestId("template-editor");
    const canvas = editor.getByTestId("template-canvas");
    const box = await canvas.boundingBox();
    await editor.getByRole("button", { name: "Linie", exact: true }).click();
    await page.mouse.move(box.x + 40, box.y + 200);
    await page.mouse.down();
    await page.mouse.move(box.x + 300, box.y + 202, { steps: 6 });
    await page.mouse.up();
    await editor.getByRole("button", { name: "Text", exact: true }).click();
    await canvas.click({ position: { x: 420, y: 205 } });
    await editor.getByTestId("template-text").getByLabel("Platzhalter einsetzen").selectOption("{status}");
    await editor.getByLabel("Name der Vorlage").fill("Firma");
    await answerDialogsWith(page, templatePath);
    await editor.getByRole("button", { name: "Als Datei speichern …" }).click();
    await editor.getByText(/Vorlage gespeichert/).waitFor();
    assert(existsSync(templatePath), "template file");
    assert(JSON.parse(readFileSync(templatePath, "utf8")).format === "tronic-title-block", "template format");
    await shot("editor");
    await editor.getByRole("button", { name: "Vorlage übernehmen" }).click();
    await dialog.getByLabel("Dokumentstatus").fill("Freigegeben");
    await dialog.getByRole("button", { name: "Übernehmen" }).click();
    await dialog.waitFor({ state: "detached" });
    const settings = await invoke(page, "schematic_frame_settings");
    assert(settings.template.name === "Firma", settings.template.name);
    const level = settings.template.lines.filter(([a, b]) => a.y === b.y && b.x - a.x > 30 * MM);
    assert(level.length >= 1, "a level line was drawn");
    const frame = await invoke(page, "schematic_frame", { sheet: 1, labels: {} });
    assert(frame.drawing.texts.some((t) => t.text === "Freigegeben"), "new field filled");
  });

  await step("switching to the board and back does not open the frame dialog again", async () => {
    await page.locator("nav.rail").getByRole("button", { name: "Leiterplatte", exact: true }).click();
    await settled();
    await page.locator("nav.rail").getByRole("button", { name: "Schaltplan", exact: true }).click();
    await page.locator(".editor-canvas").waitFor();
    await wait(800);
    assert((await page.getByTestId("frame-dialog").count()) === 0, "the frame dialog came back");
  });

  await step("the web view's own context menu (with reload) is never offered", async () => {
    const prevented = await page.evaluate(() => {
      const target = document.querySelector(".side-tab") ?? document.body;
      const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
      target.dispatchEvent(event);
      const field = document.createElement("input");
      document.body.append(field);
      const inField = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
      field.dispatchEvent(inField);
      field.remove();
      return { side: event.defaultPrevented, field: inField.defaultPrevented };
    });
    assert(prevented.side, "the side panel offered the browser menu");
    assert(!prevented.field, "text fields keep copy and paste");
    // Reload keys would start the program over as well.
    const reloaded = await page.evaluate(() => {
      const event = new KeyboardEvent("keydown", { key: "F5", bubbles: true, cancelable: true });
      document.body.dispatchEvent(event);
      return event.defaultPrevented;
    });
    assert(reloaded, "F5 reloads the interface");
  });

  await step("the schematic goes out as a PDF with its frame and a bookmark per sheet", async () => {
    await answerDialogsWith(page, pdfPath);
    await menu("Datei", "Schaltplan als PDF exportieren …");
    await page.getByTestId("output-notice").getByText(/PDF gespeichert/).waitFor({ timeout: 20000 });
    const bytes = readFileSync(pdfPath);
    const text = bytes.toString("latin1");
    assert(text.startsWith("%PDF-"), "a PDF");
    assert(text.includes("/MediaBox [0 0 841.8898 595.2756]"), "A4 landscape page");
    assert(text.includes("TRONIC+NotoSans-Regular"), "embedded font");
    assert(text.includes("/Outlines"), "bookmarks");
    assert(bytes.length < 400_000, `small: ${bytes.length}`);
    writeFileSync(join(artifacts, "frame-schematic.pdf"), bytes);
  });

  await step("printing puts one page per sheet into the print dialog", async () => {
    await page.evaluate(() => {
      window.__printed = -1;
      window.print = () => {
        window.__printed = document.querySelectorAll("#troniccad-print .print-page svg").length;
        window.__paper = document.adoptedStyleSheets.some((sheet) => [...sheet.cssRules].some((rule) => rule.cssText.includes("297mm 210mm")));
      };
    });
    await page.locator(".editor-canvas").click({ position: { x: 5, y: 5 } });
    await page.keyboard.press("Control+p");
    await page.waitForFunction(() => window.__printed >= 0, null, { timeout: 15000 });
    assert((await page.evaluate(() => window.__printed)) === 1, "one page");
    assert(await page.evaluate(() => window.__paper), "the page has its paper size while printing");
    const svg = await page.evaluate(() => document.querySelector("#troniccad-print svg")?.outerHTML ?? "");
    assert(svg.includes('viewBox="0 0 297 210"') && svg.includes("Netzteil 5 V"), "the sheet with its frame");
    await page.evaluate(() => window.dispatchEvent(new Event("afterprint")));
    assert((await page.evaluate(() => document.getElementById("troniccad-print"))) === null, "cleared after printing");
  });

  await step("the application reported no errors", async () => {
    assert(problems.length === 0, problems.join(" | "));
  });
} catch {
  await page.screenshot({ path: join(artifacts, "frame-failure.png") }).catch(() => undefined);
  exitCode = 1;
} finally {
  await app.browser.close().catch(() => undefined);
  try {
    execFileSync("taskkill", ["/PID", String(app.child.pid), "/T", "/F"], { stdio: "ignore" });
  } catch {
    // The process has already ended.
  }
  await wait(500);
  cleanUp(root);
  cleanUp(dataDir);
}

const passed = results.filter((result) => result.ok).length;
writeFileSync(join(artifacts, "frame-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
