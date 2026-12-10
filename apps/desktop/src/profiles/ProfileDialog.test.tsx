import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../api/backend";
import i18n from "../i18n";
import type { PcbView } from "../pcb/types";
import { ProfileDialog, today } from "./ProfileDialog";
import type { AppliedProfile, Profile, ProfileList, ProfilePlan } from "./types";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      pcb: { profilePreview: vi.fn(), profileApply: vi.fn() },
      profiles: { list: vi.fn(), saveOwn: vi.fn(), import: vi.fn(), export: vi.fn(), remove: vi.fn() },
      pickSaveFile: vi.fn(),
      pickOpenFile: vi.fn(),
    },
  };
});

const api = vi.mocked(backend, true);

const jlc: Profile = {
  format: 1,
  id: "jlcpcb-2l",
  revision: 1,
  name: "JLCPCB 2L 1 oz",
  manufacturer: "JLCPCB",
  source: "https://jlcpcb.com/capabilities/pcb-capabilities",
  retrieved: "2026-11-20",
  reviewed: false,
  layers: 2,
  rules: { min_clearance: { mm: 0.1, quote: "1- and 2-layer: 0.10 / 0.10 mm" } },
};

const own: Profile = { ...jlc, id: "own-werkstatt", name: "Werkstatt", manufacturer: "Eigen", source: "Eigene Festlegung" };

const list: ProfileList = {
  profiles: [
    { profile: jlc, builtin: true },
    { profile: own, builtin: false },
  ],
  broken: [{ file: "kaputt.json", error: { code: "profile.missingSource", params: {} } }],
  status: null,
};

const applied = { id: "jlcpcb-2l", builtin: true } as AppliedProfile;

const plan: ProfilePlan = {
  applied,
  changes: [
    { key: "min_clearance", old: 200_000, new: 100_000, origin: "profile" },
    { key: "via_diameter", old: 600_000, new: 700_000, origin: "adjusted" },
    { key: "min_via_annular_ring", old: null, new: 50_000, origin: "profile" },
    { key: "mask_margin", old: 50_000, new: 50_000, origin: "not_stated" },
  ],
};

describe("ProfileDialog", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("de-DE");
    vi.clearAllMocks();
    api.profiles.list.mockResolvedValue(list);
    api.pcb.profilePreview.mockResolvedValue(plan);
  });

  it("shows what a profile changes, with the words of its source, and applies it", async () => {
    const view = { board: {} } as PcbView;
    api.pcb.profileApply.mockResolvedValue({ view, created: [] });
    const onView = vi.fn();
    const onClose = vi.fn();
    render(<ProfileDialog onView={onView} onError={vi.fn()} onClose={onClose} />);
    const apply = screen.getByRole("button", { name: "Anwenden" });
    expect(apply).toBeDisabled();
    await userEvent.click(await screen.findByRole("button", { name: /JLCPCB 2L 1 oz/ }));
    expect(api.pcb.profilePreview).toHaveBeenCalledWith("jlcpcb-2l", true);
    const table = await screen.findByRole("table");
    const rows = within(table).getAllByRole("row");
    // Header, then the three changes; the value not stated is listed apart.
    expect(rows).toHaveLength(4);
    expect(rows[1]).toHaveTextContent("Mindestabstand (mm)0,2 mm0,1 mm1- and 2-layer: 0.10 / 0.10 mm");
    expect(rows[2]).toHaveTextContent("angehoben");
    expect(rows[3]).toHaveTextContent("wie allgemein");
    expect(screen.getByText(/Ohne Angabe des Fertigers.*Lötstopp-Rand/)).toBeInTheDocument();
    expect(screen.getByText(/noch nicht von einer Person/)).toBeInTheDocument();
    expect(screen.getByText(/Maßgeblich sind die Angaben des Fertigers/)).toBeInTheDocument();
    expect(screen.getByText(/kaputt\.json.*braucht eine Quelle/)).toBeInTheDocument();
    // Shipped profiles cannot be deleted.
    expect(screen.queryByRole("button", { name: "Löschen" })).toBeNull();
    await userEvent.click(apply);
    await waitFor(() => expect(onView).toHaveBeenCalledWith(view));
    expect(api.pcb.profileApply).toHaveBeenCalledWith("jlcpcb-2l", true);
    expect(onClose).toHaveBeenCalled();
  });

  it("deletes an own profile only after asking again", async () => {
    api.profiles.remove.mockResolvedValue({ ...list, profiles: [list.profiles[0]!] });
    render(<ProfileDialog onView={vi.fn()} onError={vi.fn()} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: /Werkstatt/ }));
    await userEvent.click(screen.getByRole("button", { name: "Löschen" }));
    expect(api.profiles.remove).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Wirklich löschen?" }));
    await waitFor(() => expect(api.profiles.remove).toHaveBeenCalledWith("own-werkstatt"));
  });

  it("saves the board as an own profile once name, manufacturer and source are given", async () => {
    api.profiles.saveOwn.mockResolvedValue(list);
    render(<ProfileDialog onView={vi.fn()} onError={vi.fn()} onClose={vi.fn()} />);
    await userEvent.click(screen.getByRole("button", { name: "Aktuelle Regeln als Profil …" }));
    const save = screen.getByRole("button", { name: "Speichern" });
    await userEvent.type(screen.getByLabelText("Name"), "Werkstatt");
    await userEvent.type(screen.getByLabelText("Fertiger"), "Eigen");
    expect(save).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Quelle (Webadresse oder Notiz)"), "Datenblatt der Fräse");
    await userEvent.click(save);
    await waitFor(() =>
      expect(api.profiles.saveOwn).toHaveBeenCalledWith({
        name: "Werkstatt",
        manufacturer: "Eigen",
        source: "Datenblatt der Fräse",
        retrieved: today(),
      }),
    );
  });

  it("writes today in local time", () => {
    expect(today(new Date(2026, 0, 5, 23, 30))).toBe("2026-01-05");
  });
});
