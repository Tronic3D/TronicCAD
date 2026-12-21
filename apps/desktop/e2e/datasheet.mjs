// End-to-end test of a part proposal from a datasheet, in the real application:
// a PDF is read on this computer, the chosen pages go to a recording model
// server on this computer, and the answer fills the symbol editor, which only
// saves after the user confirms the check. An external provider gets nothing
// without consent for the one request.
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer as createHttp } from "node:http";
import { createServer as createTcp } from "node:net";
import { networkInterfaces, tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, repo, selectLanguage, useIsolatedData, wait } from "./lib.mjs";

const PORT = 9411;
const KEYRING_SERVICE = `TronicCAD-e2e-${process.pid}`;
process.env.TRONICCAD_KEYRING_SERVICE = KEYRING_SERVICE;
const dataDir = useIsolatedData();
const root = mkdtempSync(join(tmpdir(), "troniccad-datasheet-"));
mkdirSync(artifacts, { recursive: true });
process.env.WEBVIEW2_USER_DATA_FOLDER = join(root, "webview");
const pdf = join(repo, "crates", "tronic-ai", "tests", "fixtures", "test-datasheet.pdf");
const problems = [];
const results = [];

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

// The answer a model might give for the test datasheet, with one made-up
// pin kind and a note of doubt.
const PART = {
  name: "TST358",
  reference_prefix: "U",
  description: "Test dual amplifier",
  package: "SOIC-8",
  pins: [
    { number: "1", name: "OUTA", kind: "output" },
    { number: "2", name: "INA-", kind: "input" },
    { number: "3", name: "INA+", kind: "input" },
    { number: "4", name: "GND", kind: "power_in" },
    { number: "5", name: "INB+", kind: "input" },
    { number: "6", name: "INB-", kind: "input" },
    { number: "7", name: "OUTB", kind: "output" },
    { number: "8", name: "VCC", kind: "supply" },
  ],
  footprint: { template: "dual", pins: 8, pitch: 1.27, span: 5.4, pad_width: 1.55, pad_height: 0.6, drill: null },
  body: { width: 3.9, length: 4.9, height: 1.75 },
  uncertain: ["Lötflächen aus dem Text übernommen, keine Zeichnung"],
};
const answer = `Hier ist der Vorschlag.\n\`\`\`tronic-part\n${JSON.stringify(PART, null, 1)}\n\`\`\``;

const requests = [];
// Tokens the fake server reports as read; null reports nothing.
let promptTokens = null;
const sse = (text) => {
  const pieces = text.match(/[\s\S]{1,40}/g) ?? [];
  const lines = pieces.map((content) => `data: ${JSON.stringify({ choices: [{ delta: { content }, finish_reason: null }] })}\n\n`);
  lines.push(`data: ${JSON.stringify({ choices: [{ delta: {}, finish_reason: "stop" }] })}\n\n`);
  if (promptTokens !== null) lines.push(`data: ${JSON.stringify({ choices: [], usage: { prompt_tokens: promptTokens, completion_tokens: 9 } })}\n\n`);
  lines.push("data: [DONE]\n\n");
  return lines;
};
const server = createHttp((request, response) => {
  let body = "";
  request.on("data", (part) => (body += part));
  request.on("end", () => {
    requests.push({ url: request.url, body });
    if (request.url === "/v1/models") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ data: [{ id: "klein" }] }));
      return;
    }
    if (request.url === "/api/ps") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({ models: [{ name: "klein", size: 1000, size_vram: 1000, context_length: 4096 }] }));
      return;
    }
    response.writeHead(200, { "content-type": "text/event-stream" });
    for (const line of sse(answer)) response.write(line);
    response.end();
  });
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const serverUrl = `http://127.0.0.1:${server.address().port}`;
const chats = () => requests.filter((r) => r.url === "/v1/chat/completions");

// An address of this computer that is not loopback counts as external.
const lanAddress = Object.values(networkInterfaces())
  .flat()
  .find((item) => item.family === "IPv4" && !item.internal && !item.address.startsWith("169.254"))?.address;
let externalConnections = 0;
const externalServer = createTcp((socket) => {
  externalConnections += 1;
  socket.destroy();
});
await new Promise((done) => externalServer.listen(0, "0.0.0.0", done));

let app;
let exitCode = 0;
try {
  app = await launch(PORT, problems);
  const { page } = app;
  const shot = (name) => page.screenshot({ path: join(artifacts, `datasheet-${name}.png`) });
  const menu = async (title, entry) => {
    await page.getByRole("menubar").getByRole("menuitem", { name: title, exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: entry, exact: true }).click();
  };
  const form = () => page.getByTestId("symbol-editor-panel");
  // The datasheet import is folded away in the list column of the symbol editor.
  const openImport = async () => {
    const details = page.locator("details.editor-import");
    if (!(await details.evaluate((element) => element.open))) await details.locator("summary").click();
  };
  const safeInvoke = (command, args) =>
    page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a).catch((error) => ({ rejected: error })), [command, args]);
  // The assistant module needs a project; the setting itself does not.
  const setProvider = async (url) => {
    await invoke(page, "ai_set_provider", { config: { kind: "open_ai_compatible", base_url: url, model: "klein", max_tokens: null } });
    await page.reload();
    await page.locator(".app, #root").first().waitFor();
    await selectLanguage(page, "de-DE");
  };

  await step("without a provider the symbol editor says what is needed", async () => {
    await selectLanguage(page, "de-DE");
    await menu("Werkzeuge", "Symboleditor");
    await page.getByRole("heading", { name: "Symboleditor" }).waitFor();
    await openImport();
    assert(await form().getByRole("button", { name: "Aus Datenblatt vorschlagen (KI) …" }).isDisabled(), "needs a provider");
    await form().getByText(/Dafür braucht es einen KI-Anbieter/).waitFor();
  });

  await step("the pinout drawings are read without a model into a check list, and only checked parts are taken", async () => {
    const before = requests.length;
    const drawing = join(repo, "crates", "tronic-ai", "tests", "fixtures", "pinout-drawing.pdf");
    await answerDialogsWith(page, drawing);
    await openImport();
    await form().getByRole("button", { name: "Pinbelegung aus Datenblatt lesen (ohne KI) …" }).click();
    const review = page.getByTestId("import-review");
    await review.waitFor();
    await form().getByText("Gefundene Gehäuse: 2.").waitFor();
    const entries = review.getByTestId("review-entry");
    assert((await entries.count()) === 2, "two packages");
    await entries.nth(0).getByText(/8 PDIP · Seite 1/).waitFor();
    await entries.nth(0).getByText(/Footprint DIP-8/).waitFor();
    await entries.nth(1).getByText(/16 QFN/).waitFor();
    // Symbol and footprint as small pictures, one entry under the other. This
    // datasheet has no dimension tables, so no 3D body is made up.
    await entries.nth(0).getByTestId("footprint-preview").waitFor();
    assert((await entries.nth(0).getByTestId("package-3d").count()) === 0, "a body without dimensions");
    assert((await entries.nth(1).getByTestId("symbol-preview").count()) === 1, "symbol of the second");
    await entries.nth(0).getByText("Pins (8)").click();
    await entries.nth(0).getByText(/1 VCC · 2 RX/).waitFor();
    await entries.nth(0).getByLabel("Name").fill("TST8051 8 PDIP");
    await entries.nth(1).getByLabel("Name").fill("TST8051 16 QFN");
    await page.screenshot({ path: join(artifacts, "datasheet-pinouts.png") });
    // Nothing is taken before it is checked.
    assert(await review.getByRole("button", { name: "Geprüfte in die Bibliothek übernehmen (0)" }).isDisabled(), "nothing checked yet");
    assert((await invoke(page, "own_library_list")).length === 0, "nothing saved yet");
    await entries.nth(0).getByRole("checkbox", { name: "Geprüft" }).check();
    await entries.nth(1).getByRole("checkbox", { name: "Geprüft" }).check();
    await review.getByRole("button", { name: "Geprüfte in die Bibliothek übernehmen (2)" }).click();
    const saved = page.getByText(/Gespeichert in .*TST8051 8 PDIP, TST8051 16 QFN/);
    await saved.waitFor({ timeout: 10000 }).catch(async () => {
      await page.screenshot({ path: join(artifacts, "datasheet-pinouts-failed.png") });
      const shown = await page.locator("[role=alert], .field-error, .sim-warning, [role=status]").allInnerTexts();
      throw new Error(`not saved: ${shown.join(" | ")}`);
    });
    await page.getByTestId("symbol-list").getByText("TST8051 8 PDIP", { exact: true }).waitFor();
    await page.getByTestId("symbol-list").getByText("TST8051 16 QFN", { exact: true }).waitFor();
    // Both are taken, so nothing is left to check and the list is gone.
    await review.waitFor({ state: "detached" });
    assert(requests.length === before, "no request went to any provider");
    // The following steps start from an empty library.
    for (const part of await invoke(page, "own_library_list")) {
      await invoke(page, "own_library_delete", { id: part.id, library: part.library });
    }
  });

  await step("the dimension tables give each checked part its footprint and 3D model", async () => {
    const tables = join(repo, "crates", "tronic-ai", "tests", "fixtures", "package-tables.pdf");
    await answerDialogsWith(page, tables);
    await openImport();
    await form().getByRole("button", { name: "Pinbelegung aus Datenblatt lesen (ohne KI) …" }).click();
    const review = page.getByTestId("import-review");
    await review.waitFor();
    const entries = review.getByTestId("review-entry");
    await entries.nth(1).waitFor();
    assert((await entries.count()) === 2, "two packages");
    // Each entry found its table on page 2, and the backend built a 3D model from it.
    await entries.nth(0).getByText("Gelesen von Seite 2: 8-Lead PDIP (300 mil)").waitFor();
    await entries.nth(1).getByText("Gelesen von Seite 2: 16-Lead QFN 3x3 mm").waitFor();
    await entries.nth(0).getByTestId("package-3d").waitFor();
    await entries.nth(1).getByTestId("package-3d").waitFor();
    assert((await entries.nth(0).getByLabel("eA Nenn", { exact: true }).inputValue()) === "7.62", "row spacing in mm, not inches");
    // A missing value holds the part back until it is there again.
    await entries.nth(1).getByLabel("e Nenn", { exact: true }).fill("");
    await entries.nth(1).getByText("Es fehlen Maße, oder Min, Nenn und Max stehen in falscher Reihenfolge.").waitFor();
    assert(await entries.nth(1).getByRole("checkbox", { name: "Geprüft" }).isDisabled(), "cannot be ticked");
    await entries.nth(1).getByLabel("e Nenn", { exact: true }).fill("0.5");
    await entries.nth(1).getByTestId("package-3d").waitFor();
    // The 3D picture turns when dragged.
    const picture = entries.nth(0).getByTestId("package-3d");
    const box = await picture.boundingBox();
    await page.mouse.move(box.x + 40, box.y + 50);
    await page.mouse.down();
    await page.mouse.move(box.x + 90, box.y + 60, { steps: 5 });
    await page.mouse.up();
    await entries.nth(0).getByLabel("Name").fill("TST8051 8 PDIP");
    await entries.nth(1).getByLabel("Name").fill("TST8051 16 QFN");
    await page.screenshot({ path: join(artifacts, "datasheet-dimensions.png") });
    await entries.nth(0).getByRole("checkbox", { name: "Geprüft" }).check();
    await entries.nth(1).getByRole("checkbox", { name: "Geprüft" }).check();
    await review.getByRole("button", { name: "Geprüfte in die Bibliothek übernehmen (2)" }).click();
    await review.waitFor({ state: "detached" });
    // The stored footprints carry the computed pads and the bodies of the table.
    const paths = (await invoke(page, "libraries_writable")).libraries.map((library) => library.path);
    const files = paths.flatMap((path) => {
      try {
        return readdirSync(join(path, "footprints")).map((name) => join(path, "footprints", name));
      } catch {
        return [];
      }
    });
    const stored = files.map((file) => JSON.parse(readFileSync(file, "utf8")).footprint);
    const dip = stored.find((footprint) => footprint.name === "TST8051 8 PDIP");
    const qfn = stored.find((footprint) => footprint.name === "TST8051 16 QFN");
    assert(dip && qfn, `both stored: ${stored.map((footprint) => footprint.name).join(", ")}`);
    // DIP: holes of 0.87 mm, rows 7.62 mm apart, a bevelled body.
    assert(dip.pads.every((pad) => pad.drill === 870000), "drill from the lead size");
    assert(dip.pads.find((pad) => pad.number === "1").at.x === -3810000, "row spacing eA");
    assert(dip.body.some((part) => part.shape?.type === "chamfered"), "bevelled body");
    // QFN: 16 leads and the exposed pad as pad 17.
    assert(qfn.pads.length === 17 && qfn.pads.some((pad) => pad.number === "17"), "exposed pad");
    for (const part of await invoke(page, "own_library_list")) {
      await invoke(page, "own_library_delete", { id: part.id, library: part.library });
    }
  });

  await step("the PDF is read here, and the pages on pins and the package are chosen", async () => {
    await setProvider(serverUrl);
    await menu("Werkzeuge", "Symboleditor");
    await openImport();
    await answerDialogsWith(page, pdf);
    await openImport();
    await form().getByRole("button", { name: "Aus Datenblatt vorschlagen (KI) …" }).click();
    const dialog = page.getByRole("dialog", { name: /Seiten wählen/ });
    await dialog.getByText("Seite 2").waitFor();
    const boxes = dialog.getByRole("checkbox");
    assert((await boxes.count()) === 2, "two pages");
    assert((await boxes.nth(0).isChecked()) && (await boxes.nth(1).isChecked()), "page 1 and the pin page");
    await dialog.getByRole("listitem").filter({ hasText: "Seite 2" }).getByText("Pins", { exact: true }).waitFor();
    assert((await dialog.getByTestId("datasheet-packages").count()) === 0, "one package, no hint");
    assert(chats().length === 0, "reading sends nothing");
    await shot("pages");
    for (const language of ["en-US", "zh-CN", "fr-FR", "de-DE"]) {
      await selectLanguage(page, language);
      await wait(100);
      await assertNoOverflow(page, `pages ${language}`);
    }
  });

  await step("a local model gets exactly the chosen pages and fills the symbol editor", async () => {
    const dialog = page.getByRole("dialog", { name: /Seiten wählen/ });
    await dialog.getByRole("checkbox").nth(0).uncheck();
    await dialog.getByRole("button", { name: "Weiter: Inhalt ansehen" }).click();
    await form().getByText("KI-Vorschlag aus dem Datenblatt, ungeprüft").waitFor({ timeout: 30000 });
    assert(chats().length === 1, `one request, got ${chats().length}`);
    const sent = JSON.parse(chats()[0].body);
    const text = sent.messages.map((m) => m.content).join("\n");
    assert(text.includes("Pin 8 VCC power"), "the pin page went");
    assert(!text.includes("Made-up datasheet"), "the unchosen first page did not");
    assert(!text.includes(pdf) && !text.includes("test-datasheet"), "no file path or name");
    assert((await form().getByLabel("Name", { exact: true }).inputValue()) === "TST358", "name");
    // The pins are in the pin table, the pads in the footprint waiting to be saved with the symbol.
    await page.getByTestId("open-pin-table").click();
    const table = page.getByRole("dialog", { name: "Pin-Tabelle" });
    const rows = table.getByTestId("pin-table").locator("tbody tr");
    assert((await rows.count()) === 8, "eight pins");
    // Pin 8 wherever the symbol put it: VCC, its unknown kind taken as passive.
    const pins = await table.getByTestId("pin-table").evaluate((element) =>
      [...element.querySelectorAll("tbody tr")].map((row) => [...row.querySelectorAll("input, select")].slice(0, 3).map((field) => field.value).join(" ")),
    );
    assert(pins.includes("8 VCC passive"), pins.join(", "));
    await table.getByRole("button", { name: "Abbrechen" }).click();
    await form().getByTestId("pending-footprint").waitFor();
    await form().getByTestId("pending-footprint-path").filter({ hasText: /TST358\.tronicfp$/ }).waitFor();
    await form().getByRole("listitem").filter({ hasText: "Lötflächen aus dem Text übernommen, keine Zeichnung" }).waitFor();
    await form().getByRole("listitem").filter({ hasText: "Unbekannte Pinart, als passiv übernommen: 8: supply" }).waitFor();
    await shot("proposal");
  });

  await step("it is saved only after the user confirms the check, and says where it came from", async () => {
    await form().getByRole("button", { name: "Symbol und Footprint speichern" }).click();
    await form().getByText("Bitte bestätigen Sie zuerst").waitFor();
    assert((await invoke(page, "own_library_list")).length === 0, "nothing saved");
    await form().getByLabel("Ich habe alle Werte mit dem Datenblatt verglichen.").check();
    await form().getByRole("button", { name: "Symbol und Footprint speichern" }).click();
    await form().getByText("„TST358“ ist in der Bibliothek „Eigene Bibliothek“ gespeichert.").waitFor();
    const parts = await invoke(page, "own_library_list");
    assert(parts.length === 1 && parts[0].pins === 8 && parts[0].pads === 8 && parts[0].fromProposal, JSON.stringify(parts));
    await page.getByTestId("symbol-list").getByText("TST358", { exact: true }).waitFor();
    assert((await form().getByTestId("datasheet-cut").count()) === 0, "no cut warning");
  });

  await step("a request the server probably cut is named, with the context of the model", async () => {
    // Ollama at a context of 4096 counts a cut request as about half of it.
    promptTokens = 2050;
    await answerDialogsWith(page, pdf);
    await openImport();
    await form().getByRole("button", { name: "Aus Datenblatt vorschlagen (KI) …" }).click();
    await page.getByRole("dialog", { name: /Seiten wählen/ }).getByRole("button", { name: "Weiter: Inhalt ansehen" }).click();
    await form().getByTestId("datasheet-cut").getByText(/womöglich abgeschnitten.*4096 Tokens/).waitFor({ timeout: 30000 });
    await shot("cut");
    promptTokens = null;
  });

  if (lanAddress) await step("an external provider gets nothing without consent for this one request", async () => {
    await setProvider(`https://${lanAddress}:${externalServer.address().port}`);
    await invoke(page, "part_datasheet_open", { path: pdf });
    const prepared = await invoke(page, "part_datasheet_prepare", { pages: [2], language: "de-DE" });
    assert(prepared.needs_consent === true && prepared.locality === "external", JSON.stringify(prepared));
    for (const consent of ["none", "project"]) {
      const refused = await safeInvoke("part_datasheet_send", { id: prepared.id, consent });
      assert(refused.rejected?.code === "ai.consentRequired", JSON.stringify(refused));
    }
    await wait(500);
    assert(externalConnections === 0, `connections: ${externalConnections}`);
    // The dialog offers only this one request.
    await menu("Werkzeuge", "Symboleditor");
    await openImport();
    await answerDialogsWith(page, pdf);
    await openImport();
    await form().getByRole("button", { name: "Aus Datenblatt vorschlagen (KI) …" }).click();
    await page.getByRole("dialog", { name: /Seiten wählen/ }).getByRole("button", { name: "Weiter: Inhalt ansehen" }).click();
    const consent = page.getByRole("dialog", { name: "Datenblatt an externen Anbieter senden?" });
    await consent.getByTestId("ai-payload").getByText(/Pin 8 VCC power/).waitFor();
    assert((await consent.getByRole("button", { name: "Für dieses Projekt erlauben" }).count()) === 0, "no standing consent");
    await shot("consent");
    await consent.getByRole("button", { name: "Abbrechen" }).click();
    await wait(300);
    assert(externalConnections === 0, "cancel sends nothing");
  });

  await step("the application reported no errors", () => {
    assert(problems.length === 0, problems.join("; "));
  });
} catch (error) {
  if (results.every((result) => result.ok)) console.error(`FAIL  before or between steps\n      ${String(error).slice(0, 1500)}`);
  exitCode = 1;
  await app?.page.screenshot({ path: join(artifacts, "datasheet-failure.png") }).catch(() => undefined);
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
  server.close();
  externalServer.close();
  cleanUp(root);
  cleanUp(dataDir);
}
const passed = results.filter((result) => result.ok).length;
writeFileSync(join(artifacts, "datasheet-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
