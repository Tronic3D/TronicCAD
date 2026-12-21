// End-to-end test of the board editor: placed and routed with real mouse and
// keyboard input in the real application, checked against backend and files.
// Also records performance numbers for a large board.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { answerDialogsWith, artifacts, assert, assertNoOverflow, cleanUp, invoke, launch, repo, selectLanguage, statusIs, useIsolatedData, wait, projectFolder, openProjectPage, laterMigration } from "./lib.mjs";

const PORT = 9337;
const GRID = 1_270_000;
const MM = 1_000_000;
const SCALE = 10; // Pixels per millimetre on an empty board.
const dataDir = useIsolatedData();
const root = mkdtempSync(join(tmpdir(), "troniccad-pcb-"));
mkdirSync(artifacts, { recursive: true });
const projectPath = join(root, "Platine", "Platine.tronic");
const exportDir = join(root, "fertigung");
mkdirSync(exportDir);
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

const app = await launch(PORT, problems);
const { page } = app;
const shot = (name) => page.screenshot({ path: join(artifacts, `pcb-${name}.png`) });
// After each change, the view as the board editor drew it: it fits the parts after syncing.
const settled = async () => {
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => setTimeout(done, 40))));
  const canvas = page.locator(".editor-canvas");
  const drawn = await canvas.getAttribute("data-camera", { timeout: 2000 }).catch(() => null);
  if (drawn) {
    camera = JSON.parse(drawn);
    // Banners above the canvas come and go and move it.
    canvasBox = (await canvas.boundingBox()) ?? canvasBox;
  }
};
const board = async () => (await invoke(page, "pcb_view")).board;
const part = async (reference) => (await board()).footprints.find((f) => f.reference === reference);
const padOf = async (reference, number) =>
  (await board()).pads.find((pad) => pad.reference === reference && pad.number === number);

let canvasBox;
/** The board editor's view: board origin in the canvas and pixels per millimetre. */
let camera = { ox: 0, oy: 0, scale: SCALE };
/** Screen position of a board position in millimetres, in the view last drawn. */
const screen = (x, y) => ({
  x: canvasBox.x + camera.ox + x * camera.scale,
  y: canvasBox.y + camera.oy + y * camera.scale,
});
async function click(x, y) {
  const p = screen(x, y);
  await page.mouse.move(p.x, p.y);
  await page.mouse.click(p.x, p.y);
  await settled();
}
async function dragTo(from, to) {
  const a = screen(from.x, from.y);
  const b = screen(to.x, to.y);
  await page.mouse.move(a.x, a.y);
  await page.mouse.down();
  await page.mouse.move(b.x, b.y, { steps: 6 });
  await page.mouse.up();
  await settled();
}
const mm = (nm) => nm / MM;

async function schematicCommand(command) {
  return invoke(page, "schematic_apply", { viewSheet: 1, command });
}

let exitCode = 0;
try {
  await step("sets up a project with a schematic", async () => {
    await selectLanguage(page, "de-DE");
    await answerDialogsWith(page, projectFolder(projectPath));
    await page.getByRole("button", { name: /Neues Projekt/ }).click();
    await page.getByLabel("Projektname").fill("Platine");
    await page.getByRole("button", { name: "Auswählen …" }).click();
    await page.getByText(projectFolder(projectPath), { exact: true }).waitFor();
    // The outline is drawn below; the preset outline is checked in ui.mjs.
    await page.getByRole("dialog").getByLabel("Leiterplatte", { exact: true }).selectOption({ label: "Später zeichnen" });
    await page.getByRole("button", { name: "Anlegen" }).click();
    await statusIs(page, "Projekt angelegt");
    const place = (symbol, x, y) => schematicCommand({ type: "place_component", sheet: 1, symbol, at: { x: x * GRID, y: y * GRID } });
    await place("device:resistor", 0, 0);
    await place("device:led", 0, 10);
    await place("supply:5v", 0, -8);
    await place("supply:gnd", 0, 18);
    for (const [a, b] of [[-8, -4], [4, 6], [14, 18]]) {
      await schematicCommand({ type: "add_wires", sheet: 1, points: [{ x: 0, y: a * GRID }, { x: 0, y: b * GRID }] });
    }
  });

  await step("the board module shows the difference to the schematic", async () => {
    await page.getByRole("button", { name: "Leiterplatte" }).click();
    await page.locator(".editor-canvas").waitFor();
    await settled();
    canvasBox = await page.locator(".editor-canvas").boundingBox();
    await page.getByText("Die Platine weicht vom Schaltplan ab (2)").waitFor();
  });

  await step("updating from the schematic brings the parts with their nets", async () => {
    await page.getByRole("button", { name: "Aus Schaltplan aktualisieren" }).click();
    await page.getByRole("dialog").getByText("D1, R1").waitFor();
    await shot("01-sync");
    await page.getByRole("dialog").getByRole("button", { name: "Schließen" }).click();
    await settled();
    canvasBox = await page.locator(".editor-canvas").boundingBox();
    const data = await board();
    assert(data.footprints.length === 2, `${data.footprints.length} parts`);
    assert(data.airwires.length === 1, `${data.airwires.length} airwires`);
    assert(data.airwires[0].net === "Net-D1-1", data.airwires[0].net);
    assert((await padOf("R1", "1")).net === "+5V", "R1.1 net");
    assert((await padOf("D1", "2")).net === "GND", "D1.2 net");
    assert(!(await page.locator(".sync-banner").count()), "banner stays after syncing");
    const again = await invoke(page, "pcb_sync");
    assert(again.report.added.length === 0 && again.report.updated.length === 0, "not idempotent");
  });

  await step("draws the outline with clicks", async () => {
    // Syncing fitted the view to the two parts; zoom out so the outline fits on screen.
    await settled();
    assert(camera.scale > SCALE, `fitted to the parts, scale ${camera.scale}`);
    await page.mouse.move(canvasBox.x + canvasBox.width / 2, canvasBox.y + canvasBox.height / 2);
    while (camera.scale > SCALE) {
      await page.mouse.wheel(0, 120);
      await settled();
    }
    // And pan the board origin to the middle with the middle mouse button.
    const middle = { x: canvasBox.x + canvasBox.width / 2, y: canvasBox.y + canvasBox.height / 2 };
    await page.mouse.move(canvasBox.x + camera.ox, canvasBox.y + camera.oy);
    await page.mouse.down({ button: "middle" });
    await page.mouse.move(middle.x, middle.y, { steps: 5 });
    await page.mouse.up({ button: "middle" });
    await settled();
    assert(Math.abs(canvasBox.x + camera.ox - middle.x) < 2 && Math.abs(canvasBox.y + camera.oy - middle.y) < 2, JSON.stringify(camera));
    await page.getByRole("button", { name: "Platinenumriss (Linien)" }).click();
    for (const [x, y] of [[-25, -20], [5, -20], [5, 20]]) await click(x, y);
    // Closed with a double click on the last corner, which used to add it twice.
    const last = screen(-25, 20);
    await page.mouse.move(last.x, last.y);
    await page.mouse.dblclick(last.x, last.y);
    await settled();
    assert((await page.getByRole("dialog").count()) === 0, "an error dialog appeared");
    const data = await board();
    assert(data.outline.length === 4, `outline ${data.outline.length}`);
    assert(data.outline[0].x === -25 * MM && data.outline[2].y === 20 * MM, JSON.stringify(data.outline[0]));
  });

  await step("draws the outline as a rectangle and by typed size, with its dimensions shown", async () => {
    const corners = (data) => JSON.stringify(data.outline.map((p) => [mm(p.x), mm(p.y)]));
    const expected = JSON.stringify([[-25, -20], [5, -20], [5, 20], [-25, 20]]);
    // Dragged from the bottom right to the top left: the same rectangle.
    await page.getByRole("button", { name: "Platinenumriss (Rechteck aufziehen)" }).click();
    const a = screen(5, 20);
    const b = screen(-25, -20);
    await page.mouse.move(a.x, a.y);
    await page.mouse.down();
    await page.mouse.move(b.x, b.y, { steps: 8 });
    await settled();
    await shot("01b-rectangle-drag");
    await page.mouse.up();
    await settled();
    assert(corners(await board()) === expected, `rectangle ${corners(await board())}`);

    await page.getByRole("button", { name: "Umriss nach Maß …" }).click();
    const dialog = page.getByRole("dialog");
    assert((await dialog.getByLabel("Breite (mm)").inputValue()) === "30", "width of the current outline");
    await dialog.getByLabel("Breite (mm)").fill("0");
    assert(await dialog.getByRole("button", { name: "OK" }).isDisabled(), "a width of 0 is refused");
    await dialog.getByLabel("Breite (mm)").fill("50,5");
    await dialog.getByLabel("Höhe (mm)").fill("40");
    await dialog.getByRole("button", { name: "OK" }).click();
    await settled();
    const sized = (await board()).outline;
    assert(mm(sized[1].x - sized[0].x) === 50.5 && mm(sized[2].y - sized[1].y) === 40, corners({ outline: sized }));
    await shot("01c-dimensions");

    // Back to the outline the following steps expect.
    await page.getByRole("button", { name: "Umriss nach Maß …" }).click();
    await dialog.getByLabel("Breite (mm)").fill("30");
    await dialog.getByRole("button", { name: "OK" }).click();
    await settled();
    assert(corners(await board()) === expected, `restored ${corners(await board())}`);
    assert((await page.getByLabel("Bemaßung anzeigen").isChecked()) === true, "dimensions are shown");
  });

  await step("drags the parts onto the board", async () => {
    await page.keyboard.press("Escape");
    const r1 = await part("R1");
    const d1 = await part("D1");
    await dragTo({ x: mm(r1.at.x), y: mm(r1.at.y) }, { x: -15, y: -5 });
    await dragTo({ x: mm(d1.at.x), y: mm(d1.at.y) }, { x: -5, y: 5 });
    assert((await part("R1")).at.x === -15 * MM, "R1 not moved");
    assert((await part("D1")).at.y === 5 * MM, "D1 not moved");
    await page.keyboard.press("Escape");
    await settled();
  });

  await step("drags the reference of a part off its pads, it goes into the silkscreen, and resets", async () => {
    const d1 = await part("D1");
    const [min, max] = d1.courtyard;
    // The reference sits centred above the courtyard, 1 mm high.
    const from = { x: mm((min.x + max.x) / 2), y: mm(min.y) - 0.7 };
    await dragTo(from, { x: from.x + 6, y: from.y - 3 });
    const moved = await part("D1");
    assert(moved.reference_at, `reference not moved: ${JSON.stringify(moved.reference_at)}`);
    assert(moved.at.x === d1.at.x && moved.at.y === d1.at.y, "the part itself moved");
    await page.screenshot({ path: join(artifacts, "pcb-reference-moved.png") });
    await page.getByRole("button", { name: "Referenz zurücksetzen" }).click();
    await settled();
    assert(!(await part("D1")).reference_at, "reset did not work");
    await page.keyboard.press("Escape");
    await settled();
  });

  await step("rotates and flips a part, undo restores", async () => {
    const r1 = await part("R1");
    await click(mm(r1.at.x), mm(r1.at.y));
    await page.keyboard.press("r");
    await settled();
    assert((await part("R1")).rotation === 90, "not rotated");
    await page.keyboard.press("f");
    await settled();
    assert((await part("R1")).bottom === true, "not flipped");
    assert((await padOf("R1", "1")).layer === 1, "pad not on the bottom layer");
    await page.keyboard.press("Control+z");
    await settled();
    await page.keyboard.press("Control+z");
    await settled();
    const back = await part("R1");
    assert(back.rotation === 0 && back.bottom === false, "undo did not restore");
    await page.keyboard.press("Escape");
    await settled();
  });

  await step("routes across layers with a via and closes the connection", async () => {
    const from = await padOf("R1", "2");
    const to = await padOf("D1", "1");
    await page.keyboard.press("x");
    await click(mm(from.at.x), mm(from.at.y));
    await click(-11, -5); // Straight along the top.
    await page.keyboard.press("v");
    await settled();
    await click(-11, 2);
    await page.keyboard.press("v");
    await settled();
    await click(mm(to.at.x), mm(to.at.y));
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await settled();
    const data = await board();
    const layers = new Set(data.tracks.map((t) => t.layer));
    assert(layers.has(0) && layers.has(1), `layers ${[...layers]}`);
    assert(data.vias.length === 2, `${data.vias.length} vias`);
    assert(data.airwires.length === 0, JSON.stringify(data.airwires));
    assert(data.tracks.every((t) => t.net === "Net-D1-1"), "wrong net on a track");
    assert(data.net_lengths["Net-D1-1"] > 0, "no net length");
    await shot("02-routed");
  });

  await step("a track started in free space does nothing", async () => {
    const before = (await board()).tracks.length;
    await page.keyboard.press("x");
    await click(-20, 15);
    await click(-18, 15);
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    assert((await board()).tracks.length === before, "created copper without a net");
  });

  await step("the design rule check accepts the routed board", async () => {
    await page.getByRole("button", { name: "DRC ausführen" }).first().click();
    await page.locator(".erc-summary").getByText("Keine Befunde.").waitFor();
  });

  await step("a track takes the chosen width and a right-angle corner, with its current shown", async () => {
    const settings = page.getByRole("group", { name: "Neue Leiterbahn" });
    await settings.getByLabel("Breite").selectOption(String(1_000_000));
    await settings.getByLabel("Zulässige Erwärmung").selectOption("20");
    await settings.getByTestId("track-current").filter({ hasText: "2,8 A bei 20 °C" }).waitFor();
    await settings.getByLabel("Ecke").selectOption("90");
    const before = (await board()).tracks.length;
    const from = await padOf("R1", "2");
    // Keys go to the editor, not to the list just used.
    const unfocus = () => page.evaluate(() => document.activeElement?.blur());
    await unfocus();
    await page.keyboard.press("x");
    await click(mm(from.at.x), mm(from.at.y));
    await click(mm(from.at.x) + 4, mm(from.at.y) + 3);
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await settled();
    const added = (await board()).tracks.slice(before);
    assert(added.length === 2, `${added.length} new segments`);
    assert(added.every((t) => t.width === 1_000_000), `widths ${added.map((t) => t.width)}`);
    const [first, second] = added;
    assert(first.a.y === first.b.y && second.a.x === second.b.x, "first along x, then along y");
    // The "/" key goes on to the rounded corner.
    await unfocus();
    await page.keyboard.press("/");
    assert((await settings.getByLabel("Ecke").inputValue()) === "arc", "the key changes the corner");
    await page.keyboard.press("Control+z");
    await settled();
    assert((await board()).tracks.length === before, "undo removes the track");
    await settings.getByLabel("Breite").selectOption("rule");
    await settings.getByLabel("Ecke").selectOption("45");
  });

  await step("draws on the silkscreen and a keepout, which the check reports", async () => {
    const others = page.getByRole("list", { name: "Weitere Lagen" });
    await others.getByRole("button", { name: "Bestückungsdruck oben" }).click();
    const drawing = page.getByRole("group", { name: "Zeichnen" });
    await drawing.getByLabel("Form").selectOption("rect");
    await dragTo({ x: -20, y: 10 }, { x: -16, y: 12 });
    await drawing.getByLabel("Form").selectOption("text");
    await click(-18, 16);
    const dialog = page.getByRole("dialog", { name: "Text auf der Leiterplatte" });
    await dialog.getByLabel("Text").fill("REV A");
    await dialog.getByRole("button", { name: "OK" }).click();
    await settled();
    let drawings = (await board()).drawings;
    assert(drawings.length === 2, `${drawings.length} drawings`);
    assert(drawings.every((d) => d.layer === "silk_top"), "on the top silkscreen");
    assert(drawings[0].shape.kind === "rect" && drawings[1].shape.kind === "text" && drawings[1].shape.text === "REV A", JSON.stringify(drawings));

    // Lines are not offered where only areas make sense.
    await others.getByRole("button", { name: "Sperrfläche" }).click();
    const kinds = await drawing.getByLabel("Form").locator("option").allInnerTexts();
    assert(!kinds.includes("Linie") && !kinds.includes("Text"), kinds.join());
    await drawing.getByLabel("Form").selectOption("rect");
    await dragTo({ x: -12, y: -6 }, { x: -10, y: -4 });
    drawings = (await board()).drawings;
    assert(drawings.length === 3 && drawings[2].layer === "keepout" && drawings[2].filled, JSON.stringify(drawings[2]));
    await page.getByRole("button", { name: "DRC ausführen" }).first().click();
    await page.getByText(/liegt in einer Sperrfläche/).first().waitFor();
    await shot("03-keepout");
    await page.evaluate(() => document.activeElement?.blur());
    await page.keyboard.press("Control+z");
    await settled();
    assert((await board()).drawings.length === 2, "undo removes the keepout");
    await page.getByRole("button", { name: "DRC ausführen" }).first().click();
    await page.locator(".erc-summary").getByText("Keine Befunde.").waitFor();
    // Back to copper: the drawing tool ends.
    await page.locator(".layer-list").first().getByRole("button", { name: "Oben", exact: true }).click();
    assert((await page.getByRole("group", { name: "Zeichnen" }).count()) === 0, "drawing settings are gone");
  });

  await step("draws a copper zone with clicks and it fills around other nets", async () => {
    await page.getByRole("button", { name: "Kupferfläche" }).click();
    // Closed by clicking the first corner again.
    for (const [x, y] of [[-24, -19], [4, -19], [4, 19], [-24, 19], [-24, -19]]) await click(x, y);
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("Netz").selectOption("GND");
    await dialog.getByRole("button", { name: "OK" }).click();
    await settled();
    const data = await board();
    assert(data.zones.length === 1 && data.zones[0].net === "GND" && data.zones[0].layer === 0, JSON.stringify(data.zones));
    assert(data.fills[0].shapes.length >= 1, "no fill");
    assert(data.fills[0].shapes[0].length > 1, "fill has no cut-outs");
    await page.getByRole("button", { name: "DRC ausführen" }).first().click();
    await page.locator(".erc-summary").getByText("Keine Befunde.").waitFor();
    await shot("02b-zone");
    await page.keyboard.press("Escape");
  });

  await step("inside a copper zone a drag draws a selection box, and the zone is taken only at its edge", async () => {
    await page.keyboard.press("s");
    const before = (await board()).zones[0];
    const panel = page.locator(".side-panel");
    await page.getByRole("tab", { name: "Eigenschaften" }).click();
    // Inside the zone, away from parts, tracks and drawings: the zone stays where it is.
    await dragTo({ x: -22, y: -16 }, { x: -18, y: -12 });
    assert(JSON.stringify((await board()).zones[0].outline) === JSON.stringify(before.outline), "the zone moved");
    // A box around the whole board takes everything but the zone, until it is ticked.
    await dragTo({ x: -28, y: -23 }, { x: 8, y: 23 });
    const kinds = panel.getByTestId("selection-kinds");
    await kinds.getByLabel("Kupferflächen (0)").waitFor();
    assert(!(await kinds.getByLabel("Kupferflächen (0)").isChecked()), "zones are off");
    await kinds.getByLabel("Bauteile (2)").waitFor();
    await kinds.getByLabel("Kupferflächen (0)").check();
    await kinds.getByLabel("Kupferflächen (1)").waitFor();
    await shot("02c-box-kinds");
    await kinds.getByLabel("Kupferflächen (1)").uncheck();
    await kinds.getByLabel("Kupferflächen (0)").waitFor();
    // Deleting this selection leaves the zone, which fills the places again.
    const filled = JSON.stringify((await board()).fills[0]);
    // The checkbox has the focus; keys go to the editor only once it is left.
    await page.evaluate(() => document.activeElement?.blur());
    await page.keyboard.press("Delete");
    await settled();
    const after = await board();
    assert(after.zones.length === 1 && after.tracks.length === 0, JSON.stringify({ zones: after.zones.length, tracks: after.tracks.length }));
    assert(JSON.stringify(after.fills[0]) !== filled, "the fill follows at once");
    await page.keyboard.press("Control+z");
    await settled();
    assert((await board()).tracks.length > 0, "undo brings the tracks back");
    // The edge of the zone selects it alone.
    await click(-24, 0);
    await kinds.waitFor({ state: "detached" });
    await panel.getByText("Oben", { exact: true }).waitFor();
    await page.keyboard.press("Escape");
  });

  await step("a part pushed off the board is found and marked", async () => {
    const r1 = await part("R1");
    await page.keyboard.press("s");
    await dragTo({ x: mm(r1.at.x), y: mm(r1.at.y) }, { x: -24, y: -5 });
    await page.getByRole("button", { name: "DRC ausführen" }).first().click();
    await page.locator(".erc-item", { hasText: "R1 liegt nicht vollständig auf der Platine." }).waitFor();
    await page.locator(".erc-item", { hasText: "nicht vollständig auf der Platine" }).click();
    await settled();
    await shot("03-drc-findings");
    await page.keyboard.press("Control+z");
    await settled();
    await page.locator(".review-note", { hasText: "seit dieser Prüfung" }).waitFor();
    await page.getByRole("button", { name: "DRC ausführen" }).first().click();
    await page.locator(".erc-summary").getByText("Keine Befunde.").waitFor();
    await page.keyboard.press("Home");
    await settled();
  });

  await step("the layer count can be changed to every supported value", async () => {
    await page.getByRole("tab", { name: "Regeln" }).click();
    // The count is offered in the layer list and among the rules; both change the same board.
    const select = page.getByRole("complementary", { name: "Lagen" }).getByLabel("Kupferlagen");
    const inRules = page.locator(".side-panel").getByLabel("Kupferlagen");
    for (const [index, layers] of ["4", "6", "8", "2"].entries()) {
      await (index % 2 ? inRules : select).selectOption(layers);
      await settled();
      assert((await select.inputValue()) === layers && (await inRules.inputValue()) === layers, "both lists show the count");
      const data = await board();
      assert(data.copper_layers === Number(layers), `layers ${data.copper_layers}`);
      assert(data.tracks.some((t) => t.layer === Number(layers) - 1), "bottom copper did not follow");
    }
    await page.getByRole("button", { name: /Innen/ }).waitFor({ state: "detached" });
    await select.selectOption("1");
    await page.getByRole("dialog").getByText("liegt Kupfer").waitFor();
    await page.getByRole("dialog").getByRole("button", { name: "Schließen" }).click();
    await settled();
    assert((await board()).copper_layers === 2, "layers changed despite copper");
  });

  await step("rules can be edited and take effect", async () => {
    const field = page.getByLabel("Minimale Bahnbreite (mm)");
    await field.fill("0,3");
    await page.getByRole("button", { name: "Übernehmen" }).click();
    await settled();
    assert((await board()).rules.min_track_width === 300_000, "rule not applied");
    await page.getByRole("button", { name: "DRC ausführen" }).first().click();
    await page.locator(".erc-item", { hasText: "0.250 mm breit" }).first().waitFor();
    await page.getByRole("button", { name: "Rückgängig (Strg+Z)" }).click();
    await settled();
    assert((await board()).rules.min_track_width === 200_000, "undo did not restore the rule");
  });

  await step("a manufacturer profile shows its changes, applies as one step and is named", async () => {
    await page.getByRole("tab", { name: "Regeln" }).click();
    await page.locator(".profile-line", { hasText: "keines" }).waitFor();
    await page.getByRole("button", { name: "Fertigerprofil wählen …" }).click();
    const dialog = page.getByRole("dialog", { name: "Fertigerprofil" });
    for (const name of ["JLCPCB 2L 1 oz", "JLCPCB 4L 1 oz", "PCBWay Standard PCB", "AISLER 2L 35 µm ENIG", "AISLER 4L 35 µm ENIG"]) {
      await dialog.getByRole("button", { name: new RegExp(name) }).waitFor();
    }
    await dialog.getByRole("button", { name: /AISLER 2L 35 µm ENIG/ }).click();
    const row = dialog.locator('tr[data-key="min_clearance"]');
    await row.waitFor();
    assert((await row.textContent()).includes("125 µm / 5 mil"), "the source's words are shown");
    await dialog.getByText("noch nicht von einer Person").waitFor();
    await shot("03-profile");
    await dialog.getByRole("button", { name: "Anwenden" }).click();
    await dialog.waitFor({ state: "detached" });
    await settled();
    const data = await board();
    assert(data.rules.min_clearance === 125_000 && data.rules.min_via_annular_ring === 100_000, JSON.stringify(data.rules));
    await page.locator(".profile-line", { hasText: "AISLER 2L 35 µm ENIG" }).waitFor();
    const report = await invoke(page, "pcb_readiness");
    assert(report.profile?.applied.id === "aisler-2l-35um-enig" && !report.profile.changed, JSON.stringify(report.profile));
    // One step back restores every rule.
    await page.getByRole("button", { name: "Rückgängig (Strg+Z)" }).click();
    await settled();
    assert((await board()).rules.min_clearance === 200_000, "undo did not restore the rules");
    await page.locator(".profile-line", { hasText: "keines" }).waitFor();
  });

  await step("the board's rules become an own profile, which can be deleted again", async () => {
    await page.getByRole("button", { name: "Fertigerprofil wählen …" }).click();
    const dialog = page.getByRole("dialog", { name: "Fertigerprofil" });
    await dialog.getByRole("button", { name: "Aktuelle Regeln als Profil …" }).click();
    await dialog.getByLabel("Name", { exact: true }).fill("Werkstatt");
    await dialog.getByLabel("Fertiger", { exact: true }).fill("Eigen");
    await dialog.getByLabel("Quelle (Webadresse oder Notiz)").fill("Eigene Festlegung");
    await dialog.getByRole("button", { name: "Speichern" }).click();
    await dialog.getByRole("button", { name: /Werkstatt/ }).click();
    await dialog.getByText("Das Profil ändert an dieser Platine nichts.").waitFor();
    await dialog.getByRole("button", { name: "Löschen" }).click();
    await dialog.getByRole("button", { name: "Wirklich löschen?" }).click();
    await dialog.getByText("Noch keine eigenen Profile.").waitFor();
    await dialog.getByRole("button", { name: "Abbrechen" }).click();
  });

  await step("a footprint chosen in the schematic reaches the board", async () => {
    await page.getByRole("button", { name: "Schaltplan", exact: true }).click();
    await page.locator(".editor-canvas").waitFor();
    await settled();
    const view = await invoke(page, "schematic_view", { sheet: 1 });
    const r1 = view.sheet.components.find((c) => c.reference === "R1");
    await schematicCommand({ type: "set_footprint", sheet: 1, id: r1.id, footprint: "chip:1206" });
    await page.getByRole("button", { name: "Leiterplatte" }).click();
    await page.locator(".editor-canvas").waitFor();
    await page.getByText("weicht vom Schaltplan ab").waitFor({ state: "detached" }).catch(() => undefined);
    await page.getByRole("button", { name: "Aus Schaltplan aktualisieren" }).click();
    await page.getByRole("dialog").getByText("Aktualisiert").waitFor();
    await page.getByRole("dialog").getByRole("button", { name: "Schließen" }).click();
    assert((await part("R1")).footprint === "Chip 1206", (await part("R1")).footprint);
  });

  await step("export packs all files into one ZIP, also from the tools menu", async () => {
    const zipDir = join(root, "fertigung-zip");
    mkdirSync(zipDir);
    // The web view's storage is shared between runs, and this test chooses
    // single files below; start from a first export.
    await page.evaluate(() => window.localStorage.removeItem("troniccad.fabPackage"));
    await answerDialogsWith(page, zipDir);
    await page.getByRole("menubar").getByRole("menuitem", { name: "Werkzeuge", exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: "Fertigungsdaten exportieren …", exact: true }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("radio", { name: /ZIP-Archiv/ }).waitFor();
    assert(await dialog.getByRole("radio", { name: /ZIP-Archiv/ }).isChecked(), "ZIP is the default");
    assert((await dialog.getByRole("radio", { name: /tar\.gz/ }).count()) === 0, "no tar.gz on Windows");
    await shot("04-export-format");
    await dialog.getByRole("button", { name: "Ordner wählen …" }).click();
    await page.getByRole("heading", { name: "Fertigungsdaten geschrieben" }).waitFor();
    await dialog.getByText(/Das Archiv .*-gerber\.zip mit \d+ Dateien wurde geschrieben\./).waitFor();
    await dialog.getByRole("button", { name: "Schließen" }).click();
    const packed = readdirSync(zipDir);
    assert(packed.length === 1 && packed[0].endsWith("-gerber.zip"), packed.join());
    const bytes = readFileSync(join(zipDir, packed[0]));
    assert(bytes[0] === 0x50 && bytes[1] === 0x4b, "a ZIP file");
    // Windows' own tar reads ZIP archives too.
    const windowsTar = join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
    const listed = execFileSync(windowsTar, ["-tf", join(zipDir, packed[0])], { encoding: "utf8" });
    assert(listed.includes("copper-l1-top.gbr") && listed.includes("bom.csv"), listed);
  });

  await step("export writes all files and runs the check list first", async () => {
    await answerDialogsWith(page, exportDir);
    const dialog = page.getByRole("dialog");
    const separately = async () => {
      await dialog.getByRole("radio", { name: /Einzelne Dateien/ }).check();
      await dialog.getByRole("button", { name: "Ordner wählen …" }).click();
    };
    // A board ready to order exports without asking.
    const ready = await invoke(page, "pcb_readiness");
    assert(ready.checks.every((check) => check.status === "ok"), JSON.stringify(ready.checks.filter((c) => c.status !== "ok")));
    await page.getByRole("button", { name: "Fertigungsdaten exportieren" }).click();
    await separately();
    await page.getByRole("heading", { name: "Fertigungsdaten geschrieben" }).waitFor();
    await dialog.getByRole("button", { name: "Schließen" }).click();

    // A rule the board breaks: the check list comes first and says where.
    const rules = (await board()).rules;
    await invoke(page, "pcb_apply", { command: { type: "set_rules", rules: { ...rules, min_track_width: 300_000 } } });
    await page.getByRole("button", { name: "Fertigungsdaten exportieren" }).click();
    await page.getByRole("heading", { name: "Prüfliste „bestellbereit“" }).waitFor();
    const drcLine = dialog.locator('.readiness-line[data-check="drc"]');
    assert((await drcLine.getAttribute("data-status")) === "error", "DRC line is red");
    assert((await dialog.locator('.readiness-line[data-check="outline"]').getAttribute("data-status")) === "ok", "outline is green");
    await shot("04-readiness");
    // A finding jumps to its place on the board.
    const before = await page.locator(".editor-canvas").getAttribute("data-camera");
    await drcLine.getByRole("button", { name: /Leiterbahn/ }).first().click();
    await dialog.waitFor({ state: "detached" });
    await page.waitForFunction((camera) => document.querySelector(".editor-canvas")?.getAttribute("data-camera") !== camera, before);
    // Cancelling writes nothing; exporting anyway notes the open lines.
    await page.getByRole("button", { name: "Fertigungsdaten exportieren" }).click();
    await dialog.getByRole("button", { name: "Abbrechen" }).click();
    assert(!readdirSync(exportDir).some((name) => name.endsWith("-readiness.json")), "no note yet");
    await page.getByRole("button", { name: "Fertigungsdaten exportieren" }).click();
    await dialog.getByRole("button", { name: "Trotzdem exportieren" }).click();
    // The last choice is kept.
    assert(await dialog.getByRole("radio", { name: /Einzelne Dateien/ }).isChecked(), "last format kept");
    await dialog.getByRole("button", { name: "Ordner wählen …" }).click();
    await page.getByRole("heading", { name: "Fertigungsdaten geschrieben" }).waitFor();
    await dialog.getByRole("button", { name: "Schließen" }).click();
    await invoke(page, "pcb_apply", { command: { type: "set_rules", rules } });
    const names = readdirSync(exportDir);
    const note = JSON.parse(readFileSync(join(exportDir, names.find((n) => n.endsWith("-readiness.json"))), "utf8"));
    assert(note.exported_despite_open_checks.some((line) => line.check === "drc" && line.status === "error"), JSON.stringify(note));
    for (const suffix of ["copper-l1-top.gbr", "copper-l2-bottom.gbr", "mask-top.gbr", "silk-top.gbr", "paste-top.gbr", "outline.gbr", "plated.drl", "nonplated.drl", "bom.csv", "placement.csv"]) {
      assert(names.some((name) => name.endsWith(suffix)), `missing ${suffix}: ${names}`);
    }
    const top = readFileSync(join(exportDir, names.find((n) => n.endsWith("copper-l1-top.gbr"))), "utf8");
    assert(top.includes("%TF.FileFunction,Copper,L1,Top*%") && top.includes("G36*"), "top layer content");
    assert(readFileSync(join(exportDir, names.find((n) => n.endsWith("bom.csv"))), "utf8").includes("R1"), "BOM");
  });

  await step("the check list from the menu jumps into the schematic", async () => {
    const dialog = page.getByRole("dialog");
    const openList = async () => {
      await page.getByRole("menubar").getByRole("menuitem", { name: "Werkzeuge", exact: true }).click();
      await page.getByRole("menu").getByRole("menuitem", { name: "Prüfliste „bestellbereit“ …", exact: true }).click();
      await page.getByRole("heading", { name: "Prüfliste „bestellbereit“" }).waitFor();
    };
    await openList();
    await dialog.getByText("Alles grün. Die Platine ist bereit für die Bestellung.").waitFor();
    await dialog.getByRole("button", { name: "Schließen" }).click();
    // A part only in the schematic: the line points to it there.
    const placed = await schematicCommand({ type: "place_component", sheet: 1, symbol: "device:resistor", at: { x: 20 * GRID, y: 0 } });
    await openList();
    const syncLine = dialog.locator('.readiness-line[data-check="sync"]');
    assert((await syncLine.getAttribute("data-status")) === "error", "sync line is red");
    await syncLine.getByRole("button").first().click();
    await dialog.waitFor({ state: "detached" });
    await page.locator('.rail-item[aria-current="page"]', { hasText: "Schaltplan" }).waitFor();
    await page.locator(".editor-canvas").waitFor();
    await shot("06-readiness-jump-schematic");
    const id = placed.created[0];
    await schematicCommand({ type: "delete", sheet: 1, ids: [id] });
    await page.getByRole("button", { name: "Leiterplatte" }).click();
    await page.locator(".editor-canvas").waitFor();
  });

  await step("the exported files parse with an independent reader", async () => {
    const python = process.env.TRONICCAD_VERIFY_PYTHON;
    if (!python) {
      console.log("      skipped: TRONICCAD_VERIFY_PYTHON is not set");
      return;
    }
    const script = join(repo, "scripts", "parse_gerber.py");
    const output = execFileSync(python, [script, exportDir], { encoding: "utf8" });
    assert(output.includes("All files parsed"), output);
    // TronicCAD's own reader, used by the Gerber view, sees the same.
    const own = join(root, "own-reader.json");
    execFileSync("cargo", ["run", "-q", "-p", "tronic-gerber", "--example", "summary", "--", exportDir, own], { cwd: repo, encoding: "utf8" });
    const compared = execFileSync(python, [join(repo, "scripts", "gerber_crosscheck.py"), exportDir, own], { encoding: "utf8" });
    assert(compared.includes("Both readers agree"), compared);
  });

  await step("the Gerber view shows the files as written and compares them with the board", async () => {
    const dialog = page.getByRole("dialog", { name: "Gerber-Ansicht" });
    await page.getByRole("menubar").getByRole("menuitem", { name: "Werkzeuge", exact: true }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: "Gerber-Ansicht …", exact: true }).click();
    await dialog.getByTestId("gerber-clean").waitFor();
    const files = readdirSync(exportDir).filter((name) => name.endsWith(".gbr") || name.endsWith(".drl"));
    assert((await dialog.getByRole("checkbox").count()) === files.length, `one line per file: ${files.length}`);
    assert(await dialog.getByRole("checkbox", { name: "Kupfer L1 (oben)" }).isChecked(), "top copper shown");
    assert(!(await dialog.getByRole("checkbox", { name: "Lötstopp oben" }).isChecked()), "mask hidden at first");
    await shot("07-gerber-top");
    await dialog.getByRole("radio", { name: "Von unten" }).click();
    assert((await dialog.locator(".gerber-canvas").getAttribute("data-side")) === "bottom", "seen from below");
    assert(await dialog.getByRole("checkbox", { name: "Bestückungsdruck unten" }).isChecked(), "bottom silkscreen shown");
    // Measure 100 pixels to the right: the distance follows from the scale.
    await dialog.getByRole("button", { name: "Messen" }).click();
    const canvas = dialog.locator(".gerber-canvas");
    const box = await canvas.boundingBox();
    const scale = JSON.parse(await canvas.getAttribute("data-camera")).scale;
    await page.mouse.click(box.x + 200, box.y + 200);
    await page.mouse.click(box.x + 300, box.y + 200);
    const readout = await dialog.getByTestId("gerber-distance").textContent();
    const shown = Number(/Abstand ([\d.]+) mm/.exec(readout)?.[1]);
    assert(Math.abs(shown - 100 / scale) < 0.01, `${readout} at ${scale} px/mm`);
    await shot("07-gerber-bottom-measure");
    await dialog.getByRole("button", { name: "Schließen" }).click();
    await dialog.waitFor({ state: "detached" });

    // From the export it returns to the choice of format.
    await page.getByRole("button", { name: "Fertigungsdaten exportieren" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Gerber-Ansicht …" }).click();
    await dialog.getByTestId("gerber-clean").waitFor();
    await dialog.getByRole("button", { name: "Schließen" }).click();
    await page.getByRole("dialog").getByRole("radio", { name: /ZIP-Archiv/ }).waitFor();
    await page.getByRole("dialog").getByRole("button", { name: "Abbrechen" }).click();
  });

  await step("the board survives saving and reopening", async () => {
    const before = JSON.stringify(await board());
    await page.keyboard.press("Control+s");
    await statusIs(page, "Gespeichert");
    assert(JSON.parse(readFileSync(projectPath, "utf8")).format_version === 4, "format version");
    await page.getByRole("button", { name: "Schließen", exact: true }).click();
    await statusIs(page, "Kein Projekt geöffnet");
    await page.locator(".recent-open", { hasText: "Platine" }).first().click();
    await statusIs(page, "Projekt geöffnet");
    await laterMigration(page);
    assert(JSON.stringify(await board()) === before, "board changed after reopening");
    await page.getByRole("button", { name: "Leiterplatte" }).click();
    await page.locator(".editor-canvas").waitFor();
    await settled();
    await shot("05-reopened");
  });

  for (const [code, heading] of [
    ["en-US", "Layers"],
    ["fr-FR", "Couches"],
    ["zh-CN", "板层"],
    ["de-DE", "Lagen"],
  ]) {
    await step(`the board editor in ${code} has no layout overflow`, async () => {
      await selectLanguage(page, code);
      await page.getByRole("heading", { name: heading, exact: true }).waitFor();
      await settled();
      await assertNoOverflow(page, code);
      await shot(`06-${code}`);
    });
  }

  await step("measures a large board", async () => {
    const perf = await page.evaluate(async ({ MM }) => {
      const call = window.__TAURI_INTERNALS__.invoke;
      const timed = async (command, args) => {
        const start = performance.now();
        const result = await call(command, args);
        return [performance.now() - start, result];
      };
      // 200 x 100 mm with 8 000 track segments in rows on two layers.
      await call("pcb_apply", { command: { type: "set_outline", points: [{ x: -300 * MM, y: -200 * MM }, { x: 300 * MM, y: -200 * MM }, { x: 300 * MM, y: 200 * MM }, { x: -300 * MM, y: 200 * MM }] } });
      for (let row = 0; row < 40; row++) {
        const points = [];
        for (let i = 0; i <= 100; i++) points.push({ x: (-250 + i * 5) * MM, y: (-190 + row * 9) * MM });
        await call("pcb_apply", { command: { type: "add_tracks", net: `N${row}`, layer: row % 2, points, width: 250_000 } });
      }
      for (let row = 0; row < 40; row++) {
        const points = [];
        for (let i = 0; i <= 100; i++) points.push({ x: (-250 + i * 5) * MM, y: (-186 + row * 9) * MM });
        await call("pcb_apply", { command: { type: "add_tracks", net: `M${row}`, layer: row % 2, points, width: 250_000 } });
      }
      const [editMs, edit] = await timed("pcb_apply", { command: { type: "add_via", net: "N0", at: { x: -280 * MM, y: -190 * MM } } });
      const [drcMs] = await timed("pcb_drc");
      const [saveMs] = await timed("project_save", { overwrite: false });
      return { tracks: edit.view.board.tracks.length, editMs, viewBytes: JSON.stringify(edit).length, drcMs, saveMs };
    }, { MM });
    await page.keyboard.press("Home");
    // The editor only sees the new board after a reload of its view.
    await openProjectPage(page);
    await page.getByRole("button", { name: "Leiterplatte" }).click();
    await page.locator(".editor-canvas").waitFor();
    await settled();
    const box = await page.locator(".editor-canvas").boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.evaluate(() => {
      window.__frames = [];
      let last = performance.now();
      const tick = (now) => {
        window.__frames.push(now - last);
        last = now;
        window.__frameRequest = requestAnimationFrame(tick);
      };
      window.__frameRequest = requestAnimationFrame(tick);
    });
    for (let i = 0; i < 60; i++) {
      await page.mouse.wheel(0, i % 2 ? 120 : -120);
      await wait(16);
    }
    const frames = await page.evaluate(() => {
      cancelAnimationFrame(window.__frameRequest);
      return window.__frames.slice(5).sort((a, b) => a - b);
    });
    perf.zoomFrameMedianMs = frames[Math.floor(frames.length / 2)];
    perf.zoomFrameP95Ms = frames[Math.floor(frames.length * 0.95)];
    await shot("07-large");
    writeFileSync(join(artifacts, "pcb-perf.json"), `${JSON.stringify(perf, null, 2)}\n`);
    console.log(`      ${JSON.stringify(perf)}`);
  });

  await step("no errors or CSP violations in the console", async () => {
    assert(problems.length === 0, problems.join(" | "));
  });
} catch {
  await page.screenshot({ path: join(artifacts, "pcb-failure.png") }).catch(() => undefined);
  exitCode = 1;
} finally {
  await app.browser.close().catch(() => undefined);
  try {
    execFileSync("taskkill", ["/PID", String(app.child.pid), "/T", "/F"], { stdio: "ignore" });
  } catch {
    // The process has already ended.
  }
  await wait(600);
  cleanUp(root);
  if (existsSync(dataDir)) cleanUp(dataDir);
}

const passed = results.filter((result) => result.ok).length;
writeFileSync(join(artifacts, "pcb-results.json"), `${JSON.stringify(results, null, 2)}\n`);
console.log(`\n${passed}/${results.length} steps passed`);
process.exit(exitCode);
