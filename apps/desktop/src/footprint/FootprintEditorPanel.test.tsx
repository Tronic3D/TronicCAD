import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../api/backend";
import i18n from "../i18n";
import { FootprintEditorPanel } from "./FootprintEditorPanel";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      pickModelFile: vi.fn(),
      libraries: { writable: vi.fn() },
      schematic: { footprints: vi.fn() },
      footprintEditor: { list: vi.fn(), load: vi.fn(), save: vi.fn(), remove: vi.fn(), group: vi.fn() },
    },
  };
});

const api = vi.mocked(backend, { deep: true });

beforeEach(async () => {
  vi.resetAllMocks();
  api.footprintEditor.list.mockResolvedValue([]);
  api.footprintEditor.group.mockResolvedValue(["two_pad", "smd"]);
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
});
