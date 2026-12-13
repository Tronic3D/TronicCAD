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

  it("previews a part's footprint when the part is chosen, and a clicked one with the assign button", async () => {
    const shape = { pads: [], graphics: [], body: null, mount: "smd", group: "chip" };
    api.footprintEditor.load.mockImplementation(async () => shape as never);
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    // R1 has none: nothing to load yet.
    await screen.findByText("R1");
    expect(api.footprintEditor.load).not.toHaveBeenCalled();
    await userEvent.click(await screen.findByText("R2"));
    await waitFor(() => expect(api.footprintEditor.load).toHaveBeenLastCalledWith("chip:0805"));
    const details = await screen.findByTestId("assign-details");
    expect(details.textContent).toContain("chip:0805");
    expect(screen.getByTestId("assign-current").textContent).toContain("R2");
    expect(screen.queryByRole("button", { name: "R2 zuweisen" })).toBeNull();
    // Clicking a footprint on the right previews that one and offers to assign it.
    await userEvent.click(within(screen.getByTestId("assign-footprints")).getByText("R_0603"));
    await waitFor(() => expect(api.footprintEditor.load).toHaveBeenLastCalledWith("kicad:Resistor_SMD:R_0603"));
    expect(await screen.findByRole("button", { name: "R2 zuweisen" })).toBeEnabled();
    expect(screen.getByTestId("assign-details").textContent).toContain("R_0603");
  });

  it("shows a clicked footprint on the right even when the part already has it", async () => {
    api.footprintEditor.load.mockImplementation(async () => ({ pads: [], graphics: [], body: null, mount: "smd", group: "chip" }) as never);
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    await userEvent.click(await screen.findByText("R2"));
    // The symbol's filter keeps to resistor footprints; off, the part's own one is listed too.
    await userEvent.click(screen.getByRole("checkbox", { name: "Filter des Symbols" }));
    await userEvent.click(within(screen.getByTestId("assign-footprints")).getByText("C_0805"));
    const candidate = screen.getByTestId("assign-candidate");
    await waitFor(() => expect(within(candidate).getAllByRole("img")).toHaveLength(2));
    expect(candidate.textContent).toContain("chip:0805");
    expect(candidate.textContent).toContain("schon zugewiesen");
    // Nothing to assign: it is the same footprint.
    expect(screen.queryByRole("button", { name: "R2 zuweisen" })).toBeNull();
    expect(screen.getByTestId("assign-current").textContent).toContain("R2");
  });

  it("names a footprint kept only in the project as such", async () => {
    api.assign.parts.mockResolvedValue([part("R1", 1, { footprint: "lfs:eigen" })]);
    api.footprintEditor.load.mockImplementation(async () => ({ pads: [], graphics: [], body: null, mount: "smd", group: "chip" }) as never);
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    const details = await screen.findByTestId("assign-details");
    expect(details.textContent).toContain("lfs:eigen");
    expect(details.textContent).toContain("Nur im Projekt");
  });

  it("says so when a footprint has no preview, instead of an empty frame", async () => {
    api.footprintEditor.load.mockRejectedValue({ code: "footprint.notFound", params: {} });
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    await userEvent.click(await screen.findByText("R2"));
    const assigned = screen.getByTestId("assign-assigned");
    await waitFor(() => expect(assigned.textContent).toContain("Für diesen Footprint gibt es keine Vorschau."));
    expect(within(assigned).queryAllByRole("img")).toHaveLength(0);
    // The right side has nothing to compare yet, which is not "no preview".
    expect(screen.getByTestId("assign-candidate").textContent).not.toContain("keine Vorschau");
  });

  it("shows the assigned footprint and the clicked one side by side", async () => {
    api.footprintEditor.load.mockImplementation(async () => ({ pads: [], graphics: [], body: null, mount: "smd", group: "chip" }) as never);
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    await userEvent.click(await screen.findByText("R2"));
    const assigned = screen.getByTestId("assign-assigned");
    const candidate = screen.getByTestId("assign-candidate");
    await waitFor(() => expect(within(assigned).getAllByRole("img").length).toBe(2));
    expect(assigned.textContent).toContain("chip:0805");
    // Nothing clicked yet: the right side asks for one and shows no pictures.
    expect(candidate.textContent).toContain("Rechts einen passenden Footprint anklicken");
    expect(within(candidate).queryAllByRole("img")).toHaveLength(0);
    await userEvent.click(within(screen.getByTestId("assign-footprints")).getByText("R_0603"));
    await waitFor(() => expect(within(candidate).getAllByRole("img").length).toBe(2));
    expect(candidate.textContent).toContain("kicad:Resistor_SMD:R_0603");
    // The assigned one stays on the left for comparison.
    expect(assigned.textContent).toContain("chip:0805");
    expect(within(assigned).getAllByRole("img")).toHaveLength(2);
    expect(api.footprintEditor.load).toHaveBeenCalledWith("chip:0805");
    expect(api.footprintEditor.load).toHaveBeenCalledWith("kicad:Resistor_SMD:R_0603");
  });
});
