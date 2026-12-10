// Checks that a beta installer updates an earlier beta in place, as a tester would do it:
// installs the old package for this user into a test folder, leaves a setting and a saved
// project behind, runs the new installer over it and looks at what is there afterwards.
// Usage: beta_upgrade.mjs <old package directory> <new package directory>
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [oldDirectory, newDirectory] = process.argv.slice(2, 4).map((path) => resolve(path ?? ""));
const root = mkdtempSync(join(tmpdir(), "troniccad-upgrade-"));
const target = join(root, "installiert");
process.env.TRONICCAD_BIN = join(target, "troniccad.exe");
const { acceptDisclaimer, artifacts, cleanUp, invoke, launch, useIsolatedData, wait } = await import("./lib.mjs");

const UNINSTALL_KEY = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\TronicCAD";
if (spawnSync("reg", ["query", UNINSTALL_KEY]).status === 0) {
  console.log("TronicCAD is installed on this computer: the update was not checked");
  process.exit(1);
}
mkdirSync(artifacts, { recursive: true });
const dataDir = useIsolatedData();
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
process.env.TRONICCAD_KEYRING_SERVICE = `TronicCAD-e2e-upgrade-${process.pid}`;
const projects = join(root, "projekte");
mkdirSync(projects, { recursive: true });

function packageOf(directory) {
  const build = JSON.parse(readFileSync(join(directory, "build-windows.json"), "utf8"));
  // Older betas have no update installer of their own; the update is the same file.
  const setup = readdirSync(directory).find((name) => name === (build.update ?? build.file));
  if (!setup) throw new Error(`no installer in ${directory}`);
  return { setup: join(directory, setup), build };
}

let failed = false;
function check(name, condition, detail = "") {
  console.log(`${condition ? "ok   " : "FAIL "} ${name}${condition ? "" : ` ${detail}`}`);
  if (!condition) failed = true;
}
const sha256 = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");
const installLocation = () => {
  const result = spawnSync("reg", ["query", UNINSTALL_KEY, "/v", "InstallLocation"], { encoding: "utf8" });
  return result.status === 0 ? result.stdout : "";
};

const OWN_PART = {
  name: "Aus der alten Beta",
  referencePrefix: "U",
  pins: [{ number: "1", name: "A", kind: "passive", side: "left" }],
  footprint: {
    name: "Aus der alten Beta",
    pads: [{ number: "1", at: { x: 0, y: 0 }, size: { x: 1000000, y: 1000000 }, shape: "rect", drill: null }],
    body: { width: 2000000, length: 2000000, height: 1000000, color: [20, 20, 20] },
  },
};

let app;
async function close() {
  if (!app) return;
  await app.browser.close().catch(() => undefined);
  spawnSync("taskkill", ["/PID", String(app.child.pid), "/T", "/F"], { stdio: "ignore" });
  app = undefined;
  await wait(1500);
}

try {
  const old = packageOf(oldDirectory);
  const next = packageOf(newDirectory);
  check("old checksum matches", sha256(old.setup) === old.build.sha256);
  check("new checksum matches", sha256(next.setup) === next.build.sha256);

  execFileSync(old.setup, ["/S", `/D=${target}`], { stdio: "ignore" });
  check(`${old.build.label} installed`, existsSync(process.env.TRONICCAD_BIN));
  const problems = [];
  app = await launch(9351, problems);
  await acceptDisclaimer(app.page);
  let info = await invoke(app.page, "app_info");
  check(`it is ${old.build.label}`, info.beta === old.build.label, String(info.beta));
  await invoke(app.page, "settings_set", { key: "tool_labels", value: "text" });
  await invoke(app.page, "settings_set", { key: "theme", value: "dark" });
  const created = await invoke(app.page, "project_create", {
    location: projects,
    name: "Vor dem Update",
    description: "angelegt mit der alten Beta",
    ownFolder: true,
    outline: null,
    example: null,
  });
  await invoke(app.page, "project_save", { overwrite: true });
  // A part of the own library, where this beta keeps it.
  const ownBefore = await invoke(app.page, "own_library_save", { part: OWN_PART }).then(
    () => true,
    () => false,
  );
  check("an own part is saved", ownBefore);
  check("a project is saved", existsSync(created.path), created.path);
  const projectBefore = sha256(created.path);
  const programBefore = sha256(process.env.TRONICCAD_BIN);
  await close();

  execFileSync(next.setup, ["/S", `/D=${target}`], { stdio: "ignore" });
  check("the program file was replaced", existsSync(process.env.TRONICCAD_BIN) && sha256(process.env.TRONICCAD_BIN) !== programBefore);
  check("the uninstall entry points to the same folder", installLocation().includes(target), installLocation().trim());
  check("the project file is untouched", sha256(created.path) === projectBefore);

  app = await launch(9352, problems);
  info = await invoke(app.page, "app_info");
  check(`it is now ${next.build.label}`, info.beta === next.build.label, String(info.beta));
  const settings = await invoke(app.page, "settings_get");
  check("settings are kept", settings.toolLabels === "text" && settings.theme === "dark", JSON.stringify(settings));
  check("the disclaimer is not asked again", Boolean(settings.disclaimerAccepted));
  const ownAfter = await invoke(app.page, "own_library_list");
  check("the own part is still there", ownAfter.some((entry) => entry.name === OWN_PART.name), JSON.stringify(ownAfter));
  const own = await invoke(app.page, "own_library_info").catch(() => null);
  if (own) {
    check("the old library file was taken over into the library folder", own.migrated === 1 && own.present && Boolean(own.legacyFile), JSON.stringify(own));
  }
  const opened = await invoke(app.page, "project_open", { path: created.path });
  check("the old project opens", opened.name === "Vor dem Update", opened.name);
  await app.page.getByText(next.build.label).first().waitFor();
  await app.page.screenshot({ path: join(artifacts, "beta-upgraded.png") });
  check("no errors", problems.length === 0, problems.join("; "));
} catch (error) {
  console.error(`FAIL  ${String(error).slice(0, 1200)}`);
  failed = true;
} finally {
  await close();
  if (existsSync(join(target, "uninstall.exe"))) {
    spawnSync(join(target, "uninstall.exe"), ["/S"], { stdio: "ignore" });
    for (let attempt = 0; attempt < 80 && existsSync(target); attempt++) await wait(250);
    check("uninstalled", !existsSync(target));
    // The uninstaller runs on from a copy and removes its entry last.
    const entryLeft = () => spawnSync("reg", ["query", UNINSTALL_KEY]).status === 0;
    for (let attempt = 0; attempt < 80 && entryLeft(); attempt++) await wait(250);
    check("no uninstall entry is left", !entryLeft());
  }
  cleanUp(root);
  cleanUp(dataDir);
}
console.log(failed ? "\nUPDATE CHECK FAILED" : "\nUPDATE CHECK PASSED");
process.exit(failed ? 1 : 0);
