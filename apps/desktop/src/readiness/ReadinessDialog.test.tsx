import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { describeFinding, ReadinessDialog } from "./ReadinessDialog";
import { overall, ReadinessCheck, ReadinessReport } from "./types";

const green = (id: ReadinessCheck["id"]): ReadinessCheck => ({ id, status: "ok", findings: [] });

const unrouted: ReadinessCheck = {
  id: "unrouted",
  status: "error",
  findings: [
    {
      severity: "error",
      source: "drc",
      detail: { code: "unconnected", severity: "error", at: { x: 1, y: 2 }, layer: null, elements: [], params: { net: "GND" } },
      target: { view: "board", at: { x: 1, y: 2 }, layer: null, elements: [] },
    },
  ],
};

const footprints: ReadinessCheck = {
  id: "footprints",
  status: "error",
  findings: [
    {
      severity: "error",
      source: "deviation",
      detail: { kind: "missing_footprint", reference: "R3", footprint: null },
      target: { view: "schematic", sheet: 1, at: { x: 0, y: 0 }, elements: [7] },
    },
  ],
};

const values: ReadinessCheck = {
  id: "values",
  status: "warning",
  findings: [{ severity: "warning", source: "missing_value", detail: { reference: "C1" }, target: null }],
};

const open: ReadinessReport = { checks: [green("erc"), unrouted, footprints, values], profile: null };
const first = (check: ReadinessCheck) => check.findings[0]!;

describe("the check list before ordering", () => {
  it("takes the worst line as the result", () => {
    expect(overall({ checks: [green("erc")], profile: null })).toBe("ok");
    expect(overall({ checks: [green("erc"), values], profile: null })).toBe("warning");
    expect(overall(open)).toBe("error");
  });

  it("says each finding in words", async () => {
    await i18n.changeLanguage("de-DE");
    const t = i18n.t.bind(i18n);
    expect(describeFinding(t, first(unrouted))).toContain("GND");
    expect(describeFinding(t, first(footprints))).toContain("R3");
    expect(describeFinding(t, first(values))).toBe(
      "C1 hat keinen Wert; die Stückliste sagt nicht, was zu kaufen ist",
    );
    expect(
      describeFinding(t, { severity: "warning", source: "silk_on_pad", detail: { reference: "C2", pad_of: "R1", pad: "1" }, target: null }),
    ).toBe("Bestückungsdruck von C2 liegt auf Pad 1 von R1");
  });

  it("jumps to a place and offers to export anyway", async () => {
    await i18n.changeLanguage("de-DE");
    const onJump = vi.fn();
    const onExport = vi.fn();
    render(
      <ReadinessDialog report={open} forExport onJump={onJump} onRecheck={vi.fn()} onExport={onExport} onClose={vi.fn()} />,
    );
    expect(screen.getByRole("status").textContent).toBe("Punkte mit Fehlern: 2 · mit Warnungen: 1");
    const lines = document.querySelectorAll(".readiness-line");
    expect([...lines].map((line) => line.getAttribute("data-status"))).toEqual(["ok", "error", "error", "warning"]);
    await userEvent.click(screen.getByRole("button", { name: /R3/ }));
    expect(onJump).toHaveBeenCalledWith(first(footprints).target);
    // A finding without a place is text, not a button.
    expect(screen.queryByRole("button", { name: /C1/ })).toBeNull();
    expect(screen.getByText(/readiness\.json/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Trotzdem exportieren" }));
    expect(onExport).toHaveBeenCalled();
  });

  it("only closes when opened from the menu", async () => {
    await i18n.changeLanguage("de-DE");
    render(
      <ReadinessDialog report={{ checks: [green("erc")], profile: null }} forExport={false} onJump={vi.fn()} onRecheck={vi.fn()} onExport={vi.fn()} onClose={vi.fn()} />,
    );
    expect(screen.getByRole("status").textContent).toBe("Alles grün. Die Platine ist bereit für die Bestellung.");
    expect(screen.queryByRole("button", { name: /exportieren/i })).toBeNull();
    expect(screen.getByRole("button", { name: "Schließen" })).toBeTruthy();
  });
});
