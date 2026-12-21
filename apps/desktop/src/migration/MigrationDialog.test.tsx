import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MigrationGroup } from "../api/backend";
import "../i18n";

const plan = vi.fn();
const apply = vi.fn();
vi.mock("../api/backend", () => ({
  backend: {
    migration: { plan: () => plan(), apply: (choices: unknown) => apply(choices), check: vi.fn() },
    sources: { search: vi.fn(async () => []) },
  },
}));

const { MigrationDialog, initialTicks, migrationSkipped, skipMigration } = await import("./MigrationDialog");

const symbol = (id: string) => ({ id, name: id, category: "", kind: "normal", reference_prefix: "R", graphics: [], pins: [] });

function group(id: string, references: string[], pins: [string, string][] | null): MigrationGroup {
  return {
    symbol: id,
    name: id,
    references,
    guessed: id.startsWith("lfs:"),
    split: false,
    definition: symbol(id) as never,
    target:
      pins === null
        ? null
        : { symbol: `lib:${id}`, name: id.toUpperCase(), description: "", pins, renumbered: pins.some(([a, b]) => a !== b), definition: symbol(id) as never },
  };
}

describe("MigrationDialog", () => {
  beforeEach(() => {
    plan.mockReset();
    apply.mockReset();
    localStorage.clear();
  });

  it("splits wide symbols into their units only when ticked", async () => {
    const wide = { ...group("base:LM324", ["U1", "U2"], [["1", "1"]]), split: true };
    expect(initialTicks([wide]).size).toBe(0);
    plan.mockResolvedValue([wide]);
    apply.mockResolvedValue({ replaced: [], kept: [], footprint_cleared: [], split: ["U1", "U2"] });
    const onApplied = vi.fn();
    render(<MigrationDialog onApplied={onApplied} onClose={vi.fn()} onAssign={vi.fn()} onError={vi.fn()} />);
    fireEvent.click(await screen.findByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: /\(2/ }));
    expect(await screen.findByTestId("migration-split")).toHaveTextContent("U1, U2");
    expect(onApplied).toHaveBeenCalled();
  });

  it("ticks only the groups whose pins fit", () => {
    const ticks = initialTicks([group("a", ["R1"], [["1", "1"]]), group("b", ["Q1"], []), group("c", ["U1"], null), group("lfs:diode", ["D1"], [["1", "1"]])]);
    expect([...ticks]).toEqual(["a"]);
  });

  it("changes nothing before the user moves the parts, then sends the ticked choices", async () => {
    plan.mockResolvedValue([
      group("device:diode", ["D1", "D2"], [["1", "2"], ["2", "1"]]),
      group("lfs:nmos", ["Q1"], null),
    ]);
    apply.mockResolvedValue({ replaced: ["D1", "D2"], kept: [], footprint_cleared: [], split: [] });
    const onApplied = vi.fn();
    render(<MigrationDialog onClose={vi.fn()} onApplied={onApplied} onAssign={vi.fn()} onError={vi.fn()} />);
    const button = await screen.findByRole("button", { name: /\(2/ });
    expect(apply).not.toHaveBeenCalled();
    // A project symbol without a proposal cannot be ticked.
    expect(screen.getByRole("checkbox", { name: /lfs:nmos/ })).toBeDisabled();
    fireEvent.click(button);
    await waitFor(() => expect(apply).toHaveBeenCalledWith([{ old: "device:diode", new: "lib:device:diode" }]));
    expect(onApplied).toHaveBeenCalled();
  });

  it("remembers projects the user does not want to be asked about", () => {
    expect(migrationSkipped("C:/a.tronic")).toBe(false);
    skipMigration("C:/a.tronic");
    expect(migrationSkipped("C:/a.tronic")).toBe(true);
    expect(migrationSkipped("C:/b.tronic")).toBe(false);
  });
});
