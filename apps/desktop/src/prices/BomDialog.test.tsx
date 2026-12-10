import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../api/backend";
import i18n from "../i18n";
import { BomDialog } from "./BomDialog";
import type { BomView, PriceSetup } from "./types";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      prices: { setup: vi.fn(), configure: vi.fn(), consent: vi.fn(), bom: vi.fn(), fetch: vi.fn() },
      schematic: { apply: vi.fn() },
    },
  };
});

const api = vi.mocked(backend, true);

const settings = { digikey_account_id: "", digikey_site: "DE", digikey_currency: "EUR", tme_country: "DE", tme_currency: "EUR", own: [] };

const setup = (consent: boolean): PriceSetup => ({
  settings,
  providers: [
    { id: "mouser", kind: "mouser", name: "Mouser", ready: true, consent },
    { id: "digikey", kind: "digikey", name: "Digi-Key", ready: false, consent: false },
  ],
});

const line = (references: string[], part_number: string | null, quantity: number) => ({
  references,
  value: "10k",
  footprint: "R_0805",
  manufacturer: null,
  part_number,
  quantity,
  parts: references.map((_, i) => [1, i + 10] as [number, number]),
});

const empty: BomView = {
  boards: 1,
  rows: [{ line: line(["R1", "R2"], "RC0805FR-0710KL", 2), quotes: {} }, { line: line(["C1"], null, 1), quotes: {} }],
  totals: {},
  outgoing: [{ part_number: "RC0805FR-0710KL", quantity: 2 }],
};

const priced: BomView = {
  ...empty,
  rows: [
    {
      line: line(["R1", "R2"], "RC0805FR-0710KL", 2),
      quotes: {
        mouser: {
          fetched: Math.floor(Date.now() / 1000) - 120,
          found: true,
          cost: { ordered: 2, unit_price: 0.1, total: 0.2, currency: "EUR", in_stock: true },
          offer: { part_number: "RC0805FR-0710KL", manufacturer: "Yageo", sku: "603-RC", stock: 5000, lead_time: null, currency: "EUR", breaks: [], minimum: 1, multiple: 1, url: null },
        },
      },
    },
    { line: line(["C1"], null, 1), quotes: {} },
  ],
  totals: { mouser: { currency: "EUR", total: 0.2, missing: 0, mixed: false } },
};

describe("BomDialog", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("de-DE");
    vi.clearAllMocks();
    api.prices.bom.mockResolvedValue(empty);
    api.prices.setup.mockResolvedValue(setup(false));
  });

  it("asks for consent first, shows what goes out, and only then queries", async () => {
    api.prices.consent.mockResolvedValue(setup(true));
    api.prices.fetch.mockResolvedValue(priced);
    render(<BomDialog onError={vi.fn()} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Bei Mouser abfragen" }));
    // Nothing went out yet.
    expect(api.prices.fetch).not.toHaveBeenCalled();
    expect(api.prices.consent).not.toHaveBeenCalled();
    const dialog = screen.getByRole("dialog", { name: "Teilenummern an Mouser senden?" });
    expect(within(dialog).getByTestId("outgoing").textContent).toBe("RC0805FR-0710KL · 2");
    expect(within(dialog).getByText(/Projektname, Ihr Name, Netze und Schaltplan gehen nicht hinaus/)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Zustimmen und abfragen" }));
    await waitFor(() => expect(api.prices.fetch).toHaveBeenCalledWith("mouser", 1));
    expect(api.prices.consent).toHaveBeenCalledWith("mouser", true);
    // The price, its source and its age.
    const row = await screen.findByText("R1, R2");
    expect(row.closest("tr")?.textContent).toMatch(/0,20\s*€.*Lager: 5000.*vor 2 Minuten/);
    expect(screen.getByText("Preise und Bestand von Mouser Electronics.")).toBeInTheDocument();
  });

  it("does not ask again for consent once given, and can take it back", async () => {
    api.prices.setup.mockResolvedValue(setup(true));
    api.prices.fetch.mockResolvedValue(priced);
    api.prices.consent.mockResolvedValue(setup(false));
    render(<BomDialog onError={vi.fn()} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Bei Mouser abfragen" }));
    await waitFor(() => expect(api.prices.fetch).toHaveBeenCalled());
    expect(screen.queryByRole("dialog", { name: /senden\?/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Zustimmung zurückziehen" }));
    await waitFor(() => expect(api.prices.consent).toHaveBeenCalledWith("mouser", false));
  });

  it("a provider without keys offers to set it up instead of asking", async () => {
    render(<BomDialog onError={vi.fn()} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Digi-Key einrichten" }));
    expect(screen.getByLabelText("Kontonummer (Account-ID)")).toBeInTheDocument();
  });

  it("a part number set in a line goes to all its parts", async () => {
    api.schematic.apply.mockResolvedValue({} as never);
    render(<BomDialog onError={vi.fn()} onClose={vi.fn()} />);
    const field = await screen.findByLabelText("Teilenummer für C1");
    await userEvent.type(field, "GRM188R71H104KA93D{Enter}");
    await waitFor(() =>
      expect(api.schematic.apply).toHaveBeenCalledWith(1, {
        type: "set_part_number",
        sheet: 1,
        id: 10,
        manufacturer: null,
        part_number: "GRM188R71H104KA93D",
      }),
    );
  });
});
