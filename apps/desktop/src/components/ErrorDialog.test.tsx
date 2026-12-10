import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../api/backend";
import i18n from "../i18n";
import { ErrorDialog } from "./dialogs";
import { foreignPart } from "./format";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: { settings: vi.fn(), setSetting: vi.fn(), ai: { settings: vi.fn(), translate: vi.fn() } },
  };
});

const api = vi.mocked(backend);
const unreachable = { code: "ai.unreachable", params: { detail: "connection refused by the remote host" } };

function settings(translateMessages: "ask" | "yes" | "no") {
  api.settings.mockResolvedValue({
    theme: "system",
    projectsDirectory: null,
    defaultProjectsDirectory: null,
    ownFolder: true,
    saveOnSwitch: "auto",
    toolLabels: "icons",
    translateMessages,
    schematic: { gridUnit: "mil", grid: 1_270_000, crosshair: "small", crosshairAlways: true }, pcb: { gridUnit: "mm", grid: 500_000, crosshair: "small", crosshairAlways: true }, disclaimerAccepted: "1",
  });
}

beforeEach(async () => {
  vi.resetAllMocks();
  api.ai.settings = vi.fn().mockResolvedValue({
    config: { kind: "open_ai_compatible", base_url: "http://localhost:11434", model: "llama3", max_tokens: null },
    locality: "local",
    has_key: false,
    key_store_available: true,
  });
  api.ai.translate = vi.fn().mockResolvedValue("Verbindung vom entfernten Rechner abgelehnt");
  api.setSetting.mockResolvedValue();
  await i18n.changeLanguage("de-DE");
});

describe("messages of other programs", () => {
  it("are found in the parameters that carry them, not in numbers or paths", () => {
    expect(foreignPart(unreachable)).toEqual({ param: "detail", text: "connection refused by the remote host" });
    expect(foreignPart({ code: "x", params: { detail: "404" } })).toBeNull();
    expect(foreignPart({ code: "x", params: { detail: "C:\Projekte\a b c.tronic" } })).toBeNull();
    expect(foreignPart({ code: "x", params: { path: "file not found here" } })).toBeNull();
    expect(foreignPart("plain")).toBeNull();
  });

  it("are not sent anywhere before the user agrees", async () => {
    settings("ask");
    const user = userEvent.setup();
    render(<ErrorDialog error={unreachable} onClose={() => undefined} />);
    await screen.findByTestId("translation-offer");
    expect(screen.getByText(/localhost:11434 \(llama3\)/)).toBeTruthy();
    expect(api.ai.translate).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Immer übersetzen" }));
    expect(api.setSetting).toHaveBeenCalledWith("translate_messages", "yes");
    await screen.findByText(/Verbindung vom entfernten Rechner abgelehnt/);
    expect(api.ai.translate).toHaveBeenCalledWith("connection refused by the remote host", "de-DE");
  });

  it("are translated at once once allowed, the original one click away", async () => {
    settings("yes");
    const user = userEvent.setup();
    render(<ErrorDialog error={unreachable} onClose={() => undefined} />);
    await screen.findByText(/Verbindung vom entfernten Rechner abgelehnt/);
    await user.click(screen.getByRole("button", { name: "Original anzeigen" }));
    await screen.findByText(/connection refused by the remote host/);
  });

  it("stay as they are when the user said no or the interface is English", async () => {
    settings("no");
    render(<ErrorDialog error={unreachable} onClose={() => undefined} />);
    await waitFor(() => expect(api.settings).toHaveBeenCalled());
    expect(screen.queryByTestId("translation-offer")).toBeNull();
    expect(api.ai.translate).not.toHaveBeenCalled();

    await i18n.changeLanguage("en-US");
    settings("yes");
    render(<ErrorDialog error={unreachable} onClose={() => undefined} />);
    expect(api.ai.translate).not.toHaveBeenCalled();
  });
});
