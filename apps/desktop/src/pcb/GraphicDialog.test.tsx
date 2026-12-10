import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { GraphicDialog, TextDialog } from "./PcbDialogs";

beforeEach(async () => {
  await i18n.changeLanguage("de-DE");
});

describe("GraphicDialog", () => {
  it("offers copper with an open mask only for copper", async () => {
    const onConfirm = vi.fn();
    render(<GraphicDialog bottomAllowed pickFile={() => Promise.resolve("C:\logo.svg")} onCancel={vi.fn()} onConfirm={onConfirm} />);
    await userEvent.click(screen.getByRole("button", { name: "Auswählen …" }));
    expect(screen.queryByLabelText(/Lötstopp öffnen/)).toBeNull();
    await userEvent.selectOptions(screen.getByRole("combobox"), "copper_bottom");
    await userEvent.click(screen.getByLabelText(/Lötstopp öffnen/));
    await userEvent.click(screen.getByRole("button", { name: "Platzieren" }));
    expect(onConfirm).toHaveBeenCalledWith("C:\logo.svg", "copper_bottom", 20_000_000, true);
  });

  it("never opens the mask over silkscreen", async () => {
    const onConfirm = vi.fn();
    render(<GraphicDialog bottomAllowed={false} pickFile={() => Promise.resolve("C:\logo.svg")} onCancel={vi.fn()} onConfirm={onConfirm} />);
    expect(screen.queryByRole("option", { name: /Kupfer unten/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Auswählen …" }));
    await userEvent.selectOptions(screen.getByRole("combobox"), "copper_top");
    await userEvent.click(screen.getByLabelText(/Lötstopp öffnen/));
    await userEvent.selectOptions(screen.getByRole("combobox"), "silk_top");
    await userEvent.click(screen.getByRole("button", { name: "Platzieren" }));
    expect(onConfirm).toHaveBeenCalledWith("C:\logo.svg", "silk_top", 20_000_000, false);
  });
});

describe("TextDialog", () => {
  it("asks about the mask only for copper text", async () => {
    const onConfirm = vi.fn();
    const { rerender } = render(<TextDialog layerName="x" heightText={String} onCancel={vi.fn()} onConfirm={onConfirm} />);
    expect(screen.queryByLabelText(/Lötstopp öffnen/)).toBeNull();
    rerender(<TextDialog layerName="x" heightText={String} copper onCancel={vi.fn()} onConfirm={onConfirm} />);
    await userEvent.type(screen.getByRole("textbox"), "V1");
    await userEvent.click(screen.getByLabelText(/Lötstopp öffnen/));
    await userEvent.click(screen.getByRole("button", { name: "OK" }));
    expect(onConfirm).toHaveBeenCalledWith("V1", 1_000_000, true);
  });
});
