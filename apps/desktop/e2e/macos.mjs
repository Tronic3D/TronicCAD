// Start test under macOS. WKWebView offers no WebDriver and no DevTools
// protocol for automation, so the interface cannot be driven as under Windows
// and Linux. This test starts the built application bundle, checks that it
// keeps running without a crash, and keeps a screenshot as evidence.
//
//   TRONICCAD_APP   the .app bundle, default target/debug/bundle/macos/TronicCAD.app
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { artifacts, assert, cleanUp, repo, useIsolatedData, wait } from "./lib.mjs";

const bundle = process.env.TRONICCAD_APP ?? join(repo, "target/debug/bundle/macos/TronicCAD.app");
const results = [];
const dataDir = useIsolatedData();
mkdirSync(artifacts, { recursive: true });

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

let child;
let output = "";
let exitCode = 0;
try {
  await step("the application bundle holds the program", () => {
    assert(existsSync(bundle), `no bundle at ${bundle}`);
    const programs = readdirSync(join(bundle, "Contents", "MacOS"));
    assert(programs.length === 1, `programs in the bundle: ${programs.join(", ")}`);
  });

  await step("the program starts and keeps running for 20 seconds", async () => {
    const program = join(bundle, "Contents", "MacOS", readdirSync(join(bundle, "Contents", "MacOS"))[0]);
    child = spawn(program, [], { stdio: ["ignore", "pipe", "pipe"] });
    let exited = null;
    child.on("exit", (code, signal) => {
      exited = `${code ?? signal}`;
    });
    child.stdout.on("data", (chunk) => (output += chunk));
    child.stderr.on("data", (chunk) => (output += chunk));
    await wait(20000);
    assert(exited === null, `the program ended with ${exited}: ${output.slice(-1500)}`);
    assert(!/panicked|fatal error/i.test(output), `the program reported: ${output.slice(-1500)}`);
  });

  await step("a picture of the screen is kept", () => {
    const picture = join(artifacts, "macos-01-started.png");
    const taken = spawnSync("screencapture", ["-x", picture]);
    assert(taken.status === 0 && existsSync(picture), `screencapture failed: ${taken.stderr}`);
  });

  await step("the program wrote its settings into the data folder", () => {
    assert(readdirSync(dataDir).length > 0, "the data folder is empty");
  });
} catch {
  exitCode = 1;
} finally {
  child?.kill();
  await wait(500);
  writeFileSync(join(artifacts, "macos-output.txt"), output);
  cleanUp(dataDir);
}
const passed = results.filter((result) => result.ok).length;
writeFileSync(join(artifacts, "macos-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
