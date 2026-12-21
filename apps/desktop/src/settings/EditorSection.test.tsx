import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend, EditorView } from "../api/backend";
import { formatGrid, GRID_CHOICES, pinsOnGrid } from "../components/grid";
import i18n from "../i18n";
import { EditorSection } from "./EditorSection";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      setSetting: vi.fn(),
      frame: { defaultFrame: vi.fn(), templates: vi.fn(), create: vi.fn(), setDefaultFrame: vi.fn() },
    },
  };
});

const api = vi.mocked(backend, { deep: true });
const MM = 1_000_000;
const block = (name: string) => ({ name, size: { x: 180 * MM, y: 40 * MM }, lines: [], texts: [], logo: null });
const schematic: EditorView = { gridUnit: "mil", grid: 1_270_000, crosshair: "small", crosshairAlways: true };

beforeEach(async () => {
  vi.resetAllMocks();
  api.setSetting.mockResolvedValue(undefined);
  api.frame.templates.mockResolvedValue([block("ISO 7200"), block("ANSI")]);
  api.frame.defaultFrame.mockResolvedValue({ format: { size: "a4", orientation: "landscape" }, template: block("ISO 7200"), values: {}, logo: null });
  api.frame.setDefaultFrame.mockImplementation(async (frame) => frame);
  await i18n.changeLanguage("de-DE");
});

describe("grid sizes", () => {
  it("are named in the chosen unit and warn when pins leave the grid", () => {
    expect(formatGrid(1_270_000, "mil", "de-DE")).toBe("50 mil");
    expect(formatGrid(1_270_000, "mm", "de-DE")).toBe("1,27 mm");
    expect(pinsOnGrid(1_270_000)).toBe(true);
    expect(pinsOnGrid(254_000)).toBe(true);
    expect(pinsOnGrid(2_540_000)).toBe(false);
    expect(pinsOnGrid(1_000_000)).toBe(false);
    expect(GRID_CHOICES.schematic.mil).toContain(1_270_000);
  });
});

describe("the editor settings", () => {
  it("stores grid, unit and crosshair of the schematic editor", async () => {
    const onChanged = vi.fn();
    const { rerender } = render(<EditorSection editor="schematic" view={schematic} onChanged={onChanged} onFailure={vi.fn()} />);
    await userEvent.selectOptions(screen.getByLabelText("Rastergröße"), "254000");
    expect(api.setSetting).toHaveBeenCalledWith("schematic_grid", "254000");
    await userEvent.click(screen.getByLabelText("Fensterfüllendes Fadenkreuz"));
    expect(api.setSetting).toHaveBeenCalledWith("schematic_crosshair", "full");
    await userEvent.click(screen.getByLabelText("Fadenkreuz immer anzeigen"));
    expect(api.setSetting).toHaveBeenCalledWith("schematic_crosshair_always", "false");
    // Millimetres: the grid moves to the nearest size of that unit.
    await userEvent.click(screen.getByLabelText("Millimeter"));
    // 10 mil was chosen just before: 0,25 mm is nearest.
    await waitFor(() => expect(api.setSetting).toHaveBeenCalledWith("schematic_grid", "250000"));
    expect(onChanged).toHaveBeenCalled();
    rerender(<EditorSection editor="schematic" view={{ ...schematic, gridUnit: "mm", grid: 1_000_000 }} onChanged={onChanged} onFailure={vi.fn()} />);
    expect(screen.getByText(/Pins neben dem Raster/)).toBeTruthy();
  });

  it("keeps a size chosen while the new unit is still being saved", async () => {
    // Reported by the end-to-end test: mm clicked, 0,1 mm chosen at once, and the
    // late nearest size (1 mm) overwrote the choice.
    let release: () => void = () => {};
    api.setSetting.mockImplementation((key) => (key === "schematic_grid_unit" ? new Promise<void>((done) => (release = done)) : Promise.resolve()));
    render(<EditorSection editor="schematic" view={schematic} onChanged={vi.fn()} onFailure={vi.fn()} />);
    await userEvent.click(screen.getByLabelText("Millimeter"));
    await userEvent.selectOptions(screen.getByLabelText("Rastergröße"), "100000");
    release();
    await waitFor(() => expect(api.setSetting).toHaveBeenCalledWith("schematic_grid_unit", "mm"));
    await new Promise((done) => setTimeout(done, 0));
    const grids = api.setSetting.mock.calls.filter(([key]) => key === "schematic_grid").map(([, value]) => value);
    expect(grids.at(-1)).toBe("100000");
    expect(screen.getByLabelText("Rastergröße")).toHaveValue("100000");
  });

  it("chooses the frame for new projects, or none", async () => {
    render(<EditorSection editor="schematic" view={schematic} onChanged={vi.fn()} onFailure={vi.fn()} />);
    const choice = await screen.findByLabelText("Zeichnungsrahmen");
    expect(choice).toHaveValue("builtin:0");
    await userEvent.selectOptions(choice, "none");
    await waitFor(() => expect(api.frame.setDefaultFrame).toHaveBeenCalledWith(null));
    expect(await screen.findByText("Neue Projekte beginnen ohne Rahmen.")).toBeTruthy();
  });

  it("has no frame for the board editor", () => {
    render(<EditorSection editor="pcb" view={{ ...schematic, gridUnit: "mm", grid: 500_000 }} onChanged={vi.fn()} onFailure={vi.fn()} />);
    expect(screen.queryByLabelText("Zeichnungsrahmen")).toBeNull();
    expect(screen.queryByText(/Pins neben dem Raster/)).toBeNull();
  });
});
