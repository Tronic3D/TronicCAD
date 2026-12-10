import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { GRID } from "../schematic/geometry";
import { PinDef } from "../schematic/types";
import { pinGroups, PinTable } from "./PinTable";

const pin = (number: string, name: string, y: number): PinDef => ({
  number,
  name,
  kind: "passive",
  at: { x: -6 * GRID, y: y * GRID },
  direction: "right",
  length: 3 * GRID,
  hide_name: false,
  hide_number: false,
});

describe("the pin table", () => {
  beforeAll(async () => {
    await i18n.changeLanguage("de-DE");
  });

  it("groups pins of the same name", () => {
    expect(pinGroups([pin("1", "GND", 0), pin("2", "VCC", 2), pin("3", "GND", 4)])).toEqual([
      { name: "GND", indexes: [0, 2] },
      { name: "VCC", indexes: [1] },
    ]);
  });

  it("changes every pin of a group at once and applies only on request", async () => {
    const apply = vi.fn();
    render(<PinTable pins={[pin("1", "GND", 0), pin("2", "VCC", 2), pin("3", "GND", 4)]} onApply={apply} onClose={vi.fn()} />);
    await userEvent.click(screen.getByRole("checkbox", { name: "Nach Name gruppieren" }));
    const groups = screen.getByTestId("pin-groups");
    expect(within(groups).getByText("1, 3")).toBeTruthy();
    await userEvent.selectOptions(within(groups).getByLabelText("Art GND"), "power_in");
    await userEvent.selectOptions(within(groups).getByLabelText("Grafikstil GND"), "inverted");
    expect(apply).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Übernehmen" }));
    const pins = apply.mock.calls[0]![0] as PinDef[];
    expect(pins.map((p) => [p.kind, p.style ?? "line"])).toEqual([
      ["power_in", "inverted"],
      ["passive", "line"],
      ["power_in", "inverted"],
    ]);
  });

  it("refuses a number twice and a position that is no number, and puts positions on the grid", async () => {
    const apply = vi.fn();
    render(<PinTable pins={[pin("1", "A", 0), pin("2", "B", 2)]} onApply={apply} onClose={vi.fn()} />);
    const table = screen.getByTestId("pin-table");
    const second = within(table).getByLabelText("Nummer 2");
    await userEvent.clear(second);
    await userEvent.type(second, "1");
    expect(screen.getByRole("alert").textContent).toBe("Pin 1 gibt es zweimal.");
    expect(screen.getByRole("button", { name: "Übernehmen" })).toBeDisabled();
    await userEvent.type(second, "0");
    const y = within(table).getByLabelText("Y (mm) 1");
    await userEvent.clear(y);
    await userEvent.type(y, "x");
    expect(screen.getByRole("alert").textContent).toBe("Zeile 1: Die Position ist keine Zahl.");
    await userEvent.clear(y);
    await userEvent.type(y, "2,6");
    await userEvent.click(screen.getByRole("button", { name: "Übernehmen" }));
    const pins = apply.mock.calls[0]![0] as PinDef[];
    expect(pins[1]?.number).toBe("10");
    // 2.6 mm is put on the pin grid: 2.54 mm.
    expect(pins[0]?.at.y).toBe(2 * GRID);
  });
});
