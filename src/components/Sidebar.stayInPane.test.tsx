// A split window with the real pane-focus listeners and the left sidebar beside
// the panes: whatever is pressed there opens in the pane the user is in.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { installPaneFocusTracking } from "../navigation";
import { focusPane, focusedPaneId, paneRouter, resetPaneLayoutToSingle, splitPane } from "../navigation/panes";
import { makePdfRoute } from "../navigation/router";
import { Sidebar } from "../shell/Sidebar";
import { closeContextMenu, resetLeftSidebarSections, rightSidebar, setFavorites, setRecentPages, setRightSidebar, setRightSidebarOpen } from "../ui";

const page = (name: string) => ({ kind: "page", name, pageKind: "page" } as const);
const RECENT = "#sidebar-recent-list .nav-page";
let dispose: () => void;
let stop: () => void;
let user: string;

beforeEach(() => {
  resetPaneLayoutToSingle();
  paneRouter("main").replaceActiveRoute(page("Alpha"));
  user = splitPane("main", "row")!;
  paneRouter(user).replaceActiveRoute(page("Beta"));
  const third = splitPane(user, "col")!;
  paneRouter(third).replaceActiveRoute(page("Gamma"));
  focusPane(user);
  setFavorites(["Favorite page"]);
  setRecentPages([{ name: "Recent page", kind: "page" }]);
  const root = document.createElement("div");
  document.body.append(root);
  dispose = render(() => <Sidebar />, root);
  stop = installPaneFocusTracking();
});

afterEach(() => {
  stop();
  dispose();
  closeContextMenu();
  setFavorites([]);
  setRecentPages([]);
  setRightSidebar([]);
  setRightSidebarOpen(false);
  resetLeftSidebarSections();
  resetPaneLayoutToSingle();
  document.body.replaceChildren();
});

const find = (selector: string, text = "") => [...document.querySelectorAll<HTMLElement>(selector)]
  .find((el) => el.textContent?.includes(text))!;
/** A press and what follows it, as a mouse or a finger sends them. */
function press(selector: string, text = "", type = "click", init: MouseEventInit = {}) {
  const target = find(selector, text);
  target.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, cancelable: true, ...init }));
  target.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, ...init }));
}
const routes = () => ["main", user].map((id) => paneRouter(id).route());

describe("left sidebar in a split window", () => {
  it.each([
    ["a Recent row", () => press(RECENT), page("Recent page")],
    ["a favorite", () => press("#sidebar-favorites-list .nav-page", "Favorite page"), { name: "Favorite page" }],
    ["Journals", () => press(".nav-item", "Journals"), { kind: "journals" }],
    ["All pages", () => press(".nav-all-pages-open"), { kind: "all-pages" }],
    ["All graphs in the graph menu", () => { press(".graph-switch-btn"); press(".graph-switch-menu > button.ctx-item"); }, { kind: "all-graphs" }],
  ])("opens %s in the pane the user is in", async (_name, act, wanted) => {
    act();
    await vi.waitFor(() => expect(paneRouter(user).route()).toMatchObject(wanted));
    expect(focusedPaneId()).toBe(user);
    expect(paneRouter("main").route()).toMatchObject(page("Alpha"));
  });

  it("a middle click opens a background tab in that pane", () => {
    const tabs = () => ["main", user].map((id) => paneRouter(id).tabs().length);
    const before = tabs();
    press(RECENT, "", "auxclick", { button: 1 });
    expect(tabs()).toEqual([before[0], before[1] + 1]);
    expect(routes()).toMatchObject([page("Alpha"), page("Beta")]);
  });

  it("shift+click and the context menu leave the panes and the user as they were", () => {
    press(RECENT, "", "click", { shiftKey: true });
    expect(rightSidebar()).toMatchObject([{ kind: "page", name: "Recent page" }]);
    press(RECENT, "", "contextmenu", { button: 2 });
    expect(focusedPaneId()).toBe(user);
    expect(routes()).toMatchObject([page("Alpha"), page("Beta")]);
  });

  it("over a PDF, the page takes the pane's tab as it does from the search box, with Back to the PDF", async () => {
    paneRouter(user).openRoute(makePdfRoute("paper.pdf", "paper", {}));
    const tabs = paneRouter(user).tabs().length;
    press(RECENT);
    await vi.waitFor(() => expect(paneRouter(user).route()).toMatchObject(page("Recent page")));
    expect(paneRouter(user).tabs().length).toBe(tabs);
    paneRouter(user).goBack();
    expect(paneRouter(user).route().kind).toBe("pdf");
  });
});
