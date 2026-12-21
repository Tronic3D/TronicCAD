import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DatasheetOverview } from "./types";
import "../i18n";

const overview = vi.fn();
const assign = vi.fn();
const suggestions = vi.fn();
const openDatasheet = vi.fn(async () => undefined);
vi.mock("../api/backend", () => ({
  backend: {
    datasheets: { overview: () => overview(), assign: (choices: unknown) => assign(choices), suggestions: (names: unknown) => suggestions(names) },
    schematic: { openDatasheet: (...args: unknown[]) => openDatasheet(...(args as [])) },
  },
}));

const { DatasheetDialog } = await import("./DatasheetDialog");
const { DatasheetOffer } = await import("../schematic/DatasheetOffer");

const file = (name: string, text: "read" | "none" = "read", used = 0) => ({ path: `C:\\L\\${name}`, name, library: "own", text, used });
const found: DatasheetOverview = {
  libraries: [{ key: "own", name: "Eigene" }],
  files: [file("lm358.pdf"), file("scan.pdf", "none"), file("used.pdf", "read", 1)],
  parts: [
    { library: "own", id: "own:X", name: "X", missing: null, suggestions: [] },
    { library: "own", id: "own:LM358DR", name: "LM358DR", missing: null, suggestions: [{ path: "C:\\L\\lm358.pdf", name: "lm358.pdf", evidence: "fileName", exact: false }] },
  ],
};

beforeEach(() => {
  for (const mock of [overview, assign, suggestions, openDatasheet]) mock.mockReset();
  overview.mockResolvedValue(found);
  openDatasheet.mockResolvedValue(undefined);
});

describe("DatasheetDialog", () => {
  it("suggests without ticking and stores only what the user ticked", async () => {
    assign.mockResolvedValue({ assigned: ["LM358DR"], kept: [] });
    render(<DatasheetDialog onClose={vi.fn()} onError={vi.fn()} />);
    const rows = await screen.findAllByTestId("datasheet-part");
    expect(rows[0]).toHaveTextContent("LM358DR");
    for (const box of screen.getAllByRole("checkbox")) expect(box).not.toBeChecked();
    const apply = document.querySelector("button.primary") as HTMLButtonElement;
    expect(apply).toBeDisabled();
    fireEvent.click(within(rows[0] as HTMLElement).getByRole("checkbox"));
    fireEvent.click(apply);
    await waitFor(() => expect(assign).toHaveBeenCalledWith([{ library: "own", id: "own:LM358DR", path: "C:\\L\\lm358.pdf" }]));
    expect(await screen.findByTestId("datasheets-done")).toHaveTextContent("LM358DR");
  });

  it("ticks a part whose file is chosen by hand, and opens the file", async () => {
    render(<DatasheetDialog onClose={vi.fn()} onError={vi.fn()} />);
    const row = (await screen.findAllByTestId("datasheet-part"))[1] as HTMLElement;
    expect(within(row).getByRole("checkbox")).toBeDisabled();
    fireEvent.change(within(row).getByRole("combobox"), { target: { value: "C:\\L\\scan.pdf" } });
    expect(within(row).getByRole("checkbox")).toBeChecked();
    fireEvent.click(within(row).getByRole("button"));
    expect(openDatasheet).toHaveBeenCalledWith("C:\\L\\scan.pdf");
  });

  it("lists only the PDFs no part names", async () => {
    render(<DatasheetDialog onClose={vi.fn()} onError={vi.fn()} />);
    const unused = await screen.findByTestId("datasheets-unused");
    expect(unused.querySelectorAll("li")).toHaveLength(2);
    expect(unused).not.toHaveTextContent("used.pdf");
  });

  it("says where to put PDFs when there are none, and reports a failure", async () => {
    overview.mockResolvedValueOnce({ ...found, files: [] });
    const { unmount } = render(<DatasheetDialog onClose={vi.fn()} onError={vi.fn()} />);
    expect(await screen.findByTestId("datasheets-empty")).toBeInTheDocument();
    unmount();
    overview.mockRejectedValueOnce({ code: "x", params: {} });
    const onError = vi.fn();
    render(<DatasheetDialog onClose={vi.fn()} onError={onError} />);
    await waitFor(() => expect(onError).toHaveBeenCalled());
  });
});

describe("DatasheetOffer", () => {
  it("offers matching PDFs of a placed part and shows nothing without one", async () => {
    suggestions.mockResolvedValueOnce([{ path: "C:\\L\\lm358.pdf", name: "lm358.pdf", evidence: "fileName", exact: true }]);
    const onChoose = vi.fn();
    const { rerender } = render(<DatasheetOffer names={["LM358"]} onChoose={onChoose} />);
    fireEvent.click(await screen.findByRole("button"));
    expect(onChoose).toHaveBeenCalledWith("C:\\L\\lm358.pdf");
    suggestions.mockRejectedValueOnce(new Error("no"));
    rerender(<DatasheetOffer names={["100n"]} onChoose={onChoose} />);
    await waitFor(() => expect(screen.queryByTestId("datasheet-offer")).toBeNull());
  });
});
