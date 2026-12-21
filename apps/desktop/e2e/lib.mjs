// Shared helpers of the end-to-end tests.
import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, openSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

const here = dirname(fileURLToPath(import.meta.url));
export const repo = resolve(here, "../../..");
export const binary = process.env.TRONICCAD_BIN ?? join(repo, "target/debug/troniccad.exe");
export const artifacts = join(repo, "e2e-artifacts");

/** Keeps the test away from the user's settings, recent list and snapshots. */
export function useIsolatedData() {
  const directory = mkdtempSync(join(tmpdir(), "troniccad-data-"));
  process.env.TRONICCAD_DATA_DIR = directory;
  return directory;
}

/**
 * A small TronicCAD library in `folder` that stands in for the one the setup
 * carries, and makes the program use it. Each part is a box with its pins
 * one above the other, given as [number, name, y in grid steps of 1.27 mm].
 * A part in units has `units` instead of `pins`: { name, pins, kind?, alternate? };
 * with `alternate` the second form has its pins two steps further out.
 * A part may name its footprint (`footprint`); `footprints` are written as
 * { name, library, pads: [[number, x in mm]] }, rectangles 1 × 1.3 mm.
 */
export function useTestLibrary(folder, parts, footprints = []) {
  for (const sub of ["symbols", "footprints", "3dmodels", "LIZENZEN"]) mkdirSync(join(folder, sub), { recursive: true });
  const json = (path, value) => writeFileSync(join(folder, path), JSON.stringify(value));
  json("tronic-library.json", { format: "troniclibraryfolder", format_version: 1, name: "TronicCAD-Bibliothek Test", description: "", license: "CC BY-SA 4.0" });
  writeFileSync(join(folder, "LIZENZEN", "HERKUNFT.md"), "KiCad Libraries Team\n");
  const GRID = 1270000;
  const box = [{ type: "rect", a: { x: -GRID, y: -2 * GRID }, b: { x: GRID, y: 2 * GRID } }];
  const pinsAt = (pins, x = 0, out = 0, kind = "passive") =>
    pins.map(([number, name, y]) => ({ number, name, kind, at: { x: x * GRID, y: (y + Math.sign(y) * out) * GRID }, direction: y < 0 ? "down" : "up", length: 2 * GRID }));
  for (const part of parts) {
    const units = (part.units ?? []).map((unit) => ({
      name: unit.name,
      graphics: box,
      pins: pinsAt(unit.pins, 0, 0, unit.kind),
      ...(unit.alternate ? { alternate: { graphics: [{ type: "circle", center: { x: 0, y: 0 }, radius: 2 * GRID, filled: false }], pins: pinsAt(unit.pins, 0, 2, unit.kind) } } : {}),
    }));
    json(`symbols/${part.name}.tronicsym`, {
      format: "tronicsymbol",
      format_version: 1,
      symbol: {
        id: `own:${part.name}`,
        name: part.name,
        category: "custom",
        kind: "part",
        reference_prefix: part.prefix,
        default_value: part.value ?? "",
        description: part.description ?? "",
        graphics: box,
        pins: part.units ? part.units.flatMap((unit, index) => pinsAt(unit.pins, index * 8, 0, unit.kind)) : pinsAt(part.pins),
        ...(part.units ? { units } : {}),
        part: { footprint: part.footprint ? `own:${part.footprint}` : null, model_3d: null, manufacturer: "", part_number: "", datasheet: null, limits: [], keywords: "", footprint_filters: part.filters ?? [] },
        provenance: { source: `KiCad-Bibliothek ${part.library}:${part.name}, Tag 9.0.9, umgewandelt`, author: "KiCad Libraries Team", license: "CC BY-SA 4.0", reviewed: false },
      },
    });
  }
  const MM = 1_000_000;
  for (const footprint of footprints) {
    const xs = footprint.pads.map(([, x]) => x);
    json(`footprints/${footprint.name}.tronicfp`, {
      format: "tronicfootprint",
      format_version: 1,
      footprint: {
        id: `own:${footprint.name}`,
        name: footprint.name,
        pads: footprint.pads.map(([number, x]) => ({ number, at: { x: Math.round(x * MM), y: 0 }, size: { x: MM, y: 1.3 * MM }, shape: "rect", drill: null, plated: true })),
        silk: [],
        courtyard: [{ x: Math.round((Math.min(...xs) - 1) * MM), y: -MM }, { x: Math.round((Math.max(...xs) + 1) * MM), y: MM }],
        provenance: { source: `KiCad-Bibliothek ${footprint.library}:${footprint.name}, Tag 9.0.9, umgewandelt`, author: "KiCad Libraries Team", license: "CC BY-SA 4.0", reviewed: false },
        body: [],
        graphics: [],
      },
    });
  }
  process.env.TRONICCAD_BASE_LIBRARY = folder;
}

/**
 * Removes a test's folder. The web view can hold files for a while after the program
 * ended, on slower computers for longer. What remains is only a temporary folder, and it
 * must not take the place of the test's own result.
 */
export function cleanUp(path) {
  try {
    rmSync(path, { recursive: true, force: true, maxRetries: 20, retryDelay: 500 });
  } catch (error) {
    console.warn(`note: ${path} could not be removed: ${error.code ?? error}`);
  }
}

export function assert(condition, message) {
  if (!condition) throw new Error(message);
}

export const wait = (ms) => new Promise((done) => setTimeout(done, ms));

/** What the program printed, kept so that a failed start can be explained. */
export function outputFile(port) {
  mkdirSync(artifacts, { recursive: true });
  return openSync(join(artifacts, `app-output-${port}.log`), "w");
}

/** Records what is going on while the program hangs, before it is ended. */
export function recordHang(port) {
  const script = [
    "Add-Type -AssemblyName System.Windows.Forms, System.Drawing",
    "$s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds",
    "$p = New-Object System.Drawing.Bitmap $s.Width, $s.Height",
    "[System.Drawing.Graphics]::FromImage($p).CopyFromScreen($s.Location, [System.Drawing.Point]::Empty, $s.Size)",
    `$p.Save('${join(artifacts, "hang-desktop.png")}')`,
    "Get-CimInstance Win32_Process | Where-Object { $_.Name -match 'troniccad|msedgewebview2|WerFault' } | ForEach-Object { $_.Name + ' ' + $_.CommandLine }",
    `Get-NetTCPConnection -LocalPort ${port} -ErrorAction SilentlyContinue | Format-List State, OwningProcess`,
  ].join("; ");
  const found = spawnSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8", timeout: 30000 });
  console.error(`at the hang:\n${found.stdout}\n${found.stderr}`.slice(0, 6000));
  try {
    console.error(`program output:\n${readFileSync(join(artifacts, `app-output-${port}.log`), "utf8").slice(0, 3000)}`);
  } catch {
    // Nothing written.
  }
}

/** Waits for the interface. If it does not come, says what is there instead. */
export async function waitForInterface(page, problems) {
  try {
    await page.waitForSelector(".toolbar");
  } catch (error) {
    mkdirSync(artifacts, { recursive: true });
    await page.screenshot({ path: join(artifacts, "start-failure.png") }).catch(() => undefined);
    const shown = await page.evaluate(() => document.body?.innerText?.slice(0, 500)).catch(() => "unreadable");
    throw new Error(`no interface at ${page.url()}: ${JSON.stringify(shown)}; console: ${problems.join("; ")}; ${error}`);
  }
  await acceptDisclaimer(page);
}

/**
 * Confirms the limitation of liability, which a fresh data folder asks for on
 * start. Versions from before it was there show neither it nor the marker,
 * and are left alone.
 */
export async function acceptDisclaimer(page) {
  const shown = await page
    .waitForSelector("[data-testid=disclaimer], .app[data-settings-loaded]", { timeout: 15000 })
    .catch(() => null);
  if (!shown || (await page.locator("[data-testid=disclaimer]").count()) === 0) return;
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("checkbox").check();
  await dialog.locator("button.primary").click();
  await page.locator("[data-testid=disclaimer]").waitFor({ state: "detached" });
}

export async function launch(port, problems) {
  const child = spawn(binary, [], {
    env: {
      ...process.env,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
      // Its own web view folder: an installed TronicCAD that is open uses the shared
      // one, and a second web view with other arguments may not start on it.
      WEBVIEW2_USER_DATA_FOLDER: process.env.WEBVIEW2_USER_DATA_FOLDER ?? join(process.env.TRONICCAD_DATA_DIR ?? tmpdir(), "webview"),
    },
    stdio: ["ignore", outputFile(port), outputFile(port)],
  });
  let browser;
  // A first start of the web view on a fresh computer can take much longer than here.
  for (let attempt = 0; attempt < 240 && !browser && child.exitCode === null; attempt++) {
    try {
      browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
    } catch {
      await wait(500);
    }
  }
  if (!browser) {
    const code = child.exitCode;
    recordHang(port);
    // Left running, it would keep its folders locked and hold up the rest of the run.
    child.kill();
    throw new Error(`application did not expose its web view, exit code ${code}`);
  }
  let page;
  for (let attempt = 0; attempt < 40 && !page; attempt++) {
    page = browser.contexts().flatMap((context) => context.pages())[0];
    if (!page) await wait(250);
  }
  assert(page, "no page found");
  page.on("console", (message) => {
    if (message.type() === "error") problems.push(message.text());
  });
  page.on("pageerror", (error) => problems.push(String(error)));
  await waitForInterface(page, problems);
  return { child, browser, page };
}

/** Makes native file dialogs answer with `path`, one level below Tauri's locked internals. */
export async function answerDialogsWith(page, path) {
  await page.evaluate((target) => {
    window.__e2eDialogPath = target;
    if (!window.__e2ePatched) {
      window.__e2ePatched = true;
      const realFetch = window.fetch;
      window.fetch = (url, init) =>
        String(url).includes("plugin%3Adialog")
          ? Promise.resolve(
              new Response(JSON.stringify(window.__e2eDialogPath), {
                headers: { "Tauri-Response": "ok", "Content-Type": "application/json" },
              }),
            )
          : realFetch(url, init);
    }
  }, path);
}

export const invoke = (page, command, args) =>
  page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [command, args]);

export async function statusIs(page, text) {
  await page.waitForFunction(
    (expected) => document.querySelector(".statusbar [role=status]")?.textContent === expected,
    text,
    { timeout: 30000 },
  );
}

export async function selectLanguage(page, code) {
  await page.selectOption(".language-picker select", code);
  await page.waitForFunction((c) => document.documentElement.lang === c, code);
}

export async function assertNoOverflow(page, label) {
  const overflow = await page.evaluate(() => {
    const doc = document.documentElement;
    const clipped = [...document.querySelectorAll(".tool-button, .rail-text, .start-card, .modal, h1, h2, label, .part, .side-tab, .erc-run, .erc-item")]
      .filter((el) => el.scrollWidth > el.clientWidth + 1 && el.clientWidth > 0)
      .map((el) => `${el.className || el.tagName}: ${el.textContent?.slice(0, 40)}`);
    return { page: doc.scrollWidth > doc.clientWidth, clipped };
  });
  assert(!overflow.page, `${label}: page overflows horizontally`);
  assert(overflow.clipped.length === 0, `${label}: clipped elements: ${overflow.clipped.join(" | ")}`);
}

/** The folder chosen for a new project: the file lies in a folder named after it. */
export const projectFolder = (projectPath) => dirname(dirname(projectPath));

/** Opens the updates through the menu: Help > Check for updates. */
/** Opens a section of the settings, which need no project. */
export async function openSettings(page, section) {
  await page.getByRole("menubar").getByRole("menuitem", { name: "Werkzeuge", exact: true }).click();
  await page.getByRole("menu").getByRole("menuitem", { name: "Einstellungen …" }).click();
  await page.getByRole("navigation", { name: "Einstellungen" }).getByRole("button", { name: section, exact: true }).click();
  await page.getByRole("heading", { name: section, exact: true }).waitFor();
}

/** The save button of the AI provider form in the settings. */
export const saveProvider = (page) => page.locator(".settings-section").getByRole("button", { name: "Speichern", exact: true }).click();

export async function openUpdates(page) {
  await page.getByRole("menubar").getByRole("menuitem", { name: "Hilfe", exact: true }).click();
  await page.getByRole("menu").getByRole("menuitem", { name: "Nach Updates suchen …" }).click();
  // Updates sit at the end of Settings › General, not in a section of their own.
  await page.getByTestId("update-panel").waitFor();
}

/**
 * Shows the project page and waits until it is there. Leaving an editor with
 * unsaved changes saves first, and a click on another module while that runs
 * only changes where the switch goes; a test that leaves an editor to make it
 * load again must wait here.
 */
/**
 * An opened project with built-in symbols offers the move to the library;
 * answers "Später" and returns whether the hint came. Nothing changes then.
 */
export async function laterMigration(page, timeout = 5000) {
  const hint = page.getByRole("dialog", { name: "Ältere Symbole in diesem Projekt" });
  try {
    await hint.waitFor({ timeout });
  } catch {
    return false;
  }
  await hint.getByRole("button", { name: "Später", exact: true }).click();
  await hint.waitFor({ state: "detached" });
  return true;
}

export async function openProjectPage(page) {
  // "Projekte" is the start page; the open project's data are in the entry below it.
  await page.locator("nav.rail").getByRole("button", { name: "Projektdaten", exact: true }).click();
  await page.getByRole("heading", { name: "Projektdaten", exact: true }).waitFor();
}
