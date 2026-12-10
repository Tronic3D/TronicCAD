// Footprint presets of the part designer: through-hole or surface-mount, then
// a group, then a package with usual sizes. They only fill the template form;
// every value can be changed before the pads are made. Sizes in millimetres,
// as typed. They are guide values close to common library footprints, to be
// checked against the datasheet of the part.
import { TemplateForm } from "./model";

export type Mount = "tht" | "smd";

export type Group =
  | "axial"
  | "radial"
  | "dip"
  | "header"
  | "to"
  | "terminal"
  | "chip"
  | "diode"
  | "sot"
  | "tab"
  | "soic"
  | "qfp"
  | "qfn"
  | "bga";

export const GROUPS: Record<Mount, Group[]> = {
  tht: ["axial", "radial", "dip", "header", "to", "terminal"],
  smd: ["chip", "diode", "sot", "tab", "soic", "qfp", "qfn", "bga"],
};

export interface Preset {
  /** The package name, the same in every language. */
  name: string;
  group: Group;
  template: TemplateForm;
}

const blank: TemplateForm = {
  kind: "chip",
  pins: "",
  rows: "",
  pitch: "",
  span: "",
  padWidth: "",
  padHeight: "",
  drill: "",
  tabWidth: "",
  tabHeight: "",
  thermal: "",
  columns: "",
};

const form = (values: Partial<TemplateForm> & Pick<TemplateForm, "kind">): TemplateForm => ({ ...blank, ...values });

/** One row of leads through the board: header, SIP, TO packages, two-lead parts. */
const row = (pins: number, pitch: string, pad: string, drill: string) =>
  form({ kind: "header", pins: String(pins), rows: "1", pitch, padWidth: pad, drill });

const dip = (pins: number, span = "7.62") =>
  form({ kind: "dual", pins: String(pins), pitch: "2.54", span, padWidth: "1.6", padHeight: "1.6", drill: "0.8" });

const chip = (pitch: string, padWidth: string, padHeight: string) => form({ kind: "chip", pitch, padWidth, padHeight });

const dual = (pins: number, pitch: string, span: string, padWidth: string, padHeight: string) =>
  form({ kind: "dual", pins: String(pins), pitch, span, padWidth, padHeight });

const quad = (pins: number, pitch: string, span: string, padWidth: string, padHeight: string) =>
  form({ kind: "quad", pins: String(pins), pitch, span, padWidth, padHeight });

const qfn = (pins: number, pitch: string, span: string, thermal: string) =>
  form({ kind: "qfn", pins: String(pins), pitch, span, padWidth: "0.8", padHeight: "0.25", thermal });

const sot = (pins: number, pitch: string, span: string, padWidth: string, padHeight: string) =>
  form({ kind: "sot", pins: String(pins), pitch, span, padWidth, padHeight });

const bga = (rows: number, pitch: string, ball: string) =>
  form({ kind: "bga", rows: String(rows), columns: String(rows), pitch, padWidth: ball });

export const PRESETS: Preset[] = [
  // Axial: resistors and diodes lying flat.
  { name: "Axial 7,62 mm (R 1/8 W, DO-35)", group: "axial", template: row(2, "7.62", "1.6", "0.8") },
  { name: "Axial 10,16 mm (R 1/4 W)", group: "axial", template: row(2, "10.16", "1.6", "0.8") },
  { name: "Axial 12,7 mm (R 1/2 W)", group: "axial", template: row(2, "12.7", "1.8", "0.9") },
  { name: "DO-41 10,16 mm", group: "axial", template: row(2, "10.16", "2", "1") },
  { name: "DO-201 15,24 mm", group: "axial", template: row(2, "15.24", "2.6", "1.4") },
  // Radial: standing capacitors, LEDs.
  { name: "Radial 2,0 mm (Ø 4–5 mm)", group: "radial", template: row(2, "2", "1.4", "0.7") },
  { name: "Radial 2,5 mm (Ø 5–6,3 mm, LED 5 mm)", group: "radial", template: row(2, "2.5", "1.6", "0.8") },
  { name: "Radial 3,5 mm (Ø 8 mm)", group: "radial", template: row(2, "3.5", "1.8", "0.9") },
  { name: "Radial 5,0 mm (Ø 10–13 mm, Folie)", group: "radial", template: row(2, "5", "2", "1") },
  { name: "Radial 7,5 mm (Ø 16–18 mm)", group: "radial", template: row(2, "7.5", "2.4", "1.2") },
  // DIP.
  ...[8, 14, 16, 18, 20, 24, 28].map((pins) => ({ name: `DIP-${pins}`, group: "dip" as const, template: dip(pins) })),
  { name: "DIP-28 breit (15,24 mm)", group: "dip", template: dip(28, "15.24") },
  { name: "DIP-40", group: "dip", template: dip(40, "15.24") },
  // Headers and SIP.
  { name: "Stiftleiste 1 × 4, 2,54 mm", group: "header", template: row(4, "2.54", "1.7", "1") },
  { name: "Stiftleiste 2 × 5, 2,54 mm", group: "header", template: form({ kind: "header", pins: "10", rows: "2", pitch: "2.54", padWidth: "1.7", drill: "1" }) },
  { name: "Stiftleiste 1 × 4, 1,27 mm", group: "header", template: row(4, "1.27", "1", "0.65") },
  { name: "SIP-8", group: "header", template: row(8, "2.54", "1.6", "0.8") },
  // TO packages.
  { name: "TO-92 in Reihe, 1,27 mm", group: "to", template: row(3, "1.27", "1.05", "0.75") },
  { name: "TO-92 gebogen, 2,54 mm", group: "to", template: row(3, "2.54", "1.5", "0.8") },
  { name: "TO-220-3", group: "to", template: row(3, "2.54", "2", "1.2") },
  { name: "TO-247-3", group: "to", template: row(3, "5.45", "2.6", "1.5") },
  // Terminal blocks.
  { name: "Schraubklemme 2-polig, 5,08 mm", group: "terminal", template: row(2, "5.08", "2.6", "1.3") },
  { name: "Schraubklemme 3-polig, 5,08 mm", group: "terminal", template: row(3, "5.08", "2.6", "1.3") },
  { name: "Schraubklemme 2-polig, 3,5 mm", group: "terminal", template: row(2, "3.5", "2.2", "1.1") },
  // Chip resistors and capacitors.
  { name: "0402", group: "chip", template: chip("1.02", "0.54", "0.64") },
  { name: "0603", group: "chip", template: chip("1.65", "0.8", "0.95") },
  { name: "0805", group: "chip", template: chip("1.825", "1.025", "1.4") },
  { name: "1206", group: "chip", template: chip("2.925", "1.125", "1.75") },
  { name: "1210", group: "chip", template: chip("2.925", "1.125", "2.65") },
  { name: "2010", group: "chip", template: chip("4.875", "1.275", "2.5") },
  { name: "2512", group: "chip", template: chip("6.25", "1.525", "3.35") },
  // Two-lead SMD diodes.
  { name: "SOD-323", group: "diode", template: chip("2.2", "0.6", "0.5") },
  { name: "SOD-123", group: "diode", template: chip("3.3", "0.9", "1.2") },
  { name: "SMA (DO-214AC)", group: "diode", template: chip("4", "2.5", "1.7") },
  { name: "SMB (DO-214AA)", group: "diode", template: chip("4.3", "2.5", "2.3") },
  { name: "SMC (DO-214AB)", group: "diode", template: chip("6.8", "3.3", "3.5") },
  // SOT.
  { name: "SOT-23", group: "sot", template: sot(3, "0.95", "2.2", "0.6", "1") },
  { name: "SOT-23-5", group: "sot", template: sot(5, "0.95", "2.2", "0.6", "1") },
  { name: "SOT-23-6", group: "sot", template: sot(6, "0.95", "2.2", "0.6", "1") },
  { name: "SC-70 (SOT-323)", group: "sot", template: sot(3, "0.65", "1.9", "0.4", "0.8") },
  // Leads and a tab.
  {
    name: "SOT-223",
    group: "tab",
    template: form({ kind: "tab", pins: "3", pitch: "2.3", span: "6.3", padWidth: "1", padHeight: "2", tabWidth: "3.6", tabHeight: "2" }),
  },
  // Two rows.
  { name: "SOIC-8", group: "soic", template: dual(8, "1.27", "5.4", "1.55", "0.6") },
  { name: "SOIC-14", group: "soic", template: dual(14, "1.27", "5.4", "1.55", "0.6") },
  { name: "SOIC-16", group: "soic", template: dual(16, "1.27", "5.4", "1.55", "0.6") },
  { name: "SOIC-16 breit (7,5 mm)", group: "soic", template: dual(16, "1.27", "9.3", "2", "0.6") },
  { name: "MSOP-8", group: "soic", template: dual(8, "0.65", "4.4", "1.45", "0.4") },
  { name: "TSSOP-14", group: "soic", template: dual(14, "0.65", "5.8", "1.45", "0.4") },
  { name: "TSSOP-20", group: "soic", template: dual(20, "0.65", "5.8", "1.45", "0.4") },
  { name: "SSOP-28 (5,3 mm)", group: "soic", template: dual(28, "0.65", "7.2", "1.75", "0.45") },
  // Four sides.
  { name: "TQFP-32 (7 × 7 mm)", group: "qfp", template: quad(32, "0.8", "8.4", "1.5", "0.55") },
  { name: "TQFP-44 (10 × 10 mm)", group: "qfp", template: quad(44, "0.8", "11.4", "1.5", "0.55") },
  { name: "LQFP-48 (7 × 7 mm)", group: "qfp", template: quad(48, "0.5", "8.4", "1.5", "0.3") },
  { name: "LQFP-64 (10 × 10 mm)", group: "qfp", template: quad(64, "0.5", "11.4", "1.5", "0.3") },
  { name: "LQFP-100 (14 × 14 mm)", group: "qfp", template: quad(100, "0.5", "15.4", "1.5", "0.3") },
  // Four sides with an exposed pad.
  { name: "QFN-16 (3 × 3 mm)", group: "qfn", template: qfn(16, "0.5", "2.9", "1.7") },
  { name: "QFN-20 (4 × 4 mm)", group: "qfn", template: qfn(20, "0.5", "3.9", "2.6") },
  { name: "QFN-24 (4 × 4 mm)", group: "qfn", template: qfn(24, "0.5", "3.9", "2.6") },
  { name: "VQFN-28 (4 × 4 mm, 0,45 mm)", group: "qfn", template: { ...qfn(28, "0.45", "3.9", "2.6"), padHeight: "0.24" } },
  { name: "QFN-32 (5 × 5 mm)", group: "qfn", template: qfn(32, "0.5", "4.9", "3.1") },
  // Ball grids.
  { name: "BGA 8 × 8, 0,8 mm", group: "bga", template: bga(8, "0.8", "0.4") },
  { name: "BGA 10 × 10, 1,0 mm", group: "bga", template: bga(10, "1", "0.5") },
  { name: "BGA 12 × 12, 0,5 mm", group: "bga", template: bga(12, "0.5", "0.25") },
];

export const mountOf = (group: Group): Mount => (GROUPS.tht.includes(group) ? "tht" : "smd");

export const presetsOf = (group: Group) => PRESETS.filter((preset) => preset.group === group);
