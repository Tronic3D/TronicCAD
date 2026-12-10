import { describe, expect, it } from "vitest";
import { previewProjectPath } from "./dialogs";

const windows = String.raw`C:\Projekte`;

describe("previewProjectPath", () => {
  it("puts the project into a folder of its own", () => {
    expect(previewProjectPath(windows, "Blinker", true)).toBe(String.raw`C:\Projekte\Blinker\Blinker.tronic`);
    expect(previewProjectPath("/home/a/projects/", "Blinker", true)).toBe("/home/a/projects/Blinker/Blinker.tronic");
  });

  it("can put it directly into the chosen folder", () => {
    expect(previewProjectPath(windows, "Blinker", false)).toBe(String.raw`C:\Projekte\Blinker.tronic`);
  });

  it("names the file as the backend does", () => {
    expect(previewProjectPath("/p", " A/B: C? ", true)).toBe("/p/A_B_ C_/A_B_ C_.tronic");
    expect(previewProjectPath("/p", "Version 1.", false)).toBe("/p/Version 1.tronic");
  });
});
