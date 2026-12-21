#!/usr/bin/env node
// Runs every automated check and writes reports/QUALITY_REPORT.md from the
// actual results. Exit code 1 if any required check fails.
//
//   node scripts/quality.mjs          all checks
//   node scripts/quality.mjs --no-e2e without the application end-to-end test
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const ui = join(repo, "apps/desktop");
const skipE2e = process.argv.includes("--no-e2e") || process.platform !== "win32";
const npx = process.platform === "win32" ? "npx.cmd" : "npx";
const npm = process.platform === "win32" ? "npm.cmd" : "npm";

const checks = [
  ["Rust-Formatierung", "Qualität", "cargo", ["fmt", "--all", "--check"], repo],
  ["Rust-Lint (clippy, Warnungen sind Fehler)", "Qualität", "cargo", ["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"], repo],
  ["Rust-Tests", "Tests", "cargo", ["test", "--profile", "fast-test", "--workspace", "--no-fail-fast"], repo],
  ["KiCad-Vergleich der zwei größten Beispielprojekte (optimiert)", "Tests", "cargo", ["test", "--profile", "fast-test", "-p", "tronic-kicad", "--test", "fixtures_and_real", "--", "--ignored"], repo],
  ["Rust-Schwachstellen (cargo audit)", "Sicherheit", "cargo", ["audit"], repo],
  ["Rust-Lizenzen und Quellen (cargo deny)", "Lizenz", "cargo", ["deny", "check", "licenses", "sources", "bans"], repo],
  ["TypeScript-Typprüfung", "Qualität", npx, ["tsc", "--noEmit"], ui],
  ["UI-Tests (vitest)", "Tests", npx, ["vitest", "run"], ui],
  ["Tests der Skripte (Setup-Name, Programmart)", "Tests", "node", ["--test", "scripts/setup.test.mjs"], repo],
  ["npm-Schwachstellen, ausgelieferte Pakete", "Sicherheit", npm, ["audit", "--omit=dev"], ui],
  ["Lizenzliste, SBOM und Positivliste", "Lizenz", "node", ["scripts/licenses.mjs", "--check"], repo],
  ["Keine Schlüssel und Zugangsdaten im Repository", "Sicherheit", "node", ["scripts/secrets_check.mjs"], repo],
  ["Eine Version für Programm, Installer und Oberfläche", "Release", "node", ["scripts/check_versions.mjs"], repo],
];
if (!skipE2e) {
  checks.push(["Anwendung und Installer bauen", "Tests", npx, ["tauri", "build", "--debug", "--bundles", "nsis"], ui]);
  checks.push(["End-to-End gegen die echte Anwendung", "Tests", "node", ["e2e/smoke.mjs"], ui]);
  checks.push(["End-to-End Schaltplan mit Maus und Tastatur", "Tests", "node", ["e2e/schematic.mjs"], ui]);
  checks.push(["End-to-End Absturz und Wiederherstellung", "Tests", "node", ["e2e/recovery.mjs"], ui]);
  checks.push(["End-to-End Menü, Einstellungen und Projektordner", "Tests", "node", ["e2e/ui.mjs"], ui]);
  checks.push(["End-to-End Leiterplatte mit Maus und Tastatur", "Tests", "node", ["e2e/pcb.mjs"], ui]);
  checks.push(["End-to-End Bauformen, Datenblätter und Footprint-Tausch", "Tests", "node", ["e2e/parts.mjs"], ui]);
  checks.push(["End-to-End Symboleditor, Footprinteditor, Zuweisung und eigene Bibliothek", "Tests", "node", ["e2e/designer.mjs"], ui]);
  checks.push(["End-to-End Mehrteilige Symbole", "Tests", "node", ["e2e/units.mjs"], ui]);
  checks.push(["End-to-End Bauteil aus dem Datenblatt (KI)", "Tests", "node", ["e2e/datasheet.mjs"], ui]);
  checks.push(["End-to-End Zeichnungsrahmen, PDF und Druck", "Tests", "node", ["e2e/frame.mjs"], ui]);
  checks.push(["End-to-End Bauteile teilen gegen einen Testserver", "Tests", "node", ["e2e/share.mjs"], ui]);
  checks.push(["End-to-End KiCad-Bibliotheksquellen", "Tests", "node", ["e2e/kicad.mjs"], ui]);
  checks.push(["End-to-End Basisbibliothek", "Tests", "node", ["e2e/base_library.mjs"], ui]);
  checks.push(["End-to-End Bibliothek als Download mit manipulierten Paketen", "Tests", "node", ["e2e/library_download.mjs"], ui]);
  checks.push(["End-to-End EasyEDA-Projekt importieren", "Tests", "node", ["e2e/easyeda.mjs"], ui]);
  checks.push(["End-to-End Projektarchiv", "Tests", "node", ["e2e/archive.mjs"], ui]);
  checks.push(["End-to-End Autorouter", "Tests", "node", ["e2e/router.mjs"], ui]);
  checks.push(["End-to-End Simulation und 3D", "Tests", "node", ["e2e/sim3d.mjs"], ui]);
  checks.push(["End-to-End KI-Assistent", "Tests", "node", ["e2e/ai.mjs"], ui]);
  checks.push(["End-to-End Cloud mit zwei Geräten", "Tests", "node", ["e2e/cloud.mjs"], ui]);
  checks.push(["End-to-End Team mit zwei Konten", "Tests", "node", ["e2e/team.mjs"], ui]);
  checks.push(["End-to-End Updates mit manipulierten Paketen", "Tests", "node", ["e2e/update.mjs"], ui]);
  checks.push(["End-to-End Erweiterungen und Fremdkomponenten", "Tests", "node", ["e2e/extensions.mjs"], ui]);
  checks.push(["End-to-End Stückliste und Preise gegen einen nachgebildeten Händler", "Tests", "node", ["e2e/prices.mjs"], ui]);
  checks.push(["End-to-End Installer", "Tests", "node", ["e2e/installer.mjs"], ui]);
  checks.push(["Website bauen", "Tests", "node", ["website/build.mjs"], repo]);
  checks.push(["Website im Browser prüfen", "Tests", "node", ["website/check.mjs"], repo]);
}

// Real EasyEDA exports of the user, kept outside the repository, if there are any.
const easyedaFolder = process.env.TRONICCAD_EASYEDA_DIR ?? join(repo, "EasyEDA");
if (existsSync(easyedaFolder)) {
  checks.push(["EasyEDA-Exporte: Pads und Pins an ihrer Stelle, Schaltplan und Leiterplatte stimmen überein", "Tests", "cargo", ["test", "-p", "tronic-easyeda", "--test", "real_exports", "--", "--ignored"], repo]);
}

// Independent check of the manufacturing files, if the parser is available.
const verifyPython = process.env.TRONICCAD_VERIFY_PYTHON;
if (verifyPython) {
  const samples = join(repo, "target", "fab-sample");
  for (const layers of [1, 2, 4, 6, 8]) {
    const directory = join(samples, String(layers));
    checks.push([`Gerber erzeugen, ${layers} Lagen`, "Tests", "cargo", ["run", "-q", "-p", "tronic-fab", "--example", "fab_sample", "--", directory, String(layers)], repo]);
    checks.push([`Gerber mit fremdem Parser prüfen, ${layers} Lagen`, "Tests", verifyPython, ["scripts/verify_gerber.py", directory, String(layers)], repo]);
    const own = join(samples, `own-reader-${layers}.json`);
    checks.push([`Eigenen Gerber-Leser lesen lassen, ${layers} Lagen`, "Tests", "cargo", ["run", "-q", "-p", "tronic-gerber", "--example", "summary", "--", directory, own], repo]);
    checks.push([`Eigenen Gerber-Leser mit fremdem Parser vergleichen, ${layers} Lagen`, "Tests", verifyPython, ["scripts/gerber_crosscheck.py", directory, own], repo]);
  }
}

if (verifyPython) {
  const directory = join(repo, "target", "fab-sample", "slots");
  const own = join(repo, "target", "fab-sample", "own-reader-slots.json");
  checks.push(["Gerber erzeugen, Langlöcher", "Tests", "cargo", ["run", "-q", "-p", "tronic-fab", "--example", "fab_sample", "--", directory, "2", "slots"], repo]);
  checks.push(["Eigenen Gerber-Leser lesen lassen, Langlöcher", "Tests", "cargo", ["run", "-q", "-p", "tronic-gerber", "--example", "summary", "--", directory, own], repo]);
  checks.push(["Eigenen Gerber-Leser mit fremdem Parser vergleichen, Langlöcher", "Tests", verifyPython, ["scripts/gerber_crosscheck.py", directory, own], repo]);
}

// Independent check of the STEP files with Open CASCADE as FreeCAD ships it.
const freecad = process.env.TRONICCAD_FREECAD;
if (freecad) {
  checks.push(["STEP-Dateien bekannter Platinen schreiben", "Tests", "cargo", ["run", "-q", "-p", "tronic-step", "--example", "crosscheck", "--", join(repo, "target", "step-sample")], repo]);
  checks.push(["STEP-Dateien mit FreeCAD zurücklesen: Körper, Maße, Bohrungen", "Tests", freecad, ["scripts/step_crosscheck.py"], repo]);
}

// Independent check of the simulator, if ngspice is available. Development only:
// it is neither shipped nor linked.
const ngspice = process.env.TRONICCAD_NGSPICE;
if (ngspice) {
  const decks = join(repo, "target", "sim-decks");
  checks.push(["Simulationsfälle erzeugen", "Tests", "cargo", ["run", "-q", "-p", "tronic-sim", "--example", "sim_decks", "--", decks], repo]);
  checks.push(["Simulation gegen ngspice prüfen", "Tests", verifyPython ?? "python", ["scripts/verify_sim.py", decks, ngspice], repo]);
}

// What does not depend on each other runs side by side. Cargo commands stay in
// one row, because cargo locks the target folder; the tests with the window
// share two rows, and the installer test has the computer to itself.
const isE2e = ([name]) => name.startsWith("End-to-End") && name !== "End-to-End Installer";
const isBuild = ([name]) => name === "Anwendung und Installer bauen";
const firstE2e = checks.findIndex(isBuild);
const before = firstE2e < 0 ? checks : checks.slice(0, firstE2e);
const after = firstE2e < 0 ? [] : checks.slice(firstE2e);
const phases = [
  [before.filter((check) => check[2] === "cargo"), before.filter((check) => check[2] !== "cargo")],
  [after.filter(isBuild)],
  [after.filter(isE2e), "shared"],
  [after.filter((check) => !isBuild(check) && !isE2e(check))],
];

const done = new Map();
function runCheck(check) {
  const [name, area, command, args, cwd] = check;
  const started = Date.now();
  console.log(`… ${name}`);
  return new Promise((finish) => {
    const run = spawn(command, args, {
      cwd,
      shell: process.platform === "win32" && command.endsWith(".cmd"),
      stdio: ["ignore", "pipe", "pipe"],
      env: { ...process.env, NO_COLOR: "1", CARGO_TERM_COLOR: "never" },
    });
    const out = [];
    const err = [];
    run.stdout.on("data", (data) => out.push(data));
    run.stderr.on("data", (data) => err.push(data));
    let ended = false;
    const end = (ok, extra = "") => {
      if (ended) return;
      ended = true;
      const output = Buffer.concat([...out, ...err]).toString("utf8") + extra;
      const seconds = (Date.now() - started) / 1000;
      // A test that finds nothing to run against says so with 0/0 steps.
      const skipped = ok && /^0\/0 steps passed/m.test(output);
      done.set(check, { name, area, ok, skipped, seconds, output });
      console.log(`${skipped ? "NICHT GELAUFEN" : ok ? "OK    " : "FEHLER"} ${name} (${seconds.toFixed(1)} s)`);
      if (!ok) console.log(output.split("\n").slice(-30).join("\n"));
      finish();
    };
    run.on("error", (error) => end(false, String(error)));
    run.on("close", (status) => end(status === 0));
  });
}
async function runRow(row) {
  while (row.length > 0) await runCheck(row.shift());
}
for (const [first, second] of phases) {
  await Promise.all([runRow(first), runRow(second === "shared" ? first : (second ?? []))]);
}
// In the report in the order of the list above.
const results = checks.map((check) => done.get(check));

function detail(result) {
  const { name, output } = result;
  if (name === "Rust-Tests") {
    let passed = 0;
    let failed = 0;
    for (const match of output.matchAll(/test result: \w+\. (\d+) passed; (\d+) failed/g)) {
      passed += Number(match[1]);
      failed += Number(match[2]);
    }
    return `${passed} bestanden, ${failed} fehlgeschlagen`;
  }
  if (name.startsWith("UI-Tests")) return output.match(/Tests\s+(.*)/)?.[1]?.trim() ?? "";
  if (name.startsWith("End-to-End")) return output.match(/\d+\/\d+ steps passed/)?.[0] ?? "";
  if (name.startsWith("Lizenzliste")) return output.split("\n").slice(0, 2).join("; ");
  if (name.startsWith("npm-Schw")) return output.match(/found \d+ vulnerabilities/)?.[0] ?? "";
  return "";
}

const cargoVersion = spawnSync("rustc", ["--version"], { encoding: "utf8" }).stdout.trim();
const nodeVersion = process.version;
const passed = results.filter((result) => result.ok && !result.skipped);
const failed = results.filter((result) => !result.ok);
const skipped = results.filter((result) => result.skipped);
const ran = results.length - skipped.length;
const inArea = (area) => results.filter((result) => result.area === area);
const knownIssues = join(repo, "reports/KNOWN_ISSUES.md");

let report = `# Qualitätsbericht\n\n<!-- Generated by scripts/quality.mjs. Do not edit by hand. -->\n\n`;
report += `- **Zeitpunkt:** ${new Date().toISOString()}\n- **Plattform:** ${process.platform} ${process.arch}\n- **Werkzeuge:** ${cargoVersion}, Node ${nodeVersion}\n`;
report += `- **Ergebnis:** ${passed.length} von ${ran} Prüfungen bestanden${skipped.length ? `, ${skipped.length} nicht gelaufen` : ""}\n\n`;
report += "Dieser Bericht gilt nur für die genannte Plattform. Andere Plattformen prüft die CI.\n\n";
report += "| Prüfung | Bereich | Ergebnis | Details | Dauer |\n|---|---|---|---|---|\n";
for (const result of results) {
  report += `| ${result.name} | ${result.area} | ${result.skipped ? "nicht gelaufen" : result.ok ? "bestanden" : "**fehlgeschlagen**"} | ${detail(result).replace(/\|/g, "/")} | ${result.seconds.toFixed(1)} s |\n`;
}
report += `\n## Fehlgeschlagen\n\n${failed.length ? failed.map((r) => `- ${r.name}`).join("\n") : "Keine."}\n`;
report += `\n## Sicherheitsprobleme\n\n${inArea("Sicherheit").some((r) => !r.ok) ? "Siehe fehlgeschlagene Sicherheitsprüfungen." : "Keine bekannten Schwachstellen in den geprüften Datenbanken. Das ersetzt keine manuelle Sicherheitsprüfung."}\n`;
report += `\n## Lizenzprobleme\n\n${inArea("Lizenz").some((r) => !r.ok) ? "Siehe fehlgeschlagene Lizenzprüfungen." : "Keine Verstöße gegen die Positivliste. Die rechtliche Freigabe steht aus, siehe IP_COMPLIANCE.md."}\n`;
report += `\n## Nicht ausgeführt\n\n${skipped.map((r) => `- ${r.name}: ${r.output.split("\n").find((line) => line.trim())?.trim()}\n`).join("")}${skipE2e ? "- Anwendungs-Build und End-to-End-Test\n" : ""}${verifyPython ? "" : "- Prüfung der Gerber-Dateien mit fremdem Parser: TRONICCAD_VERIFY_PYTHON ist nicht gesetzt\n"}${freecad ? "" : "- Rücklesen der STEP-Dateien mit FreeCAD: TRONICCAD_FREECAD ist nicht gesetzt\n"}${ngspice ? "" : "- Vergleich der Simulation mit ngspice: TRONICCAD_NGSPICE ist nicht gesetzt\n"}${process.env.TRONICCAD_RCLONE ? "" : "- S3 und WebDAV gegen echte Server: TRONICCAD_RCLONE ist nicht gesetzt\n"}${process.env.TRONICCAD_TEST_DATABASE_URL ? "" : "- Cloud-Dienst gegen PostgreSQL: TRONICCAD_TEST_DATABASE_URL ist nicht gesetzt\n"}- Speichertests: noch nicht eingerichtet, siehe TESTPLAN.md\n- Prüfung der Fertigungsdaten durch einen Fertiger: steht aus\n- Tests auf macOS und Linux: nur über die CI vorgesehen\n`;
report += `\n## Bekannte Fehler, Performanceprobleme und offene Aufgaben\n\n`;
report += existsSync(knownIssues) ? readFileSync(knownIssues, "utf8") : "Keine Datei reports/KNOWN_ISSUES.md gefunden.\n";

mkdirSync(join(repo, "reports"), { recursive: true });
writeFileSync(join(repo, "reports/QUALITY_REPORT.md"), report);
console.log(`\n${passed.length}/${ran} bestanden, ${skipped.length} nicht gelaufen. Bericht: reports/QUALITY_REPORT.md`);
process.exit(failed.length ? 1 : 0);
