// Guards requirement B5/I: every language is complete and no display text is
// hardcoded. These tests fail the build when a translation is forgotten.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import handbook from "../help/handbook.json";
import { describe, expect, it } from "vitest";
import { CATEGORY_ORDER } from "../schematic/LibraryPanel";
import deDE from "./locales/de-DE.json";
import enUS from "./locales/en-US.json";
import frFR from "./locales/fr-FR.json";
import zhCN from "./locales/zh-CN.json";
import { matchLanguage } from "./index";

type Tree = { [key: string]: string | Tree };

function flatten(tree: Tree, prefix = ""): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(tree)) {
    const path = prefix ? `${prefix}.${key}` : key;
    if (typeof value === "string") out[path] = value;
    else Object.assign(out, flatten(value, path));
  }
  return out;
}

const locales: Record<string, Record<string, string>> = {
  "de-DE": flatten(deDE),
  "en-US": flatten(enUS),
  "fr-FR": flatten(frFR),
  "zh-CN": flatten(zhCN),
};
const reference = locales["en-US"] ?? {};
const placeholders = (text: string) => (text.match(/{{\w+}}/g) ?? []).sort();

function sourceFiles(directory: string): string[] {
  return readdirSync(directory).flatMap((name) => {
    const path = join(directory, name);
    if (statSync(path).isDirectory()) return sourceFiles(path);
    return /\.tsx?$/.test(name) && !name.includes(".test.") ? [path] : [];
  });
}
const sources = sourceFiles("src").map((path) => ({ path, text: readFileSync(path, "utf8") }));

describe.each(Object.entries(locales))("locale %s", (_code, messages) => {
  it("has exactly the reference keys", () => {
    expect(Object.keys(messages).sort()).toEqual(Object.keys(reference).sort());
  });

  it("has no empty text", () => {
    for (const [key, value] of Object.entries(messages)) {
      expect(value.trim(), key).not.toBe("");
    }
  });

  it("uses the same placeholders as the reference", () => {
    for (const [key, value] of Object.entries(reference)) {
      expect(placeholders(messages[key] ?? ""), key).toEqual(placeholders(value));
    }
  });
});

describe("translation use", () => {
  it("defines every key used in the source code", () => {
    for (const { path, text } of sources) {
      for (const match of text.matchAll(/\bt\("([\w.]+)"/g)) {
        expect(reference, `${path}: ${match[1]}`).toHaveProperty([match[1] as string]);
      }
    }
  });

  it("defines every dynamically built module and status key", () => {
    for (const id of ["project", "schematic", "pcb", "view3d", "simulation", "ai", "cloud", "team", "update", "extensions", "help"]) {
      expect(reference).toHaveProperty([`modules.${id}`]);
    }
    for (const status of ["ready", "saved", "created", "opened", "recovered"]) {
      expect(reference).toHaveProperty([`status.${status}`]);
    }
  });

  it("translates every error code the backend can send", () => {
    const backend = ["src-tauri/src/error.rs", "src-tauri/src/lib.rs", "src-tauri/src/pcb.rs", "src-tauri/src/update.rs", "src-tauri/src/extensions.rs", "src-tauri/src/frame.rs", "src-tauri/src/share.rs"]
      .map((path) => readFileSync(path, "utf8"))
      .join("\n");
    const codes = [...backend.matchAll(/CommandError::new\("([\w.]+)"\)|Self::new\("([\w.]+)"\)/g)];
    expect(codes.length).toBeGreaterThan(5);
    for (const match of codes) {
      const code = match[1] ?? match[2];
      expect(reference, code).toHaveProperty([`errors.${code}`]);
    }
  });

  it("translates every note of the KiCad and EasyEDA imports", () => {
    const sources = [
      ...["board.rs", "schematic.rs", "symbols.rs", "footprints.rs"].map((file) => `../../crates/tronic-kicad/src/${file}`),
      ...["board.rs", "schematic.rs", "project.rs"].map((file) => `../../crates/tronic-easyeda/src/${file}`),
      "src-tauri/src/lib.rs",
    ]
      .map((path) => readFileSync(path, "utf8"))
      .join("\n");
    const keys = new Set(
      [...sources.matchAll(/notes\.(?:add|insert)\(\s*"(\w+)"/g), ...sources.matchAll(/=> "(board\w+)"/g)].map((match) => match[1]),
    );
    expect(keys.size).toBeGreaterThan(30);
    for (const key of keys) expect(reference, key).toHaveProperty([`import.notes.${key}`]);
  });

  it("translates every ERC rule", () => {
    const rules = readFileSync("../../crates/tronic-erc/src/lib.rs", "utf8");
    const codes = [...rules.matchAll(/"([a-z_]+)",\s*Severity::/g)].map((match) => match[1]);
    expect(codes.length).toBeGreaterThan(15);
    for (const code of codes) expect(reference, code).toHaveProperty([`erc.${code}`]);
  });

  it("translates every DRC rule", () => {
    const rules = readFileSync("../../crates/tronic-drc/src/lib.rs", "utf8");
    const codes = [...rules.matchAll(/"([a-z_]+)",\s*Severity::/g)].map((match) => match[1]);
    expect(codes.length).toBeGreaterThan(12);
    for (const code of codes) expect(reference, code).toHaveProperty([`drc.${code}`]);
  });

  it("translates every error of a manufacturer profile and every rule of its preview", () => {
    const source = readFileSync("../../crates/tronic-profiles/src/lib.rs", "utf8");
    const codes = new Set([...source.matchAll(/=> "profile\.([A-Za-z]+)"/g)].map((match) => match[1]!));
    expect(codes.size).toBe(12);
    for (const code of codes) expect(reference, code).toHaveProperty(["errors", "profile", code]);
    const keys = source.match(/pub const RULE_KEYS[^=]*= \[([^\]]+)\]/)?.[1] ?? "";
    const rules = [...keys.matchAll(/"([a-z_]+)"/g)].map((match) => match[1]!);
    expect(rules.length).toBe(13);
    for (const rule of [...rules, "thickness"]) expect(reference, rule).toHaveProperty(["pcb", "rules", rule]);
  });

  it("translates every error of the price queries", () => {
    const source = readFileSync("../../crates/tronic-prices/src/lib.rs", "utf8");
    const codes = new Set([...source.matchAll(/=> "prices\.([A-Za-z]+)"/g)].map((match) => match[1]!));
    expect(codes.size).toBe(8);
    for (const code of codes) expect(reference, code).toHaveProperty(["errors", "prices", code]);
  });

  it("translates every error of the STEP writer", () => {
    const source = readFileSync("../../crates/tronic-step/src/lib.rs", "utf8");
    const codes = new Set([...source.matchAll(/=> "step\.([A-Za-z]+)"/g)].map((match) => match[1]!));
    expect(codes.size).toBe(2);
    for (const code of codes) expect(reference, code).toHaveProperty(["errors", "step", code]);
  });

  it("translates every error of the Gerber and Excellon reader and every mismatch", () => {
    const reader = ["gerber.rs", "excellon.rs", "lib.rs"]
      .map((file) => readFileSync(`../../crates/tronic-gerber/src/${file}`, "utf8"))
      .join("\n");
    const errors = new Set([...reader.matchAll(/ReadError::new\("([A-Za-z]+)"/g)].map((match) => match[1]));
    expect(errors.size).toBeGreaterThan(10);
    for (const code of errors) expect(reference, code).toHaveProperty([`gerberView.errors.${code}`]);
    const mismatches = new Set([...reader.matchAll(/mismatch\(\s*"([a-z_]+)"/g)].map((match) => match[1]));
    expect(mismatches.size).toBe(5);
    for (const code of mismatches) expect(reference, code).toHaveProperty([`gerberView.mismatch.${code}`]);
  });

  it("translates every library category", () => {
    const source = readFileSync("../../crates/tronic-library/src/builtin.rs", "utf8");
    const block = source.slice(source.indexOf("CATEGORIES"), source.indexOf("];"));
    const names = [...block.matchAll(/"([a-z]+)"/g)].map((match) => match[1]);
    expect(names.length).toBe(34);
    for (const name of names) {
      expect(reference, name).toHaveProperty([`library.categories.${name}`]);
      expect(CATEGORY_ORDER).toContain(name);
    }
    expect(reference).toHaveProperty(["library.categories.custom"]);
  });

  it("translates the name of every generic part", () => {
    const source = readFileSync("../../crates/tronic-library/src/builtin.rs", "utf8");
    const ids = [...source.matchAll(/"((?:device|mcu|cpu|relay|sensor|display):\w+)"/g)].map((m) => m[1] as string);
    expect(ids.length).toBeGreaterThan(15);
    // The circuit symbols after DIN EN 60617 all have names in every language.
    const iec = readFileSync("../../crates/tronic-library/src/iec.rs", "utf8");
    const symbols = [...iec.matchAll(/"((?:device|relay|logic|analog|supply):\w+)"/g)].map((m) => m[1] as string);
    expect(symbols.length).toBeGreaterThan(80);
    ids.push(...symbols);
    for (const id of ids) {
      expect(reference, id).toHaveProperty([`library.parts.${id.replace(":", "_")}`]);
    }
  });

  it("contains no hardcoded text inside JSX", () => {
    for (const { path, text } of sources) {
      if (!path.endsWith(".tsx")) continue;
      // Text between tags, on one line or on its own line. Only the product
      // name is exempt, because it is the same in every language.
      for (const match of text.matchAll(/>\s*([^<>{}`;()=]*\p{L}[^<>{}`;()=]*?)\s*<\//gu)) {
        expect(match[1], path).toBe("TronicCAD");
      }
    }
  });

  it("uses full-width punctuation in Chinese text", () => {
    for (const [key, value] of Object.entries(locales["zh-CN"] ?? {})) {
      expect(value.replace(/{{\w+}}/g, ""), key).not.toMatch(/[,:;?!]/);
    }
  });
});

describe("matchLanguage", () => {
  it.each([
    ["de-AT", "de-DE"],
    ["fr-CA", "fr-FR"],
    ["zh-Hans-CN", "zh-CN"],
    ["en-GB", "en-US"],
    ["ja-JP", "en-US"],
    [undefined, "en-US"],
  ])("maps %s to %s", (input, expected) => {
    expect(matchLanguage(input)).toBe(expected);
  });
});

describe("handbook", () => {
  const languages = Object.keys(handbook);

  it("exists in all four languages with the same sections", () => {
    expect(languages.sort()).toEqual(["de-DE", "en-US", "fr-FR", "zh-CN"]);
    const reference = (handbook as Record<string, { id: string }[]>)["en-US"]?.map((section) => section.id);
    expect(reference?.length).toBeGreaterThan(10);
    for (const language of languages) {
      const sections = (handbook as Record<string, { id: string; title: string; text: string[] }[]>)[language] ?? [];
      expect(sections.map((section) => section.id), language).toEqual(reference);
      for (const section of sections) {
        expect(section.title.trim(), `${language} ${section.id}`).not.toBe("");
        expect(section.text.length, `${language} ${section.id}`).toBeGreaterThan(0);
      }
    }
  });

  it("has a picture in every language for each captioned section, and only for those", () => {
    const folder = join(__dirname, "../help/images");
    const sections = handbook as Record<string, { id: string; image?: string }[]>;
    const captioned = (language: string) => (sections[language] ?? []).filter((section) => section.image).map((section) => section.id);
    expect(captioned("de-DE").length).toBeGreaterThan(5);
    for (const language of languages) {
      expect(captioned(language), language).toEqual(captioned("de-DE"));
      const pictures = readdirSync(join(folder, language)).map((file) => file.replace(/\.jpg$/, ""));
      // Steps of a guide name their own pictures, or one of a section.
      const steps = (language: string) =>
        (handbook as Record<string, { steps?: { image?: string }[] }[]>)[language]?.flatMap((section) => section.steps ?? []).flatMap((step) => (step.image ? [step.image] : [])) ?? [];
      expect(steps(language), language).toEqual(steps("de-DE"));
      expect(pictures.sort(), language).toEqual([...new Set([...captioned(language), ...steps(language)])].sort());
    }
  });

  it("warns in every language where a wrong result could cost money", () => {
    for (const language of languages) {
      const sections = (handbook as Record<string, { id: string; text: string[] }[]>)[language] ?? [];
      for (const id of ["schematic", "simulation", "ai"]) {
        const text = sections.find((section) => section.id === id)?.text.join(" ") ?? "";
        expect(text, `${language} ${id}`).toContain("**");
      }
    }
  });
});

describe("library groups", () => {
  it("name every reference designator, power symbols and the rest", async () => {
    const { DESIGNATORS } = await import("../schematic/designators");
    const names = (deDE as { library: { designators: Record<string, string> } }).library.designators;
    expect(Object.keys(names).sort()).toEqual([...DESIGNATORS, "power", "other"].sort());
  });
});

describe("German form of address", () => {
  // The German texts address the user as "Sie", never as "du".
  const informal = /\b(du|dich|dir|dein|deine|deinen|deinem|deiner|deines)\b|\bBitte (gib|wähle|prüfe|starte|speichere|aktualisiere|öffne|klicke|lege)\b/i;
  const sections = (handbook as Record<string, { title: string; text: string[] }[]>)["de-DE"] ?? [];
  const texts = [
    ...Object.entries(flatten(deDE)),
    ...sections.flatMap((section, i) => [section.title, ...section.text].map((text, j) => [`handbook ${i}.${j}`, text] as const)),
  ];

  it("uses Sie throughout", () => {
    expect(texts.filter(([, text]) => informal.test(text))).toEqual([]);
  });
});
