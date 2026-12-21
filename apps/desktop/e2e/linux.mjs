// End-to-end test under Linux: drives the built program through WebDriver
// (tauri-driver with WebKitWebDriver), because WebKitGTK has no DevTools
// protocol as WebView2 has. Talks to WebDriver over HTTP, without a client
// library. Run in a display, for example `xvfb-run node e2e/linux.mjs`.
//
//   TRONICCAD_BIN      the program, default target/debug/troniccad
//   TAURI_DRIVER       the driver, default tauri-driver on the PATH
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { artifacts, assert, cleanUp, repo, useIsolatedData, wait } from "./lib.mjs";

const program = process.env.TRONICCAD_BIN ?? join(repo, "target/debug/troniccad");
const PORT = 4444;
const ELEMENT = "element-6066-11e4-a52e-4f735466cecf";
const results = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-linux-"));
const dataDir = useIsolatedData();
mkdirSync(artifacts, { recursive: true });
const projects = join(root, "projekte");
const restored = join(root, "wiederhergestellt");
mkdirSync(projects, { recursive: true });
mkdirSync(restored, { recursive: true });
const archivePath = join(root, "Linux.zip");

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

async function wd(method, path, body) {
  const response = await fetch(`http://127.0.0.1:${PORT}${path}`, {
    method,
    headers: { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json = await response.json();
  if (!response.ok || json.value?.error) {
    throw new Error(`${method} ${path}: ${JSON.stringify(json.value).slice(0, 400)}`);
  }
  return json.value;
}

let session;
const at = (path) => `/session/${session}${path}`;

/** Runs `body` (an async function body) in the page with `args`. */
async function run(body, ...args) {
  const script = `const done = arguments[arguments.length - 1];
    (async (...args) => { ${body} })(...Array.from(arguments).slice(0, -1))
      .then((value) => done({ value }), (error) => done({ error: String(error) }));`;
  const result = await wd("POST", at("/execute/async"), { script, args });
  if (result?.error) throw new Error(result.error);
  return result?.value;
}

async function waitUntil(body, label, timeout = 30000, ...args) {
  const end = Date.now() + timeout;
  for (;;) {
    const value = await run(body, ...args).catch(() => undefined);
    if (value) return value;
    if (Date.now() > end) throw new Error(`timed out: ${label}`);
    await wait(250);
  }
}

async function find(xpath, timeout = 30000) {
  const end = Date.now() + timeout;
  for (;;) {
    try {
      const found = await wd("POST", at("/element"), { using: "xpath", value: xpath });
      return found[ELEMENT];
    } catch (error) {
      if (Date.now() > end) throw new Error(`not found: ${xpath}\n${error}`);
      await wait(250);
    }
  }
}

async function click(xpath) {
  const id = await find(xpath);
  await wd("POST", at(`/element/${id}/click`), {});
}

async function shot(name) {
  const png = await wd("GET", at("/screenshot"));
  writeFileSync(join(artifacts, `linux-${name}.png`), Buffer.from(png, "base64"));
}

const button = (text) => `//button[normalize-space(.)='${text}']`;
const invoke = (command, args) => run("return window.__TAURI_INTERNALS__.invoke(args[0], args[1]);", command, args);

async function selectLanguage(code) {
  await run(
    `const select = document.querySelector(".language-picker select");
     Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(select, args[0]);
     select.dispatchEvent(new Event("change", { bubbles: true }));
     return true;`,
    code,
  );
  await waitUntil("return document.documentElement.lang === args[0];", `language ${code}`, 10000, code);
}

async function fill(label, text) {
  await run(
    `const label = [...document.querySelectorAll("label")].find((l) => l.textContent.trim().startsWith(args[0]));
     const input = label.control ?? label.querySelector("input, textarea");
     Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, args[1]);
     input.dispatchEvent(new Event("input", { bubbles: true }));
     return true;`,
    label,
    text,
  );
}

/**
 * Answers the file dialogs: folders, files to open and files to save. Tauri's
 * invoke cannot be replaced, so the request one level below it is answered,
 * as e2e/lib.mjs does under Windows.
 */
async function answerDialogs(folder, file) {
  await run(
    `window.__e2eAnswers = { folder: args[0], file: args[1] };
     if (!window.__e2ePatched) {
       window.__e2ePatched = true;
       const realFetch = window.fetch;
       window.fetch = (url, init) => {
         window.__e2eRequests = [...(window.__e2eRequests ?? []), String(url)].slice(-20);
         if (!String(url).includes("plugin%3Adialog")) return realFetch(url, init);
         let directory = false;
         try {
           directory = !!JSON.parse(init?.body ?? "{}")?.options?.directory;
         } catch {}
         const answer = directory ? window.__e2eAnswers.folder : window.__e2eAnswers.file;
         return Promise.resolve(
           new Response(JSON.stringify(answer), {
             headers: { "Tauri-Response": "ok", "Content-Type": "application/json" },
           }),
         );
       };
     }
     return true;`,
    folder,
    file,
  );
}

const status = (text) =>
  waitUntil(`return document.querySelector(".statusbar [role=status]")?.textContent === args[0];`, `status ${text}`, 30000, text);

async function noOverflow(label) {
  const found = await run(`
    const clipped = [...document.querySelectorAll(".tool-button, .rail-text, .start-card, .modal, h1, h2, label, .side-tab")]
      .filter((el) => el.scrollWidth > el.clientWidth + 1 && el.clientWidth > 0)
      .map((el) => (el.className || el.tagName) + ": " + el.textContent.slice(0, 40));
    return { page: document.documentElement.scrollWidth > document.documentElement.clientWidth, clipped };`);
  assert(!found.page, `${label}: page overflows horizontally`);
  assert(found.clipped.length === 0, `${label}: clipped ${found.clipped.join(" | ")}`);
}

async function menu(title, entry) {
  await click(`//*[@role='menubar']//*[@role='menuitem'][normalize-space(.)='${title}']`);
  await click(`//*[@role='menu']//*[@role='menuitem'][starts-with(normalize-space(.), '${entry}')]`);
}

const driver = spawn(process.env.TAURI_DRIVER ?? "tauri-driver", ["--port", String(PORT)], {
  stdio: ["ignore", "inherit", "inherit"],
});
let exitCode = 0;
try {
  assert(existsSync(program), `no program at ${program}`);
  for (let i = 0; i < 40; i += 1) {
    if (await fetch(`http://127.0.0.1:${PORT}/status`).then(() => true, () => false)) break;
    await wait(250);
  }
  const created = await wd("POST", "/session", {
    capabilities: { alwaysMatch: { "tauri:options": { application: program } } },
  });
  session = created.sessionId;

  await step("the program starts and shows its start screen", async () => {
    await waitUntil("return !!window.__TAURI_INTERNALS__ && !!document.querySelector('.language-picker select');", "start screen", 60000);
    // A fresh data folder asks for the limitation of liability first.
    await waitUntil("return !!document.querySelector('.app[data-settings-loaded]');", "settings", 30000);
    if (await run("return !!document.querySelector('[data-testid=disclaimer]');")) {
      await shot("00-disclaimer");
      await click("//div[@role='dialog']//input[@type='checkbox']");
      await click("//div[@role='dialog']//button[contains(@class, 'primary')]");
      await waitUntil("return !document.querySelector('[data-testid=disclaimer]');", "disclaimer closed", 10000);
    }
    await selectLanguage("de-DE");
    await find(`//button[contains(normalize-space(.), 'Neues Projekt')]`);
    await shot("01-start");
  });

  await step("all four languages fit the start screen", async () => {
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(language);
      await wait(150);
      await noOverflow(`start ${language}`);
    }
  });

  await step("a project is created through the dialog", async () => {
    await answerDialogs(projects, archivePath);
    await click(`//button[contains(normalize-space(.), 'Neues Projekt')]`);
    await fill("Projektname", "Linux");
    await click(button("Auswählen …"));
    await click(button("Anlegen"));
    await status("Projekt angelegt").catch(async (error) => {
      // Shows whether the program talks to its backend through fetch here.
      const seen = await run("return window.__e2eRequests ?? [];").catch(() => "unknown");
      throw new Error(`${error.message}; requests seen: ${JSON.stringify(seen)}`);
    });
    assert(existsSync(join(projects, "Linux", "Linux.tronic")), "the project file");
    await invoke("schematic_apply", {
      viewSheet: 1,
      command: { type: "place_component", sheet: 1, symbol: "device:resistor", at: { x: 0, y: 0 } },
    });
  });

  await step("schematic, board and 3D view open", async () => {
    for (const [module, selector, name] of [
      ["Schaltplan", ".editor-canvas", "02-schematic"],
      ["Leiterplatte", ".editor-canvas", "03-board"],
      ["3D-Ansicht", ".view3d-canvas", "04-view3d"],
    ]) {
      await click(`//nav//button[normalize-space(.)='${module}']`);
      await waitUntil("const c = document.querySelector(args[0]); return !!c && c.clientWidth > 0;", module, 30000, selector);
      await wait(400);
      await shot(name);
    }
  });

  await step("the project is archived and restored", async () => {
    await answerDialogs(restored, archivePath);
    await menu("Datei", "Projekt archivieren");
    await find(`//*[@role='dialog']//*[normalize-space(.)='Projekt archiviert']`);
    await click(`//*[@role='dialog']${button("OK")}`);
    assert(existsSync(archivePath), "the archive");
    await menu("Datei", "Archiv wiederherstellen");
    // The open project has unsaved changes; the program asks before it opens
    // the restored one.
    await click(`//*[@role='dialog']${button("Nicht speichern")}`);
    await find(`//*[@role='dialog']//*[normalize-space(.)='Archiv wiederhergestellt']`);
    await shot("05-restored");
    await click(`//*[@role='dialog']${button("OK")}`);
    assert(existsSync(join(restored, "Linux", "Linux.tronic")), "the restored project");
  });

  // Only with TRONICCAD_LIVE_UPDATE_LATEST: the program, started as an older version
  // (TRONICCAD_TEST_APP_VERSION) with the real address and keys
  // (TRONICCAD_TEST_UPDATE_URL, _KEYS), reads the published manifest. Under Linux
  // there is no file to install; the button at the top right names the new version.
  const latest = process.env.TRONICCAD_LIVE_UPDATE_LATEST;
  if (latest) {
    await step(`the published release ${latest} is announced, not installed`, async () => {
      // The automatic search runs 30 seconds after the start, as for every user.
      await waitUntil(
        "const b = document.querySelector('[data-testid=version-badge]'); return b && b.textContent.trim() === args[0];",
        "the button names the new version",
        90000,
        `Update v${latest}`,
      );
      const found = await invoke("update_status");
      assert(found.last_error === null, `the search reported: ${JSON.stringify(found.last_error)}`);
      assert(found.can_install === false, "Linux cannot install by itself");
      assert(found.available === null, `a file was offered: ${JSON.stringify(found.available)}`);
      assert(found.notice?.version === latest, `notice: ${JSON.stringify(found.notice)}`);
      await shot("06-update-notice");
    });
  }
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
  if (session) await shot("failure").catch(() => undefined);
} finally {
  if (session) await wd("DELETE", `/session/${session}`).catch(() => undefined);
  driver.kill();
  await wait(500);
  cleanUp(root);
  cleanUp(dataDir);
}
const passed = results.filter((result) => result.ok).length;
writeFileSync(join(artifacts, "linux-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
