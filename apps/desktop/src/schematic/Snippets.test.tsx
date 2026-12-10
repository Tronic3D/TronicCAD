import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend, Snippet } from "../api/backend";
import i18n from "../i18n";
import { clipBounds, GRID } from "./geometry";
import { matchSnippets, referencesOf, SnippetManager, SnippetPanel, SnippetSaveDialog, symbolsOf, today } from "./Snippets";
import { SymbolDef } from "./types";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      pickDirectory: vi.fn(),
      snippets: { folder: vi.fn(), setFolder: vi.fn(), list: vi.fn(), save: vi.fn(), rename: vi.fn(), remove: vi.fn(), place: vi.fn() },
    },
  };
});

const api = vi.mocked(backend, { deep: true });

const resistor: SymbolDef = {
  id: "builtin:resistor",
  name: "Widerstand",
  category: "passive",
  kind: "part",
  reference_prefix: "R",
  default_value: "10k",
  description: "",
  graphics: [{ type: "rect", a: { x: -GRID, y: -2 * GRID }, b: { x: GRID, y: 2 * GRID } }],
  pins: [],
  part: { footprint: null, model_3d: null, manufacturer: null, part_number: null, datasheet: null, limits: [] },
  provenance: { source: "t", author: "t", license: "t", reviewed: false },
};

const part = (id: number, reference: string, x: number) => ({
  id,
  symbol: resistor.id,
  reference,
  value: "10k",
  at: { x, y: 0 },
  rotation: 0 as const,
  mirror: false,
});

const snippet = (name: string, description: string, references: string[]): Snippet => ({
  format: "tronic-snippet",
  version: 1,
  name,
  description,
  created: "2026-12-05",
  program: "TronicCAD 0.1.0",
  clip: {
    components: references.map((reference, i) => part(i + 1, reference, i * 4 * GRID)),
    wires: [{ id: 10, a: { x: 0, y: 0 }, b: { x: 4 * GRID, y: 0 } }],
    buses: [],
    labels: [],
    no_connects: [],
    junctions: [],
  },
  symbols: [resistor],
});

const filter = snippet("RC-Filter", "Tiefpass erster Ordnung", ["R10", "R2"]);
const divider = snippet("Spannungsteiler", "Zwei Widerstände", ["R1"]);

beforeEach(async () => {
  vi.resetAllMocks();
  api.snippets.list.mockResolvedValue({
    snippets: [
      { file: "RC-Filter.tronicsnippet", snippet: filter },
      { file: "Spannungsteiler.tronicsnippet", snippet: divider },
    ],
    unreadable: ["kaputt.tronicsnippet"],
  });
  api.snippets.folder.mockResolvedValue({ path: "C:\\Docs\\TronicCAD\\Snippets", default: true });
  await i18n.changeLanguage("de-DE");
});

describe("snippet helpers", () => {
  it("writes today's date as YYYY-MM-DD in local time", () => {
    expect(today(new Date(2026, 0, 7, 23, 59))).toBe("2026-01-07");
  });

  it("finds snippets by every word in name or description", () => {
    const entries = [{ snippet: filter }, { snippet: divider }];
    expect(matchSnippets(entries, "")).toHaveLength(2);
    expect(matchSnippets(entries, "tiefpass rc").map((e) => e.snippet.name)).toEqual(["RC-Filter"]);
    expect(matchSnippets(entries, "widerstände")).toHaveLength(1);
    expect(matchSnippets(entries, "nichts")).toHaveLength(0);
  });

  it("sorts references naturally and covers parts and wires in the bounds", () => {
    expect(referencesOf(filter)).toEqual(["R2", "R10"]);
    const bounds = clipBounds(filter.clip, symbolsOf(filter));
    expect(bounds).toEqual({ minX: -GRID, minY: -2 * GRID, maxX: 5 * GRID, maxY: 2 * GRID });
    expect(clipBounds({ components: [], wires: [], buses: [], labels: [], no_connects: [], junctions: [] }, {})).toBeNull();
  });
});

describe("SnippetSaveDialog", () => {
  it("saves name and description and stays open when saving failed", async () => {
    const onSave = vi.fn().mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    render(<SnippetSaveDialog count={3} onCancel={vi.fn()} onSave={onSave} />);
    const save = screen.getByRole("button", { name: "Speichern" });
    expect(save).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Name"), "Netzteil");
    await userEvent.type(screen.getByLabelText("Beschreibung"), "5 V");
    await userEvent.click(save);
    expect(onSave).toHaveBeenCalledWith("Netzteil", "5 V");
    await waitFor(() => expect(save).toBeEnabled());
    expect(screen.getByText("Markierte Elemente: 3")).toBeInTheDocument();
  });
});

describe("SnippetPanel", () => {
  it("lists snippets with their information and hands over the chosen one", async () => {
    const onChoose = vi.fn();
    render(<SnippetPanel onChoose={onChoose} onClose={vi.fn()} onError={vi.fn()} />);
    const cards = await screen.findAllByTestId("snippet-card");
    expect(cards).toHaveLength(2);
    expect(screen.getByText("R2, R10")).toBeInTheDocument();
    expect(screen.getByText(/kaputt\.tronicsnippet/)).toBeInTheDocument();
    await userEvent.type(screen.getByRole("searchbox"), "teiler");
    expect(screen.getAllByTestId("snippet-card")).toHaveLength(1);
    await userEvent.click(screen.getByTestId("snippet-card"));
    expect(onChoose).toHaveBeenCalledWith("Spannungsteiler.tronicsnippet", divider);
  });

  it("closes with Escape and reports a list that could not be read", async () => {
    const onClose = vi.fn();
    const onError = vi.fn();
    api.snippets.list.mockRejectedValue({ code: "snippet.noFolder", params: {} });
    render(<SnippetPanel onChoose={vi.fn()} onClose={onClose} onError={onError} />);
    await waitFor(() => expect(onError).toHaveBeenCalledWith({ code: "snippet.noFolder", params: {} }));
    expect(screen.getByText(/Noch keine Snippets/)).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalled();
  });
});

describe("SnippetManager", () => {
  it("renames and deletes only after confirmation", async () => {
    api.snippets.rename.mockResolvedValue("RC-Tiefpass.tronicsnippet");
    api.snippets.remove.mockResolvedValue(undefined);
    render(<SnippetManager canCreate={false} onCreate={vi.fn()} onClose={vi.fn()} onError={vi.fn()} />);
    await userEvent.click(await screen.findByRole("option", { name: "RC-Filter" }));
    const name = screen.getByLabelText("Name");
    await userEvent.clear(name);
    await userEvent.type(name, "RC-Tiefpass");
    await userEvent.click(screen.getByRole("button", { name: "Änderungen speichern" }));
    expect(api.snippets.rename).toHaveBeenCalledWith("RC-Filter.tronicsnippet", "RC-Tiefpass", "Tiefpass erster Ordnung");

    await userEvent.click(await screen.findByRole("option", { name: "Spannungsteiler" }));
    await userEvent.click(screen.getByRole("button", { name: "Löschen" }));
    expect(api.snippets.remove).not.toHaveBeenCalled();
    expect(screen.getByRole("alert")).toHaveTextContent("Spannungsteiler");
    await userEvent.click(screen.getByRole("button", { name: "Löschen" }));
    expect(api.snippets.remove).toHaveBeenCalledWith("Spannungsteiler.tronicsnippet");
  });

  it("offers a new snippet only with a selection and changes the folder", async () => {
    const onCreate = vi.fn();
    api.pickDirectory.mockResolvedValue("D:\\Team\\Snippets");
    api.snippets.setFolder.mockResolvedValue({ path: "D:\\Team\\Snippets", default: false });
    const { rerender } = render(<SnippetManager canCreate={false} onCreate={onCreate} onClose={vi.fn()} onError={vi.fn()} />);
    expect(screen.getByRole("button", { name: "Neu aus Markierung" })).toBeDisabled();
    rerender(<SnippetManager canCreate onCreate={onCreate} onClose={vi.fn()} onError={vi.fn()} />);
    await userEvent.click(screen.getByRole("button", { name: "Neu aus Markierung" }));
    expect(onCreate).toHaveBeenCalled();

    expect(await screen.findByTestId("snippet-folder")).toHaveTextContent("C:\\Docs\\TronicCAD\\Snippets (Standard)");
    expect(screen.getByRole("button", { name: "Standardordner" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Ordner wählen …" }));
    expect(api.snippets.setFolder).toHaveBeenCalledWith("D:\\Team\\Snippets");
    await waitFor(() => expect(screen.getByTestId("snippet-folder")).toHaveTextContent("D:\\Team\\Snippets"));
    expect(screen.getByRole("button", { name: "Standardordner" })).toBeEnabled();
  });
});
