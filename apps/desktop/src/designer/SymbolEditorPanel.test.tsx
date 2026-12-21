import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend, WritableLibraries } from "../api/backend";
import i18n from "../i18n";
import { SymbolEditorPanel } from "./SymbolEditorPanel";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      pickDirectory: vi.fn(),
      pickModelFile: vi.fn(),
      pickOpenFile: vi.fn(),
      pickSaveFile: vi.fn(),
      ai: { settings: vi.fn(), onText: vi.fn(), cancel: vi.fn() },
      sources: { inspect: vi.fn(), search: vi.fn(), onChanged: vi.fn(async () => () => undefined), base: vi.fn(async () => ({ status: "ready" })) },
      libraries: { writable: vi.fn(), create: vi.fn() },
      schematic: { footprints: vi.fn(), library: vi.fn() },
      symbolEditor: { list: vi.fn(), load: vi.fn(), save: vi.fn(), remove: vi.fn() },
      adopt: { symbol: vi.fn(), footprint: vi.fn() },
      footprintEditor: { list: vi.fn(), load: vi.fn(), save: vi.fn(), remove: vi.fn(), group: vi.fn() },
      designer: { list: vi.fn(), template: vi.fn(), check: vi.fn(), packagePreview: vi.fn(), save: vi.fn(), remove: vi.fn(), importLibrary: vi.fn(), exportLibrary: vi.fn(), datasheet: { onProgress: vi.fn(), store: vi.fn() } },
    },
  };
});

const api = vi.mocked(backend, { deep: true });

const libraries: WritableLibraries = {
  libraries: [
    { key: "own", name: "Eigene", path: "C:\\Docs\\TronicCAD\\Bibliotheken\\Eigene", own: true, present: true },
    { key: "s2", name: "Team", path: "N:\\Team", own: false, present: true },
  ],
  last: "s2",
};

const pad = (number: string, x: number) => ({
  number,
  at: { x, y: 0 },
  size: { x: 1_000_000, y: 1_200_000 },
  shape: "rect" as const,
  drill: null,
  plated: true,
});

beforeEach(async () => {
  vi.resetAllMocks();
  api.ai.settings.mockResolvedValue({ config: null, locality: "local", has_key: false, key_store_available: true });
  api.ai.onText.mockResolvedValue(() => undefined);
  api.designer.list.mockResolvedValue([]);
  api.designer.template.mockResolvedValue([pad("1", -1_000_000), pad("2", 1_000_000)]);
  api.designer.check.mockResolvedValue([]);
  api.libraries.writable.mockResolvedValue(libraries);
  api.symbolEditor.list.mockResolvedValue([]);
  api.footprintEditor.list.mockResolvedValue([]);
  api.schematic.footprints.mockResolvedValue([]);
  api.schematic.library.mockResolvedValue([]);
  api.designer.datasheet.onProgress.mockResolvedValue(() => undefined);
  localStorage.clear();
  await i18n.changeLanguage("de-DE");
});

const dipPins = ["VCC", "A", "B", "GND", "C", "D", "E", "F"].map((name, i) => ({ number: String(i + 1), name, functions: [] }));
const entry = (key: string, title: string) => ({
  key,
  name: `TST ${title}`,
  titles: [title],
  pages: [1],
  pinout: { page: 1, title, arrangement: "dual", pins: dipPins },
  preset: title === "8 PDIP" ? "DIP-8" : "SOIC-8",
  status: "open",
});

describe("the check list of a datasheet", () => {
  it("takes only checked parts into the library and keeps only the rest in the list", async () => {
    localStorage.setItem("troniccad.designer.review", JSON.stringify([entry("a", "8 PDIP"), entry("b", "8 SOIC")]));
    api.designer.save.mockResolvedValue({ id: "own:TST 8 PDIP", tight: [], parts: [] });
    render(<SymbolEditorPanel onSaved={vi.fn()} />);
    const review = await screen.findByTestId("import-review");
    const entries = within(review).getAllByTestId("review-entry");
    expect(entries).toHaveLength(2);
    const take = within(review).getByRole("button", { name: "Geprüfte in die Bibliothek übernehmen (0)" });
    expect(take).toBeDisabled();

    await userEvent.click(within(entries[0]!).getByRole("checkbox", { name: "Geprüft" }));
    await userEvent.click(within(review).getByRole("button", { name: "Geprüfte in die Bibliothek übernehmen (1)" }));
    await waitFor(() => expect(api.designer.save).toHaveBeenCalledTimes(1));
    expect(api.designer.save).toHaveBeenCalledWith(expect.objectContaining({ name: "TST 8 PDIP" }), "s2", false);
    // The saved part leaves the list; the unchecked one stays, also after the designer is opened again.
    await waitFor(() => expect(within(review).getAllByTestId("review-entry")).toHaveLength(1));
    expect(within(review).getByDisplayValue("TST 8 SOIC")).toBeTruthy();
    expect(JSON.parse(localStorage.getItem("troniccad.designer.review") ?? "[]")).toHaveLength(1);
  });

  it("takes footprint and 3D body from the dimension table, and holds a broken table back", async () => {
    const rows = ["A", "A1", "b", "c", "D", "E", "E1", "e", "L"].map((symbol) => ({ symbol, min: null, nom: 1_000_000, max: null }));
    const withTable = {
      ...entry("a", "8 SOIC"),
      dimensions: { source: { page: 2, title: "8-Lead SOIC", inches: false, unitAssumed: false }, rows, density: "nominal" },
    };
    localStorage.setItem("troniccad.designer.review", JSON.stringify([withTable]));
    const dimensions = { family: "gull_wing_dual", pins: 8 };
    api.designer.packagePreview.mockResolvedValue({
      dimensions,
      pattern: { pads: [pad("1", -2_000_000), pad("2", 2_000_000)], bodySize: { x: 3_900_000, y: 4_900_000 }, height: 1_750_000, courtyardMargin: 250_000 },
      meshes: [{ color: [32, 32, 36], mesh: { positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], normals: [] } }],
    });
    api.designer.save.mockResolvedValue({ id: "own:TST 8 SOIC", tight: [], parts: [] });
    render(<SymbolEditorPanel onSaved={vi.fn()} />);
    const review = await screen.findByTestId("import-review");
    await within(review).findByText("Gelesen von Seite 2: 8-Lead SOIC");
    await within(review).findByTestId("package-3d");
    expect(api.designer.packagePreview).toHaveBeenCalledWith("gull_wing_dual", 8, rows, "nominal");
    // A value out of order is marked and the part cannot be ticked.
    const dMin = within(review).getByLabelText("D Min");
    await userEvent.type(dMin, "5");
    await within(review).findByText("Es fehlen Maße, oder Min, Nenn und Max stehen in falscher Reihenfolge.");
    expect(within(review).getByRole("checkbox", { name: "Geprüft" })).toBeDisabled();
    await userEvent.clear(dMin);
    await waitFor(() => expect(within(review).getByRole("checkbox", { name: "Geprüft" })).toBeEnabled());
    // An error of the backend is shown in words.
    api.designer.packagePreview.mockRejectedValueOnce({ code: "package.missing", params: { symbol: "e" } });
    await userEvent.selectOptions(within(review).getByLabelText("Platz für die Pads (IPC-7351)"), "most");
    await within(review).findByText("In der Maßtabelle fehlt e.");
    expect(within(review).getByRole("checkbox", { name: "Geprüft" })).toBeDisabled();
    await userEvent.selectOptions(within(review).getByLabelText("Platz für die Pads (IPC-7351)"), "nominal");
    await waitFor(() => expect(within(review).getByRole("checkbox", { name: "Geprüft" })).toBeEnabled());
    await userEvent.click(within(review).getByRole("checkbox", { name: "Geprüft" }));
    await userEvent.click(within(review).getByRole("button", { name: "Geprüfte in die Bibliothek übernehmen (1)" }));
    await waitFor(() => expect(api.designer.save).toHaveBeenCalledTimes(1));
    const part = api.designer.save.mock.calls[0]![0] as { footprint: { pads: unknown[]; body: { width: number }; package: unknown } };
    expect(part.footprint.pads).toHaveLength(2);
    expect(part.footprint.body.width).toBe(3_900_000);
    expect(part.footprint.package).toEqual({ dimensions, density: "nominal" });
  });

  it("is gone when its last part is removed", async () => {
    localStorage.setItem("troniccad.designer.review", JSON.stringify([entry("a", "8 SOIC")]));
    render(<SymbolEditorPanel onSaved={vi.fn()} />);
    const review = await screen.findByTestId("import-review");
    await userEvent.click(within(review).getByRole("button", { name: "Entfernen" }));
    await waitFor(() => expect(screen.queryByTestId("import-review")).toBeNull());
    expect(localStorage.getItem("troniccad.designer.review")).toBeNull();
  });

  it("loads an entry with its footprint into the editor, and saves both after the footprint path is changed", async () => {
    localStorage.setItem("troniccad.designer.review", JSON.stringify([entry("a", "8 SOIC"), entry("b", "8 PDIP")]));
    api.designer.template.mockResolvedValue([1, 2, 3, 4, 5, 6, 7, 8].map((n) => pad(String(n), n * 2_000_000)));
    api.footprintEditor.save.mockResolvedValue({ id: "own:SOIC eigen", tight: [], footprints: [] });
    api.symbolEditor.save.mockResolvedValue({ id: "own:TST 8 SOIC", symbols: [] });
    render(<SymbolEditorPanel onSaved={vi.fn()} />);
    const review = await screen.findByTestId("import-review");
    await userEvent.click(within(review).getAllByRole("button", { name: "Im Symboleditor bearbeiten" })[0]!);
    expect(screen.getAllByLabelText("Name").some((input) => (input as HTMLInputElement).value === "TST 8 SOIC")).toBe(true);
    await waitFor(() => expect(within(review).getAllByTestId("review-entry")).toHaveLength(1));
    expect(within(review).getByDisplayValue("TST 8 PDIP")).toBeTruthy();
    // The footprint shows where it will be saved; its name and model path can be changed.
    const pending = await screen.findByTestId("pending-footprint");
    await waitFor(() => expect(screen.getByTestId("pending-footprint-path").textContent).toBe("N:\\Team\\footprints\\TST 8 SOIC.tronicfp"));
    const footprintName = within(pending).getByLabelText("Name des Footprints");
    await userEvent.clear(footprintName);
    await userEvent.type(footprintName, "SOIC eigen");
    expect(screen.getByTestId("pending-footprint-path").textContent).toBe("N:\\Team\\footprints\\SOIC eigen.tronicfp");
    await userEvent.type(within(pending).getByTestId("pending-model-path"), "C:\\Modelle\\soic.step");
    await userEvent.click(screen.getByRole("button", { name: "Symbol und Footprint speichern" }));
    await waitFor(() => expect(api.symbolEditor.save).toHaveBeenCalled());
    expect(api.footprintEditor.save).toHaveBeenCalledWith(
      expect.objectContaining({ name: "SOIC eigen", model: { path: "C:\\Modelle\\soic.step", scale: 1, zOffset: 0, offset: [0, 0, 0], rotate: [0, 0, 0] } }),
      "s2",
      false,
    );
    expect(api.symbolEditor.save).toHaveBeenCalledWith(expect.objectContaining({ name: "TST 8 SOIC", footprint: "own:SOIC eigen" }), "s2", false);
    expect(api.designer.save).not.toHaveBeenCalled();
  });
});

describe("the datasheet of a designed part", () => {
  it("is copied into the library when it is a file", async () => {
    await fillIn();
    api.designer.datasheet.store.mockResolvedValue({ path: "N:\\Team\\datasheets\\a.pdf", alreadyThere: false });
    await userEvent.type(screen.getByLabelText("Datenblatt"), "C:\\Daten\\a.pdf");
    await userEvent.click(screen.getByRole("button", { name: "In Bibliothek speichern" }));
    await waitFor(() => expect(api.symbolEditor.save).toHaveBeenCalled());
    expect(api.designer.datasheet.store).toHaveBeenCalledWith("C:\\Daten\\a.pdf", "s2");
    expect(api.symbolEditor.save).toHaveBeenCalledWith(expect.objectContaining({ datasheet: "N:\\Team\\datasheets\\a.pdf" }), "s2", false);
  });

  it("stays a link when it is one", async () => {
    await fillIn();
    await userEvent.type(screen.getByLabelText("Datenblatt"), "https://example.com/a.pdf");
    await userEvent.click(screen.getByRole("button", { name: "In Bibliothek speichern" }));
    await waitFor(() => expect(api.symbolEditor.save).toHaveBeenCalled());
    expect(api.designer.datasheet.store).not.toHaveBeenCalled();
    expect(api.symbolEditor.save).toHaveBeenCalledWith(expect.objectContaining({ datasheet: "https://example.com/a.pdf" }), "s2", false);
  });
});

/** A symbol with a name and one pin, added through the pin table. */
async function fillIn() {
  api.symbolEditor.save.mockResolvedValue({ id: "own:Sensor", symbols: [] });
  render(<SymbolEditorPanel onSaved={vi.fn()} />);
  await userEvent.type(screen.getByLabelText("Name"), "Sensor");
  await userEvent.click(screen.getByTestId("open-pin-table"));
  const dialog = await screen.findByRole("dialog", { name: "Pin-Tabelle" });
  await userEvent.click(within(dialog).getByRole("button", { name: "Pin hinzufügen" }));
  await userEvent.click(within(dialog).getByRole("button", { name: "Übernehmen" }));
}

describe("the library a designed part goes into", () => {
  it("is chosen in a list that starts with the one used last", async () => {
    await fillIn();
    const list = screen.getByTestId<HTMLSelectElement>("designer-library");
    await waitFor(() => expect(list.value).toBe("s2"));
    expect(within(list).getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Eigene Bibliothek",
      "Team",
      "Neue Bibliothek …",
    ]);
    expect(screen.getByTestId("designer-library-path").textContent).toBe("N:\\Team");
    await userEvent.selectOptions(list, "own");
    await userEvent.click(screen.getByRole("button", { name: "In Bibliothek speichern" }));
    expect(api.symbolEditor.save).toHaveBeenCalledWith(expect.objectContaining({ name: "Sensor" }), "own", false);
    expect((await screen.findByRole("status")).textContent).toBe("„Sensor“ ist in der Bibliothek „Eigene Bibliothek“ gespeichert.");
  });

  it("asks before a part of the same name is replaced", async () => {
    await fillIn();
    api.symbolEditor.save.mockRejectedValueOnce({ code: "designer.partExists", params: { name: "Sensor" } });
    await userEvent.click(screen.getByRole("button", { name: "In Bibliothek speichern" }));
    const dialog = await screen.findByRole("dialog", { name: "Bauteil ersetzen?" });
    expect(dialog.textContent).toContain("Projekte, die es verwenden, behalten ihre Kopie.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Ersetzen" }));
    await waitFor(() => expect(api.symbolEditor.save).toHaveBeenLastCalledWith(expect.anything(), "s2", true));
  });

  it("can be a new one, which is set up and then selected", async () => {
    await fillIn();
    api.pickDirectory.mockResolvedValue("D:\\Neu");
    api.sources.inspect.mockResolvedValue({ kind: "empty", name: "Neu", missing: [] });
    const created: WritableLibraries = {
      libraries: [...libraries.libraries, { key: "s3", name: "Neu", path: "D:\\Neu", own: false, present: true }],
      last: "s3",
    };
    api.libraries.create.mockResolvedValue(created);
    const list = screen.getByTestId<HTMLSelectElement>("designer-library");
    await userEvent.selectOptions(list, "Neue Bibliothek …");
    await waitFor(() => expect(api.libraries.create).toHaveBeenCalledWith("D:\\Neu", "Neu"));
    await waitFor(() => expect(list.value).toBe("s3"));
    expect((await screen.findByRole("status")).textContent).toContain("unter Einstellungen → Bibliotheken eingetragen");
  });

  it("is not a KiCad folder", async () => {
    await fillIn();
    api.pickDirectory.mockResolvedValue("C:\\KiCad");
    api.sources.inspect.mockResolvedValue({ kind: "kicad", name: "KiCad", missing: [] });
    await userEvent.selectOptions(screen.getByTestId("designer-library"), "Neue Bibliothek …");
    expect((await screen.findByRole("alert")).textContent).toContain("enthält KiCad-Bibliotheken");
    expect(api.libraries.create).not.toHaveBeenCalled();
  });
});

describe("library files in the part editor", () => {
  it("imports into the chosen library and says what was left out", async () => {
    const user = userEvent.setup();
    api.pickOpenFile.mockResolvedValue("C:\\Austausch\\teile.troniclib");
    api.designer.importLibrary.mockResolvedValue({ imported: 2, existing: ["NE555"], invalid: [], parts: [] });
    render(<SymbolEditorPanel onSaved={vi.fn()} onOpenFootprintEditor={vi.fn()} />);
    await screen.findByTestId("designer-library-path");
    await user.click(screen.getByRole("button", { name: "Importieren …" }));
    await waitFor(() => expect(api.designer.importLibrary).toHaveBeenCalledWith("C:\\Austausch\\teile.troniclib", "s2"));
    expect(api.pickOpenFile).toHaveBeenCalledWith("TronicCAD-Bibliothek", "troniclib");
    expect(await screen.findByText(/Übernommene Bauteile in „Team“: 2\. Schon vorhanden, nicht ersetzt: NE555\./)).toBeInTheDocument();
    // The list shows what came in.
    expect(api.symbolEditor.list).toHaveBeenCalledTimes(2);
  });

  it("exports the chosen library and reports an empty one", async () => {
    const user = userEvent.setup();
    api.pickSaveFile.mockResolvedValue("C:\\Austausch\\team.troniclib");
    api.designer.exportLibrary.mockResolvedValueOnce(3).mockRejectedValueOnce({ code: "designer.nothingToExport", params: {} });
    render(<SymbolEditorPanel onSaved={vi.fn()} onOpenFootprintEditor={vi.fn()} />);
    await screen.findByTestId("designer-library-path");
    await user.click(screen.getByRole("button", { name: "Exportieren …" }));
    expect(await screen.findByText("Exportierte Bauteile: 3, Datei „C:\\Austausch\\team.troniclib“.")).toBeInTheDocument();
    expect(api.designer.exportLibrary).toHaveBeenCalledWith("C:\\Austausch\\team.troniclib", "s2");
    await user.click(screen.getByRole("button", { name: "Exportieren …" }));
    expect(await screen.findByText("Diese Bibliothek enthält noch keine Bauteile zum Exportieren.")).toBeInTheDocument();
  });
});

describe("a symbol of the project edited as one's own", () => {
  const original = {
    id: "lib:LM358",
    name: "LM358",
    category: "lib",
    kind: "part" as const,
    reference_prefix: "U",
    default_value: "LM358",
    description: "Zweifach-OPV",
    graphics: [],
    pins: [{ number: "1", name: "OUT", kind: "output" as const, at: { x: 0, y: 0 }, direction: "right" as const, length: 2_540_000, hide_name: false, hide_number: false }],
    part: { footprint: "lib:SOIC-8", model_3d: null, manufacturer: null, part_number: null, datasheet: null, limits: [] },
    provenance: { source: "lib", author: "", license: "CC-BY-SA-4.0", reviewed: false },
  };

  it("opens as a copy and moves the project onto it once saved", async () => {
    api.symbolEditor.load.mockResolvedValue({ symbol: original, library: null, file: null });
    api.symbolEditor.save.mockResolvedValue({ id: "own:LM358 (eigen)", symbols: [] });
    api.adopt.symbol.mockResolvedValue({ replaced: ["U1"], kept: [{ reference: "U2", reason: "connections" }] });
    const onAdopted = vi.fn();
    render(<SymbolEditorPanel start="lib:LM358" adopt="lib:LM358" onSaved={vi.fn()} onAdopted={onAdopted} />);
    await waitFor(() => expect(screen.getAllByLabelText("Name").some((input) => (input as HTMLInputElement).value === "LM358 (eigen)")).toBe(true));
    expect(screen.getByTestId("adopt-hint").textContent).toContain("lib:LM358");
    await userEvent.click(screen.getByRole("button", { name: "In Bibliothek speichern" }));
    await waitFor(() => expect(api.adopt.symbol).toHaveBeenCalledWith("lib:LM358", "own:LM358 (eigen)"));
    expect(onAdopted).toHaveBeenCalledTimes(1);
    const status = await screen.findByText(/Das Projekt nutzt jetzt die Kopie \(U1\)\./);
    expect(status.textContent).toContain("Diese Teile behalten das Original, weil Pins oder Verbindungen nicht passen: U2.");
    expect(screen.queryByTestId("adopt-hint")).toBeNull();
  });

  it("opens one's own symbol as it is, without moving the project", async () => {
    api.symbolEditor.load.mockResolvedValue({ symbol: { ...original, id: "own:LM358" }, library: "own", file: null });
    api.symbolEditor.save.mockResolvedValue({ id: "own:LM358", symbols: [] });
    render(<SymbolEditorPanel start="own:LM358" adopt="own:LM358" onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getAllByLabelText("Name").some((input) => (input as HTMLInputElement).value === "LM358")).toBe(true));
    expect(screen.queryByTestId("adopt-hint")).toBeNull();
  });
});

describe("a symbol in units", () => {
  it("is opened, changed and saved with its units", async () => {
    const pin = (number: string) => ({ number, name: number, kind: "passive", at: { x: 0, y: 0 }, direction: "right", length: 1_270_000, hide_name: false, hide_number: false });
    const units = [
      { name: "A", graphics: [], pins: [pin("1")], alternate: { graphics: [], pins: [pin("1")] } },
      { name: "B", graphics: [], pins: [pin("2")] },
    ];
    const symbol = { id: "own:Dual", name: "Dual", reference_prefix: "U", default_value: "Dual", description: "", graphics: [], pins: [pin("1"), pin("2")], units, part: {} };
    api.symbolEditor.load.mockResolvedValue({ symbol, library: "own" } as never);
    api.symbolEditor.save.mockResolvedValue({ id: "own:Dual", symbols: [] });
    render(<SymbolEditorPanel onSaved={vi.fn()} start="own:Dual" />);
    const bar = await screen.findByTestId("unit-bar");
    await userEvent.click(await within(bar).findByRole("tab", { name: "B" }));
    await userEvent.click(within(bar).getByRole("button", { name: "Teil kopieren" }));
    expect(within(bar).getAllByRole("tab").map((tab) => tab.textContent)).toEqual(["A", "B", "C"]);
    await userEvent.click(screen.getByRole("button", { name: "In Bibliothek speichern" }));
    await waitFor(() => expect(api.symbolEditor.save).toHaveBeenCalled());
    const spec = api.symbolEditor.save.mock.calls[0]![0];
    expect(spec.units?.map((unit) => [unit.name, unit.pins.map((entry) => entry.number).join()])).toEqual([["A", "1"], ["B", "2"], ["C", "3"]]);
    expect(spec.units?.[0]?.alternate?.pins).toHaveLength(1);
  });
});
