import { render, screen, within } from "@testing-library/react";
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

const symbols = [
  symbol("test:resistor", "Widerstand", "resistors"),
  symbol("test:led", "LED", "leds", "D"),
  symbol("test:diode", "Diode", "diodes", "D"),
  symbol("test:gnd", "GND", "supply", "#PWR"),
  symbol("own:part", "Mein Teil", "custom", "U"),
];

function panel(onPick = vi.fn()) {
  return render(
    <LibraryPanel
      symbols={symbols}
      activeSymbol={null}
      onPick={onPick}
      onNewPart={() => undefined}
      onImport={() => undefined}
      onExport={() => undefined}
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
    api.sources.symbol.mockResolvedValue(null);
  });

  it("lists the parts by reference designator, groups closed until opened", async () => {
    const user = userEvent.setup();
    panel();
    const titles = screen.getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent);
    expect(titles).toEqual(["D – Diodes, LEDs, thyristors", "R – Resistors", "Power symbols", "Own libraries"]);
    const diodes = screen.getByRole("region", { name: "D – Diodes, LEDs, thyristors" });
    expect(within(diodes).queryByRole("button", { name: "LED" })).not.toBeInTheDocument();
    await user.click(within(diodes).getByRole("button", { name: /D – Diodes/, expanded: false }));
    // Inside a group the parts are sorted by name.
    expect(within(diodes).getAllByRole("button", { name: /^(Diode|LED)$/ }).map((button) => button.textContent)).toEqual(["Diode", "LED"]);
    expect(JSON.parse(window.localStorage.getItem(OPEN_KEY) ?? "[]")).toEqual(["designator:D"]);
    // The user's own parts stay apart and open.
    expect(within(screen.getByRole("region", { name: "Own libraries" })).getByRole("button", { name: "Mein Teil" })).toBeInTheDocument();
  });

  it("remembers favourites, recently used parts and opened groups", async () => {
    const user = userEvent.setup();
    const onPick = vi.fn();
    const { unmount } = panel(onPick);

    const resistors = screen.getByRole("region", { name: "R – Resistors" });
    await user.click(within(resistors).getByRole("button", { name: /R – Resistors/, expanded: false }));
    await user.click(screen.getByRole("button", { name: "Add Widerstand to favourites" }));
    expect(screen.getByRole("region", { name: "Favourites" })).toBeInTheDocument();
    const diodes = screen.getByRole("region", { name: "D – Diodes, LEDs, thyristors" });
    await user.click(within(diodes).getByRole("button", { name: /D – Diodes/ }));
    await user.click(screen.getByRole("button", { name: "LED" }));
    expect(onPick).toHaveBeenCalledWith("test:led");
    const recent = screen.getByRole("region", { name: "Recently used" });
    expect(within(recent).getByRole("button", { name: "LED (recently used)" })).toBeInTheDocument();
    // Closed again.
    await user.click(within(screen.getByRole("region", { name: "D – Diodes, LEDs, thyristors" })).getByRole("button", { name: /D – Diodes/, expanded: true }));
    expect(JSON.parse(window.localStorage.getItem(OPEN_KEY) ?? "[]")).toEqual(["designator:R"]);
    expect(JSON.parse(window.localStorage.getItem(FAVORITES_KEY) ?? "[]")).toEqual([{ id: "test:resistor", name: "Widerstand" }]);
    expect(JSON.parse(window.localStorage.getItem(RECENT_KEY) ?? "[]")).toEqual([{ id: "test:led", name: "LED" }]);

    // Opened again, the panel looks the same.
    unmount();
    panel();
    expect(within(screen.getByRole("region", { name: "Favourites" })).getByRole("button", { name: "Widerstand (favourite)" })).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: "R – Resistors" })).getByRole("button", { name: "Widerstand" })).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: "D – Diodes, LEDs, thyristors" })).queryByRole("button", { name: "LED" })).not.toBeInTheDocument();
    // Favourites can be closed; that is remembered as before.
    await user.click(within(screen.getByRole("region", { name: "Favourites" })).getByRole("button", { name: /Favourites/, expanded: true }));
    expect(JSON.parse(window.localStorage.getItem(COLLAPSED_KEY) ?? "[]")).toEqual(["favorites"]);
  });

  it("opens every group while searching", async () => {
    const user = userEvent.setup();
    panel();
    await user.type(screen.getByRole("searchbox"), "wider");
    expect(screen.getByRole("button", { name: "Widerstand" })).toBeInTheDocument();
  });

  it("opens a whole group by its letter or its name in German or English", async () => {
    const user = userEvent.setup();
    panel();
    const box = screen.getByRole("searchbox");
    for (const term of ["D", "dioden", "diodes"]) {
      await user.clear(box);
      await user.type(box, term);
      expect(screen.getByRole("button", { name: "LED" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Diode" })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Widerstand" })).toBeNull();
    }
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
