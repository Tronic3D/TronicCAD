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
      footprintEditor: { load: vi.fn(), preview: vi.fn() },
      sources: { onChanged: vi.fn() },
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
const footprint = (id: string, name: string, pads: number, library = "kicad:Resistor_SMD", category = "Resistor_SMD"): AssignFootprint => ({ id, name, library, category, pads, mount: "smd", group: null });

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
  api.sources.onChanged.mockImplementation(async (handler) => {
    changed = handler;
    return () => undefined;
  });
  await i18n.changeLanguage("de-DE");
});

let changed: () => void = () => undefined;

describe("the footprint assignment", () => {
  it("offers a capacitor of an older project the capacitors, finds them by search and follows the library once it is ready", async () => {
    // C1 of an older project: a built-in symbol without footprint filters.
    api.assign.parts.mockResolvedValue([part("C1", 1, { symbol: "device:capacitor", symbolName: "Kondensator", filters: [] })]);
    api.assign.footprints.mockResolvedValue([]);
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    const list = await screen.findByTestId("assign-footprints");
    await screen.findByText("Kein Footprint passt zu den Filtern.");
    // The TronicCAD library becomes ready after the start.
    api.assign.footprints.mockResolvedValue([
      footprint("lib:C_1206_3216Metric", "C_1206_3216Metric", 2, "tronic", "Capacitor_SMD"),
      footprint("lib:AMASS_XT30PW-F", "AMASS_XT30PW-F_1x02_P2.50mm_Horizontal", 2, "tronic", "Connector_AMASS"),
      footprint("lib:C_0805_2012Metric", "C_0805_2012Metric", 2, "tronic", "Capacitor_SMD"),
      footprint("lib:C_Disc_D3.0mm", "C_Disc_D3.0mm", 2, "tronic", "Capacitor_THT"),
      footprint("lib:R_0805_2012Metric", "R_0805_2012Metric", 2, "tronic", "Resistor_SMD"),
    ]);
    changed();
    await within(list).findByText("C_0805_2012Metric");
    const names = () => within(list).getAllByRole("option").map((button) => button.querySelector("strong")?.textContent);
    expect(names()).toEqual(["C_0805_2012Metric", "C_1206_3216Metric", "C_Disc_D3.0mm"]);
    expect(screen.getByLabelText("Kategorie C – Kondensatoren")).toBeChecked();
    await userEvent.type(screen.getByLabelText("Suchen …"), "0805");
    await waitFor(() => expect(names()).toEqual(["C_0805_2012Metric"]));
    await userEvent.clear(screen.getByLabelText("Suchen …"));
    await userEvent.type(screen.getByLabelText("Suchen …"), "kondensator tht");
    await waitFor(() => expect(names()).toEqual(["C_Disc_D3.0mm"]));
    // Without the category, every footprint with two pads.
    await userEvent.clear(screen.getByLabelText("Suchen …"));
    await userEvent.click(screen.getByLabelText("Kategorie C – Kondensatoren"));
    await waitFor(() => expect(names()).toHaveLength(5));
  });

  it("lists only fitting footprints, assigns by double-click and jumps to the next part without one", async () => {
    const pending = vi.fn();
    render(<AssignPanel onApplied={vi.fn()} onPending={pending} onError={vi.fn()} />);
    const list = await screen.findByTestId("assign-footprints");
    await waitFor(() => expect(within(list).getAllByRole("option").map((b) => b.querySelector("strong")?.textContent)).toEqual(["R_0603", "R_0805"]));
    // Without the symbol's filter the capacitor-named one fits too; the array never, it has 8 pads.
    await userEvent.click(screen.getByRole("checkbox", { name: "Filter des Symbols" }));
    expect(within(list).getAllByRole("option")).toHaveLength(3);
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

  it("removes the assignments of several ticked parts, or of all, at once", async () => {
    api.assign.parts.mockResolvedValue([part("R1", 1, { footprint: "a" }), part("R2", 2, { footprint: "b" }), part("R3", 3, { footprint: "c" }), part("R4", 4)]);
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    await screen.findByText("R4");
    await userEvent.click(screen.getByRole("checkbox", { name: "R1 auswählen" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "R3 auswählen" }));
    await userEvent.click(screen.getByRole("button", { name: "Zuweisungen entfernen (2)" }));
    expect(screen.getByRole("button", { name: "Übernehmen (2)" })).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "R1 auswählen" })).not.toBeChecked();
    // All: R4 has none of its own, so three go.
    await userEvent.click(screen.getByRole("checkbox", { name: "Alle Bauteile auswählen" }));
    await userEvent.click(screen.getByRole("button", { name: "Zuweisungen entfernen (1)" }));
    expect(screen.getByRole("button", { name: "Übernehmen (3)" })).toBeEnabled();
  });

  const rowsOf = () => within(screen.getByTestId("assign-parts")).getAllByRole("row").slice(1);
  const selected = () => rowsOf().filter((row) => row.getAttribute("aria-selected") === "true").map((row) => row.children[1]?.textContent);
  const chosen = () => within(screen.getByTestId("assign-footprints")).queryAllByRole("option").find((option) => option.getAttribute("aria-selected") === "true")?.querySelector("strong")?.textContent;
  const four = () => [part("R1", 1), part("R2", 2), part("R3", 3), part("R4", 4)];

  it("assigns one footprint to several parts chosen with Ctrl and Shift", async () => {
    api.assign.parts.mockResolvedValue(four());
    api.footprintEditor.load.mockImplementation(async () => ({ pads: [], graphics: [], body: null, mount: "smd", group: "chip" }) as never);
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    const user = userEvent.setup();
    await user.click(await screen.findByText("R1"));
    await user.keyboard("{Control>}");
    await user.click(screen.getByText("R3"));
    await user.keyboard("{/Control}");
    expect(selected()).toEqual(["R1", "R3"]);
    await user.click(within(screen.getByTestId("assign-footprints")).getByText("R_0805"));
    await user.click(await screen.findByRole("button", { name: "2 Bauteilen zuweisen" }));
    expect(rowsOf().map((row) => row.textContent?.includes("R_0805"))).toEqual([true, false, true, false]);
    // On to a part without a footprint, with nothing else chosen.
    expect(selected()).toEqual(["R4"]);
    // A range with Shift, and a plain click ends it.
    await user.click(screen.getByText("R2"));
    await user.keyboard("{Shift>}");
    await user.click(screen.getByText("R4"));
    await user.keyboard("{/Shift}");
    expect(selected()).toEqual(["R2", "R3", "R4"]);
    await user.click(screen.getByText("R2"));
    expect(selected()).toEqual(["R2"]);
    expect(screen.getByRole("checkbox", { name: "R3 auswählen" })).not.toBeChecked();
  });

  it("chooses, assigns and removes with the keyboard alone", async () => {
    api.assign.parts.mockResolvedValue(four());
    const outside = vi.fn();
    window.addEventListener("keydown", outside);
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    const user = userEvent.setup();
    await screen.findByText("R4");
    screen.getByTestId("assign-parts").focus();
    // A range grows and shrinks; Space adds a part apart from it.
    await user.keyboard("{Shift>}{ArrowDown}{ArrowDown}{ArrowUp}{/Shift}");
    expect(selected()).toEqual(["R1", "R2"]);
    await user.keyboard("{ArrowDown}{ArrowDown}");
    expect(selected()).toEqual(["R1", "R2"]);
    await user.keyboard(" ");
    expect(selected()).toEqual(["R1", "R2", "R4"]);
    // Right: the arrows choose footprints and stop at the ends, Enter assigns to all.
    await user.keyboard("{Enter}");
    expect(screen.getByTestId("assign-footprints")).toHaveFocus();
    expect(chosen()).toBe("R_0603");
    await user.keyboard("{ArrowDown}{ArrowDown}");
    expect(chosen()).toBe("R_0805");
    await user.keyboard("{ArrowUp}{ArrowUp}");
    expect(chosen()).toBe("R_0603");
    await user.keyboard("{End}{Enter}");
    expect(rowsOf().map((row) => row.textContent?.includes("R_0805"))).toEqual([true, true, false, true]);
    expect(selected()).toEqual(["R3"]);
    // Back on the left, everything goes with Ctrl+A and Del.
    await user.keyboard("{ArrowLeft}");
    expect(screen.getByTestId("assign-parts")).toHaveFocus();
    await user.keyboard("{Control>}a{/Control}{Delete}");
    expect(screen.getByRole("button", { name: "Übernehmen (0)" })).toBeDisabled();
    await user.keyboard("{Control>}a{/Control}");
    expect(selected()).toHaveLength(4);
    await user.keyboard("{Escape}");
    expect(selected()).toEqual(["R3"]);
    // None of it reached the shortcuts of the window, such as Del in the schematic.
    const keys = outside.mock.calls.map(([event]) => (event as KeyboardEvent).key).filter((key) => key !== "Shift" && key !== "Control");
    window.removeEventListener("keydown", outside);
    expect(keys).toEqual([]);
  });

  it("goes from the search into the list, and says when the chosen parts differ in pins", async () => {
    api.assign.parts.mockResolvedValue([part("R1", 1), part("U1", 2, { pins: 8, filters: [] })]);
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    await screen.findByText("U1");
    await userEvent.type(screen.getByLabelText("Suchen …"), "0805{ArrowDown}");
    expect(screen.getByTestId("assign-footprints")).toHaveFocus();
    expect(chosen()).toBe("R_0805");
    expect(screen.queryByTestId("assign-mixed-pins")).toBeNull();
    await userEvent.click(screen.getByRole("checkbox", { name: "Alle Bauteile auswählen" }));
    expect(screen.getByTestId("assign-mixed-pins").textContent).toContain("(2, 8)");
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
    await waitFor(() => expect(within(candidate).getAllByRole("img")).toHaveLength(1));
    expect(candidate.textContent).toContain("chip:0805");
    expect(candidate.textContent).toContain("schon zugewiesen");
    // Nothing to assign: it is the same footprint.
    expect(screen.queryByRole("button", { name: "R2 zuweisen" })).toBeNull();
    expect(screen.getByTestId("assign-current").textContent).toContain("R2");
  });

  it("shows the footprint's 3D model where it has one, and nothing in its place otherwise", async () => {
    const model = { file: "own:R_0805.step", offset: { x: 0, y: 0, z: 0 }, rotation: { x: 0, y: 0, z: 0 } };
    const shape = { id: "chip:0805", name: "C_0805", pads: [], graphics: [], body: null, hasBody: true, shapedBody: true, model, mount: "smd", group: "chip" };
    api.footprintEditor.load.mockImplementation(async (id) => (id === "chip:0805" ? shape : { ...shape, id, model: null, hasBody: false, shapedBody: false }) as never);
    api.footprintEditor.preview.mockResolvedValue({ scene: { board: { positions: [] }, parts: [] }, board: {}, modelFailed: false } as never);
    render(<AssignPanel onApplied={vi.fn()} onPending={vi.fn()} onError={vi.fn()} />);
    await userEvent.click(await screen.findByText("R2"));
    const assigned = screen.getByTestId("assign-assigned");
    await waitFor(() => expect(within(assigned).getByTestId("assign-model")).toBeTruthy());
    expect(api.footprintEditor.preview).toHaveBeenCalledWith(expect.objectContaining({ model, keepBodyOf: "chip:0805" }));
    // A footprint without a model needs no 3D scene.
    api.footprintEditor.preview.mockClear();
    await userEvent.click(within(screen.getByTestId("assign-footprints")).getByText("R_0603"));
    const candidate = screen.getByTestId("assign-candidate");
    await waitFor(() => expect(within(candidate).getAllByRole("img")).toHaveLength(1));
    expect(within(candidate).queryByTestId("body-picture")).toBeNull();
    expect(within(candidate).queryByTestId("assign-model")).toBeNull();
    expect(api.footprintEditor.preview).not.toHaveBeenCalled();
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
    await waitFor(() => expect(within(assigned).getAllByRole("img").length).toBe(1));
    expect(assigned.textContent).toContain("chip:0805");
    // Nothing clicked yet: the right side asks for one and shows no pictures.
    expect(candidate.textContent).toContain("Rechts einen passenden Footprint anklicken");
    expect(within(candidate).queryAllByRole("img")).toHaveLength(0);
    await userEvent.click(within(screen.getByTestId("assign-footprints")).getByText("R_0603"));
    await waitFor(() => expect(within(candidate).getAllByRole("img").length).toBe(1));
    expect(candidate.textContent).toContain("kicad:Resistor_SMD:R_0603");
    // The assigned one stays on the left for comparison.
    expect(assigned.textContent).toContain("chip:0805");
    expect(within(assigned).getAllByRole("img")).toHaveLength(1);
    expect(api.footprintEditor.load).toHaveBeenCalledWith("chip:0805");
    expect(api.footprintEditor.load).toHaveBeenCalledWith("kicad:Resistor_SMD:R_0603");
  });
});
