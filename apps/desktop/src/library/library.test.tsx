import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChangedPart, CheckedLibrary, Finding } from "./types";
import "../i18n";

const check = vi.fn();
const changes = vi.fn();
const apply = vi.fn();
const openFolder = vi.fn(async () => undefined);
vi.mock("../api/backend", () => ({
  backend: {
    libraryCare: { check: () => check(), changes: () => changes(), apply: (choices: unknown) => apply(choices) },
    libraries: { openFolder: (...args: unknown[]) => openFolder(...(args as [])) },
  },
}));

const { LibraryCheckDialog } = await import("./LibraryCheckDialog");
const { LibraryUpdateDialog, initialTicks, updatable } = await import("./LibraryUpdateDialog");

const symbol = (id: string) => ({ id, name: id, category: "", kind: "part", reference_prefix: "R", graphics: [], pins: [] }) as never;
const look = { pads: [], graphics: [] };

const part = (kind: ChangedPart["kind"], id: string, fit: string): ChangedPart =>
  ({
    kind,
    id,
    name: id,
    references: [`${id}1`],
    changes: kind === "symbol" ? ["drawing"] : ["pads"],
    fit,
    old: kind === "symbol" ? symbol(id) : look,
    new: kind === "symbol" ? symbol(id) : look,
  }) as ChangedPart;

const finding = (kind: Finding["kind"], subject: Finding["subject"], name: string, error: boolean, detail = ""): Finding => ({ kind, subject, name, error, detail, id: subject === "library" ? "" : `own:${name}` });

const library = (findings: Finding[]): CheckedLibrary => ({ key: "own", name: "Eigene", own: true, symbols: 2, footprints: 1, findings });

beforeEach(() => {
  for (const mock of [check, changes, apply, openFolder]) mock.mockClear();
});

describe("LibraryCheckDialog", () => {
  it("lists the findings by kind and leads to the matching editor or the folder", async () => {
    check.mockResolvedValue([
      library([
        finding("pinWithoutPad", "symbol", "IC", true, "7, 8"),
        finding("noModel", "footprint", "SOT", false),
        finding("noLicense", "library", "Eigene", false),
      ]),
    ]);
    const onEdit = vi.fn();
    render(<LibraryCheckDialog onClose={vi.fn()} onEdit={onEdit} onError={vi.fn()} />);
    expect(await screen.findByTestId("finding-pinWithoutPad")).toHaveTextContent("7, 8");
    fireEvent.click(screen.getByRole("button", { name: /IC/ }));
    expect(onEdit).toHaveBeenLastCalledWith("symbol", "own:IC");
    fireEvent.click(screen.getByRole("button", { name: /SOT/ }));
    expect(onEdit).toHaveBeenLastCalledWith("footprint", "own:SOT");
    fireEvent.click(screen.getByTestId("finding-noLicense").querySelector("button") as HTMLElement);
    expect(openFolder).toHaveBeenCalledWith("own");
  });

  it("shows a long list in part and says how many more there are", async () => {
    check.mockResolvedValue([library(Array.from({ length: 205 }, (_, i) => finding("noFootprint", "symbol", `S${i}`, false)))]);
    render(<LibraryCheckDialog onClose={vi.fn()} onEdit={vi.fn()} onError={vi.fn()} />);
    const group = await screen.findByTestId("finding-noFootprint");
    expect(group.querySelectorAll("li")).toHaveLength(200);
    expect(group).toHaveTextContent(/205/);
    expect(group.lastElementChild).toHaveTextContent(/5/);
  });

  it("reports a failed check", async () => {
    check.mockRejectedValue({ code: "library.notReady", params: {} });
    const onError = vi.fn();
    render(<LibraryCheckDialog onClose={vi.fn()} onEdit={vi.fn()} onError={onError} />);
    await waitFor(() => expect(onError).toHaveBeenCalled());
  });
});

describe("LibraryUpdateDialog", () => {
  it("ticks only what needs no check of the board afterwards", () => {
    const parts = [part("symbol", "a", "fits"), part("symbol", "b", "renumbered"), part("footprint", "c", "moved"), part("footprint", "d", "pads")];
    expect([...initialTicks(parts)]).toEqual(["symbol a"]);
    expect(parts.map(updatable)).toEqual([true, true, true, false]);
  });

  it("changes nothing before the user updates, then sends the ticked parts", async () => {
    changes.mockResolvedValue({ parts: [part("symbol", "a", "fits"), part("footprint", "c", "moved"), part("symbol", "x", "connections")], missing: [{ kind: "symbol", id: "own:Weg", references: ["R9"] }], compared: 4 });
    apply.mockResolvedValue({ symbols: ["a1"], footprints: ["c1"], kept: [] });
    const onApplied = vi.fn();
    render(<LibraryUpdateDialog onClose={vi.fn()} onApplied={onApplied} onError={vi.fn()} />);
    const boxes = await screen.findAllByRole("checkbox");
    expect(boxes.map((box) => (box as HTMLInputElement).checked)).toEqual([true, false, false]);
    expect(boxes[2]).toBeDisabled();
    expect(screen.getByText(/Weg \(R9\)/)).toBeInTheDocument();
    fireEvent.click(boxes[1] as HTMLElement);
    expect(apply).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /\(2\)/ }));
    await waitFor(() => expect(onApplied).toHaveBeenCalled());
    expect(apply).toHaveBeenCalledWith([
      { kind: "symbol", id: "a" },
      { kind: "footprint", id: "c" },
    ]);
    // After changed pads the tracks need a look.
    expect(screen.getByRole("dialog")).toHaveTextContent(/DRC/);
  });

  it("says so when everything is up to date", async () => {
    changes.mockResolvedValue({ parts: [], missing: [], compared: 12 });
    render(<LibraryUpdateDialog onClose={vi.fn()} onApplied={vi.fn()} onError={vi.fn()} />);
    expect(await screen.findByTestId("library-update-nothing")).toHaveTextContent("12");
    expect(screen.getAllByRole("button")).toHaveLength(1);
  });
});
