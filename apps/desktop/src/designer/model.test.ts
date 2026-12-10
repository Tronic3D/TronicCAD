import { describe, expect, it } from "vitest";
import { formFromTemplate, nextPadNumber, padsFromRows, packageFamilies, pinLines, readMm, rowsFromPads, suggestPages, TEMPLATE_DEFAULTS, templateRequest } from "./model";

describe("designer model", () => {
  it("reads millimetres with a comma or a point", () => {
    expect(readMm("1,27")).toBe(1.27);
    expect(readMm(" -2.5 ")).toBe(-2.5);
    expect(readMm("")).toBeNull();
    expect(readMm("abc")).toBeNull();
  });

  it("turns the default templates into requests in nanometres", () => {
    const dual = templateRequest(TEMPLATE_DEFAULTS.dual);
    expect(dual).toEqual({
      ok: true,
      template: { kind: "dual", pins: 8, pitch: 1_270_000, span: 5_400_000, pad_width: 1_500_000, pad_height: 600_000, drill: null },
    });
    const quad = templateRequest(TEMPLATE_DEFAULTS.quad);
    expect(quad.ok && quad.template.pins_per_side).toBe(8);
    for (const form of Object.values(TEMPLATE_DEFAULTS)) expect(templateRequest(form).ok).toBe(true);
  });

  it("names the field that is wrong", () => {
    expect(templateRequest({ ...TEMPLATE_DEFAULTS.dual, pitch: "0" })).toEqual({ ok: false, field: "pitch" });
    expect(templateRequest({ ...TEMPLATE_DEFAULTS.quad, pins: "30" })).toEqual({ ok: false, field: "pins" });
    expect(templateRequest({ ...TEMPLATE_DEFAULTS.header, drill: "" })).toEqual({ ok: false, field: "drill" });
  });

  it("keeps pads through the table unchanged", () => {
    const pads = [
      { number: "1", at: { x: -950_000, y: 0 }, size: { x: 1_000_000, y: 1_300_000 }, shape: "rect" as const, drill: null, plated: true },
      { number: "2", at: { x: 950_000, y: 0 }, size: { x: 1_600_000, y: 1_600_000 }, shape: "round" as const, drill: 800_000, plated: true },
    ];
    const rows = rowsFromPads(pads);
    expect(rows[0]?.x).toBe("-0.95");
    expect(rows[1]?.drill).toBe("0.8");
    expect(padsFromRows(rows)).toEqual({ ok: true, pads });
  });

  it("finds a wrong cell and the next pad number", () => {
    const rows = rowsFromPads([
      { number: "1", at: { x: 0, y: 0 }, size: { x: 1_000_000, y: 1_000_000 }, shape: "rect", drill: null, plated: true },
    ]);
    expect(padsFromRows([{ ...rows[0]!, width: "0" }])).toEqual({ ok: false, row: 0, field: "width" });
    expect(padsFromRows([{ ...rows[0]!, drill: "x" }])).toEqual({ ok: false, row: 0, field: "drill" });
    expect(nextPadNumber(rows)).toBe("2");
    expect(nextPadNumber([])).toBe("1");
  });
});

describe("proposals from a datasheet", () => {
  it("fill the template form as typed", () => {
    const form = formFromTemplate({ kind: "dual", pins: 8, pitch: 1_270_000, span: 5_400_000, pad_width: 1_550_000, pad_height: 600_000, drill: null });
    expect(form).toMatchObject({ kind: "dual", pins: "8", pitch: "1.27", span: "5.4", padWidth: "1.55", padHeight: "0.6", drill: "" });
    expect(formFromTemplate({ kind: "quad", pins_per_side: 8, pitch: 500_000, span: 6_000_000, pad_width: 1_000_000, pad_height: 300_000 }).pins).toBe("32");
  });

  it("put inputs left and outputs right in the pin list", () => {
    const text = pinLines([
      { number: "1", name: "OUT A", kind: "output" },
      { number: "2", name: "IN", kind: "input" },
      { number: "3", name: "NC", kind: "passive" },
    ]);
    expect(text).toBe("1 OUT_A output right\n2 IN input left\n3 NC passive left");
  });

  it("choose the first page and pages on pins, within the limit", () => {
    const pages = [
      { number: 1, chars: 100, topic: null, package: null },
      { number: 2, chars: 100, topic: null, package: null },
      { number: 3, chars: 100, topic: "pins", package: null },
      { number: 4, chars: 1000, topic: "pins", package: null },
    ] as const;
    expect(suggestPages([...pages], 500)).toEqual([1, 3]);
  });

  it("choose the drawings of a single package, but not of several", () => {
    const one = [
      { number: 1, chars: 100, topic: null, package: null },
      { number: 2, chars: 100, topic: "pins", package: null },
      { number: 7, chars: 100, topic: "package", package: "SOIC" },
      { number: 8, chars: 100, topic: "package", package: null },
    ] as const;
    expect(suggestPages([...one], 10_000)).toEqual([1, 2, 7, 8]);
    expect(packageFamilies([...one])).toEqual(["SOIC"]);
    const several = [
      ...one,
      { number: 9, chars: 100, topic: "package", package: "TSSOP" },
      { number: 10, chars: 100, topic: "package", package: "SOIC" },
    ] as const;
    expect(suggestPages([...several], 10_000)).toEqual([1, 2]);
    expect(packageFamilies([...several])).toEqual(["SOIC", "TSSOP"]);
  });
});

describe("datasheet links", () => {
  it("tells web links from files on this computer", async () => {
    const { isWebLink } = await import("./model");
    expect(isWebLink("https://www.ti.com/lit/ds/symlink/lm317.pdf")).toBe(true);
    expect(isWebLink(" HTTP://example.com/a.pdf ")).toBe(true);
    expect(isWebLink("C:\\Datenblätter\\lm317.pdf")).toBe(false);
    expect(isWebLink("\\\\nas\\daten\\lm317.pdf")).toBe(false);
    expect(isWebLink("ftp://example.com/a.pdf")).toBe(false);
    expect(isWebLink("https://")).toBe(false);
  });
});
