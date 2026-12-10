// Takes the pictures of the in-app handbook from the real program, one set
// per language, into apps/desktop/src/help/images/<language>/<section>.jpg.
//
// Build first:  cd apps/desktop && npx tauri build --debug --bundles nsis
// Then:         node scripts/handbook_images.mjs [de-DE en-US ...]
//
// Windows only, like the end-to-end tests whose helpers it uses. The NE555
// example is created in a temporary folder; two of its resistors are set to
// the through-hole footprints so the 3D picture shows their colour rings.
import { mkdirSync, mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "..");
const desktop = join(repo, "apps/desktop");
const lib = await import(pathToFileURL(join(desktop, "e2e/lib.mjs")).href);
const { answerDialogsWith, cleanUp, invoke, launch, selectLanguage, useIsolatedData, wait } = lib;

const LANGUAGES = process.argv.slice(2).length ? process.argv.slice(2) : ["de-DE", "en-US", "fr-FR", "zh-CN"];
const QUALITY = 72;

const localeOf = (language) => JSON.parse(readFileSync(join(desktop, `src/i18n/locales/${language}.json`), "utf8"));
const lookup = (tree, key) => key.split(".").reduce((node, part) => node?.[part], tree);

async function pictures(language, port) {
  const words = localeOf(language);
  const t = (key) => {
    const text = lookup(words, key);
    if (typeof text !== "string") throw new Error(`${language}: no text for ${key}`);
    return text;
  };
  const out = join(desktop, "src/help/images", language);
  mkdirSync(out, { recursive: true });
  const root = mkdtempSync(join(tmpdir(), "troniccad-handbook-"));
  const dataDir = useIsolatedData();
  process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
  const app = await launch(port, []);
  const shot = async (name) => {
    await wait(900);
    await app.page.screenshot({ path: join(out, `${name}.jpg`), type: "jpeg", quality: QUALITY });
    console.log(`${language}/${name}.jpg`);
  };
  try {
    const { page } = app;
    await selectLanguage(page, language);
    const rail = (key) => page.locator("nav.rail").getByRole("button", { name: t(key), exact: true });
    await shot("start");

    // The NE555 example in a temporary folder.
    await answerDialogsWith(page, root);
    await page.getByText(t("welcome.examples.ne555_blinker.title"), { exact: true }).click();
    await page.getByRole("button", { name: t("newProject.chooseLocation") }).click();
    await page.getByText(root, { exact: true }).waitFor();
    await shot("tutorial-new");
    await page.getByRole("button", { name: t("newProject.create"), exact: true }).click();
    await rail("modules.schematic").waitFor();
    await page.waitForFunction(() => !document.querySelector(".modal"));

    // R1 carbon film, R2 and R3 metal film: the 3D picture shows both kinds.
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    const sheet = view.sheet ?? view.sheets?.[0];
    const footprints = { R1: "axial:r_carbon_0.5w_p12.70", R2: "axial:r_metal_0207_p10.16", R3: "axial:r_metal_0207_p10.16" };
    for (const component of sheet.components) {
      const footprint = footprints[component.reference];
      if (!footprint) continue;
      await invoke(page, "schematic_apply", {
        viewSheet: 1,
        command: { type: "set_footprint", sheet: 1, id: component.id, footprint },
      });
    }

    await rail("modules.schematic").click();
    await page.getByRole("button", { name: t("schematic.fit") }).click();
    await shot("schematic");
    await page.locator("button.erc-run").click();
    await page.locator(".erc-list").waitFor({ state: "attached" });
    await shot("tutorial-erc");

    await rail("modules.pcb").click();
    await page.getByRole("button", { name: t("pcb.sync") }).click();
    // The report of what came over.
    const report = page.locator(".modal");
    await report.waitFor();
    await shot("tutorial-sync");
    await report.getByRole("button").last().click();
    await report.waitFor({ state: "detached" });

    // Onto the board, in the order of the schematic (mm from its corner).
    const places = { U1: [25, 20], R1: [11, 8], R2: [11, 17], C1: [11, 28], C2: [25, 33], R3: [40, 10], D1: [40, 25] };
    const pcb = await invoke(page, "pcb_view", {});
    const outline = pcb.board.outline;
    const left = Math.min(...outline.map((p) => p.x));
    const top = Math.min(...outline.map((p) => p.y));
    for (const part of pcb.board.footprints) {
      const place = places[part.reference];
      if (!place) continue;
      const delta = { x: left + place[0] * 1e6 - part.at.x, y: top + place[1] * 1e6 - part.at.y };
      await invoke(page, "pcb_apply", { command: { type: "move", ids: [part.id], delta } });
    }
    // Shown again from the backend's state.
    await rail("modules.schematic").click();
    await rail("modules.pcb").click();
    await wait(800);
    await shot("pcb");

    await page.getByRole("menubar").getByRole("menuitem", { name: t("menu.tools"), exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: t("menu.readiness"), exact: true }).click();
    await page.locator(".modal").waitFor();
    await shot("tutorial-check");
    await page.keyboard.press("Escape");
    await page.locator(".modal").waitFor({ state: "detached" });

    await rail("modules.view3d").click();
    await page.getByRole("tab", { name: t("view3d.tabs.parts"), exact: true }).click();
    await page.locator(".view3d-parts tbody tr").first().waitFor();
    await page.locator(".view3d-parts tbody tr", { hasText: "R3" }).click();
    await shot("view3d");

    await rail("modules.simulation").click();
    await page.locator(".sim-results").waitFor();
    const start = page.getByRole("button", { name: t("sim.run") });
    if (await start.isEnabled().catch(() => false)) await start.click();
    await shot("simulation");

    await rail("modules.ai").click();
    await shot("ai");

    await page.getByRole("menubar").getByRole("menuitem", { name: t("menu.tools"), exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: t("menu.settings"), exact: true }).click();
    await shot("settings");
  } finally {
    await app.browser.close().catch(() => undefined);
    try {
      (await import("node:child_process")).execFileSync("taskkill", ["/PID", String(app.child.pid), "/T", "/F"], { stdio: "ignore" });
    } catch {
      // Already ended.
    }
    await wait(500);
    cleanUp(root);
    cleanUp(dataDir);
  }
}

let port = 9410;
for (const language of LANGUAGES) await pictures(language, port++);
