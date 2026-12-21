import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import i18n from "../i18n";
import { BOX_KINDS, ElementKind, MM } from "./geometry";
import { SelectionKinds } from "./PcbSidePanel";
import { BoardView } from "./types";

const p = (x: number, y: number) => ({ x: x * MM, y: y * MM });
const board = {
  copper_layers: 2,
  footprints: [{ id: 1 }],
  tracks: [{ id: 2 }, { id: 3 }],
  vias: [{ id: 4 }],
  zones: [{ id: 5, net: "GND", layer: 0, outline: [p(0, 0), p(9, 0), p(9, 9)] }],
  drawings: [],
} as unknown as BoardView;

describe("kinds a selection box takes", () => {
  it("counts the selected kinds, has copper zones off, and reports a changed tick", async () => {
    await i18n.changeLanguage("de-DE");
    const onKinds = vi.fn<(kinds: ReadonlySet<ElementKind>) => void>();
    render(<SelectionKinds board={board} selection={new Set([1, 2, 3, 4])} kinds={BOX_KINDS} onKinds={onKinds} />);
    expect(screen.getByLabelText("Bauteile (1)")).toBeChecked();
    expect(screen.getByLabelText("Leiterbahnen (2)")).toBeChecked();
    expect(screen.getByLabelText("Durchkontaktierungen (1)")).toBeChecked();
    expect(screen.getByLabelText("Zeichnungen (0)")).toBeChecked();
    const zones = screen.getByLabelText("Kupferflächen (0)");
    expect(zones).not.toBeChecked();

    fireEvent.click(zones);
    expect([...(onKinds.mock.calls[0]?.[0] ?? [])].sort()).toEqual(["drawings", "footprints", "tracks", "vias", "zones"]);
    fireEvent.click(screen.getByLabelText("Leiterbahnen (2)"));
    expect([...(onKinds.mock.calls[1]?.[0] ?? [])].sort()).toEqual(["drawings", "footprints", "vias"]);
  });
});
