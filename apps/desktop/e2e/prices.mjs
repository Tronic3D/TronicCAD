// End-to-end test of the bill of materials with prices, against a simulated
// Mouser server on this computer (TRONICCAD_PRICES_URL). Checks that nothing
// is asked without consent, that only part numbers and quantities go out,
// and that withdrawing consent forgets the answers. A real distributor is
// not asked.
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, cleanUp, invoke, launch, selectLanguage, statusIs, useIsolatedData, wait } from "./lib.mjs";

const KEYRING_SERVICE = `TronicCAD-e2e-prices-${process.pid}`;
process.env.TRONICCAD_KEYRING_SERVICE = KEYRING_SERVICE;
const results = [];
const problems = [];
const root = mkdtempSync(join(tmpdir(), "troniccad-prices-"));
const dataDir = useIsolatedData();
mkdirSync(artifacts, { recursive: true });
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");

// The simulated Mouser search: records each request and answers in Mouser's format.
const received = [];
const server = createServer((request, response) => {
  let body = "";
  request.on("data", (chunk) => (body += chunk));
  request.on("end", () => {
    received.push({ url: request.url, body });
    const asked = JSON.parse(body || "{}").SearchByPartRequest?.mouserPartNumber?.split("|") ?? [];
    const parts = asked
      .filter((number) => number === "NE555P")
      .map(() => ({
        ManufacturerPartNumber: "NE555P",
        Manufacturer: "Texas Instruments",
        MouserPartNumber: "595-NE555P",
        AvailabilityInStock: "1234",
        LeadTime: "6 Weeks",
        Min: "1",
        Mult: "1",
        PriceBreaks: [
          { Quantity: 1, Price: "0,50 €", RawPrice: 0.5, Currency: "EUR" },
          { Quantity: 10, Price: "0,40 €", RawPrice: 0.4, Currency: "EUR" },
        ],
      }));
    response.writeHead(200, { "content-type": "application/json" });
    response.end(JSON.stringify({ Errors: [], SearchResults: { NumberOfResult: parts.length, Parts: parts } }));
  });
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
process.env.TRONICCAD_PRICES_URL = `http://127.0.0.1:${server.address().port}`;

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
  app = await launch(9395, problems);
  const { page } = app;
  await selectLanguage(page, "de-DE");
  const menu = async (title, entry) => {
    await page.getByRole("menubar").getByRole("menuitem", { name: title, exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: entry, exact: true }).click();
  };
  const dialog = () => page.getByRole("dialog", { name: "Stückliste und Preise" });

  await step("a project with a timer and two resistors", async () => {
    await answerDialogsWith(page, root);
    await page.getByRole("button", { name: /Neues Projekt/ }).click();
    await page.getByLabel("Projektname").fill("Preise");
    await page.getByRole("button", { name: "Auswählen …" }).click();
    await page.getByText(root, { exact: true }).waitFor();
    await page.getByRole("dialog").getByLabel("Leiterplatte", { exact: true }).selectOption({ label: "Später zeichnen" });
    await page.getByRole("button", { name: "Anlegen" }).click();
    await statusIs(page, "Projekt angelegt");
    const place = (symbol, x) =>
      invoke(page, "schematic_apply", {
        viewSheet: 1,
        command: { type: "place_component", sheet: 1, symbol, at: { x, y: 0 } },
      });
    await place("timer:ne555", 0);
    await place("device:resistor", 20_000_000);
    await place("device:resistor", 30_000_000);
  });

  await step("the bill of materials lists the parts, and a part number is set in a line", async () => {
    await menu("Werkzeuge", "Stückliste und Preise …");
    await dialog().waitFor();
    const field = dialog().getByLabel(/^Teilenummer für U1$/);
    await field.fill("NE555P");
    await field.press("Enter");
    await dialog().locator('tr[data-references="U1"]').waitFor();
    await page.waitForFunction(() => document.querySelector('input[aria-label="Teilenummer für U1"]')?.value === "NE555P");
    // Two resistors without part number share a line.
    await dialog().getByText("R1, R2").waitFor();
  });

  await step("without a key the provider offers its set-up; the key goes to the key store", async () => {
    await dialog().getByRole("button", { name: "Mouser einrichten" }).click();
    await dialog().getByLabel("API-Schlüssel").first().fill("TEST-KEY");
    await dialog().getByRole("button", { name: "Zugänge speichern" }).click();
    await dialog().getByRole("button", { name: "Bei Mouser abfragen" }).waitFor();
    assert(execFileSync("cmdkey", ["/list"], { encoding: "utf8" }).includes(KEYRING_SERVICE), "key in the key store");
  });

  await step("consent is asked first and shows what goes out; nothing before", async () => {
    await page.getByRole("button", { name: "Bei Mouser abfragen" }).click();
    const consent = page.getByRole("dialog", { name: "Teilenummern an Mouser senden?" });
    await consent.waitFor();
    assert((await consent.getByTestId("outgoing").textContent()) === "NE555P · 1", await consent.getByTestId("outgoing").textContent());
    assert(received.length === 0, "nothing was asked before consent");
    await page.screenshot({ path: join(artifacts, "prices-consent.png") });
    await consent.getByRole("button", { name: "Zustimmen und abfragen" }).click();
    await dialog().locator('td[data-total="mouser"]').waitFor();
  });

  await step("only the part number left the computer, and the price shows with its source", async () => {
    assert(received.length === 1, `${received.length} requests`);
    assert(received[0].url.includes("apiKey=TEST-KEY"), received[0].url);
    assert(
      JSON.stringify(JSON.parse(received[0].body)) === JSON.stringify({ SearchByPartRequest: { mouserPartNumber: "NE555P", partSearchOptions: "Exact" } }),
      received[0].body,
    );
    assert(!received[0].body.includes("Preise"), "no project name");
    const cell = await dialog().locator('tr[data-references="U1"] td[data-provider="mouser"]').textContent();
    assert(/0,50\s*€/.test(cell) && cell.includes("Lager: 1234"), cell);
    await dialog().getByText("Preise und Bestand von Mouser Electronics.").waitFor();
    // Ten boards: the 10-piece break applies.
    await dialog().getByLabel("Anzahl Platinen").fill("10");
    await page.waitForFunction(() => /4,00\s*€/.test(document.querySelector('td[data-total="mouser"]')?.textContent ?? ""));
    await page.screenshot({ path: join(artifacts, "prices-table.png") });
  });

  await step("a second query within a day uses the stored answer", async () => {
    await dialog().getByRole("button", { name: "Bei Mouser abfragen" }).click();
    await dialog().locator('td[data-total="mouser"]').waitFor();
    assert(received.length === 1, `${received.length} requests`);
  });

  await step("withdrawing consent forgets the answers and stops the queries", async () => {
    await dialog().getByRole("button", { name: "Zustimmung zurückziehen" }).click();
    await dialog().locator('td[data-total="mouser"]').waitFor({ state: "detached" });
    const view = await invoke(page, "prices_bom", { boards: 1 });
    assert(Object.keys(view.totals).length === 0, JSON.stringify(view.totals));
    const refused = await page.evaluate(() =>
      window.__TAURI_INTERNALS__.invoke("prices_fetch", { provider: "mouser", boards: 1 }).then(
        () => null,
        (error) => error?.code ?? String(error),
      ),
    );
    assert(refused === "prices.noConsent", String(refused));
    assert(received.length === 1, "no request after withdrawing");
  });

  await step("no errors in the console", () => {
    assert(problems.length === 0, problems.join("\n"));
  });
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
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
  try {
    const listed = execFileSync("cmdkey", ["/list"], { encoding: "utf8" });
    for (const match of listed.matchAll(new RegExp(`[^\\s=]*${KEYRING_SERVICE}[^\\s]*`, "g"))) {
      execFileSync("cmdkey", [`/delete:${match[0]}`], { stdio: "ignore" });
    }
  } catch {
    // Nothing to clean up.
  }
  server.closeAllConnections?.();
  server.close();
  cleanUp(root);
  cleanUp(dataDir);
}
const passed = results.filter((result) => result.ok).length;
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode || (passed === results.length ? 0 : 1));
