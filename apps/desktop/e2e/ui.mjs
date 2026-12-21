// End-to-end test of the menu bar, the settings, projects in folders of their
// own and saving when leaving an editor, in the real application.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, selectLanguage, statusIs, useIsolatedData, wait } from "./lib.mjs";

const results = [];
const problems = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-ui-"));
const dataDir = useIsolatedData();
mkdirSync(artifacts, { recursive: true });
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
const projectPath = join(root, "Ordnertest", "Ordnertest.tronic");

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
  app = await launch(9360, problems);
  const { page } = app;
  await selectLanguage(page, "de-DE");
  const menu = async (title, entry) => {
    await page.getByRole("menubar").getByRole("menuitem", { name: title, exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: entry, exact: true }).click();
  };
  const openModule = (name) => page.locator("nav.rail").getByRole("button", { name, exact: true }).click();
  const settled = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => setTimeout(done, 60))));
  const dragOnCanvas = async (from, to) => {
    const box = await page.locator(".editor-canvas").boundingBox();
    await page.mouse.move(box.x + box.width * from[0], box.y + box.height * from[1]);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width * to[0], box.y + box.height * to[1], { steps: 6 });
    await page.mouse.up();
    await settled();
  };
  const outline = async () => (await invoke(page, "pcb_view")).board.outline;

  await step("the menu bar has File, Edit, Tools and Help; updates left the module bar", async () => {
    const titles = await page.getByRole("menubar").locator(":scope > .menu > [role=menuitem]").allInnerTexts();
    assert(JSON.stringify(titles) === JSON.stringify(["Datei", "Bearbeiten", "Werkzeuge", "Hilfe"]), titles.join());
    const rail = await page.getByRole("navigation").first().innerText();
    assert(!/Updates/.test(rail), `the module bar still has updates: ${rail}`);
    await page.getByRole("menubar").getByRole("menuitem", { name: "Bearbeiten" }).click();
    assert(await page.getByRole("menu").getByRole("menuitem", { name: /Rückgängig/ }).isDisabled(), "undo without an editor");
    await page.screenshot({ path: join(artifacts, "ui-01-menu.png") });
    await page.keyboard.press("Escape");
    assert((await page.getByRole("menu").count()) === 0, "Escape closes the menu");
  });

  await step("the settings open from Tools and switch to the light appearance", async () => {
    await menu("Werkzeuge", "Einstellungen …");
    await page.getByRole("heading", { name: "Allgemein" }).waitFor();
    // "As the system" may already be light, so dark is chosen first.
    await page.getByRole("radio", { name: "Dunkel" }).click();
    await page.waitForFunction(() => document.documentElement.dataset.theme === "dark");
    const dark = await page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor);
    await page.getByRole("radio", { name: "Hell" }).click();
    await page.waitForFunction(() => document.documentElement.dataset.theme === "light");
    const light = await page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor);
    assert(dark !== light, `background stayed ${light}`);
    assert((await invoke(page, "settings_get")).theme === "light", "stored");
    await page.screenshot({ path: join(artifacts, "ui-02-settings-light.png") });
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `settings ${language}`);
    }
  });

  await step("the projects folder is chosen in the settings", async () => {
    await page.getByRole("navigation", { name: "Einstellungen" }).getByRole("button", { name: "Projekte", exact: true }).click();
    await answerDialogsWith(page, root);
    await page.getByRole("button", { name: "Auswählen …" }).click();
    await page.getByTestId("projects-directory").filter({ hasText: root }).waitFor();
    assert((await invoke(page, "settings_get")).projectsDirectory === root, "stored");
  });

  await step("a new project gets a folder of its own in the projects folder", async () => {
    await menu("Datei", "Neu");
    const dialog = page.getByRole("dialog");
    await dialog.getByText(root, { exact: true }).waitFor();
    await dialog.getByLabel("Projektname").fill("Ordnertest");
    await dialog.getByTestId("new-project-path").filter({ hasText: projectPath }).waitFor();
    await dialog.getByLabel("Leiterplatte", { exact: true }).selectOption({ label: "Später zeichnen" });
    await dialog.getByRole("button", { name: "Anlegen" }).click();
    await statusIs(page, "Projekt angelegt");
    assert(existsSync(projectPath), `no file at ${projectPath}`);
  });

  await step("the Edit menu undoes in the board editor", async () => {
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    await page.getByRole("button", { name: "Platinenumriss (Rechteck aufziehen)" }).click();
    await dragOnCanvas([0.3, 0.3], [0.6, 0.6]);
    assert((await outline()).length === 4, "rectangle drawn");
    await statusIs(page, "Ungespeicherte Änderungen");
    await menu("Bearbeiten", "Rückgängig");
    await settled();
    assert((await outline()).length === 0, "undone through the menu");
    await menu("Bearbeiten", "Wiederholen");
    await settled();
    assert((await outline()).length === 4, "redone through the menu");
  });

  // The toolbar says in words, by a mark and in colour whether all is saved.
  const saveState = () =>
    page.evaluate(() => ({
      text: document.querySelector("[data-testid=save-state]")?.textContent,
      button: document.querySelector(".tool-button.save-unsaved, .tool-button.save-saved")?.className,
    }));
  await step("the toolbar shows unsaved changes, and icons are coloured", async () => {
    const state = await saveState();
    assert(state.text === "●Nicht gespeichert" && state.button?.includes("save-unsaved"), JSON.stringify(state));
    const colours = await page.evaluate(() => new Set([...document.querySelectorAll(".icon-tool:not(:disabled) .icon")].map((icon) => getComputedStyle(icon).color)).size);
    assert(colours >= 4, `${colours} icon colours`);
    const height = await page.evaluate(() => document.querySelector(".toolbar").getBoundingClientRect().height);
    assert(height < 50, `the toolbar wraps: ${height} px high`);
    await page.screenshot({ path: join(artifacts, "ui-02b-unsaved.png") });
  });

  // Were the bar to wrap when the first change is made, the drawing would jump
  // under the pointer, and the next click would miss its place.
  await step("the toolbar stays one row at every width and in every language", async () => {
    const size = await page.evaluate(() => ({ width: innerWidth, height: innerHeight }));
    const wrong = [];
    for (const width of [960, 1160, 1161, 1240, 1241, 1280, 1360, 1361, 1500, 1501]) {
      await page.setViewportSize({ width, height: size.height });
      for (const language of ["fr-FR", "en-US", "zh-CN", "de-DE"]) {
        await selectLanguage(page, language);
        await settled();
        const bar = await page.evaluate(() => {
          const tab = document.querySelector(".project-tab");
          const badge = document.querySelector("[data-testid=version-badge]");
          const [name, version] = [tab.textContent, badge.textContent];
          tab.textContent = "Ein langer Projektname für die Leiste";
          badge.textContent = "Mise à jour v10.10.10";
          const toolbar = document.querySelector(".toolbar");
          const found = {
            height: toolbar.getBoundingClientRect().height,
            over: Math.max(...[...toolbar.children].map((e) => e.getBoundingClientRect().right)) - innerWidth,
          };
          [tab.textContent, badge.textContent] = [name, version];
          return found;
        });
        if (bar.height > 45 || bar.over > 0) wrong.push(`${width} ${language}: ${JSON.stringify(bar)}`);
      }
    }
    await page.setViewportSize(size);
    await settled();
    assert(wrong.length === 0, wrong.join(" | "));
  });

  await step("leaving the editor saves automatically", async () => {
    const before = readFileSync(projectPath);
    await openModule("Schaltplan");
    await statusIs(page, "Gespeichert");
    assert(!readFileSync(projectPath).equals(before), "the file was not written");
    const state = await saveState();
    assert(state.text === "✓Gespeichert" && state.button?.includes("save-saved"), JSON.stringify(state));
    await page.screenshot({ path: join(artifacts, "ui-02c-saved.png") });
  });

  await step("with 'ask' a question comes, and 'later' keeps the changes unsaved", async () => {
    await menu("Werkzeuge", "Einstellungen …");
    await page.getByRole("navigation", { name: "Einstellungen" }).getByRole("button", { name: "Projekte", exact: true }).click();
    await page.getByRole("radio", { name: "Nachfragen" }).click();
    await page.waitForFunction(() => document.querySelector("input[name=save-on-switch]:checked")?.parentElement?.textContent === "Nachfragen");
    assert((await invoke(page, "settings_get")).saveOnSwitch === "ask", "stored");
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    await page.getByRole("button", { name: "Platinenumriss (Rechteck aufziehen)" }).click();
    await dragOnCanvas([0.2, 0.2], [0.7, 0.5]);
    await statusIs(page, "Ungespeicherte Änderungen");
    const before = readFileSync(projectPath);
    await openModule("3D-Ansicht");
    const dialog = page.getByRole("dialog");
    await dialog.getByText("Vor dem Wechsel speichern?").waitFor();
    await page.screenshot({ path: join(artifacts, "ui-03-ask.png") });
    await dialog.getByRole("button", { name: "Später speichern" }).click();
    await statusIs(page, "Ungespeicherte Änderungen");
    assert(readFileSync(projectPath).equals(before), "saved although asked to wait");
    await page.keyboard.press("Control+s");
    await statusIs(page, "Gespeichert");
  });

  await step("Help shows the shortcuts, About and the licenses", async () => {
    await menu("Hilfe", "Tastenkürzel");
    await page.getByRole("heading", { name: "Tastenkürzel" }).waitFor();
    await page.getByText("Leiterbahn verlegen").waitFor();
    await menu("Hilfe", "Über TronicCAD");
    const dialog = page.getByRole("dialog");
    await dialog.getByText("Apache-Lizenz 2.0").waitFor();
    await page.screenshot({ path: join(artifacts, "ui-04-about.png") });
    await dialog.getByRole("button", { name: "Lizenzen und Open-Source-Komponenten" }).click();
    await page.getByTestId("third-party-programs").waitFor();
  });

  await step("Help shows the limitation of liability, confirmed only once", async () => {
    await menu("Hilfe", "Haftungsbeschränkung");
    const text = page.getByTestId("disclaimer-text");
    await text.getByRole("heading", { name: "Haftungsbeschränkung" }).waitFor();
    await text.getByText(/nur bei Vorsatz und grober Fahrlässigkeit/).waitFor();
    assert((await page.getByTestId("disclaimer").count()) === 0, "not asked again after confirming");
    await page.screenshot({ path: join(artifacts, "ui-05-disclaimer.png") });
  });

  await step("a new project starts with the board size of the dialog", async () => {
    await menu("Datei", "Neu");
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("Projektname").fill("Platinentest");
    const board = dialog.getByLabel("Leiterplatte", { exact: true });
    assert((await board.inputValue()) === "rect", "a rectangle is preselected");
    await dialog.getByLabel("Breite (mm)").fill("50");
    await dialog.getByLabel("Höhe (mm)").fill("30,5");
    await dialog.getByRole("button", { name: "Anlegen" }).click();
    await statusIs(page, "Projekt angelegt");
    const started = await invoke(page, "pcb_view");
    const corners = JSON.stringify(started.board.outline.map((p) => [p.x / 1e6, p.y / 1e6]));
    assert(corners === "[[0,0],[50,0],[50,30.5],[0,30.5]]", corners);
    assert(!started.can_undo, "the outline of a new project is no step to undo");
  });

  await step("the shipped examples are finished projects, placed and routed", async () => {
    const examples = [
      ["Beispiel: NE555-Wechselblinker", "NE555-Wechselblinker", 2],
      ["Beispiel: ATmega328 mit ISP", "ATmega328-Grundschaltung", 2],
      ["Beispiel: Uno-kompatible Platine", "Uno-kompatibel", 4],
    ];
    for (const [title, name, layers] of examples) {
      await page.getByRole("button", { name: "Schließen", exact: true }).click();
      await page.getByRole("button", { name: title }).click();
      const dialog = page.getByRole("dialog");
      assert((await dialog.getByLabel("Projektname").inputValue()) === name, `${name}: name filled in`);
      assert((await dialog.getByLabel("Leiterplatte", { exact: true }).count()) === 0, `${name}: brings its own board`);
      await dialog.getByRole("button", { name: "Anlegen" }).click();
      await statusIs(page, "Projekt angelegt");
      const view = await invoke(page, "pcb_view");
      const board = view.board;
      assert(board.copper_layers === layers, `${name}: ${board.copper_layers} layers`);
      assert(board.tracks.length > 0 && board.zones.length === layers, `${name}: routed with areas`);
      assert(board.airwires.length === 0, `${name}: ${board.airwires.length} open`);
      // Nothing to bring from the schematic: board and schematic agree.
      const synced = await invoke(page, "pcb_sync");
      assert(synced.report.added.length === 0 && synced.report.removed.length === 0, JSON.stringify(synced.report));
    }
    await page.getByRole("button", { name: "Leiterplatte" }).click();
    await page.locator(".editor-canvas").waitFor();
    await settled();
    await page.screenshot({ path: join(artifacts, "ui-uno-example.png") });
  });

  await step("the Pi HAT template brings outline, holes and a locked header", async () => {
    await page.getByRole("button", { name: "Schließen", exact: true }).click();
    await page.getByRole("button", { name: /Vorlage: Raspberry-Pi-HAT/ }).click();
    const dialog = page.getByRole("dialog");
    assert((await dialog.getByLabel("Projektname").inputValue()) === "Pi-HAT", "name filled in");
    assert((await dialog.getByLabel("Leiterplatte", { exact: true }).count()) === 0, "the template brings its own board");
    await dialog.getByRole("button", { name: "Anlegen" }).click();
    await statusIs(page, "Projekt angelegt");
    const board = (await invoke(page, "pcb_view")).board;
    const refs = board.footprints.map((f) => f.reference).sort();
    assert(JSON.stringify(refs) === '["H1","H2","H3","H4","J1"]', JSON.stringify(refs));
    assert(board.footprints.every((f) => f.locked), "all locked");
    const xs = board.outline.map((p) => p.x / 1e6);
    const ys = board.outline.map((p) => p.y / 1e6);
    assert(Math.max(...xs) === 65 && Math.max(...ys) === 56.5, `${Math.max(...xs)} x ${Math.max(...ys)}`);
    // Nothing to bring from the schematic: the board already matches it.
    const synced = await invoke(page, "pcb_sync");
    assert(synced.report.added.length === 0 && synced.report.removed.length === 0, JSON.stringify(synced.report));
    // The locked header does not move; unlocked it does.
    const j1 = board.footprints.find((f) => f.reference === "J1");
    const refused = await page.evaluate(
      (id) =>
        window.__TAURI_INTERNALS__
          .invoke("pcb_apply", { command: { type: "move", ids: [id], delta: { x: 1_000_000, y: 0 } } })
          .then(() => null, (error) => error),
      j1.id,
    );
    assert(refused?.code === "pcb.locked" && refused.params.reference === "J1", JSON.stringify(refused));
    await page.getByRole("button", { name: "Leiterplatte" }).click();
    await page.locator(".editor-canvas").waitFor();
    await settled();
    await page.screenshot({ path: join(artifacts, "ui-hat-template.png") });
    await invoke(page, "pcb_apply", { command: { type: "set_locked", ids: [j1.id], locked: false } });
    await invoke(page, "pcb_apply", { command: { type: "move", ids: [j1.id], delta: { x: 1_000_000, y: 0 } } });
    const moved = (await invoke(page, "pcb_view")).board.footprints.find((f) => f.reference === "J1");
    assert(moved.at.x === j1.at.x + 1_000_000 && !moved.locked, JSON.stringify(moved.at));
  });

  await step("the dark appearance comes back", async () => {
    await menu("Werkzeuge", "Einstellungen …");
    await page.getByRole("radio", { name: "Dunkel" }).click();
    await page.waitForFunction(() => document.documentElement.dataset.theme === "dark");
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    await settled();
    await page.screenshot({ path: join(artifacts, "ui-06-dark.png") });
  });

  await step("the application reported no errors", () => {
    assert(problems.length === 0, problems.join("; "));
  });
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
  await app?.page.screenshot({ path: join(artifacts, "ui-failure.png") }).catch(() => undefined);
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
writeFileSync(join(artifacts, "ui-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
