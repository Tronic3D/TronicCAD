import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { icons } from "./icons";

describe("icons", () => {
  it("are told apart at a glance: no two are drawn alike", () => {
    const drawn = new Map<string, string>();
    for (const [name, icon] of Object.entries(icons)) {
      const markup = renderToStaticMarkup(icon);
      expect(drawn.get(markup), `${name} looks like ${drawn.get(markup)}`).toBeUndefined();
      drawn.set(markup, name);
    }
  });
});
