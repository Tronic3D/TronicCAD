// End-to-end test of updating an installation with a newer installer: an
// older installer installs for this user, the program runs and keeps data, and
// the newer installer is run over it while the old program is still open. The
// installation must then hold the new version in the same place, be listed
// once, keep the user's data, start, and uninstall cleanly.
//
//   TRONICCAD_PREVIOUS_SETUP   the older installer (required)
//   the newer one is the highest version in target/debug/bundle/nsis
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = resolve(fileURLToPath(new URL(".", import.meta.url)), "../../..");
const root = mkdtempSync(join(tmpdir(), "troniccad-upgrade-"));
const target = join(root, "installiert");
const program = join(target, "troniccad.exe");
process.env.TRONICCAD_BIN = program;
const { artifacts, assert, cleanUp, launch, selectLanguage, useIsolatedData, wait } = await import("./lib.mjs");

mkdirSync(artifacts, { recursive: true });
const UNINSTALL = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
const KEY = `${UNINSTALL}\\TronicCAD`;
const results = [];
const problems = [];
const dataDir = useIsolatedData();
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
process.env.TRONICCAD_KEYRING_SERVICE = `TronicCAD-e2e-upgrade-${process.pid}`;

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

function registry(value) {
  const found = spawnSync("reg", ["query", KEY, "/v", value], { encoding: "utf8" });
  if (found.status !== 0) return null;
  return found.stdout.match(new RegExp(`${value}\\s+REG_\\w+\\s+(.*)`))?.[1]?.trim() ?? null;
}

/** How many entries under the installed programs name TronicCAD. */
function listings() {
  const found = spawnSync("reg", ["query", UNINSTALL, "/s", "/f", "TronicCAD", "/d"], { encoding: "utf8" });
  return (found.stdout.match(/^HKEY_[^\r\n]+$/gm) ?? []).length;
}

const hash = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");
const previous = process.env.TRONICCAD_PREVIOUS_SETUP;
const directory = join(repoRoot, "target/debug/bundle/nsis");
// The newest installer there; its name carries its version.
const versionOf = (name) => name.match(/_(\d+\.\d+\.\d+)_/)?.[1];
const order = (v) => v.split(".").map(Number).reduce((sum, part) => sum * 1000 + part, 0);
const newer = (existsSync(directory) ? readdirSync(directory) : [])
  .filter((name) => name.endsWith("-setup.exe") && versionOf(name))
  .sort((a, b) => order(versionOf(b)) - order(versionOf(a)))[0];
const version = newer && versionOf(newer);

if (!previous || !existsSync(previous) || !newer) {
  console.log("skip  needs TRONICCAD_PREVIOUS_SETUP and a built installer");
  writeFileSync(join(artifacts, "upgrade-results.json"), `${JSON.stringify([{ name: "upgrade", skipped: true }], null, 2)}\n`);
  process.exit(0);
}
if (registry("DisplayName")) {
  // A real installation on this computer must not be touched by a test.
  console.log("TronicCAD is installed on this computer: the upgrade test did not run");
  process.exit(0);
}

function stopInstalled() {
  try {
    execFileSync(
      "powershell",
      ["-NoProfile", "-Command", `Get-Process troniccad -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '${target}*' } | Stop-Process -Force`],
      { stdio: "ignore" },
    );
  } catch {
    // Nothing was running.
  }
}

const reportedVersion = (page) => page.evaluate(() => window.__TAURI_INTERNALS__.invoke("update_status").then((status) => status.version));
let app;
let oldVersion;
let oldProgram;
let exitCode = 0;
try {
  await step("the older installer installs for this user", () => {
    execFileSync(previous, ["/S", `/D=${target}`], { stdio: "ignore" });
    assert(existsSync(program), "the program is installed");
    oldVersion = registry("DisplayVersion");
    oldProgram = hash(program);
    assert(oldVersion && oldVersion !== version, `older version listed: ${oldVersion}, newer is ${version}`);
  });

  await step("the older program runs and keeps the user's data", async () => {
    app = await launch(9420, problems);
    await selectLanguage(app.page, "de-DE");
    assert((await reportedVersion(app.page)) === oldVersion, "it reports the older version");
    assert(existsSync(join(dataDir, "troniccad.db")), "there is user data");
  });

  await step("the newer installer updates the installation while the old program is open", async () => {
    execFileSync(join(directory, newer), ["/S"], { stdio: "ignore", timeout: 180000 });
    await app.browser.close().catch(() => undefined);
    for (let attempt = 0; attempt < 40 && registry("DisplayVersion") !== version; attempt++) await wait(250);
    assert(registry("DisplayVersion") === version, `listed version: ${registry("DisplayVersion")}`);
    assert(existsSync(program), "the program is in the same place");
    // Packaging stamps the program, so it is compared with the old one, and
    // the next step checks that it is the new version.
    assert(hash(program) !== oldProgram, "the program file was replaced");
    assert(listings() === 1, `listed ${listings()} times among the installed programs`);
    assert(existsSync(join(dataDir, "troniccad.db")), "the user's data is still there");
  });

  await step("the updated program starts and reports the new version", async () => {
    stopInstalled();
    await wait(800);
    app = await launch(9421, problems);
    await selectLanguage(app.page, "de-DE");
    const reported = await reportedVersion(app.page);
    assert(reported === version, `it reports ${reported}, expected ${version}`);
    await app.page.screenshot({ path: join(artifacts, "upgrade-updated.png") });
  });

  await step("uninstalling removes everything and keeps the user's data", async () => {
    await app.browser.close().catch(() => undefined);
    stopInstalled();
    await wait(800);
    execFileSync(join(target, "uninstall.exe"), ["/S"], { stdio: "ignore" });
    for (let attempt = 0; attempt < 120 && existsSync(target); attempt++) await wait(250);
    assert(!existsSync(target), `left behind: ${existsSync(target) ? readdirSync(target).join(", ") : ""}`);
    // The entry among the installed programs goes last.
    for (let attempt = 0; attempt < 40 && listings() > 0; attempt++) await wait(250);
    assert(listings() === 0, "it is no longer listed");
    assert(existsSync(join(dataDir, "troniccad.db")), "the user's data is still there");
  });

  await step("the application reported no errors", () => {
    assert(problems.length === 0, problems.join("; "));
  });
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
} finally {
  await app?.browser.close().catch(() => undefined);
  stopInstalled();
  if (existsSync(join(target, "uninstall.exe"))) {
    try {
      execFileSync(join(target, "uninstall.exe"), ["/S"], { stdio: "ignore" });
      await wait(3000);
    } catch {
      // Left for the next run to report.
    }
  }
  cleanUp(root);
  cleanUp(dataDir);
}
const passed = results.filter((result) => result.ok).length;
writeFileSync(join(artifacts, "upgrade-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
