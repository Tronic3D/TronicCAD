import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../api/backend";
import i18n from "../i18n";
import type { DrawingFrame, TitleBlockTemplate } from "./frame";
import { FrameDialog } from "./FrameDialog";

vi.mock("../api/backend", async (original) => {
  const actual = await original<typeof import("../api/backend")>();
  return {
    ...actual,
    backend: {
      pickOpenFile: vi.fn(),
      pickSaveFile: vi.fn(),
      schematic: { frameSettings: vi.fn() },
      frame: { templates: vi.fn(), create: vi.fn(), preview: vi.fn(), loadLogo: vi.fn(), saveTemplate: vi.fn(), loadTemplate: vi.fn(), defaultFrame: vi.fn(), profileValues: vi.fn() },
    },
  };
});

const api = vi.mocked(backend, { deep: true });
const MM = 1_000_000;

const template = (name: string): TitleBlockTemplate => ({
  name,
  size: { x: 180 * MM, y: 40 * MM },
  lines: [[{ x: 0, y: 0 }, { x: 180 * MM, y: 0 }]],
  texts: [
    { at: { x: MM, y: 3 * MM }, height: 1.8 * MM, text: "{label.title}", align: "start", bold: false },
    { at: { x: MM, y: 10 * MM }, height: 5 * MM, text: "{title}", align: "start", bold: true },
    { at: { x: MM, y: 20 * MM }, height: 3.5 * MM, text: "{owner} {sheet}", align: "start", bold: false },
  ],
  logo: null,
});

const created = (): DrawingFrame => ({ format: { size: "a3", orientation: "landscape" }, template: template("ISO 7200"), values: {}, logo: null });

beforeEach(async () => {
  vi.resetAllMocks();
  api.schematic.frameSettings.mockResolvedValue(null);
  api.frame.templates.mockResolvedValue([template("ISO 7200"), template("ANSI")]);
  api.frame.create.mockResolvedValue(created());
  api.frame.defaultFrame.mockResolvedValue(null);
  api.frame.profileValues.mockResolvedValue({ owner: "Muster GmbH", title: "{project}" });
  api.frame.preview.mockResolvedValue({ paper: { x: 420 * MM, y: 297 * MM }, inside: [{ x: 20 * MM, y: 10 * MM }, { x: 410 * MM, y: 287 * MM }], lines: [], texts: [], logo: null });
  await i18n.changeLanguage("de-DE");
});

describe("the drawing frame dialog", () => {
  it("makes a new frame with today's date, the fields of its template and a format for one sheet", async () => {
    const onApply = vi.fn().mockResolvedValue(undefined);
    const onClose = vi.fn();
    render(<FrameDialog sheet={{ id: 1, name: "Netzteil", format: null }} onApply={onApply} onClose={onClose} />);
    const dialog = await screen.findByTestId("frame-dialog");
    await within(dialog).findByLabelText("Titel *");
    // The fields come from the template: title and owner, not the sheet number.
    expect(within(dialog).queryByLabelText("Blatt")).toBeNull();
    // Filled from the user's details: the project's name as a variable, the company as owner.
    expect(within(dialog).getByLabelText("Titel *")).toHaveValue("{project}");
    expect(within(dialog).getByLabelText("Rechtlicher Eigentümer *")).toHaveValue("Muster GmbH");
    await userEvent.clear(within(dialog).getByLabelText("Titel *"));
    await userEvent.type(within(dialog).getByLabelText("Titel *"), "Netzteil 5 V");
    await userEvent.selectOptions(within(dialog).getByLabelText("Blattformat"), "a4");
    await userEvent.click(within(dialog).getByLabelText("Blatt „Netzteil“ bekommt ein eigenes Format"));
    await userEvent.selectOptions(within(dialog).getByLabelText("Netzteil: Blattformat"), "a2");
    await waitFor(() => expect(api.frame.preview).toHaveBeenLastCalledWith(expect.objectContaining({ format: { size: "a4", orientation: "landscape" } }), expect.objectContaining({ title: "Titel" })));
    await userEvent.click(within(dialog).getByRole("button", { name: "Übernehmen" }));
    await waitFor(() => expect(onApply).toHaveBeenCalled());
    const [frame, own] = onApply.mock.calls[0]!;
    expect(frame.values.title).toBe("Netzteil 5 V");
    expect(frame.values.date).toMatch(/^[0-9]{4}-[0-9]{2}-[0-9]{2}$/);
    expect(frame.format).toEqual({ size: "a4", orientation: "landscape" });
    expect(own).toEqual({ size: "a2", orientation: "landscape" });
    expect(onClose).toHaveBeenCalled();
  });

  it("names a refused frame and keeps the dialog open", async () => {
    const onApply = vi.fn().mockRejectedValue({ code: "frame.templateTooLarge", params: {} });
    const onClose = vi.fn();
    render(<FrameDialog sheet={{ id: 1, name: "1", format: null }} onApply={onApply} onClose={onClose} />);
    const dialog = await screen.findByTestId("frame-dialog");
    await within(dialog).findByLabelText("Titel *");
    await userEvent.click(within(dialog).getByRole("button", { name: "Übernehmen" }));
    await within(dialog).findByText(/passt nicht in den Rahmen/);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("opens the template editor, where a text is placed and set, and takes the template back", async () => {
    const onApply = vi.fn().mockResolvedValue(undefined);
    render(<FrameDialog sheet={{ id: 1, name: "1", format: null }} onApply={onApply} onClose={vi.fn()} />);
    const dialog = await screen.findByTestId("frame-dialog");
    await within(dialog).findByLabelText("Titel *");
    await userEvent.click(within(dialog).getByRole("button", { name: "Vorlage bearbeiten …" }));
    const editor = await screen.findByTestId("template-editor");
    await userEvent.click(within(editor).getByRole("button", { name: "Text" }));
    const canvas = within(editor).getByTestId("template-canvas");
    canvas.getBoundingClientRect = () => ({ left: 0, top: 0, right: 640, bottom: 220, width: 640, height: 220, x: 0, y: 0, toJSON: () => ({}) });
    canvas.setPointerCapture = () => undefined;
    canvas.dispatchEvent(new PointerEvent("pointerdown", { clientX: 300, clientY: 100, bubbles: true, pointerId: 1 }));
    const fields = await within(editor).findByTestId("template-text");
    await userEvent.selectOptions(within(fields).getByLabelText("Platzhalter einsetzen"), "{number}");
    await userEvent.click(within(fields).getByLabelText("Fett"));
    await userEvent.click(within(editor).getByRole("button", { name: "Vorlage übernehmen" }));
    // Back in the dialog, the new field is asked for.
    await within(await screen.findByTestId("frame-dialog")).findByLabelText("Sachnummer *");
    await userEvent.click(screen.getByRole("button", { name: "Übernehmen" }));
    await waitFor(() => expect(onApply).toHaveBeenCalled());
    const texts = onApply.mock.calls[0]![0].template.texts;
    expect(texts).toHaveLength(4);
    expect(texts[3]).toMatchObject({ text: "{number}", bold: true });
  });

  it("fills the values again from the user's details on request", async () => {
    api.schematic.frameSettings.mockResolvedValue({ ...created(), values: { owner: "Alt", title: "Eigener Titel" } });
    render(<FrameDialog sheet={{ id: 1, name: "1", format: null }} onApply={vi.fn()} onClose={vi.fn()} />);
    const dialog = await screen.findByTestId("frame-dialog");
    expect(await within(dialog).findByLabelText("Rechtlicher Eigentümer *")).toHaveValue("Alt");
    await userEvent.click(within(dialog).getByRole("button", { name: "Aus Benutzerdaten neu füllen" }));
    expect(within(dialog).getByLabelText("Rechtlicher Eigentümer *")).toHaveValue("Muster GmbH");
    expect(within(dialog).getByText(/Variablen in Werten: {project}/)).toBeTruthy();
  });

  it("edits the frame for new projects without the values from the user's details", async () => {
    const onApply = vi.fn().mockResolvedValue(undefined);
    render(<FrameDialog forDefault onApply={onApply} onClose={vi.fn()} />);
    const dialog = await screen.findByTestId("frame-dialog");
    await screen.findByText("Zeichnungsrahmen für neue Projekte");
    await waitFor(() => expect(api.frame.create).toHaveBeenCalledWith({ size: "a4", orientation: "landscape" }));
    // Title and owner come from the user's details for each project.
    expect(within(dialog).queryByLabelText("Titel *")).toBeNull();
    expect(within(dialog).queryByLabelText("Rechtlicher Eigentümer *")).toBeNull();
    expect(within(dialog).queryByText(/eigenes Format/)).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "Übernehmen" }));
    await waitFor(() => expect(onApply).toHaveBeenCalledWith(expect.objectContaining({ format: { size: "a3", orientation: "landscape" } }), null));
  });
});
