import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { StartSidebar } from "./StartSidebar";

describe("the side bar of the start page", () => {
  beforeAll(async () => {
    await i18n.changeLanguage("de-DE");
  });

  it("runs the menu command of each entry and names the shortcuts", async () => {
    const onCommand = vi.fn();
    render(<StartSidebar onCommand={onCommand} />);
    for (const [name, id] of [
      [/^Neu/, "new"],
      [/^Öffnen/, "open"],
      [/^KiCad-Projekt/, "importKicad"],
      [/^EasyEDA-Export/, "importEasyeda"],
      [/^Einstellungen/, "settings"],
      [/^Handbuch/, "handbook"],
      [/^Über TronicCAD/, "about"],
    ] as const) {
      await userEvent.click(screen.getByRole("button", { name }));
      expect(onCommand).toHaveBeenLastCalledWith(id);
    }
    expect(screen.getByRole("button", { name: /^Neu/ }).textContent).toContain("Strg+N");
    expect(screen.getByText("Start").closest("[aria-current]")).not.toBeNull();
  });
});
