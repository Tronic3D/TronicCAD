import { KeyboardEvent, useEffect, useRef, useState } from "react";

export interface MenuEntry {
  id: string;
  label: string;
  shortcut?: string;
  disabled?: boolean;
}

export interface Menu {
  id: string;
  label: string;
  /** Null draws a separator. */
  items: (MenuEntry | null)[];
}

/**
 * The menu bar at the top: one menu open at a time, opened by click, moved
 * between by hovering or the arrow keys, closed by Escape or a click elsewhere.
 */
export function MenuBar(props: { menus: Menu[]; label: string; onCommand: (id: string) => void }) {
  const [open, setOpen] = useState<string | null>(null);
  const bar = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (event: MouseEvent) => {
      if (!bar.current?.contains(event.target as Node)) setOpen(null);
    };
    window.addEventListener("mousedown", onDown);
    return () => window.removeEventListener("mousedown", onDown);
  }, [open]);

  // The first enabled entry gets the focus, so the keyboard can go on from there.
  useEffect(() => {
    if (open) bar.current?.querySelector<HTMLButtonElement>(".menu-popup [role=menuitem]:not(:disabled)")?.focus();
  }, [open]);

  const run = (id: string) => {
    setOpen(null);
    props.onCommand(id);
  };

  const onKey = (event: KeyboardEvent) => {
    if (!open) return;
    const index = props.menus.findIndex((menu) => menu.id === open);
    if (event.key === "Escape") {
      setOpen(null);
      bar.current?.querySelector<HTMLButtonElement>(`[data-menu="${open}"]`)?.focus();
    } else if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      const step = event.key === "ArrowRight" ? 1 : props.menus.length - 1;
      setOpen(props.menus[(index + step) % props.menus.length]?.id ?? null);
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      const items = [...(bar.current?.querySelectorAll<HTMLButtonElement>(".menu-popup [role=menuitem]:not(:disabled)") ?? [])];
      const at = items.indexOf(document.activeElement as HTMLButtonElement);
      const next = event.key === "ArrowDown" ? (at + 1) % items.length : (at - 1 + items.length) % items.length;
      items[next]?.focus();
    } else return;
    event.preventDefault();
    event.stopPropagation();
  };

  return (
    <div className="menubar" role="menubar" aria-label={props.label} ref={bar} onKeyDown={onKey}>
      {props.menus.map((menu) => (
        <div key={menu.id} className="menu">
          <button
            type="button"
            role="menuitem"
            data-menu={menu.id}
            aria-haspopup="menu"
            aria-expanded={open === menu.id}
            className={`menu-title${open === menu.id ? " menu-title-open" : ""}`}
            onClick={() => setOpen(open === menu.id ? null : menu.id)}
            onMouseEnter={() => {
              if (open && open !== menu.id) setOpen(menu.id);
            }}
          >
            {menu.label}
          </button>
          {open === menu.id && (
            <div className="menu-popup" role="menu" aria-label={menu.label}>
              {menu.items.map((item, index) =>
                item ? (
                  <button
                    key={item.id}
                    type="button"
                    role="menuitem"
                    className="menu-entry"
                    aria-label={item.label}
                    disabled={item.disabled}
                    onClick={() => run(item.id)}
                  >
                    <span>{item.label}</span>
                    {item.shortcut && <kbd>{item.shortcut}</kbd>}
                  </button>
                ) : (
                  <hr key={`separator-${index}`} className="menu-separator" />
                ),
              )}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}
