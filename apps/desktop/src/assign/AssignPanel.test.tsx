import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../api/backend";
import i18n from "../i18n";
import { AssignPanel } from "./AssignPanel";
import type { AssignFootprint, AssignPart } from "./types";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      assign: { libraries: vi.fn(), footprints: vi.fn(), parts: vi.fn(), apply: vi.fn() },
      footprintEditor: { load: vi.fn() },
    },
  };
});

const api = vi.mocked(backend, { deep: true });

const part = (reference: string, id: number, extra: Partial<AssignPart> = {}): AssignPart => ({
  sheet: 1,
  id,
  reference,
  value: "10k",
  symbol: "device:resistor",
  symbolName: "Widerstand",
  pins: 2,
  filters: ["R_*"],
  footprint: null,
  symbolFootprint: null,
  ...extra,
});
const footprint = (id: string, name: string, pads: number, library = "kicad:Resistor_SMD"): AssignFootprint => ({ id, name, library, pads, mount: "smd", group: null });

const parts = [part("R1", 1), part("R2", 2, { footprint: "chip:0805" }), part("R3", 3)];

beforeEach(async () => {
  vi.resetAllMocks();
  api.assign.libraries.mockResolvedValue([
    { key: "tronic", name: "", kind: "builtin", count: 1 },
    { key: "kicad:Resistor_SMD", name: "Resistor_SMD", kind: "kicad", count: 2 },
  ]);
  api.assign.footprints.mockResolvedValue([
    footprint("kicad:Resistor_SMD:R_0603", "R_0603", 2),
    footprint("kicad:Resistor_SMD:R_0805", "R_0805", 2),
    footprint("chip:0805", "C_0805", 2, "tronic"),
    footprint("kicad:Resistor_SMD:R_Array", "R_Array_4", 8),
  ]);
  api.assign.parts.mockResolvedValue(parts);
  api.footprintEditor.load.mockResolvedValue(null);
  await i18n.changeLanguage("de-DE");
});

describe("the footprint assignment", () => {
  it("lists only fitting footprints, assigns by double-click and jumps to the next part without one", async () => {
    const pending = vi.fn();
    render(<AssignPanel onApplied={vi.fn()} onPending={pending} onError={vi.fn()} />);
    const list = await screen.findByTestId("assign-footprints");
    await waitFor(() => expect(within(list).getAllByRole("button").map((b) => b.querySelector("strong")?.textContent)).toEqual(["R_0603", "R_0805"]));
    // Without the symbol's filter the capacitor-named one fits too; the array never, it has 8 pads.
    await userEvent.click(screen.getByRole("checkbox", { name: "Filter des Symbols" }));
    expect(within(list).getAllByRole("button")).toHaveLength(3);
    await userEvent.click(screen.getByRole("checkbox", { name: "Filter des Symbols" }));
    const rows = within(screen.getByTestId("assign-parts")).getAllByRole("row").slice(1);
    expect(rows[0]?.getAttribute("aria-selected")).toBe("true");
    await userEvent.dblClick(within(list).getByText("R_0805"));
    expect(rows[0]?.textContent).toContain("kicad:Resistor_SMD:R_0805");
    // R2 has a footprint: the selection jumps to R3.
    expect(rows[2]?.getAttribute("aria-selected")).toBe("true");
    expect(pending).toHaveBeenLastCalledWith(true);
  });

  it("fills parts automatically and writes all changes in one go", async () => {
    const applied = vi.fn();
    api.assign.apply.mockResolvedValue([part("R1", 1, { footprint: "kicad:Resistor_SMD:R_0603" }), parts[1]!, part("R3", 3, { footprint: "kicad:Resistor_SMD:R_0603" })]);
    api.assign.footprints.mockResolvedValue([footprint("kicad:Resistor_SMD:R_0603", "R_0603", 2), footprint("kicad:Resistor_SMD:R_Array", "R_Array_4", 8)]);
    render(<AssignPanel onApplied={applied} onPending={vi.fn()} onError={vi.fn()} />);
    await screen.findByText("R3");
    await userEvent.click(screen.getByRole("button", { name: "Automatisch zuweisen" }));
    await userEvent.click(screen.getByRole("button", { name: "Übernehmen (2)" }));
    await waitFor(() => expect(api.assign.apply).toHaveBeenCalledTimes(1));
    expect(api.assign.apply).toHaveBeenCalledWith([
      { sheet: 1, id: 1, footprint: "kicad:Resistor_SMD:R_0603" },
      { sheet: 1, id: 3, footprint: "kicad:Resistor_SMD:R_0603" },
    ]);
    expect(applied).toHaveBeenCalled();
    expect((await screen.findByRole("status")).textContent).toContain("2 Zuweisungen");
  });

  it("removes an assignment and discards changes", async () => {
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    await userEvent.click(await screen.findByText("R2"));
    await userEvent.click(screen.getByRole("button", { name: "Zuweisung entfernen" }));
    expect(screen.getByRole("button", { name: "Übernehmen (1)" })).toBeEnabled();
    await userEvent.click(screen.getByRole("button", { name: "Verwerfen" }));
    expect(screen.getByRole("button", { name: "Übernehmen (0)" })).toBeDisabled();
  });
});
