import { describe, expect, it } from "vitest";
import i18n from "../i18n";
import { ercParams } from "./SidePanel";

describe("ERC message parameters", () => {
  it("shows the distance beside a pin in millimetres of the language", async () => {
    expect(ercParams({ reference: "C1", distance_nm: "80000" }, "de-DE")).toEqual({ reference: "C1", distance: "0,08 mm" });
    expect(ercParams({ distance_nm: "80000" }, "en-US")).toEqual({ distance: "0.08 mm" });
    expect(ercParams({ name: "VCC" }, "de-DE")).toEqual({ name: "VCC" });
    await i18n.changeLanguage("de-DE");
    expect(i18n.t("erc.wire_near_pin", ercParams({ reference: "C1", distance_nm: "80000" }, "de-DE"))).toContain("0,08 mm neben einem Pin von C1");
  });
});
