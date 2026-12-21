import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend, LibrarySource, OwnLibraryInfo } from "../api/backend";
import i18n from "../i18n";
import { SourcesSection } from "./SourcesSection";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      pickDirectory: vi.fn(),
      libraryDownload: { status: vi.fn(), onProgress: vi.fn() },
      update: { onChanged: vi.fn() },
      sources: {
        list: vi.fn(),
        detect: vi.fn(),
        add: vi.fn(),
        inspect: vi.fn(),
        remove: vi.fn(),
        reindex: vi.fn(),
        onChanged: vi.fn(),
        base: vi.fn(),
      },
      libraries: { own: vi.fn(), setOwnPath: vi.fn(), create: vi.fn(), openFolder: vi.fn(), writable: vi.fn() },
    },
  };
});

const api = vi.mocked(backend, { deep: true });

const own: OwnLibraryInfo = {
  path: "C:\\Users\\a\\Documents\\TronicCAD\\Bibliotheken\\Eigene",
  defaultPath: "C:\\Users\\a\\Documents\\TronicCAD\\Bibliotheken\\Eigene",
  present: true,
  symbols: 3,
  footprints: 3,
  unreadable: 0,
  migrated: 2,
  legacyFile: "C:\\data\\library\\own-library.troniclib",
  previousKept: null,
};

const tronic: LibrarySource = {
  id: "s2",
  name: "Team",
  path: "N:\\Team\\Bibliothek",
  license: "",
  enabled: true,
  kind: "tronic",
  status: "ready",
  symbols: 5,
  usable: 5,
  footprints: 4,
  usableFootprints: 4,
  unreadable: 0,
};

beforeEach(async () => {
  vi.resetAllMocks();
  api.libraryDownload.status.mockRejectedValue(new Error("not asked here"));
  api.libraryDownload.onProgress.mockResolvedValue(() => undefined);
  api.update.onChanged.mockResolvedValue(() => undefined);
  api.sources.list.mockResolvedValue([tronic]);
  api.sources.detect.mockResolvedValue([]);
  api.sources.onChanged.mockResolvedValue(() => undefined);
  api.sources.base.mockResolvedValue({ status: "missing", name: "", license: "", path: null, symbols: 0, footprints: 0 });
  api.libraries.own.mockResolvedValue(own);
  await i18n.changeLanguage("de-DE");
});

describe("libraries in the settings", () => {
  it("show the base library with its parts, licence and that it is read only", async () => {
    api.sources.base.mockResolvedValue({
      status: "ready",
      name: "Basisbibliothek 9.0.9",
      license: "CC BY-SA 4.0",
      path: "C:\\Programme\\TronicCAD\\Basisbibliothek",
      symbols: 21316,
      footprints: 13898,
    });
    render(<SourcesSection />);
    const base = await screen.findByTestId("base-library");
    await waitFor(() => expect(base.dataset.status).toBe("ready"));
    expect(base.textContent).toContain("Basisbibliothek 9.0.9");
    expect(base.textContent).toContain("21.316");
    expect(base.textContent).toContain("CC BY-SA 4.0");
    expect(base.textContent).toContain("Nur lesbar");
  });

  it("keep the newest answer when an older one arrives last", async () => {
    const answers: ((list: LibrarySource[]) => void)[] = [];
    api.sources.list.mockImplementation(() => new Promise((resolve) => answers.push(resolve)));
    let changed: () => void = () => undefined;
    api.sources.onChanged.mockImplementation(async (handler) => {
      changed = handler;
      return () => undefined;
    });
    render(<SourcesSection />);
    await waitFor(() => expect(api.sources.onChanged).toHaveBeenCalled());
    // Reading ends while the first question is still on its way.
    act(() => changed());
    expect(answers).toHaveLength(2);
    await act(async () => answers[1]?.([{ ...tronic, kind: "kicad", status: "ready" }]));
    expect(await screen.findByText("Bereit")).toBeTruthy();
    await act(async () => answers[0]?.([{ ...tronic, kind: "kicad", status: "indexing" }]));
    expect(screen.getByText("Bereit")).toBeTruthy();
  });

  it("say when the installation has no base library", async () => {
    render(<SourcesSection />);
    expect(await screen.findByText("Diese Installation enthält keine TronicCAD-Bibliothek.")).toBeTruthy();
  });

  it("speak of libraries in general, with KiCad as an example", async () => {
    render(<SourcesSection />);
    const intro = await screen.findByText(/Bauteilbibliotheken/);
    expect(intro.textContent).toContain("zum Beispiel KiCad");
    expect(intro.textContent).not.toMatch(/^Fügen Sie Ordner mit KiCad/);
  });

  it("show the own library on top, with its folder and what was taken over", async () => {
    render(<SourcesSection />);
    const card = await screen.findByTestId("own-library");
    expect(within(card).getByTestId("own-library-path").textContent).toBe(own.path);
    expect(card.textContent).toContain("Symbole: 3 · Footprints: 3");
    expect(card.textContent).toContain("2 Bauteile wurden aus der bisherigen Bibliotheksdatei übernommen");
    expect(screen.queryByRole("button", { name: "Standardordner verwenden" })).toBeNull();
    await userEvent.click(within(card).getByRole("button", { name: "Ordner öffnen" }));
    expect(api.libraries.openFolder).toHaveBeenCalledWith("own");
  });

  it("mark TronicCAD libraries apart from KiCad ones", async () => {
    render(<SourcesSection />);
    const item = await screen.findByTestId("library-source");
    expect(item.dataset.kind).toBe("tronic");
    expect(item.textContent).toContain("TronicCAD-Bibliothek");
    expect(item.textContent).toContain("Symbole: 5 · Footprints: 4");
    expect(item.textContent).toContain("Lizenz: nicht angegeben.");
    expect(within(item).getByRole("button", { name: "Neu lesen" })).toBeTruthy();
  });

  it("ask before an empty folder is set up, and list what is created", async () => {
    api.pickDirectory.mockResolvedValue("D:\\Leer");
    api.sources.inspect.mockResolvedValue({
      kind: "empty",
      name: "Leer",
      missing: ["tronic-library.json", "symbols", "footprints", "3dmodels", "datasheets"],
    });
    api.libraries.create.mockResolvedValue({ libraries: [], last: "s3" });
    render(<SourcesSection />);
    await userEvent.click(await screen.findByRole("button", { name: "Ordner hinzufügen …" }));
    const dialog = await screen.findByRole("dialog", { name: "Als TronicCAD-Bibliothek einrichten?" });
    const items = within(within(dialog).getByTestId("setup-list")).getAllByRole("listitem");
    expect(items.map((item) => item.textContent)).toEqual(["tronic-library.json", "symbols", "footprints", "3dmodels", "datasheets"]);
    expect(within(dialog).queryByRole("button", { name: "Nur lesen" })).toBeNull();
    expect(api.libraries.create).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Einrichten" }));
    expect(api.libraries.create).toHaveBeenCalledWith("D:\\Leer", "Leer");
    expect(api.sources.add).not.toHaveBeenCalled();
  });

  it("let a folder with other files be added for reading only", async () => {
    api.pickDirectory.mockResolvedValue("D:\\Gemischt");
    api.sources.inspect.mockResolvedValue({ kind: "other", name: "Gemischt", missing: ["tronic-library.json", "symbols"] });
    api.sources.add.mockResolvedValue([tronic]);
    render(<SourcesSection />);
    await userEvent.click(await screen.findByRole("button", { name: "Ordner hinzufügen …" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain("Die vorhandenen Dateien bleiben unverändert.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Nur lesen" }));
    expect(api.sources.add).toHaveBeenCalledWith("D:\\Gemischt");
    expect(api.libraries.create).not.toHaveBeenCalled();
  });

  it("add a KiCad folder at once, without asking", async () => {
    api.pickDirectory.mockResolvedValue("C:\\KiCad\\share");
    api.sources.inspect.mockResolvedValue({ kind: "kicad", name: "KiCad", missing: [] });
    api.sources.add.mockResolvedValue([]);
    render(<SourcesSection />);
    await userEvent.click(await screen.findByRole("button", { name: "Ordner hinzufügen …" }));
    await waitFor(() => expect(api.sources.add).toHaveBeenCalledWith("C:\\KiCad\\share"));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("move the own library and say that the previous folder stays a source", async () => {
    api.pickDirectory.mockResolvedValue("E:\\Neu");
    api.sources.inspect.mockResolvedValue({ kind: "empty", name: "Neu", missing: [] });
    api.libraries.setOwnPath.mockResolvedValue({ ...own, path: "E:\\Neu", previousKept: own.path });
    render(<SourcesSection />);
    await userEvent.click(await screen.findByRole("button", { name: "Ordner ändern …" }));
    await waitFor(() => expect(api.libraries.setOwnPath).toHaveBeenCalledWith("E:\\Neu", false));
    expect((await screen.findByRole("status")).textContent).toContain("bleibt als Bibliotheksquelle eingetragen");
  });

  it("refuse a KiCad folder for a new library", async () => {
    api.pickDirectory.mockResolvedValue("C:\\KiCad\\share");
    api.sources.inspect.mockResolvedValue({ kind: "kicad", name: "KiCad", missing: [] });
    render(<SourcesSection />);
    await userEvent.click(await screen.findByRole("button", { name: "Neue Bibliothek anlegen …" }));
    expect((await screen.findByRole("alert")).textContent).toContain("enthält KiCad-Bibliotheken");
    expect(api.libraries.create).not.toHaveBeenCalled();
  });
});
