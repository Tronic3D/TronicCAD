import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../api/backend";
import i18n from "../i18n";
import { ShareSection } from "./ShareSection";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      designer: { list: vi.fn() },
      share: { settings: vi.fn(), setSettings: vi.fn(), preview: vi.fn(), submit: vi.fn(), submissions: vi.fn(), refresh: vi.fn(), withdraw: vi.fn() },
    },
  };
});

const api = vi.mocked(backend, { deep: true });

const preview = {
  summary: { name: "Sensor", pins: 8, pads: 9, bodyParts: 12, model: null, modelLeftOut: true, datasheet: null, datasheetLeftOut: true, bytes: 5000 },
  symbol: { id: "own:Sensor", name: "Sensor", graphics: [], pins: [] },
  footprint: { name: "Sensor", pads: [], silk: [], courtyard: [{ x: 0, y: 0 }, { x: 1, y: 1 }] },
};

beforeEach(async () => {
  vi.resetAllMocks();
  api.share.settings.mockResolvedValue({ server: "https://troniccad.de/api/v1/", enabled: false, defaultServer: "https://troniccad.de/api/v1/" });
  api.designer.list.mockResolvedValue([{ id: "own:Sensor", name: "Sensor", pins: 8, pads: 9, footprint: "Sensor", model: "s.step", fromProposal: false, library: "own" }]);
  api.share.submissions.mockResolvedValue([]);
  api.share.preview.mockResolvedValue(preview as never);
  await i18n.changeLanguage("de-DE");
});

describe("sharing own parts", () => {
  it("shows what goes out and sends only when switched on, credited and with consent", async () => {
    api.share.setSettings.mockResolvedValue({ server: "https://troniccad.de/api/v1/", enabled: true, defaultServer: "https://troniccad.de/api/v1/" });
    api.share.submit.mockResolvedValue([{ id: "p1", name: "Sensor", part: "own:Sensor", server: "https://troniccad.de/api/v1/", sentAt: "2026-11-30T18:00:00Z", status: { status: "submitted" }, problem: null }]);
    const onFailure = vi.fn();
    render(<ShareSection onFailure={onFailure} />);
    const section = await screen.findByTestId("share-section");
    await userEvent.selectOptions(within(section).getByLabelText("Eigenes Bauteil"), "own/own:Sensor");
    const shown = await within(section).findByTestId("share-preview");
    within(shown).getByText("Symbol „Sensor“ mit 8 Pins");
    within(shown).getByText(/3D-Modell bleibt hier/);
    within(shown).getByText(/Datenblatt-Datei auf diesem Rechner wird nicht gesendet/);
    const send = within(section).getByRole("button", { name: "Senden" });
    expect(send).toBeDisabled();
    // Switched on, named and consented: now it can go.
    await userEvent.click(within(section).getByLabelText("Teilen einschalten"));
    await waitFor(() => expect(api.share.setSettings).toHaveBeenCalledWith("https://troniccad.de/api/v1/", true));
    await userEvent.type(within(section).getByLabelText("Name für die Nennung"), "Erika");
    expect(send).toBeDisabled();
    await userEvent.click(within(section).getByLabelText(/Ich stelle dieses Bauteil unter die Lizenz CC BY-SA 4.0/));
    await waitFor(() => expect(send).toBeEnabled());
    await userEvent.click(send);
    await waitFor(() => expect(api.share.submit).toHaveBeenCalledWith({ id: "own:Sensor", library: "own", ownModel: false, attribution: "Erika", contact: null, consent: true }));
    await within(section).findByText("„Sensor“ wurde eingereicht.");
    within(await within(section).findByTestId("share-list")).getByText("eingereicht");
  });

  it("can share anonymously and include a model the user made", async () => {
    api.share.settings.mockResolvedValue({ server: "https://troniccad.de/api/v1/", enabled: true, defaultServer: "https://troniccad.de/api/v1/" });
    api.share.submit.mockResolvedValue([]);
    render(<ShareSection onFailure={vi.fn()} />);
    const section = await screen.findByTestId("share-section");
    await userEvent.selectOptions(within(section).getByLabelText("Eigenes Bauteil"), "own/own:Sensor");
    await within(section).findByTestId("share-preview");
    await userEvent.click(within(section).getByLabelText(/3D-Modell habe ich selbst erstellt/));
    await waitFor(() => expect(api.share.preview).toHaveBeenLastCalledWith("own:Sensor", "own", true));
    await userEvent.click(within(section).getByLabelText(/Anonym teilen/));
    expect(within(section).queryByLabelText("Name für die Nennung")).toBeNull();
    await userEvent.click(within(section).getByLabelText(/Ich stelle dieses Bauteil/));
    await userEvent.click(within(section).getByRole("button", { name: "Senden" }));
    await waitFor(() => expect(api.share.submit).toHaveBeenCalledWith(expect.objectContaining({ attribution: null, ownModel: true })));
  });

  it("names a part of another library and follows submissions", async () => {
    api.share.preview.mockRejectedValue({ code: "share.notOwn", params: { origin: "KiCad Device" } });
    api.share.submissions.mockResolvedValue([{ id: "p1", name: "Sensor", part: "own:Sensor", server: "s", sentAt: "2026-11-30T18:00:00Z", status: { status: "in_review" }, problem: null }]);
    api.share.refresh.mockResolvedValue([{ id: "p1", name: "Sensor", part: "own:Sensor", server: "s", sentAt: "2026-11-30T18:00:00Z", status: { status: "accepted", link: "https://troniccad.de/teile/1" }, problem: null }]);
    render(<ShareSection onFailure={vi.fn()} />);
    const section = await screen.findByTestId("share-section");
    await userEvent.selectOptions(within(section).getByLabelText("Eigenes Bauteil"), "own/own:Sensor");
    await within(section).findByText(/stammt aus „KiCad Device“/);
    const list = within(section).getByTestId("share-list");
    within(list).getByText("in Prüfung");
    within(list).getByRole("button", { name: "Zurückziehen" });
    await userEvent.click(within(section).getByRole("button", { name: "Stand abfragen" }));
    await within(list).findByText("angenommen");
    expect(within(list).queryByRole("button", { name: "Zurückziehen" })).toBeNull();
  });
});
