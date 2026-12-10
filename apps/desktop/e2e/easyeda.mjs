// End-to-end test of the EasyEDA import: a board exported from EasyEDA
// Standard, and a schematic with its board, become a new project through the
// menu, with a report of what was changed or left out, in four languages.
// Other EasyEDA documents are refused. Real exports are tried too if a folder
// of them is given.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, repo, selectLanguage, useIsolatedData, wait } from "./lib.mjs";

const results = [];
const problems = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-easyeda-"));
const dataDir = useIsolatedData();
mkdirSync(artifacts, { recursive: true });
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
const fixtures = join(repo, "crates", "tronic-easyeda", "tests", "fixtures");
// Exports of the user stay outside the repository; Git ignores this folder.
const realFolder = process.env.TRONICCAD_EASYEDA_DIR ?? join(repo, "EasyEDA");
const realFiles = existsSync(realFolder) ? readdirSync(realFolder).filter((name) => name.toLowerCase().endsWith(".json")) : [];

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
  app = await launch(9398, problems);
  const { page } = app;
  await selectLanguage(page, "de-DE");
  const menu = async (title, entry) => {
    await page.getByRole("menubar").getByRole("menuitem", { name: title, exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: entry, exact: true }).click();
  };
  const openModule = (name) => page.locator("nav.rail").getByRole("button", { name, exact: true }).click();

  await step("an EasyEDA board becomes a new project with a report", async () => {
    // Into the test folder, never into the real documents folder.
    await menu("Werkzeuge", "Einstellungen …");
    await page.getByRole("navigation", { name: "Einstellungen" }).getByRole("button", { name: "Projekte", exact: true }).click();
    await answerDialogsWith(page, root);
    await page.getByRole("button", { name: "Auswählen …" }).click();
    await page.getByTestId("projects-directory").filter({ hasText: root }).waitFor();
    await page.keyboard.press("Escape");
    await answerDialogsWith(page, join(fixtures, "board.json"));
    await menu("Datei", "EasyEDA-Projekt importieren …");
    const dialog = page.getByRole("dialog", { name: "EasyEDA-Projekt importiert" });
    await dialog.getByTestId("import-summary").filter({ hasText: "Die EasyEDA-Datei wurde nicht verändert." }).waitFor();
    await dialog.getByTestId("import-board").getByText("Leiterplatte: 5 Bauteile", { exact: false }).waitFor();
    const notes = dialog.getByTestId("import-notes");
    await notes.getByText("5 Bauteile ohne Schaltplan übernommen").waitFor();
    await notes.getByText("1 Kupferstücke ohne Netz haben das Netz bekommen, das sie berühren").waitFor();
    await notes.getByText("1 Lötstopp- oder Pastenöffnungen ohne Pad weggelassen").waitFor();
    await dialog.getByText(/„Aus Schaltplan aktualisieren“ würde deshalb alle Bauteile entfernen/).waitFor();
    await page.screenshot({ path: join(artifacts, "easyeda-01-import.png") });
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `import report ${language}`);
    }
    await dialog.getByRole("button", { name: "OK" }).click();
    assert(existsSync(join(root, "board", "board.tronic")), "the project file is in a folder of its own");
  });

  await step("parts, copper and outline are on the board, with their nets", async () => {
    const board = (await invoke(page, "pcb_view")).board;
    const references = board.footprints.map((f) => f.reference).sort();
    assert(JSON.stringify(references) === JSON.stringify(["H1", "J1", "R1", "R2", "R3"]), references.join());
    assert(board.footprints.find((f) => f.reference === "R3").bottom, "R3 is on the bottom");
    assert(board.vias.length === 1 && board.zones.length === 2, JSON.stringify({ vias: board.vias.length, zones: board.zones.length }));
    assert(board.outline.length > 6, "the outline with its rounded corner");
    assert(board.tracks.every((t) => t.net === "A"), "the tracks keep their net");
    await openModule("Leiterplatte");
    await page.locator(".editor-canvas").waitFor();
    // No call to update from the empty schematic, which would remove every part.
    await page.getByRole("status").getByText(/hat keinen Schaltplan/).waitFor();
    await wait(300);
    await page.screenshot({ path: join(artifacts, "easyeda-02-board.png") });
  });

  await step("a schematic and its board become one project, joined", async () => {
    await answerDialogsWith(page, [join(fixtures, "schematic.json"), join(fixtures, "board.json")]);
    await menu("Datei", "EasyEDA-Projekt importieren …");
    const dialog = page.getByRole("dialog", { name: "EasyEDA-Projekt importiert" });
    await dialog.getByTestId("import-summary").filter({ hasText: "Bauteile: 4 · Blätter: 2 · gelesene Dateien: 2." }).waitFor();
    const notes = dialog.getByTestId("import-notes");
    await notes.getByText("Versorgungssymbole als Versorgungsanschluss übernommen: 2").waitFor();
    await notes.getByText(/^1 Bauteile nur auf der Leiterplatte/).waitFor();
    await dialog.getByText(/Schaltplan und Leiterplatte sind verbunden/).waitFor();
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `joined import report ${language}`);
    }
    await page.screenshot({ path: join(artifacts, "easyeda-03-joined.png") });
    await dialog.getByRole("button", { name: "OK" }).click();
    assert(existsSync(join(root, "schematic", "schematic.tronic")), "named after the schematic");
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    assert(view.sheets.length === 2, `sheets ${view.sheets.length}`);
    const r1 = view.sheet.components.find((c) => c.reference === "R1");
    assert(r1 && r1.footprint === "easyeda:0603", "R1 has the footprint of the board");
    // Only the mounting hole is on the board alone, which is no deviation.
    const pcb = await invoke(page, "pcb_view");
    assert(pcb.deviations.length === 0, JSON.stringify(pcb.deviations));
    assert(pcb.board.footprints.some((f) => f.reference === "H1"), "the hole stays");
    await openModule("Schaltplan");
    await page.locator(".editor-canvas").waitFor();
    await wait(300);
    await page.screenshot({ path: join(artifacts, "easyeda-04-schematic.png") });
  });

  await step("other documents and two boards are refused with a message", async () => {
    for (const [files, message] of [
      [[join(fixtures, "footprint.json")], /weder ein Schaltplan noch eine Leiterplatte.*\(Art 4\)/],
      [[join(fixtures, "board.json"), join(fixtures, "board.json")], /höchstens einen Schaltplan und eine Leiterplatte/],
    ]) {
      await answerDialogsWith(page, files);
      await menu("Datei", "EasyEDA-Projekt importieren …");
      const dialog = page.getByRole("dialog", { name: "Vorgang fehlgeschlagen" });
      await dialog.getByText(message).waitFor();
      await dialog.getByRole("button").first().click();
    }
    const board = (await invoke(page, "pcb_view")).board;
    assert(board.footprints.length === 5, "the open project is unchanged");
  });

  if (realFiles.length > 0) {
    // A schematic and a board of one project are imported together, others one by one.
    const sets = realFiles.length === 2 ? [realFiles] : realFiles.map((name) => [name]);
    await step(`real EasyEDA exports are imported (${realFiles.length} files)`, async () => {
      for (const [index, names] of sets.entries()) {
        await answerDialogsWith(page, names.map((name) => join(realFolder, name)));
        await menu("Datei", "EasyEDA-Projekt importieren …");
        const dialog = page.getByRole("dialog", { name: "EasyEDA-Projekt importiert" });
        await dialog.getByTestId("import-summary").waitFor({ timeout: 60000 });
        await page.screenshot({ path: join(artifacts, `easyeda-real-${index + 1}-report.png`) });
        await dialog.getByRole("button", { name: "OK" }).click();
        const pcb = await invoke(page, "pcb_view");
        if (pcb.board.footprints.length > 0) {
          assert(pcb.board.outline.length > 2, names.join());
          // Joined with its schematic, only parts on the board alone may differ.
          if (names.length === 2) {
            const other = pcb.deviations.filter((d) => d.kind !== "extra_footprint");
            assert(other.length === 0, JSON.stringify(other.slice(0, 5)));
          }
          await openModule("Leiterplatte");
          await wait(500);
          // e2e-artifacts is ignored by Git, so pictures of the user's design stay local.
          await page.screenshot({ path: join(artifacts, `easyeda-real-${index + 1}-board.png`) });
        }
        const view = await invoke(page, "schematic_view", { sheet: 1 });
        if (view.sheet.components.length > 0) {
          await openModule("Schaltplan");
          await wait(500);
          await page.screenshot({ path: join(artifacts, `easyeda-real-${index + 1}-schematic.png`) });
        }
      }
    });
  } else {
    console.log("skip  real EasyEDA exports: no folder found");
  }

  await step("the application reported no errors", () => {
    assert(problems.length === 0, problems.join("; "));
  });
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
  await app?.page.screenshot({ path: join(artifacts, "easyeda-failure.png") }).catch(() => undefined);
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
writeFileSync(join(artifacts, "easyeda-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
