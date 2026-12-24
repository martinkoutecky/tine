import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { ContextMenu } from "../actions/ContextMenu";
import { initParser } from "../text/parse";
import { closeContextMenu, openContextMenu } from "../ui";
import { resetStore } from "../document";
import { setDoc } from "../document/model";
import { installKeyboardInset } from "../systemInsets";

// GH #1140: a menu taller than the window must scroll; GH #1056: an iOS
// keyboard hides part of the window without shrinking it.
let dispose: (() => void) | undefined;
beforeAll(async () => { await initParser(); });
afterEach(() => { closeContextMenu(); dispose?.(); dispose = undefined; resetStore(); document.body.innerHTML = ""; vi.restoreAllMocks(); });

function openMenuWithHeight(height: number) {
  setDoc({
    byId: { leaf: { id: "leaf", raw: "Leaf", collapsed: false, parent: null, page: "P", children: [] } },
    pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: ["leaf"], format: "md", readOnly: false, guide: false }],
    feed: ["P"],
    loaded: true,
  });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const tall = this.classList.contains("ctx-menu") ? height : 20;
    return { x: 0, y: 0, left: 0, top: 0, right: 200, bottom: tall, width: 200, height: tall, toJSON: () => ({}) };
  });
  dispose = render(() => <ContextMenu />, document.body.appendChild(document.createElement("div")));
  openContextMenu(10, 10, "leaf");
}
const menu = () => document.querySelector<HTMLElement>(".ctx-menu")!;

it("marks a menu taller than the window as scrolling, and only that one", async () => {
  openMenuWithHeight(window.innerHeight + 200);
  await vi.waitFor(() => expect(menu().style.visibility).toBe("visible"));
  expect(menu().hasAttribute("data-tall")).toBe(true);
  closeContextMenu();
  dispose?.();
  vi.restoreAllMocks();
  openMenuWithHeight(200);
  await vi.waitFor(() => expect(menu().style.visibility).toBe("visible"));
  expect(menu().hasAttribute("data-tall")).toBe(false);
});

it("publishes what an overlaid keyboard hides, and nothing where the window shrinks or is pinch-zoomed", () => {
  const view = Object.assign(new EventTarget(), { height: 629, offsetTop: 0, scale: 1 });
  const root = document.createElement("div");
  installKeyboardInset(root, { innerHeight: 629, visualViewport: view } as unknown as Window);
  expect(root.style.getPropertyValue("--keyboard-inset")).toBe("0px");
  Object.assign(view, { height: 300, offsetTop: 29 });
  view.dispatchEvent(new Event("resize"));
  expect(root.style.getPropertyValue("--keyboard-inset")).toBe("300px");
  expect(root.style.getPropertyValue("--keyboard-top")).toBe("29px");
  view.scale = 2;
  view.dispatchEvent(new Event("resize"));
  expect(root.style.getPropertyValue("--keyboard-inset")).toBe("0px");
});
