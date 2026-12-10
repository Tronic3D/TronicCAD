// End-to-end test of sharing own parts (docs/specs/sharing.md) in the real
// application, against a sharing server on this computer that records what
// it gets (docs/SHARING_API.md). Nothing goes to the internet.
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";
import { artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, openSettings, selectLanguage, useIsolatedData, wait } from "./lib.mjs";

const PORT = 9398;
const SERVER_PORT = 9399;
const dataDir = useIsolatedData();
const problems = [];
const results = [];
mkdirSync(artifacts, { recursive: true });

// The sharing server: accepts a part, tells its status, takes it back.
const received = [];
let decision = { status: "in_review" };
const server = createServer((request, response) => {
  let body = "";
  request.on("data", (chunk) => (body += chunk));
  request.on("end", () => {
    received.push({ method: request.method, url: request.url, authorization: request.headers.authorization ?? null, body });
    const reply = (status, value) => {
      response.writeHead(status, { "content-type": "application/json" });
      response.end(value === undefined ? "" : JSON.stringify(value));
    };
    if (request.method === "POST" && request.url === "/api/v1/parts") return reply(201, { id: `p${received.length}`, token: "geheim-123" });
    if (request.method === "GET" && /^\/api\/v1\/parts\/p\d+\/status$/.test(request.url)) {
      return request.headers.authorization === "Bearer geheim-123" ? reply(200, decision) : reply(403, {});
    }
    if (request.method === "DELETE") return reply(204);
    reply(404, {});
  });
});
await new Promise((resolve) => server.listen(SERVER_PORT, "127.0.0.1", resolve));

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

const app = await launch(PORT, problems);
const { page } = app;
const section = () => page.getByTestId("share-section");

let exitCode = 0;
try {
  await step("an own part is shown exactly as it would go out", async () => {
    await selectLanguage(page, "de-DE");
    await invoke(page, "own_library_save", {
      part: {
        name: "Sensor",
        referencePrefix: "U",
        pins: [{ number: "1", name: "VCC", kind: "power_in", side: "left" }, { number: "2", name: "OUT", kind: "output", side: "right" }],
        footprint: {
          name: "Sensor",
          pads: [
            { number: "1", at: { x: -1_000_000, y: 0 }, size: { x: 1_000_000, y: 1_200_000 }, shape: "rect", drill: null },
            { number: "2", at: { x: 1_000_000, y: 0 }, size: { x: 1_000_000, y: 1_200_000 }, shape: "rect", drill: null },
          ],
          body: { width: 3_000_000, length: 2_000_000, height: 1_000_000, color: [30, 30, 30] },
        },
        datasheet: "https://example.org/sensor.pdf",
      },
    });
    await openSettings(page, "Teilen");
    await section().getByLabel("Eigenes Bauteil").selectOption({ label: "Sensor" });
    const preview = section().getByTestId("share-preview");
    await preview.getByText("Symbol „Sensor“ mit 2 Pins").waitFor();
    await preview.getByText("Datenblatt-Link https://example.org/sensor.pdf").waitFor();
    await preview.getByTestId("footprint-preview").waitFor();
    // Off from the start: nothing can be sent yet.
    assert(await section().getByRole("button", { name: "Senden" }).isDisabled(), "off");
    await section().getByText("Teilen ist ausgeschaltet.", { exact: false }).waitFor();
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(150);
      await assertNoOverflow(page, `share ${language}`);
    }
    await page.screenshot({ path: join(artifacts, "share-preview.png") });
  });

  await step("a wrong address is named; with sharing on, a credited part goes out with its licence", async () => {
    await section().getByLabel("Adresse").fill("http://example.org/api/");
    await section().getByRole("button", { name: "Adresse speichern" }).click();
    await page.getByText(/muss mit https:\/\/ beginnen/).waitFor();
    await section().getByLabel("Adresse").fill(`http://127.0.0.1:${SERVER_PORT}/api/v1/`);
    await section().getByLabel("Teilen einschalten").check();
    await section().getByText(`Empfänger: http://127.0.0.1:${SERVER_PORT}/api/v1/`).waitFor();
    await section().getByLabel("Name für die Nennung").fill("Erika Muster");
    await section().getByLabel("E-Mail für Rückfragen (freiwillig)").fill("erika@example.org");
    assert(await section().getByRole("button", { name: "Senden" }).isDisabled(), "needs consent");
    assert(received.length === 0, "nothing sent before the click");
    await section().getByLabel(/Ich stelle dieses Bauteil unter die Lizenz CC BY-SA 4.0/).check();
    await section().getByRole("button", { name: "Senden" }).click();
    await section().getByText("„Sensor“ wurde eingereicht.").waitFor();
    assert(received.length === 1, `one request, got ${received.length}`);
    const sent = JSON.parse(received[0].body);
    assert(sent.format === "tronic-shared-part" && sent.version === 1 && sent.license === "CC-BY-SA-4.0", "package head");
    assert(sent.attribution === "Erika Muster" && sent.contact === "erika@example.org", "credit and contact");
    assert(sent.symbol.pins.length === 2 && sent.footprint.pads.length === 2, "symbol and footprint");
    assert(sent.model === null && sent.footprint.model === null, "no model");
    assert(sent.datasheet === "https://example.org/sensor.pdf", "datasheet link");
    // The secret stays in the backend.
    const listed = await invoke(page, "share_submissions");
    assert(listed.length === 1 && !JSON.stringify(listed).includes("geheim-123"), "no secret in the interface");
    await section().getByTestId("share-list").getByText("eingereicht").waitFor();
  });

  await step("the status is asked for only on request, and an undecided part can be withdrawn", async () => {
    await section().getByRole("button", { name: "Stand abfragen" }).click();
    await section().getByTestId("share-list").getByText("in Prüfung").waitFor();
    assert(received[1].authorization === "Bearer geheim-123", "the secret goes to the server");
    await section().getByRole("button", { name: "Zurückziehen" }).click();
    await section().getByTestId("share-list").getByText("zurückgezogen").waitFor();
    assert(received[2].method === "DELETE" && received[2].url === "/api/v1/parts/p1", "withdrawn at the server");
  });

  await step("an anonymous part is credited to nobody and accepted later", async () => {
    decision = { status: "accepted", link: "https://troniccad.de/teile/2" };
    await section().getByLabel("Anonym teilen", { exact: false }).check();
    await section().getByLabel(/Ich stelle dieses Bauteil unter die Lizenz CC BY-SA 4.0/).check();
    await section().getByRole("button", { name: "Senden" }).click();
    await section().getByText("„Sensor“ wurde eingereicht.").waitFor();
    const sent = JSON.parse(received[received.length - 1].body);
    assert(sent.attribution === null, "anonymous");
    await section().getByRole("button", { name: "Stand abfragen" }).click();
    await section().getByTestId("share-list").getByText("angenommen").waitFor();
    await section().getByTestId("share-list").getByText(/troniccad\.de\/teile\/2/).waitFor();
    await page.screenshot({ path: join(artifacts, "share-list.png") });
  });

  await step("the application reported no errors", async () => {
    assert(problems.length === 0, problems.join(" | "));
  });
} catch {
  await page.screenshot({ path: join(artifacts, "share-failure.png") }).catch(() => undefined);
  exitCode = 1;
} finally {
  await app.browser.close().catch(() => undefined);
  try {
    execFileSync("taskkill", ["/PID", String(app.child.pid), "/T", "/F"], { stdio: "ignore" });
  } catch {
    // The process has already ended.
  }
  server.close();
  await wait(500);
  cleanUp(dataDir);
}

const passed = results.filter((result) => result.ok).length;
writeFileSync(join(artifacts, "share-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
