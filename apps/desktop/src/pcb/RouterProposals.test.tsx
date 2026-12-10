import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { RouterProposals } from "./RouterProposals";
import { RouteProposal } from "./types";

const proposal = (strategy: RouteProposal["strategy"], vias: number, open: string[]): RouteProposal => ({
  strategy,
  length: 12_500_000,
  result: {
    tracks: [{ net: "A", layer: 0, a: { x: 0, y: 0 }, b: { x: 1, y: 0 }, width: 1 }],
    vias: Array.from({ length: vias }, () => ({ net: "A", at: { x: 0, y: 0 } })),
    total: 3,
    remaining: open.map((net) => ({ net, a: { x: 0, y: 0 }, b: { x: 1, y: 1 } })),
    cancelled: false,
    timed_out: false,
    rip_ups: 0,
    elapsed_ms: 1,
  },
});

const proposals = [proposal("standard", 2, []), proposal("few_vias", 0, ["GND"])];

function panel(chosen = 0) {
  const handlers = { onChoose: vi.fn(), onAccept: vi.fn(), onDiscard: vi.fn() };
  render(<RouterProposals proposals={proposals} chosen={chosen} mmText={(nm) => `${nm / 1e6} mm`} {...handlers} />);
  return handlers;
}

describe("the router proposals", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("de-DE");
  });

  it("lists each proposal with its strategy, connections, vias and length", () => {
    panel();
    const options = screen.getAllByRole("option");
    expect(options).toHaveLength(2);
    expect(options[0]).toHaveTextContent("1. Ausgewogen");
    expect(options[0]).toHaveTextContent("3 von 3 Verbindungen");
    expect(options[0]).toHaveTextContent("Vias: 2 · 12.5 mm");
    expect(options[1]).toHaveTextContent("2 von 3 Verbindungen");
    expect(options[1]).toHaveTextContent("Offen: GND");
    expect(options[0]).toHaveAttribute("aria-selected", "true");
  });

  it("shows a proposal on a click and takes it over on a double click", async () => {
    const user = userEvent.setup();
    const { onChoose, onAccept } = panel();
    await user.click(screen.getAllByRole("option")[1] as HTMLElement);
    expect(onChoose).toHaveBeenCalledWith(1);
    expect(onAccept).not.toHaveBeenCalled();
    await user.dblClick(screen.getAllByRole("option")[1] as HTMLElement);
    expect(onAccept).toHaveBeenCalledWith(1);
  });

  it("takes over the chosen proposal with the button, or discards all", async () => {
    const user = userEvent.setup();
    const { onAccept, onDiscard } = panel(1);
    await user.click(screen.getByRole("button", { name: "Übernehmen" }));
    expect(onAccept).toHaveBeenCalledWith(1);
    await user.click(screen.getByRole("button", { name: "Verwerfen" }));
    expect(onDiscard).toHaveBeenCalled();
  });
});
