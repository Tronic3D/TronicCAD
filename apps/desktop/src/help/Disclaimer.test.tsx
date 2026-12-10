import { readFileSync } from "node:fs";
import { join } from "node:path";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { DisclaimerDialog, disclaimerTexts } from "./Disclaimer";
import disclaimer from "./disclaimer.json";

describe("limitation of liability", () => {
  it("has every section in all four languages", () => {
    const german = disclaimer.texts["de-DE"];
    for (const language of ["de-DE", "en-US", "fr-FR", "zh-CN"]) {
      const texts = disclaimerTexts(language);
      expect(texts.sections.length, language).toBe(german.sections.length);
      for (const value of [texts.title, texts.intro, texts.accept, texts.agree, texts.decline, ...texts.sections.flatMap((s) => [s.heading, s.text])]) {
        expect(value.trim().length, language).toBeGreaterThan(0);
      }
    }
  });

  it("is the same in DISCLAIMER.md, in German and English", () => {
    const file = readFileSync(join(__dirname, "..", "..", "..", "..", "DISCLAIMER.md"), "utf8");
    expect(file).toContain(`Fassung ${disclaimer.version} vom ${disclaimer.date}`);
    for (const language of ["de-DE", "en-US"] as const) {
      const texts = disclaimer.texts[language];
      for (const part of [texts.title, texts.intro, ...texts.sections.flatMap((s) => [s.heading, s.text])]) {
        expect(file, part.slice(0, 40)).toContain(part);
      }
    }
  });

  it("can only be confirmed after ticking that it was read", async () => {
    await i18n.changeLanguage("de-DE");
    const accept = vi.fn();
    const decline = vi.fn();
    const user = userEvent.setup();
    render(<DisclaimerDialog onAccept={accept} onDecline={decline} />);
    const agree = screen.getByRole("button", { name: "Bestätigen und fortfahren" });
    expect((agree as HTMLButtonElement).disabled).toBe(true);
    await user.click(screen.getByRole("checkbox"));
    await user.click(agree);
    expect(accept).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "Ablehnen und beenden" }));
    expect(decline).toHaveBeenCalledTimes(1);
  });
});
