// The web view's own context menu offers "reload" (and "back", "print", …), and
// F5 or Ctrl+R reload as well. Any of them starts the interface over and leaves
// the open project behind, so the program offers none of them. Text fields keep
// their menu, for copy and paste.

/** Whether the target keeps the context menu of the web view: text input only. */
export function keepsMenu(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  const field = target.closest("input, textarea, [contenteditable=''], [contenteditable='true']");
  if (!field) return false;
  if (field instanceof HTMLInputElement) {
    return ["text", "search", "email", "url", "tel", "password", "number", ""].includes(field.type);
  }
  return true;
}

/** Keys with which the web view would load the interface again. */
export function isReloadKey(event: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey">): boolean {
  if (event.key === "F5") return true;
  return (event.ctrlKey || event.metaKey) && (event.key === "r" || event.key === "R");
}

export function installWebviewGuard(target: Window = window): () => void {
  const onMenu = (event: MouseEvent) => {
    if (!keepsMenu(event.target)) event.preventDefault();
  };
  const onKey = (event: KeyboardEvent) => {
    if (isReloadKey(event)) event.preventDefault();
  };
  target.addEventListener("contextmenu", onMenu);
  target.addEventListener("keydown", onKey, true);
  return () => {
    target.removeEventListener("contextmenu", onMenu);
    target.removeEventListener("keydown", onKey, true);
  };
}
