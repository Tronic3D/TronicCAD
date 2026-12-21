import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import i18n from "../i18n";
import { backend } from "../api/backend";
import { encodedLength, ReportDialog, reportBody } from "./ReportDialog";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      supportInfo: vi.fn(),
      report: { open: vi.fn() },
    },
  };
});

const mocked = vi.mocked(backend, true);

beforeEach(async () => {
  vi.clearAllMocks();
  await i18n.changeLanguage("de-DE");
  mocked.supportInfo.mockResolvedValue({ version: "0.3.0", platform: "windows-x86_64", settings_persistent: true, contact: null });
  mocked.report.open.mockResolvedValue(undefined);
});

describe("report text", () => {
  it("puts the description first and only what was chosen after it", () => {
    const heads = { system: "Systemangaben", errors: "Fehlermeldungen" };
    expect(reportBody({ description: " Absturz \n", system: null, errors: [] }, heads)).toBe("Absturz");
    expect(
      reportBody({ description: "Absturz", system: ["TronicCAD 0.3.0"], errors: [{ code: "pcb.io", message: "Datei fehlt" }] }, heads),
    ).toBe("Absturz\n\n### Systemangaben\n- TronicCAD 0.3.0\n\n### Fehlermeldungen\n- `pcb.io`: Datei fehlt");
  });

  it("counts the length as the backend encodes it", () => {
    expect(encodedLength("a b")).toBe(5);
    expect(encodedLength("ä")).toBe(6);
    expect(encodedLength("(!)")).toBe(9);
  });
});

describe("ReportDialog", () => {
  it("opens a draft with type, title, description and the system details", async () => {
    const onClose = vi.fn();
    render(<ReportDialog errors={[]} onClose={onClose} />);
    const dialog = screen.getByRole("dialog", { name: "Fehler melden" });
    const open = screen.getByRole("button", { name: "Auf GitHub öffnen" });
    expect(open).toBeDisabled();
    // Without error messages in this session there is nothing to attach.
    expect(screen.getByLabelText("Keine Fehlermeldungen in dieser Sitzung")).toBeDisabled();

    fireEvent.change(screen.getByLabelText("Art"), { target: { value: "feature" } });
    fireEvent.change(screen.getByLabelText("Titel"), { target: { value: "Raster in Zoll" } });
    fireEvent.change(screen.getByLabelText("Beschreibung"), { target: { value: "Bitte auch 25 mil." } });
    expect(await screen.findByText(/- TronicCAD 0\.3\.0/)).toBeInTheDocument();
    expect(dialog).toHaveTextContent("Der Entwurf wird öffentlich.");
    fireEvent.click(open);

    expect(await screen.findByText(/Der Entwurf ist im Browser geöffnet/)).toBeInTheDocument();
    expect(mocked.report.open).toHaveBeenCalledWith(
      "feature",
      "Raster in Zoll",
      "Bitte auch 25 mil.\n\n### Systemangaben\n- TronicCAD 0.3.0\n- System: windows-x86_64\n- Sprache: de-DE",
    );
  });

  it("attaches the error messages only while their box is ticked, and leaves the system out on request", async () => {
    render(<ReportDialog errors={[{ code: "pcb.io", message: "Datei fehlt" }]} onClose={vi.fn()} />);
    fireEvent.change(screen.getByLabelText("Beschreibung"), { target: { value: "Beim Öffnen" } });
    await screen.findByText(/- TronicCAD 0\.3\.0/);
    fireEvent.click(screen.getByLabelText("Systemangaben (Version, System, Sprache)"));
    expect(screen.getByTestId("report-preview")).toHaveTextContent("Beim Öffnen ### Fehlermeldungen - `pcb.io`: Datei fehlt");
    fireEvent.click(screen.getByLabelText("Letzte Fehlermeldungen dieser Sitzung (1)"));
    expect(screen.getByTestId("report-preview").textContent).toBe("Beim Öffnen");
    fireEvent.click(screen.getByRole("button", { name: "Auf GitHub öffnen" }));
    await screen.findByText(/Der Entwurf ist im Browser geöffnet/);
    expect(mocked.report.open).toHaveBeenCalledWith("bug", "", "Beim Öffnen");
  });

  it("refuses a draft too long for GitHub before it opens anything", async () => {
    render(<ReportDialog errors={[]} onClose={vi.fn()} />);
    fireEvent.change(screen.getByLabelText("Beschreibung"), { target: { value: "ä".repeat(1400) } });
    expect(await screen.findByRole("alert")).toHaveTextContent("Zu lang für einen Entwurf auf GitHub.");
    expect(screen.getByRole("button", { name: "Auf GitHub öffnen" })).toBeDisabled();
  });

  it("shows what the backend refuses", async () => {
    mocked.report.open.mockRejectedValue({ code: "report.badTitle", params: { max: 200 } });
    render(<ReportDialog errors={[]} onClose={vi.fn()} />);
    fireEvent.change(screen.getByLabelText("Titel"), { target: { value: "x" } });
    fireEvent.click(screen.getByRole("button", { name: "Auf GitHub öffnen" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("höchstens 200 Zeichen");
  });

  it("speaks every language", async () => {
    for (const [language, open] of [
      ["en-US", "Open on GitHub"],
      ["fr-FR", "Ouvrir sur GitHub"],
      ["zh-CN", "在 GitHub 上打开"],
    ]) {
      await i18n.changeLanguage(language);
      const { unmount } = render(<ReportDialog errors={[]} onClose={vi.fn()} />);
      expect(screen.getByRole("button", { name: open })).toBeInTheDocument();
      unmount();
    }
  });
});
