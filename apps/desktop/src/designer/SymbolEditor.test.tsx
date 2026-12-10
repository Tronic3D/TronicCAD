import { fireEvent, render, screen } from "@testing-library/react";
import { beforeAll, describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { SymbolEditor } from "./SymbolEditor";

const empty = { graphics: [], pins: [] };

describe("symbol editor", () => {
  beforeAll(async () => {
    await i18n.changeLanguage("de-DE");
  });

  it("zooms with the mouse wheel without scrolling the page", () => {
    render(<SymbolEditor value={empty} onChange={vi.fn()} />);
    const canvas = screen.getByTestId("symbol-editor").querySelector("canvas");
    if (!canvas) throw new Error("no canvas");
    // A wheel event the page would scroll on must be cancelled by the editor.
    const event = new WheelEvent("wheel", { deltaY: -100, bubbles: true, cancelable: true });
    fireEvent(canvas, event);
    expect(event.defaultPrevented).toBe(true);
  });

  it("names every tool for screen readers and as a tooltip", () => {
    render(<SymbolEditor value={empty} onChange={vi.fn()} />);
    const toolbar = screen.getByRole("toolbar");
    for (const name of ["Auswählen", "Linie", "Rechteck", "Kreis", "Bogen", "Text"]) {
      const button = screen.getByRole("button", { name });
      expect(toolbar.contains(button)).toBe(true);
      expect(button.getAttribute("title")).toBe(name);
    }
  });
});
