import { describe, expect, it } from "vitest";
import { CROSSHAIR_ARM, crosshairShown } from "./grid";

describe("the crosshair", () => {
  it("is four times the size of the pointer cross when small", () => {
    expect(CROSSHAIR_ARM.small).toBe(4 * CROSSHAIR_ARM.pointer);
  });

  it("shows the chosen cross always or while drawing, otherwise the pointer cross", () => {
    expect(crosshairShown("small", true, false)).toBe("small");
    expect(crosshairShown("full", false, true)).toBe("full");
    expect(crosshairShown("full", false, false)).toBe("pointer");
    expect(crosshairShown("small", false, false)).toBe("pointer");
  });
});
