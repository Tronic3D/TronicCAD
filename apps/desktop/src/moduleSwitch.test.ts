import { describe, expect, it } from "vitest";
import { moduleSwitcher, type SaveOnSwitch } from "./moduleSwitch";

/** An application with a dirty board editor whose save takes a while. */
function host(mode: SaveOnSwitch = "auto") {
  const state = { module: "pcb", dirty: true, asked: [] as string[], saves: 0 };
  let finish: (saved: boolean) => void = () => undefined;
  const select = moduleSwitcher<string>({
    current: () => state.module,
    leavesUnsavedEditor: () => state.dirty && (state.module === "pcb" || state.module === "schematic"),
    mode: () => mode,
    canSave: () => true,
    save: () => {
      state.saves += 1;
      return new Promise<boolean>((resolve) => {
        finish = (saved) => {
          if (saved) state.dirty = false;
          resolve(saved);
        };
      });
    },
    show: (next) => {
      state.module = next;
    },
    ask: (next) => state.asked.push(next),
  });
  return { state, select, finish: (saved: boolean) => finish(saved) };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("switching modules with unsaved changes", () => {
  it("saves first and then switches", async () => {
    const { state, select, finish } = host();
    select("project");
    expect(state.module).toBe("pcb");
    finish(true);
    await settle();
    expect(state.module).toBe("project");
  });

  it("stays when the save fails", async () => {
    const { state, select, finish } = host();
    select("project");
    finish(false);
    await settle();
    expect(state.module).toBe("pcb");
  });

  it("follows the last choice made while saving", async () => {
    const { state, select, finish } = host();
    select("project");
    select("pcb"); // Back again before the save is done: stay in the editor.
    finish(true);
    await settle();
    expect(state.module).toBe("pcb");
    expect(state.saves).toBe(1);
  });

  it("goes where the last click went, not the first", async () => {
    const { state, select, finish } = host();
    select("project");
    select("simulation");
    finish(true);
    await settle();
    expect(state.module).toBe("simulation");
    expect(state.saves).toBe(1);
  });

  it("asks or switches at once as set", () => {
    const ask = host("ask");
    ask.select("project");
    expect(ask.state.asked).toEqual(["project"]);
    const off = host("off");
    off.select("project");
    expect(off.state.module).toBe("project");
  });
});
