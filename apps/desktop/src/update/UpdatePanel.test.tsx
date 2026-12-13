import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../api/backend";
import i18n from "../i18n";
import { UpdatePanel, UpdateStatus } from "./UpdatePanel";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return { ...actual, backend: { openDownloadPage: vi.fn(), update: { status: vi.fn() } } };
});

const api = vi.mocked(backend, { deep: true });
const status = (configured: boolean): UpdateStatus => ({
  version: "0.1.0",
  channel: "stable",
  automatic: true,
  configured,
  can_install: true,
  last_check: null,
  available: null,
  notice: null,
  last_error: null,
  previous_version: null,
  backups: [],
});

beforeEach(async () => {
  vi.resetAllMocks();
  api.openDownloadPage.mockResolvedValue(undefined);
  await i18n.changeLanguage("de-DE");
});

describe("a program without update server", () => {
  it("leads to the release page on GitHub", async () => {
    api.update.status.mockResolvedValue(status(false));
    render(<UpdatePanel onChanged={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Neue Versionen auf GitHub …" }));
    expect(api.openDownloadPage).toHaveBeenCalledWith("de-DE");
  });

  it("does not offer it when updates come through the program", async () => {
    api.update.status.mockResolvedValue(status(true));
    render(<UpdatePanel onChanged={vi.fn()} />);
    await screen.findByText("Version 0.1.0");
    expect(screen.queryByRole("button", { name: /Neue Versionen auf GitHub/ })).toBeNull();
  });
});

describe("a newer version without a file for this system", () => {
  it("is shown with its notes and leads to the release page", async () => {
    api.update.status.mockResolvedValue({
      ...status(true),
      can_install: false,
      notice: { version: "0.3.0", kind: "feature", notes: { "de-DE": "Neues Design" } },
    });
    render(<UpdatePanel onChanged={vi.fn()} embedded />);
    const card = await screen.findByTestId("update-notice");
    expect(card.textContent).toContain("0.3.0");
    expect(card.textContent).toContain("Neues Design");
    expect(screen.queryByRole("button", { name: /herunterladen/i })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Neue Versionen auf GitHub …" }));
    expect(api.openDownloadPage).toHaveBeenCalledWith("de-DE");
  });
});
