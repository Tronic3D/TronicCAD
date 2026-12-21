// End-to-end test of part packages, datasheet links, changing a footprint on
// the board and the realistic board view, in the real application.
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, projectFolder, selectLanguage, statusIs, useIsolatedData, useTestLibrary, wait } from "./lib.mjs";

const results = [];
const problems = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-parts-"));
const dataDir = useIsolatedData();
mkdirSync(artifacts, { recursive: true });
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
const projectPath = join(root, "Bauformen", "Bauformen.tronic");
const datasheet = join(root, "widerstand.pdf");
writeFileSync(datasheet, "%PDF-1.4\n% test file, never opened by the test\n");
// A small TronicCAD library: a resistor in 0805 and a capacitor, with the
// footprints a resistor can change to and one it cannot (eight pads).
useTestLibrary(
  join(root, "TronicCAD-Bibliothek"),
  [
    { name: "R", prefix: "R", library: "Device", value: "R", description: "Widerstand", footprint: "R_0805_2012Metric", filters: ["R_*"], pins: [["1", "", -4], ["2", "", 4]] },
    { name: "C", prefix: "C", library: "Device", value: "C", description: "Kondensator", footprint: "C_0805_2012Metric", filters: ["C_*"], pins: [["1", "", -4], ["2", "", 4]] },
  ],
  [
    { name: "R_0805_2012Metric", library: "Resistor_SMD", pads: [["1", -0.95], ["2", 0.95]] },
    { name: "R_1206_3216Metric", library: "Resistor_SMD", pads: [["1", -1.5], ["2", 1.5]] },
    { name: "R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal", library: "Resistor_THT", pads: [["1", 0], ["2", 10.16]] },
    { name: "C_0805_2012Metric", library: "Capacitor_SMD", pads: [["1", -0.95], ["2", 0.95]] },
    { name: "SOIC-8_3.9x4.9mm_P1.27mm", library: "Package_SO", pads: [["1", 0], ["2", 1], ["3", 2], ["4", 3], ["5", 4], ["6", 5], ["7", 6], ["8", 7]] },
  ],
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

let app;
let exitCode = 0;
try {
  app = await launch(9370, problems);
  const { page } = app;
  await selectLanguage(page, "de-DE");
  const openModule = (name) => page.locator("nav.rail").getByRole("button", { name, exact: true }).click();
  const settled = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => setTimeout(done, 60))));
  const canvasPoint = async (fx, fy) => {
    const box = await page.locator(".editor-canvas").boundingBox();
    return { x: box.x + box.width * fx, y: box.y + box.height * fy };
  };
  const components = async () => {
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    return view.sheet.components;
  };
  const failure = (command, args) =>
    page.evaluate(
      ([name, values]) =>
        window.__TAURI_INTERNALS__.invoke(name, values).then(
          () => "no error",
          (error) => error?.code ?? String(error),
        ),
      [command, args],
    );

  await step("a project is open", async () => {
    await answerDialogsWith(page, projectFolder(projectPath));
    await page.getByRole("button", { name: /Neues Projekt/ }).click();
    await page.getByLabel("Projektname").fill("Bauformen");
    await page.getByRole("button", { name: "Auswählen …" }).click();
    await page.getByText(projectFolder(projectPath), { exact: true }).waitFor();
    await page.getByRole("dialog").getByLabel("Leiterplatte", { exact: true }).selectOption({ label: "Später zeichnen" });
    await page.getByRole("button", { name: "Anlegen" }).click();
    await statusIs(page, "Projekt angelegt");
    await openModule("Schaltplan");
    await page.locator(".editor-canvas").waitFor();
  });

  let placedPackage = "";
  await step("the library is grouped by reference designator, groups closed", async () => {
    // The library arrives after the editor; wait for it before reading.
    await page.locator(".library-designator .library-group-title").first().waitFor();
    const titles = await page.locator(".library-designator .library-group-title").allInnerTexts();
    const c = titles.indexOf("C – Kondensatoren (1)");
    const r = titles.indexOf("R – Widerstände (1)");
    assert(c >= 0 && r > c, `groups: ${titles.join()}`);
    const resistors = page.getByRole("region", { name: /^R – Widerstände/ });
    assert(!(await resistors.getByRole("button", { name: "R", exact: true }).count()), "closed at first");
    await resistors.getByRole("button", { expanded: false }).click();
    await resistors.getByRole("button", { name: "R", exact: true }).waitFor();
    const listed = await resistors.innerText();
    assert(!/Kondensator|^C$/m.test(listed), `resistors: ${listed}`);
  });

  await step("parts are placed with their own package, no package choice in the schematic", async () => {
    assert((await page.getByLabel("Bauform beim Platzieren").count()) === 0, "the package choice is gone");
    await page.getByRole("region", { name: /^R – Widerstände/ }).getByRole("button", { name: "R", exact: true }).click();
    const at = await canvasPoint(0.4, 0.4);
    await page.mouse.click(at.x, at.y);
    await settled();
    const second = await canvasPoint(0.6, 0.4);
    await page.mouse.click(second.x, second.y);
    await settled();
    const both = await components();
    assert(both.length === 2, JSON.stringify(both));
    // Placed from the library, a part uses the footprint its symbol brings.
    const assigned = await invoke(page, "assign_parts");
    const packages = assigned.map((part) => part.footprint ?? part.symbolFootprint);
    assert(packages.length === 2 && packages[0] === "lib:R_0805_2012Metric" && packages[0] === packages[1], JSON.stringify(assigned));
    placedPackage = packages[0];
    await page.keyboard.press("Escape");
    await page.screenshot({ path: join(artifacts, "parts-01-library.png") });
  });

  await step("a datasheet is linked to the part and checked", async () => {
    const at = await canvasPoint(0.4, 0.4);
    await page.mouse.click(at.x, at.y);
    await settled();
    const field = page.getByLabel("Datenblatt", { exact: true });
    await field.waitFor();
    await field.fill(datasheet);
    await field.press("Enter");
    await settled();
    await page.waitForFunction(async (expected) => {
      const view = await window.__TAURI_INTERNALS__.invoke("schematic_view", { sheet: 1 });
      return view.sheet.components.some((c) => c.datasheet === expected);
    }, datasheet);
    assert(await page.getByRole("button", { name: "Datenblatt öffnen" }).isEnabled(), "open is offered");
    // Opening is checked without starting a program on this computer.
    assert((await failure("datasheet_open", { link: "javascript:alert(1)" })) === "schematic.invalidLink", "script link refused");
    assert((await failure("datasheet_open", { link: join(root, "fehlt.pdf") })) === "schematic.datasheetMissing", "missing file reported");
    const id = (await components())[0].id;
    const refused = await failure("schematic_apply", {
      viewSheet: 1,
      command: { type: "set_datasheet", sheet: 1, id, datasheet: "file:///etc/passwd" },
    });
    assert(refused === "schematic.invalidLink", refused);
    await page.screenshot({ path: join(artifacts, "parts-02-datasheet.png") });
  });

  await step("on the board, the package of a part can be changed in place", async () => {
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    await page.getByRole("button", { name: "Aus Schaltplan aktualisieren" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Schließen" }).click();
    const before = (await invoke(page, "pcb_view")).board.footprints.find((f) => f.reference === "R1");
    assert(before.footprint, "R1 is on the board");
    // R1 alone in a box.
    await page.keyboard.press("Home");
    await settled();
    const box = await page.locator(".editor-canvas").boundingBox();
    const view = await invoke(page, "pcb_view");
    const r2 = view.board.footprints.find((f) => f.reference === "R2");
    await invoke(page, "pcb_apply", { command: { type: "move", ids: [r2.id], delta: { x: 0, y: 40_000_000 } } });
    await page.keyboard.press("Home");
    await settled();
    await page.mouse.move(box.x + 4, box.y + 4);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width - 4, box.y + box.height / 2, { steps: 6 });
    await page.mouse.up();
    await settled();
    const swap = page.getByLabel("Bauform tauschen");
    await swap.waitFor();
    assert((await swap.inputValue()) === placedPackage, `shows ${await swap.inputValue()} instead of ${placedPackage}`);
    const options = await swap.locator("option").allInnerTexts();
    // The resistor's filter allows resistors only: no capacitor, nothing with eight pads.
    assert(options.includes("R_1206_3216Metric") && options.includes("R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal"), options.join());
    assert(!options.some((name) => name.startsWith("SOIC") || name.startsWith("C_")), options.join());
    await swap.selectOption("lib:R_1206_3216Metric");
    await page.waitForFunction(async () => {
      const current = await window.__TAURI_INTERNALS__.invoke("pcb_view");
      return current.board.footprints.find((f) => f.reference === "R1")?.footprint === "R_1206_3216Metric";
    });
    const after = (await invoke(page, "pcb_view")).board.footprints.find((f) => f.reference === "R1");
    assert(after.at.x === before.at.x && after.at.y === before.at.y, "kept its place");
    assert((await components())[0].footprint === "lib:R_1206_3216Metric", "stored in the schematic");
    await page.waitForFunction(() => document.querySelector("select:has(optgroup) option:checked")?.textContent === "R_1206_3216Metric");
  });

  await step("the realistic view shows the parts as they look", async () => {
    await page.getByLabel("Realistische Ansicht").check();
    await settled();
    // R1 shows its 3D model from above if the library has it, else nothing:
    // no body is made up.
    const r1 = (await invoke(page, "pcb_view")).board.footprints.find((f) => f.reference === "R1");
    const in3d = (await invoke(page, "view3d_scene")).parts.find((part) => part.reference === "R1");
    assert(r1.bodies.length > 0 === Boolean(in3d.model_name), `${r1.bodies.length} pieces, model ${in3d.model_name}`);
    await page.screenshot({ path: join(artifacts, "parts-03-realistic.png") });
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `board ${language}`);
    }
  });

  await step("the library panel holds in all four languages", async () => {
    await openModule("Schaltplan");
    await page.locator(".editor-canvas").waitFor();
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `library ${language}`);
    }
  });

  await step("the application reported no errors", () => {
    assert(problems.length === 0, problems.join("; "));
  });
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
  await app?.page.screenshot({ path: join(artifacts, "parts-failure.png") }).catch(() => undefined);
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
writeFileSync(join(artifacts, "parts-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
