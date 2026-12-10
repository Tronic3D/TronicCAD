import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { IconTool } from "./IconTool";

describe("IconTool", () => {
  it("shows the translated name with its shortcut as the tooltip", async () => {
    const onClick = vi.fn();
    render(<IconTool label="Leitung (W)" shortcut="W" icon={<svg />} onClick={onClick} />);
    const button = screen.getByRole("button", { name: "Leitung (W)" });
    expect(button.title).toBe("Leitung (W)");
    expect(button.querySelector(".icon-tool-text")?.textContent).toBe("Leitung");
    expect(button.getAttribute("aria-keyshortcuts")).toBe("W");
    await userEvent.click(button);
    expect(onClick).toHaveBeenCalledOnce();
  });

  it("names keys the way assistive technology expects", () => {
    render(<IconTool label="Rückgängig" shortcut="Ctrl+Z" icon={<svg />} onClick={vi.fn()} />);
    render(<IconTool label="Löschen" shortcut="Del" icon={<svg />} onClick={vi.fn()} />);
    expect(screen.getByRole("button", { name: "Rückgängig" }).getAttribute("aria-keyshortcuts")).toBe("Control+Z");
    expect(screen.getByRole("button", { name: "Löschen" }).getAttribute("aria-keyshortcuts")).toBe("Delete");
  });

  it("keeps a bracket that is part of the name when there is no shortcut", () => {
    render(<IconTool label="Platinenumriss (Linien)" icon={<svg />} onClick={vi.fn()} />);
    const button = screen.getByRole("button", { name: "Platinenumriss (Linien)" });
    expect(button.querySelector(".icon-tool-text")?.textContent).toBe("Platinenumriss (Linien)");
    expect(button.hasAttribute("aria-keyshortcuts")).toBe(false);
  });
});
