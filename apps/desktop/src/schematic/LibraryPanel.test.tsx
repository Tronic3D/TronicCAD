import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../api/backend";
import i18n from "../i18n";
import { LibraryPanel } from "./LibraryPanel";
import { COLLAPSED_KEY, FAVORITES_KEY, OPEN_KEY, RECENT_KEY } from "./libraryMemory";
import { SymbolDef } from "./types";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      sources: {
        list: vi.fn(),
        onChanged: vi.fn(),
        search: vi.fn(),
        symbol: vi.fn(),
        libraries: vi.fn(),
        browse: vi.fn(),
        base: vi.fn(),
        baseGroups: vi.fn(),
        baseGroup: vi.fn(),
      },
    },
  };
});

const api = vi.mocked(backend, true);

function symbol(id: string, name: string, category: string, prefix = "R"): SymbolDef {
  return {
    id,
    name,
    category,
    kind: "part",
    reference_prefix: prefix,
    default_value: "",
    description: "",
    graphics: [],
    pins: [],
    part: { footprint: null, model_3d: null, manufacturer: null, part_number: null, datasheet: null, limits: [] },
    provenance: { source: "", author: "", license: "", reviewed: true },
  };
}

// What the program itself still lists: supply symbols, simulation sources and
// the user's own parts. Everything else comes from the TronicCAD library.
const symbols = [
  symbol("supply:gnd", "GND", "supply", "#PWR"),
  symbol("sim:vsource", "Spannungsquelle", "simulation", "V"),
  symbol("own:part", "Mein Teil", "custom", "U"),
];

function part(name: string, library: string, description = "") {
  return { id: `lib:${name}`, name, library, description };
}

const groups = [
  { designator: "D", count: 2 },
  { designator: "R", count: 1 },
  { designator: "TR", count: 1 },
  { designator: "#PWR", count: 1 },
];
const parts: Record<string, ReturnType<typeof part>[]> = {
  D: [part("D", "Device"), part("LED", "Device")],
  R: [part("R", "Device", "Resistor")],
  TR: [part("Trafo", "Transformer")],
  "#PWR": [part("+5V", "power")],
};

function panel(onPick = vi.fn()) {
  return render(
    <LibraryPanel
      symbols={symbols}
      activeSymbol={null}
      onPick={onPick}
    />,
  );
}

describe("the library panel", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en-US");
    window.localStorage.clear();
    api.sources.list.mockResolvedValue([]);
    api.sources.onChanged.mockResolvedValue(() => undefined);
    api.sources.search.mockResolvedValue([]);
    api.sources.base.mockResolvedValue({ status: "ready", name: "", license: "", path: null, symbols: 0, footprints: 0 });
    api.sources.symbol.mockResolvedValue(null);
    api.sources.baseGroups.mockResolvedValue(groups);
    api.sources.baseGroup.mockImplementation(async (designators: string[]) => designators.flatMap((designator) => parts[designator] ?? []));
  });

  it("lists the TronicCAD library by reference designator, groups closed until opened", async () => {
    const user = userEvent.setup();
    panel();
    await screen.findByRole("region", { name: /^D – / });
    const titles = screen.getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent);
    expect(titles).toEqual([
      "D – Diodes, LEDs, thyristors (2)",
      "R – Resistors (1)",
      // Designators without a name of their own share one group.
      "? – Other parts (1)",
      "Power symbols (1)",
      "Simulation",
      "Own libraries",
    ]);
    const diodes = screen.getByRole("region", { name: /^D – / });
    expect(within(diodes).queryByRole("button", { name: "LED" })).not.toBeInTheDocument();
    await user.click(within(diodes).getByRole("button", { name: /D – Diodes/, expanded: false }));
    expect(api.sources.baseGroup).toHaveBeenCalledWith(["D"]);
    expect((await within(diodes).findAllByRole("button", { name: /^(D|LED)$/ })).map((button) => button.textContent)).toEqual(["D", "LED"]);
    expect(JSON.parse(window.localStorage.getItem(OPEN_KEY) ?? "[]")).toEqual(["designator:D"]);
    await user.click(within(screen.getByRole("region", { name: /^\? – / })).getByRole("button", { expanded: false }));
    expect(api.sources.baseGroup).toHaveBeenCalledWith(["TR"]);
    // Supply symbols and simulation sources are kept apart, closed.
    const simulation = screen.getByRole("region", { name: "Simulation" });
    await user.click(within(simulation).getByRole("button", { name: "Simulation", expanded: false }));
    expect(within(simulation).getByRole("button", { name: "GND" })).toBeInTheDocument();
    // The user's own parts stay apart and open.
    expect(within(screen.getByRole("region", { name: "Own libraries" })).getByRole("button", { name: "Mein Teil" })).toBeInTheDocument();
  });

  it("remembers favourites, recently used parts and opened groups", async () => {
    const user = userEvent.setup();
    const onPick = vi.fn();
    const { unmount } = panel(onPick);

    const resistors = await screen.findByRole("region", { name: /^R – / });
    await user.click(within(resistors).getByRole("button", { name: /R – Resistors/, expanded: false }));
    await user.click(await screen.findByRole("button", { name: "Add R to favourites" }));
    expect(screen.getByRole("region", { name: "Favourites" })).toBeInTheDocument();
    const diodes = screen.getByRole("region", { name: /^D – / });
    await user.click(within(diodes).getByRole("button", { name: /D – Diodes/ }));
    await user.click(await screen.findByRole("button", { name: "LED" }));
    expect(onPick).toHaveBeenCalledWith("lib:LED");
    const recent = screen.getByRole("region", { name: "Recently used" });
    expect(within(recent).getByRole("button", { name: "LED (recently used)" })).toBeInTheDocument();
    // Closed again.
    await user.click(within(screen.getByRole("region", { name: /^D – / })).getByRole("button", { name: /D – Diodes/, expanded: true }));
    expect(JSON.parse(window.localStorage.getItem(OPEN_KEY) ?? "[]")).toEqual(["designator:R"]);
    expect(JSON.parse(window.localStorage.getItem(FAVORITES_KEY) ?? "[]")).toEqual([{ id: "lib:R", name: "R" }]);
    expect(JSON.parse(window.localStorage.getItem(RECENT_KEY) ?? "[]")).toEqual([{ id: "lib:LED", name: "LED" }]);

    // Opened again, the panel looks the same.
    unmount();
    panel();
    expect(within(screen.getByRole("region", { name: "Favourites" })).getByRole("button", { name: "R (favourite)" })).toBeInTheDocument();
    expect(await within(await screen.findByRole("region", { name: /^R – / })).findByRole("button", { name: "R" })).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: /^D – / })).queryByRole("button", { name: "LED" })).not.toBeInTheDocument();
    // Favourites can be closed; that is remembered as before.
    await user.click(within(screen.getByRole("region", { name: "Favourites" })).getByRole("button", { name: /Favourites/, expanded: true }));
    expect(JSON.parse(window.localStorage.getItem(COLLAPSED_KEY) ?? "[]")).toEqual(["favorites"]);
  });

  it("shows the hits of the TronicCAD library apart from those of the sources", async () => {
    const user = userEvent.setup();
    api.sources.search.mockResolvedValue([
      { id: "lib:LM358", library: "Amplifier_Operational", name: "LM358", description: "", source: "TronicCAD-Bibliothek 9.0.9", footprint: null, skipped: null },
      { id: "kicad:Amplifier_Operational:LM358", library: "Amplifier_Operational", name: "LM358", description: "", source: "KiCad", footprint: null, skipped: null },
    ]);
    panel();
    await user.type(screen.getByRole("searchbox"), "lm358");
    const base = await screen.findByRole("region", { name: "TronicCAD library" });
    expect(within(base).getByRole("button", { name: /LM358/ }).textContent).toBe("LM358Amplifier_Operational");
    const sources = screen.getByRole("region", { name: "From library sources" });
    expect(within(sources).getByRole("button", { name: /LM358/ }).textContent).toContain("KiCad");
  });

  it("searches again once the TronicCAD library is read, and says so until then", async () => {
    const user = userEvent.setup();
    let changed = () => {};
    api.sources.onChanged.mockImplementation(async (handler) => {
      changed = handler;
      return () => undefined;
    });
    api.sources.base.mockResolvedValue({ status: "indexing", name: "", license: "", path: null, symbols: 0, footprints: 0 });
    api.sources.baseGroups.mockResolvedValue([]);
    panel();
    await user.type(screen.getByRole("searchbox"), "lm324");
    expect(await screen.findByText("Reading the TronicCAD library …")).toBeInTheDocument();
    await vi.waitFor(() => expect(api.sources.search).toHaveBeenCalledWith("lm324"));
    expect(screen.queryByText("No matching parts")).not.toBeInTheDocument();

    api.sources.base.mockResolvedValue({ status: "ready", name: "", license: "", path: null, symbols: 0, footprints: 0 });
    api.sources.search.mockResolvedValue([
      { id: "lib:LM324", library: "Amplifier_Operational", name: "LM324", description: "", source: "TronicCAD-Bibliothek 9.0.9", footprint: null, skipped: null },
    ]);
    act(() => changed());
    expect(await screen.findByRole("button", { name: /LM324/ })).toBeInTheDocument();
    expect(screen.queryByText("Reading the TronicCAD library …")).not.toBeInTheDocument();
  });

  it("opens a whole group by its letter or its name in German or English", async () => {
    const user = userEvent.setup();
    panel();
    await screen.findByRole("region", { name: /^D – / });
    const box = screen.getByRole("searchbox");
    for (const term of ["D", "dioden", "diodes"]) {
      await user.clear(box);
      await user.type(box, term);
      expect(await screen.findByRole("button", { name: "LED" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "D" })).toBeInTheDocument();
      expect(screen.queryByRole("region", { name: /^R – / })).toBeNull();
    }
    await user.clear(box);
    await user.type(box, "TR");
    expect(await screen.findByRole("button", { name: "Trafo" })).toBeInTheDocument();
  });

  it("browses the libraries of the sources, loading a library when it opens", async () => {
    const user = userEvent.setup();
    api.sources.list.mockResolvedValue([{ enabled: true, status: "ready", usable: 2, name: "KiCad" } as never]);
    api.sources.libraries.mockResolvedValue([{ source: "KiCad", library: "Device", usable: 2 }]);
    api.sources.browse.mockResolvedValue([
      { id: "kicad:Device:C", library: "Device", name: "C", description: "", source: "KiCad", footprint: null, skipped: null },
    ]);
    const onPick = vi.fn();
    panel(onPick);
    const tree = await screen.findByRole("region", { name: "Browse library sources" });
    await user.click(await within(tree).findByRole("button", { name: /Device/ }));
    expect(api.sources.browse).toHaveBeenCalledWith("Device");
    await user.click(await within(tree).findByRole("button", { name: /^C/ }));
    expect(onPick).toHaveBeenCalledWith("kicad:Device:C");
  });
});
