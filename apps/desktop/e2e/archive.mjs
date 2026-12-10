// End-to-end test of project archives: a project with a linked datasheet is
// archived through the menu, restored into another folder, and the restored
// project links the unpacked datasheet. Damaged archives are refused. The
// reports hold in all four languages.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, selectLanguage, statusIs, useIsolatedData, wait, projectFolder } from "./lib.mjs";

const results = [];
const problems = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-archive-"));
const dataDir = useIsolatedData();
mkdirSync(artifacts, { recursive: true });
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
const projects = join(root, "projekte");
const restoredInto = join(root, "wiederhergestellt");
mkdirSync(projects, { recursive: true });
mkdirSync(restoredInto, { recursive: true });
const projectPath = join(projects, "Netzteil", "Netzteil.tronic");
const datasheet = join(root, "Datenblatt LM317.pdf");
writeFileSync(datasheet, "%PDF-1.4 ein Datenblatt für den Test");
const archivePath = join(root, "Netzteil.zip");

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
  app = await launch(9400, problems);
  const { page } = app;
  await selectLanguage(page, "de-DE");
  const menu = async (title, entry) => {
    await page.getByRole("menubar").getByRole("menuitem", { name: title, exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: entry, exact: true }).click();
  };

  await step("a project with a linked datasheet is archived through the menu", async () => {
    await answerDialogsWith(page, projectFolder(projectPath));
    await page.getByRole("button", { name: /Neues Projekt/ }).click();
    await page.getByLabel("Projektname").fill("Netzteil");
    await page.getByRole("button", { name: "Auswählen …" }).click();
    await page.getByText(projectFolder(projectPath), { exact: true }).waitFor();
    await page.getByRole("dialog").getByLabel("Leiterplatte", { exact: true }).selectOption({ label: "Später zeichnen" });
    await page.getByRole("button", { name: "Anlegen" }).click();
    await statusIs(page, "Projekt angelegt");
    const placed = await invoke(page, "schematic_apply", {
      viewSheet: 1,
      command: { type: "place_component", sheet: 1, symbol: "device:resistor", at: { x: 0, y: 0 } },
    });
    const id = placed.created[0];
    await invoke(page, "schematic_apply", { viewSheet: 1, command: { type: "set_datasheet", sheet: 1, id, datasheet } });
    await invoke(page, "schematic_apply", {
      viewSheet: 1,
      command: { type: "place_component", sheet: 1, symbol: "device:resistor", at: { x: 40 * 1_270_000, y: 0 } },
    }).then((second) =>
      invoke(page, "schematic_apply", {
        viewSheet: 1,
        command: { type: "set_datasheet", sheet: 1, id: second.created[0], datasheet: join(root, "weg.pdf") },
      }),
    );
    await answerDialogsWith(page, archivePath);
    await menu("Datei", "Projekt archivieren …");
    const dialog = page.getByRole("dialog", { name: "Projekt archiviert" });
    await dialog.getByTestId("archive-summary").filter({ hasText: "Das Archiv enthält das Projekt und 1 verknüpfte Dateien." }).waitFor();
    await dialog.getByText("Nicht gefundene Dateien: 1").waitFor();
    await dialog.getByTestId("archive-missing").getByText(/weg\.pdf/).waitFor();
    await page.screenshot({ path: join(artifacts, "archive-01-archived.png") });
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `archive report ${language}`);
    }
    await dialog.getByRole("button", { name: "OK" }).click();
    assert(existsSync(archivePath), "the archive exists");
    // Archiving does not save: the file on disk has no link yet.
    assert(!readFileSync(projectPath, "utf8").includes("Datenblatt LM317"), "archiving saved the project");
  });

  await step("the archive restores into a folder of its own, linking the unpacked datasheet", async () => {
    // Restored projects go to the projects folder, chosen in the settings.
    await menu("Werkzeuge", "Einstellungen …");
    await page.getByRole("navigation", { name: "Einstellungen" }).getByRole("button", { name: "Projekte", exact: true }).click();
    await answerDialogsWith(page, restoredInto);
    await page.getByRole("button", { name: "Auswählen …" }).click();
    await page.getByTestId("projects-directory").filter({ hasText: restoredInto }).waitFor();
    await page.keyboard.press("Escape");
    await answerDialogsWith(page, archivePath);
    await menu("Datei", "Archiv wiederherstellen …");
    const dialog = page.getByRole("dialog", { name: "Archiv wiederhergestellt" });
    await dialog.getByTestId("archive-summary").filter({ hasText: "Das Projekt und 1 verknüpfte Dateien" }).waitFor();
    await page.screenshot({ path: join(artifacts, "archive-02-restored.png") });
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `restore report ${language}`);
    }
    await dialog.getByRole("button", { name: "OK" }).click();
    const restored = join(restoredInto, "Netzteil", "Netzteil.tronic");
    assert(existsSync(restored), "the restored project file");
    await page.locator(".statusbar").getByText(restored).waitFor();
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    const linked = view.sheet.components.map((c) => c.datasheet).find((link) => link && link.includes("Datenblatt"));
    assert(linked && linked.startsWith(join(restoredInto, "Netzteil")), `linked to ${linked}`);
    assert(readFileSync(linked, "utf8") === readFileSync(datasheet, "utf8"), "the datasheet came back unchanged");
  });

  await step("restoring twice into the same place and a damaged archive are refused", async () => {
    await answerDialogsWith(page, archivePath);
    await menu("Datei", "Archiv wiederherstellen …");
    let dialog = page.getByRole("dialog", { name: "Vorgang fehlgeschlagen" });
    await dialog.getByText(/existiert bereits/).waitFor();
    await dialog.getByRole("button").first().click();
    const damaged = join(root, "kaputt.zip");
    const bytes = readFileSync(archivePath);
    bytes[bytes.length - 40] ^= 0xff;
    writeFileSync(damaged, bytes);
    await answerDialogsWith(page, damaged);
    await menu("Datei", "Archiv wiederherstellen …");
    dialog = page.getByRole("dialog", { name: "Vorgang fehlgeschlagen" });
    await dialog.getByText(/kein gültiges TronicCAD-Projektarchiv/).waitFor();
    await page.screenshot({ path: join(artifacts, "archive-03-damaged.png") });
    await dialog.getByRole("button").first().click();
  });

  await step("the application reported no errors", () => {
    assert(problems.length === 0, problems.join("; "));
  });
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
  await app?.page.screenshot({ path: join(artifacts, "archive-failure.png") }).catch(() => undefined);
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
writeFileSync(join(artifacts, "archive-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
