import { afterEach, describe, expect, it } from "vitest";
import { installWebviewGuard, isReloadKey, keepsMenu } from "./webviewGuard";

let remove: (() => void) | null = null;
afterEach(() => {
  remove?.();
  remove = null;
  document.body.innerHTML = "";
});

const menuOn = (element: Element) => {
  const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
  element.dispatchEvent(event);
  return event.defaultPrevented;
};

describe("the guard of the web view", () => {
  it("takes the context menu (with reload) away everywhere but in text fields", () => {
    remove = installWebviewGuard();
    document.body.innerHTML = `<aside><button class="side-tab">ERC</button></aside><input id="name" /><textarea></textarea><input type="checkbox" id="box" />`;
    expect(menuOn(document.querySelector(".side-tab")!)).toBe(true);
    expect(menuOn(document.body)).toBe(true);
    expect(menuOn(document.getElementById("name")!)).toBe(false);
    expect(menuOn(document.querySelector("textarea")!)).toBe(false);
    expect(menuOn(document.getElementById("box")!)).toBe(true);
    expect(keepsMenu(null)).toBe(false);
  });

  it("blocks F5 and Ctrl+R but leaves R for rotating", () => {
    remove = installWebviewGuard();
    const press = (init: KeyboardEventInit) => {
      const event = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
      document.body.dispatchEvent(event);
      return event.defaultPrevented;
    };
    expect(press({ key: "F5" })).toBe(true);
    expect(press({ key: "r", ctrlKey: true })).toBe(true);
    expect(press({ key: "R", ctrlKey: true, shiftKey: true })).toBe(true);
    expect(press({ key: "r" })).toBe(false);
    expect(isReloadKey({ key: "s", ctrlKey: true, metaKey: false })).toBe(false);
  });
});
