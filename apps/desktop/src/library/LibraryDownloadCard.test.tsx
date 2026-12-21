import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend, LibraryDownloadView } from "../api/backend";
import i18n from "../i18n";
import { LibraryDownloadCard } from "./LibraryDownloadCard";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      update: { onChanged: vi.fn() },
      libraryDownload: { status: vi.fn(), check: vi.fn(), install: vi.fn(), cancel: vi.fn(), onProgress: vi.fn() },
    },
  };
});

const api = vi.mocked(backend, { deep: true });
const view = (changes: Partial<LibraryDownloadView> = {}): LibraryDownloadView => ({
  configured: true,
  version: 1,
  available: {
    version: 2,
    name: "Basisbibliothek",
    notes: { "de-DE": "Zwei neue Wandler", "en-US": "Two new converters" },
    fetch: 12_300_000,
    size: 981_000_000,
    needsApp: null,
  },
  lastCheck: 1_800_000_000,
  lastError: null,
  working: false,
  ...changes,
});

beforeEach(async () => {
  vi.resetAllMocks();
  api.update.onChanged.mockResolvedValue(() => undefined);
  api.libraryDownload.onProgress.mockResolvedValue(() => undefined);
  await i18n.changeLanguage("de-DE");
});

describe("a new version of the library", () => {
  it("says what it brings and what it costs, and is fetched only on a click", async () => {
    api.libraryDownload.status.mockResolvedValueOnce(view()).mockResolvedValue(view({ version: 2, available: null }));
    render(<LibraryDownloadCard />);
    const card = await screen.findByTestId("library-download");
    expect(card.textContent).toContain("Zwei neue Wandler");
    expect(card.textContent).toContain("13 MB");
    expect(card.textContent).toContain("981 MB");
    expect(api.libraryDownload.install).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Laden und verwenden" }));
    expect(await screen.findByText("Die Bibliothek ist jetzt auf Fassung 2.")).toBeTruthy();
  });

  it("shows how far it is and can be stopped", async () => {
    let report: (progress: { done: number; total: number }) => void = () => undefined;
    api.libraryDownload.onProgress.mockImplementation((handler) => {
      report = handler;
      return Promise.resolve(() => undefined);
    });
    api.libraryDownload.status.mockResolvedValue(view({ working: true }));
    render(<LibraryDownloadCard />);
    await screen.findByText("Vorhandene Dateien werden geprüft …");
    act(() => report({ done: 5_000_000, total: 12_300_000 }));
    expect(screen.getByText("Geladen: 5 von 13 MB")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Laden und verwenden" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Anhalten" }));
    expect(api.libraryDownload.cancel).toHaveBeenCalled();
  });

  it("is not offered to a TronicCAD that cannot read it", async () => {
    const offer = { ...view().available!, needsApp: "0.6.0" };
    api.libraryDownload.status.mockResolvedValue(view({ available: offer }));
    render(<LibraryDownloadCard />);
    expect((await screen.findByTestId("library-download")).textContent).toContain("0.6.0");
    expect(screen.queryByRole("button", { name: "Laden und verwenden" })).toBeNull();
  });

  it("names a refusal and does not claim to be up to date", async () => {
    const refused = { code: "libraryDownload.badSignature", params: {} };
    api.libraryDownload.status.mockResolvedValue(view({ available: null, lastError: refused }));
    render(<LibraryDownloadCard />);
    expect((await screen.findByRole("alert")).textContent).toContain("Signatur");
    expect(screen.queryByText("Die Bibliothek ist aktuell.")).toBeNull();
  });
});

it("says so when no server is built in", async () => {
  api.libraryDownload.status.mockResolvedValue(view({ configured: false, available: null }));
  render(<LibraryDownloadCard />);
  await screen.findByText(/kein Server für die Bibliothek eingebaut/);
  expect(screen.queryByRole("button")).toBeNull();
});
