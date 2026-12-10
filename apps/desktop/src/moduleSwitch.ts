/** What leaving an editor with unsaved changes does: save, ask or nothing. */
export type SaveOnSwitch = "auto" | "ask" | "off";

/** What the switch needs from the application. */
export interface SwitchHost<M> {
  current(): M;
  /** True if the module being left is an editor with unsaved changes. */
  leavesUnsavedEditor(): boolean;
  mode(): SaveOnSwitch;
  canSave(): boolean;
  save(): Promise<boolean>;
  show(next: M): void;
  ask(next: M): void;
}

/**
 * Switches modules, saving first if so set. While that save runs, the editor
 * is still shown; a further choice only changes where to go once it is done,
 * so the last click wins and no second save starts.
 */
export function moduleSwitcher<M>(host: SwitchHost<M>): (next: M) => void {
  let pending: { next: M } | null = null;
  return (next) => {
    if (pending) {
      pending.next = next;
      return;
    }
    const current = host.current();
    if (next === current) return;
    const mode = host.mode();
    if (!host.leavesUnsavedEditor() || mode === "off") {
      host.show(next);
    } else if (mode === "auto" && host.canSave()) {
      const waiting = { next };
      pending = waiting;
      void host.save().then(
        (saved) => {
          pending = null;
          // Chosen to stay after all, or the save failed: nothing to do.
          if (saved && waiting.next !== host.current()) host.show(waiting.next);
        },
        () => {
          pending = null;
        },
      );
    } else {
      host.ask(next);
    }
  };
}
