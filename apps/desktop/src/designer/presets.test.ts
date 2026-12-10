import { describe, expect, it } from "vitest";
import { TEMPLATE_FIELDS, templateRequest } from "./model";
import { GROUPS, mountOf, PRESETS, presetsOf } from "./presets";

describe("footprint presets", () => {
  it("offer through-hole and surface-mount groups, each with packages", () => {
    expect(GROUPS.tht).toEqual(expect.arrayContaining(["axial", "radial", "dip", "header", "to", "terminal"]));
    expect(GROUPS.smd).toEqual(expect.arrayContaining(["chip", "diode", "sot", "tab", "soic", "qfp", "qfn", "bga"]));
    for (const group of [...GROUPS.tht, ...GROUPS.smd]) expect(presetsOf(group).length).toBeGreaterThan(0);
  });

  it("are all complete templates the backend takes", () => {
    for (const preset of PRESETS) {
      const request = templateRequest(preset.template);
      expect(request.ok, `${preset.name}: ${request.ok ? "" : request.field}`).toBe(true);
      for (const field of TEMPLATE_FIELDS[preset.template.kind]) {
        if (field === "drill" && preset.template.kind === "dual" && mountOf(preset.group) === "smd") continue;
        expect(preset.template[field], `${preset.name}: ${field}`).not.toBe("");
      }
    }
  });

  it("drill through-hole parts and leave surface-mount pads without a hole", () => {
    for (const preset of PRESETS) {
      const drilled = preset.template.drill.trim() !== "";
      expect(drilled, preset.name).toBe(mountOf(preset.group) === "tht");
    }
  });

  it("have unique names", () => {
    const names = PRESETS.map((preset) => preset.name);
    expect(new Set(names).size).toBe(names.length);
  });
});
