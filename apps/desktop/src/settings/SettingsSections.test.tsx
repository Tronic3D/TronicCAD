import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend, UserProfile } from "../api/backend";
import { Target } from "../cloud/types";
import i18n from "../i18n";
import { ProfileSection } from "./ProfileSection";
import { StorageSection } from "./StorageSection";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      pickDirectory: vi.fn(),
      profile: { get: vi.fn(), set: vi.fn() },
      cloud: { overview: vi.fn(), setDevice: vi.fn(), addTarget: vi.fn(), account: vi.fn(), removeTarget: vi.fn() },
    },
  };
});

const api = vi.mocked(backend, { deep: true });

const empty: UserProfile = { company: "", department: "", firstName: "", lastName: "", street: "", postalCode: "", city: "", country: "", email: "", phone: "" };

const folder: Target = { id: "t1", name: "NAS", kind: "folder", path: "N:\\Sicherung" } as Target;
const cloud: Target = { id: "t2", name: "Firma", kind: "cloud", url: "https://cloud.example", email: "a@example.org" } as Target;

describe("settings sections", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    await i18n.changeLanguage("de-DE");
  });

  it("saves the user details as typed and shows what the backend kept", async () => {
    api.profile.get.mockResolvedValue(empty);
    api.profile.set.mockImplementation(async (profile) => ({ ...profile, company: profile.company.trim() }));
    const onFailure = vi.fn();
    render(<ProfileSection onFailure={onFailure} />);
    const company = await screen.findByLabelText("Firma");
    await userEvent.type(company, " Muster GmbH ");
    await userEvent.type(screen.getByLabelText("Ort"), "Berlin");
    await userEvent.click(screen.getByRole("button", { name: "Speichern" }));
    await screen.findByRole("status");
    expect(api.profile.set).toHaveBeenCalledWith({ ...empty, company: " Muster GmbH ", city: "Berlin" });
    expect(screen.getByLabelText("Firma")).toHaveValue("Muster GmbH");
  });

  it("reports a refused profile instead of claiming it was saved", async () => {
    api.profile.get.mockResolvedValue(empty);
    api.profile.set.mockRejectedValue({ code: "settings.invalidValue", params: { key: "street" } });
    const onFailure = vi.fn();
    render(<ProfileSection onFailure={onFailure} />);
    await userEvent.click(await screen.findByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(onFailure).toHaveBeenLastCalledWith(expect.any(String)));
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("lists storage targets under cloud storage and servers under team, each with its own form", async () => {
    api.cloud.overview.mockResolvedValue({ targets: [folder, cloud], device: "Werkstatt" });
    const { unmount } = render(<StorageSection team={false} onFailure={vi.fn()} />);
    const storage = await screen.findByTestId("storage-targets");
    await waitFor(() => expect(storage).toHaveTextContent("NAS"));
    expect(storage).not.toHaveTextContent("Firma");
    expect(screen.getByLabelText("Art")).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /TronicCAD/ })).toBeNull();
    unmount();

    render(<StorageSection team onFailure={vi.fn()} />);
    const accounts = await screen.findByTestId("team-accounts");
    await waitFor(() => expect(accounts).toHaveTextContent("Firma"));
    expect(accounts).not.toHaveTextContent("NAS");
    // Only one kind here, so no choice of kind is offered.
    expect(screen.queryByLabelText("Art")).toBeNull();
    expect(screen.getByLabelText("E-Mail")).toBeInTheDocument();
  });

  it("removes a target from the list", async () => {
    api.cloud.overview.mockResolvedValue({ targets: [folder], device: "Werkstatt" });
    api.cloud.removeTarget.mockResolvedValue([]);
    render(<StorageSection team={false} onFailure={vi.fn()} />);
    const storage = await screen.findByTestId("storage-targets");
    await waitFor(() => expect(storage).toHaveTextContent("NAS"));
    await userEvent.click(screen.getByRole("button", { name: "Entfernen" }));
    expect(api.cloud.removeTarget).toHaveBeenCalledWith("t1");
    await waitFor(() => expect(storage).not.toHaveTextContent("NAS"));
  });
});
