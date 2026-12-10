// Prices and stock for the bill of materials, as the backend sends them
// (crate tronic-prices, src-tauri/src/prices.rs).

export interface PriceBreak {
  quantity: number;
  unit_price: number;
}

export interface Offer {
  part_number: string;
  manufacturer: string | null;
  sku: string | null;
  stock: number | null;
  lead_time: string | null;
  currency: string;
  breaks: PriceBreak[];
  minimum: number | null;
  multiple: number | null;
  url: string | null;
}

export interface LineCost {
  ordered: number;
  unit_price: number;
  total: number;
  currency: string;
  in_stock: boolean | null;
}

export interface BomLine {
  references: string[];
  value: string;
  footprint: string | null;
  manufacturer: string | null;
  part_number: string | null;
  quantity: number;
  /** (sheet, id) of each part of the line. */
  parts: [number, number][];
}

export interface LineQuote {
  /** Seconds since 1970. */
  fetched: number;
  found: boolean;
  cost: LineCost | null;
  offer: Offer | null;
}

export interface ProviderTotal {
  currency: string;
  total: number;
  missing: number;
  mixed: boolean;
}

export interface BomView {
  boards: number;
  rows: { line: BomLine; quotes: Record<string, LineQuote> }[];
  totals: Record<string, ProviderTotal>;
  /** What a query sends. */
  outgoing: { part_number: string; quantity: number }[];
}

export interface OwnSource {
  id: string;
  name: string;
  url: string;
}

export interface PriceSettings {
  digikey_account_id: string;
  digikey_site: string;
  digikey_currency: string;
  tme_country: string;
  tme_currency: string;
  own: OwnSource[];
}

export interface ProviderState {
  id: string;
  kind: "mouser" | "digikey" | "tme" | "own";
  name: string;
  ready: boolean;
  consent: boolean;
}

export interface PriceSetup {
  settings: PriceSettings;
  providers: ProviderState[];
}

/** Provider, then field, then the new secret; "" removes it. */
export type Secrets = Record<string, Record<string, string>>;
