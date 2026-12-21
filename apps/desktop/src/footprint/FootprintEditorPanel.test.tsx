import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../api/backend";
import i18n from "../i18n";
import { FootprintEditorPanel, readPlacement, turnedQuarter } from "./FootprintEditorPanel";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      pickModelFile: vi.fn(),
      libraries: { writable: vi.fn() },
      schematic: { footprints: vi.fn() },
      footprintEditor: { list: vi.fn(), load: vi.fn(), save: vi.fn(), remove: vi.fn(), group: vi.fn(), preview: vi.fn() },
      adopt: { symbol: vi.fn(), footprint: vi.fn() },
    },
  };
});

const api = vi.mocked(backend, { deep: true });

beforeEach(async () => {
  vi.resetAllMocks();
  api.footprintEditor.list.mockResolvedValue([]);
  api.footprintEditor.group.mockResolvedValue(["two_pad", "smd"]);
  api.footprintEditor.preview.mockRejectedValue(new Error("no preview in tests"));
  api.schematic.footprints.mockResolvedValue([]);
  api.libraries.writable.mockResolvedValue({ libraries: [{ key: "own", name: "Eigene", path: "C:\\Eigene", own: true, present: true }], last: "own" });
  await i18n.changeLanguage("de-DE");
});

/** A click at the centre of the drawing area: the origin. */
function clickCanvas(x = 320, y = 220) {
  const canvas = screen.getByTestId("footprint-canvas").querySelector("canvas");
  if (!canvas) throw new Error("no canvas");
  fireEvent.pointerDown(canvas, { button: 0, clientX: x, clientY: y });
  fireEvent.pointerUp(canvas, { button: 0, clientX: x, clientY: y });
}

describe("the footprint editor", () => {
  it("names every tool and places pads of the chosen mount", async () => {
    render(<FootprintEditorPanel onSaved={vi.fn()} />);
    const toolbar = screen.getByRole("toolbar");
    for (const name of ["Auswählen", "Pad", "Linie", "Rechteck", "Kreis", "Bogen", "Fläche", "Text", "Ursprung", "Messen"]) {
      expect(toolbar.contains(screen.getByRole("button", { name }))).toBe(true);
    }
    await userEvent.click(screen.getByRole("button", { name: "Pad" }));
    clickCanvas();
    clickCanvas(400, 220);
    // The second pad is selected; its properties are on the right.
    const pad = await screen.findByRole("group", { name: "Pad" });
    expect(within(pad).getByLabelText<HTMLInputElement>("Nr.").value).toBe("2");
    expect(within(pad).getByLabelText<HTMLSelectElement>("Art").value).toBe("smd");
    await waitFor(() => expect(screen.getByTestId("footprint-group").textContent).toContain("Zwei Pads (Chip, SOD)"));
  });

  it("asks before converting pads to THT and saves pads and drawing", async () => {
    api.footprintEditor.save.mockResolvedValue({ id: "own:Test", tight: [], footprints: [] });
    render(<FootprintEditorPanel onSaved={vi.fn()} />);
    await userEvent.type(screen.getByLabelText("Name"), "Test");
    // The rectangle first: the view fits the first drawing, which moves the scale.
    await userEvent.click(screen.getByRole("button", { name: "Rechteck" }));
    clickCanvas(280, 180);
    clickCanvas(360, 260);
    await userEvent.click(screen.getByRole("button", { name: "Pad" }));
    clickCanvas();
    await userEvent.click(screen.getByRole("radio", { name: "THT" }));
    const dialog = await screen.findByRole("dialog", { name: "Pads umstellen?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Pads umstellen" }));
    await userEvent.click(screen.getByRole("button", { name: "Footprint speichern" }));
    await waitFor(() => expect(api.footprintEditor.save).toHaveBeenCalled());
    const [spec, library, replace] = api.footprintEditor.save.mock.calls[0]!;
    expect(library).toBe("own");
    expect(replace).toBe(false);
    expect(spec.pads).toHaveLength(1);
    expect(spec.pads[0]?.drill).toBe(600_000);
    expect(spec.graphics).toEqual([{ layer: "silk", width: 120_000, shape: { type: "rect", a: { x: -1_000_000, y: -1_000_000 }, b: { x: 1_000_000, y: 1_000_000 }, filled: false } }]);
    expect(await screen.findByRole("status")).toBeTruthy();
  });

  it("asks before a footprint of the same name is replaced", async () => {
    api.footprintEditor.save.mockRejectedValueOnce({ code: "designer.footprintExists", params: { name: "Test" } });
    api.footprintEditor.save.mockResolvedValueOnce({ id: "own:Test", tight: [], footprints: [] });
    render(<FootprintEditorPanel onSaved={vi.fn()} />);
    await userEvent.type(screen.getByLabelText("Name"), "Test");
    await userEvent.click(screen.getByRole("button", { name: "Pad" }));
    clickCanvas();
    await userEvent.click(screen.getByRole("button", { name: "Footprint speichern" }));
    const dialog = await screen.findByRole("dialog", { name: "Bauteil ersetzen?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Ersetzen" }));
    await waitFor(() => expect(api.footprintEditor.save).toHaveBeenLastCalledWith(expect.anything(), "own", true));
  });

  it("opens a library footprint with its model placed and saves the turn", async () => {
    api.footprintEditor.load.mockResolvedValue({
      id: "lib:SOIC-8",
      name: "SOIC-8",
      library: null,
      file: null,
      pads: [{ number: "1", at: { x: 0, y: 0 }, size: { x: 600_000, y: 1_500_000 }, shape: "rect", drill: null, plated: true }],
      graphics: [],
      body: { width: 3_900_000, length: 4_900_000, height: 1_500_000, color: [32, 32, 36] },
      hasBody: false,
      shapedBody: false,
      model: { path: "C:\\Bibliothek\\3dmodels\\SOIC-8.step.gz", scale: 1, zOffset: 0, offset: [0, 0, 0.1], rotate: [0, 0, 0] },
      group: "soic",
      mount: "smd",
    });
    api.footprintEditor.save.mockResolvedValue({ id: "own:SOIC-8 Kopie", tight: [], footprints: [] });
    render(<FootprintEditorPanel start="lib:SOIC-8" onSaved={vi.fn()} />);
    const offset = await screen.findByTestId("footprint-model-offset");
    expect(within(offset).getByLabelText<HTMLInputElement>("Verschieben Z (mm)").value).toBe("0.1");
    const rotate = screen.getByTestId("footprint-model-rotate");
    await userEvent.click(within(rotate).getByRole("button", { name: "90° um Z drehen" }));
    expect(within(rotate).getByLabelText<HTMLInputElement>("Drehen um Z (°)").value).toBe("90");
    // The preview asks for the turned model.
    await waitFor(() => expect(api.footprintEditor.preview).toHaveBeenLastCalledWith(expect.objectContaining({ model: expect.objectContaining({ rotate: [0, 0, 90] }) })));
    await userEvent.click(screen.getByRole("button", { name: "Footprint speichern" }));
    await waitFor(() => expect(api.footprintEditor.save).toHaveBeenCalled());
    const [spec] = api.footprintEditor.save.mock.calls[0]!;
    expect(spec.model).toEqual({ path: "C:\\Bibliothek\\3dmodels\\SOIC-8.step.gz", scale: 1, zOffset: 0, offset: [0, 0, 0.1], rotate: [0, 0, 90] });
  });

  it("moves the project onto the saved copy of its footprint, once", async () => {
    api.footprintEditor.load.mockResolvedValue({
      id: "lib:R_0805",
      name: "R_0805",
      library: null,
      file: null,
      pads: [{ number: "1", at: { x: 0, y: 0 }, size: { x: 1_000_000, y: 1_200_000 }, shape: "rect", drill: null, plated: true }],
      graphics: [],
      body: { width: 2_000_000, length: 1_250_000, height: 600_000, color: [20, 20, 20] },
      hasBody: false,
      shapedBody: false,
      model: null,
      group: "two_pad",
      mount: "smd",
    });
    api.footprintEditor.save.mockResolvedValue({ id: "own:R_0805 (eigen)", tight: [], footprints: [] });
    api.adopt.footprint.mockResolvedValue({ replaced: ["R1", "R2"], kept: [] });
    const onAdopted = vi.fn();
    render(<FootprintEditorPanel start="lib:R_0805" adopt="lib:R_0805" onSaved={vi.fn()} onAdopted={onAdopted} />);
    expect((await screen.findByTestId("adopt-hint")).textContent).toContain("lib:R_0805");
    await waitFor(() => expect(screen.getByLabelText<HTMLInputElement>("Name").value).toBe("R_0805 (eigen)"));
    await userEvent.click(screen.getByRole("button", { name: "Footprint speichern" }));
    await waitFor(() => expect(api.adopt.footprint).toHaveBeenCalledWith("lib:R_0805", "own:R_0805 (eigen)"));
    expect(onAdopted).toHaveBeenCalledTimes(1);
    expect((await screen.findByRole("status")).textContent).toContain("Das Projekt nutzt jetzt die Kopie (R1, R2). Die Leiterplatte übernimmt den Footprint mit „Aus Schaltplan aktualisieren“.");
    expect(screen.queryByTestId("adopt-hint")).toBeNull();
    // Saving again changes only the own footprint.
    await userEvent.click(screen.getByRole("button", { name: "Footprint speichern" }));
    await waitFor(() => expect(api.footprintEditor.save).toHaveBeenCalledTimes(2));
    expect(api.adopt.footprint).toHaveBeenCalledTimes(1);
  });

  it("does not move the project for one's own footprint", async () => {
    render(<FootprintEditorPanel start={null} adopt="own:Mein" onSaved={vi.fn()} />);
    await screen.findByRole("toolbar");
    expect(screen.queryByTestId("adopt-hint")).toBeNull();
  });

  it("reads the placement only when every number is one", () => {
    const fields = { path: "a.step", scale: "1", zOffset: "0", offset: ["0,5", "-1", "0"] as [string, string, string], rotate: ["0", "0", "270"] as [string, string, string] };
    expect(readPlacement(fields)).toEqual({ path: "a.step", scale: 1, zOffset: 0, offset: [0.5, -1, 0], rotate: [0, 0, 270] });
    expect(readPlacement({ ...fields, offset: ["x", "0", "0"] })).toBeNull();
    expect(readPlacement({ ...fields, scale: "0" })).toBeNull();
    expect(readPlacement({ ...fields, rotate: ["0", "0", "5000"] })).toBeNull();
    // A quarter turn more, back to 0 after 270.
    expect(turnedQuarter(fields).rotate).toEqual(["0", "0", "0"]);
  });
});
