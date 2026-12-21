import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { AboutDialog } from "./dialogs";
import { Toolbar } from "./Toolbar";

describe("donation link", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("de-DE");
  });

  it("sits in the toolbar before the language picker", async () => {
    const onDonate = vi.fn();
    render(
      <Toolbar
        menu={null}
        hasProject={false}
        canSave={false}
        onNew={vi.fn()}
        onOpen={vi.fn()}
        onSave={vi.fn()}
        onSaveAs={vi.fn()}
        onClose={vi.fn()}
        language="de-DE"
        onLanguage={vi.fn()}
        onDonate={onDonate}
        badge={null}
        onBadge={vi.fn()}
      />,
    );
    const button = screen.getByRole("button", { name: "Auf Ko-Fi unterstützen" });
    expect(button.classList.contains("pill-donate")).toBe(true);
    expect(button.nextElementSibling?.classList.contains("language-picker")).toBe(true);
    await userEvent.click(button);
    expect(onDonate).toHaveBeenCalledOnce();
  });

  it("shows at a glance whether the project is saved", () => {
    const props = {
      menu: null,
      canSave: true,
      onNew: vi.fn(),
      onOpen: vi.fn(),
      onSave: vi.fn(),
      onSaveAs: vi.fn(),
      onClose: vi.fn(),
      language: "de-DE",
      onLanguage: vi.fn(),
      onDonate: vi.fn(),
      badge: null,
      onBadge: vi.fn(),
    };
    const { rerender } = render(<Toolbar {...props} hasProject unsaved />);
    const save = () => screen.getByRole("button", { name: "Speichern" });
    // In words and by its mark, not by colour alone.
    expect(screen.getByTestId("save-state").textContent).toBe("●Nicht gespeichert");
    expect(save().classList.contains("save-unsaved")).toBe(true);
    expect(save().title).toBe("Speichern (Ctrl+S) – Es gibt ungespeicherte Änderungen");
    rerender(<Toolbar {...props} hasProject unsaved={false} />);
    expect(screen.getByTestId("save-state").textContent).toBe("✓Gespeichert");
    expect(save().classList.contains("save-saved")).toBe(true);
    rerender(<Toolbar {...props} hasProject={false} canSave={false} />);
    expect(screen.queryByTestId("save-state")).toBeNull();
    expect(save().title).toBe("Speichern (Ctrl+S)");
  });

  it("shows the version, or the waiting update, next to it", async () => {
    const onBadge = vi.fn();
    const props = {
      menu: null,
      hasProject: false,
      canSave: false,
      onNew: vi.fn(),
      onOpen: vi.fn(),
      onSave: vi.fn(),
      onSaveAs: vi.fn(),
      onClose: vi.fn(),
      language: "de-DE",
      onLanguage: vi.fn(),
      onDonate: vi.fn(),
      onBadge,
    };
    const { rerender } = render(<Toolbar {...props} badge={{ version: "0.3.0", update: null }} />);
    await userEvent.click(screen.getByRole("button", { name: "v0.3.0" }));
    expect(onBadge).toHaveBeenCalledOnce();
    rerender(<Toolbar {...props} badge={{ version: "0.3.0", update: { state: "install", version: "0.4.0", security: false } }} />);
    expect(screen.getByTestId("version-badge").textContent).toBe("Update v0.4.0");
    rerender(<Toolbar {...props} badge={{ version: "0.3.0", update: { state: "notice", version: "0.4.1", security: true } }} />);
    expect(screen.getByTestId("version-badge").textContent).toBe("Sicherheitsupdate v0.4.1");
    expect(screen.getByTestId("version-badge").classList.contains("pill-security")).toBe(true);
  });

  it("is offered in the About dialog, in the chosen language", async () => {
    await i18n.changeLanguage("en-US");
    const onDonate = vi.fn();
    render(<AboutDialog version="1.0.0" beta={null} onLicenses={vi.fn()} onDonate={onDonate} onClose={vi.fn()} />);
    await userEvent.click(screen.getByRole("button", { name: "Support on Ko-Fi" }));
    expect(onDonate).toHaveBeenCalledOnce();
  });
});
