import { render, screen } from "@testing-library/react";
import { beforeAll, describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { WelcomePanel } from "./WelcomePanel";

describe("the start page", () => {
  beforeAll(async () => {
    await i18n.changeLanguage("de-DE");
  });

  it("names projects found in the projects folder and offers no removal for them", () => {
    render(
      <WelcomePanel
        recent={[
          { path: "C:\\P\\A\\A.tronic", name: "A", openedAt: "2026-12-10T10:00:00Z", found: false },
          { path: "C:\\P\\B\\B.tronic", name: "B", openedAt: "2026-12-09T10:00:00Z", found: true },
        ]}
        onNew={vi.fn()}
        onStart={vi.fn()}
        onOpen={vi.fn()}
        onOpenRecent={vi.fn()}
        onRemoveRecent={vi.fn()}
      />,
    );
    expect(screen.getByText(/^Zuletzt geöffnet:/)).toBeTruthy();
    expect(screen.getByText(/^Im Projektordner, geändert:/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "A aus der Liste entfernen" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "B aus der Liste entfernen" })).toBeNull();
  });
});
