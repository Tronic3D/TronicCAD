import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../api/backend";
import i18n from "../i18n";
import { convexHull, distanceMm, extent, layerTitle, paintOrder, toBoard, toScreen, visibleAtStart } from "./draw";
import { GerberViewer } from "./GerberViewer";
import type { GerberPreview, Layer } from "./types";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return { ...actual, backend: { pcb: { gerberPreview: vi.fn() } } };
});

const api = vi.mocked(backend, true);

const gerber = (name: string, kind: Partial<Layer>, objects = 1): Layer =>
  ({
    name,
    ...kind,
    content: {
      format: "gerber",
      function: null,
      polarity: null,
      apertures: [{ shape: "circle", diameter: 250_000 }],
      objects: Array.from({ length: objects }, (_, i) => ({ dark: true, kind: "flash", at: { x: i * 1_000_000, y: 2_000_000 }, aperture: 0 })),
    },
  }) as Layer;

const layers: Layer[] = [
  gerber("b-copper-l1-top.gbr", { kind: "copper", number: 1, side: "top" }),
  gerber("b-copper-l2-bottom.gbr", { kind: "copper", number: 2, side: "bottom" }),
  gerber("b-silk-top.gbr", { kind: "silk", side: "top" }),
  gerber("b-silk-bottom.gbr", { kind: "silk", side: "bottom" }),
  gerber("b-mask-top.gbr", { kind: "mask", side: "top" }),
  gerber("b-outline.gbr", { kind: "outline" }),
  { name: "b-plated.drl", kind: "drill", plated: true, content: { format: "drill", plated: true, holes: [{ at: { x: 5_000_000, y: 6_000_000 }, diameter: 1_000_000 }] } },
  { name: "b-paste-top.gbr", kind: "paste", side: "top", content: { format: "error", code: "truncated", line: 7, detail: "" } },
];

describe("drawing of manufacturing files", () => {
  it("paints the far side first and drills last", () => {
    const top = paintOrder(layers, "top").map((l) => l.name);
    expect(top.indexOf("b-silk-bottom.gbr")).toBeLessThan(top.indexOf("b-copper-l2-bottom.gbr"));
    expect(top.indexOf("b-copper-l2-bottom.gbr")).toBeLessThan(top.indexOf("b-copper-l1-top.gbr"));
    expect(top.indexOf("b-copper-l1-top.gbr")).toBeLessThan(top.indexOf("b-silk-top.gbr"));
    expect(top.at(-1)).toBe("b-plated.drl");
    const bottom = paintOrder(layers, "bottom").map((l) => l.name);
    expect(bottom.indexOf("b-silk-top.gbr")).toBeLessThan(bottom.indexOf("b-copper-l1-top.gbr"));
    expect(bottom.indexOf("b-copper-l1-top.gbr")).toBeLessThan(bottom.indexOf("b-copper-l2-bottom.gbr"));
  });

  it("mirrors the view from below and finds its way back", () => {
    const camera = { scale: 10, ox: 400, oy: 50 };
    const p = { x: 3_000_000, y: 2_000_000 };
    expect(toScreen(camera, "top", p)).toEqual([430, 70]);
    expect(toScreen(camera, "bottom", p)).toEqual([370, 70]);
    for (const side of ["top", "bottom"] as const) {
      const [x, y] = toScreen(camera, side, p);
      expect(toBoard(camera, side, x, y)).toEqual(p);
    }
  });

  it("shows copper, outline, drills and the near silkscreen at first", () => {
    const shown = layers.filter((l) => visibleAtStart(l, "top")).map((l) => l.name);
    expect(shown).toEqual(["b-copper-l1-top.gbr", "b-copper-l2-bottom.gbr", "b-silk-top.gbr", "b-outline.gbr", "b-plated.drl"]);
  });

  it("measures, names layers and finds the extent", async () => {
    await i18n.changeLanguage("de-DE");
    expect(distanceMm({ x: 0, y: 0 }, { x: 3_000_000, y: 4_000_000 })).toEqual({ dx: 3, dy: 4, d: 5 });
    expect(layerTitle(i18n.t.bind(i18n), layers[1]!)).toBe("Kupfer L2 (unten)");
    expect(layerTitle(i18n.t.bind(i18n), layers[6]!)).toBe("Bohrungen, durchkontaktiert");
    expect(extent(layers)).toEqual({ min: { x: 0, y: 2_000_000 }, max: { x: 5_500_000, y: 6_500_000 } });
    expect(convexHull([[0, 0], [2, 0], [1, 1], [2, 2], [0, 2]])).toEqual([[0, 0], [2, 0], [2, 2], [0, 2]]);
  });
});

describe("the Gerber view", () => {
  const preview: GerberPreview = {
    layers,
    mismatches: [{ code: "missing_pad", file: "b-copper-l1-top.gbr", at: { x: 1, y: 2 }, params: { reference: "R1", pad: "1" } }],
  };

  beforeEach(async () => {
    await i18n.changeLanguage("de-DE");
    api.pcb.gerberPreview.mockResolvedValue(preview);
  });

  it("lists the layers, a file it could not read, and what differs from the board", async () => {
    render(<GerberViewer onClose={vi.fn()} onError={vi.fn()} />);
    await screen.findByRole("checkbox", { name: "Kupfer L1 (oben)" });
    expect(screen.getByRole("alert").textContent).toBe("Die Datei endet vorzeitig (Zeile 7).");
    expect((screen.getByRole("checkbox", { name: "Lotpaste oben" }) as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByRole("button", { name: "Pad 1 von R1 fehlt in b-copper-l1-top.gbr" })).toBeTruthy();
  });

  it("swaps the silkscreen when looking from below", async () => {
    render(<GerberViewer onClose={vi.fn()} onError={vi.fn()} />);
    const top = (await screen.findByRole("checkbox", { name: "Bestückungsdruck oben" })) as HTMLInputElement;
    const bottom = screen.getByRole("checkbox", { name: "Bestückungsdruck unten" }) as HTMLInputElement;
    expect([top.checked, bottom.checked]).toEqual([true, false]);
    await userEvent.click(screen.getByRole("radio", { name: "Von unten" }));
    expect([top.checked, bottom.checked]).toEqual([false, true]);
    expect(screen.getByRole("radio", { name: "Von unten" }).getAttribute("aria-checked")).toBe("true");
  });

  it("closes when the files cannot be made", async () => {
    api.pcb.gerberPreview.mockRejectedValue({ code: "project.noSession", params: {} });
    const onClose = vi.fn();
    const onError = vi.fn();
    render(<GerberViewer onClose={onClose} onError={onError} />);
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(onError).toHaveBeenCalled();
  });
});
