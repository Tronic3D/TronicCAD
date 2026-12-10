import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend, FootprintEntry, SourceFootprint } from "../api/backend";
import i18n from "../i18n";
import { choices, FootprintChooser, pinCount } from "./FootprintChooser";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return { ...actual, backend: { sources: { searchFootprints: vi.fn() } } };
});

const api = vi.mocked(backend, true);

const builtin: FootprintEntry[] = [
  { id: "chip:0805", name: "Chip 0805", mount: "smd", size: "0805", pads: 2 },
  { id: "tht:axial", name: "Axial 10.16 mm", mount: "tht", size: null, pads: 2 },
  { id: "soic:8", name: "SOIC-8", mount: "smd", size: null, pads: 8 },
];
const fitting: SourceFootprint[] = [
  { id: "kicad:Resistor_SMD:R_0603", library: "Resistor_SMD", name: "R_0603", fits: true, mount: "smd" },
];

describe("the entries of the footprint chooser", () => {
  const all = { query: "", mount: "all" as const, onlyFitting: false };

  it("come fitting first, then built in, then found, each once", () => {
    const found = [
      { id: "kicad:Resistor_SMD:R_0603", library: "Resistor_SMD", name: "R_0603", pads: 2, mount: "smd" as const },
      { id: "kicad:Package_SO:SOIC-14", library: "Package_SO", name: "SOIC-14", pads: 14, mount: null },
    ];
    const shown = choices(all, 2, fitting, builtin, found);
    expect(shown.map((choice) => [choice.group, choice.id])).toEqual([
      ["fitting", "kicad:Resistor_SMD:R_0603"],
      ["builtin", "chip:0805"],
      ["builtin", "tht:axial"],
      ["builtin", "soic:8"],
      ["source", "kicad:Package_SO:SOIC-14"],
    ]);
  });

  it("are filtered by words, mounting and pad count", () => {
    expect(choices({ ...all, query: "soic" }, 2, fitting, builtin, []).map((c) => c.id)).toEqual(["soic:8"]);
    expect(choices({ ...all, query: "resistor 0603" }, 2, fitting, builtin, []).map((c) => c.id)).toEqual(["kicad:Resistor_SMD:R_0603"]);
    expect(choices({ ...all, mount: "tht" }, 2, fitting, builtin, []).map((c) => c.id)).toEqual(["tht:axial"]);
    expect(choices({ ...all, onlyFitting: true }, 2, fitting, builtin, []).map((c) => c.id)).toEqual([
      "kicad:Resistor_SMD:R_0603",
      "chip:0805",
      "tht:axial",
    ]);
    // Unknown mounting is kept: it may be either.
    const unknown = [{ id: "kicad:X:Y", library: "X", name: "Y", pads: 2, mount: null }];
    expect(choices({ ...all, mount: "smd" }, 2, [], [], unknown)).toHaveLength(1);
  });

  it("count pins by their numbers", () => {
    expect(pinCount([{ number: "1" }, { number: "2" }, { number: "2" }, { number: "" }])).toBe(2);
  });
});

describe("the footprint chooser", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en-US");
    api.sources.searchFootprints.mockReset();
  });

  it("searches the sources, previews the entry under the pointer and chooses it", async () => {
    const user = userEvent.setup();
    api.sources.searchFootprints.mockResolvedValue([
      { id: "kicad:Package_SO:SOIC-8_3.9x4.9mm", library: "Package_SO", name: "SOIC-8_3.9x4.9mm", pads: 8, mount: "smd" },
    ]);
    const onChoose = vi.fn();
    const onPreview = vi.fn();
    render(<FootprintChooser current="chip:0805" pins={8} builtin={builtin} fitting={[]} onChoose={onChoose} onPreview={onPreview} />);

    await user.click(screen.getByRole("button", { name: "Change footprint, currently chip:0805" }));
    await user.type(screen.getByRole("searchbox", { name: "Search footprints" }), "soic");
    await waitFor(() => expect(api.sources.searchFootprints).toHaveBeenCalledWith("soic"));
    const found = await screen.findByRole("option", { name: /SOIC-8_3.9x4.9mm/ });
    expect(screen.getByRole("option", { name: /^SOIC-8Pads: 8/ })).toBeInTheDocument();
    await user.hover(found);
    expect(onPreview).toHaveBeenLastCalledWith("kicad:Package_SO:SOIC-8_3.9x4.9mm");
    await user.click(found);
    expect(onChoose).toHaveBeenCalledWith("kicad:Package_SO:SOIC-8_3.9x4.9mm");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  });

  it("is used with the keyboard and closes with Escape", async () => {
    const user = userEvent.setup();
    const onChoose = vi.fn();
    render(<FootprintChooser current={null} pins={2} builtin={builtin} fitting={[]} onChoose={onChoose} onPreview={() => undefined} />);
    await user.click(screen.getByRole("button", { name: "Change footprint, currently Not assigned" }));
    await user.click(screen.getByRole("checkbox", { name: "Fitting only (2 pins)" }));
    expect(screen.queryByRole("option", { name: /SOIC-8/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole("searchbox"));
    await user.keyboard("{ArrowDown}{Enter}");
    expect(onChoose).toHaveBeenCalledWith("tht:axial");

    await user.click(screen.getByRole("button", { name: /Change footprint/ }));
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(api.sources.searchFootprints).not.toHaveBeenCalled();
  });
});
