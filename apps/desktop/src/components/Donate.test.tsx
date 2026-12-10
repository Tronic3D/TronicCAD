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
      />,
    );
    const button = screen.getByRole("button", { name: "Auf Ko-Fi unterstützen" });
    expect(button.nextElementSibling?.classList.contains("language-picker")).toBe(true);
    await userEvent.click(button);
    expect(onDonate).toHaveBeenCalledOnce();
  });

  it("is offered in the About dialog, in the chosen language", async () => {
    await i18n.changeLanguage("en-US");
    const onDonate = vi.fn();
    render(<AboutDialog version="1.0.0" beta={null} onLicenses={vi.fn()} onDonate={onDonate} onClose={vi.fn()} />);
    await userEvent.click(screen.getByRole("button", { name: "Support on Ko-Fi" }));
    expect(onDonate).toHaveBeenCalledOnce();
  });
});
