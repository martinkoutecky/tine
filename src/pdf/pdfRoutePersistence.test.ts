import { expect, it } from "vitest";
import { parsePersistedSession } from "../navigation/session";
import { makePdfRoute } from "../navigation/router";

it("restores a PDF as an ordinary pane tab with its own page and zoom", () => {
  const pdf = { kind: "pdf", viewId: "pdf-1", filename: "paper.pdf", label: "Paper", page: 7, scale: 1.75 };
  const raw = JSON.stringify({
    tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }],
    activeIndex: 0,
    layout: { kind: "split", dir: "row", ratio: 0.6, children: [
      { kind: "pane", paneId: "main", tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 },
      { kind: "pane", paneId: "reader", tabs: [{ history: [pdf], pos: 0, pinned: false }], activeIndex: 0 },
    ] },
    focusedPaneId: "reader",
  });
  const restored = parsePersistedSession(raw);
  expect(restored?.snapshots.get("reader")?.tabs[0].history[0]).toEqual(pdf);
  expect(restored?.focusedPaneId).toBe("reader");
});

it("keeps a malformed saved PDF visible as an error tab", () => {
  const raw = JSON.stringify({ tabs: [{ history: [{ kind: "pdf", filename: "../bad.pdf", page: -4 }],
    pos: 0, pinned: false }], activeIndex: 0 });
  const route = parsePersistedSession(raw)?.snapshots.get("main")?.tabs[0].history[0];
  expect(route).toMatchObject({ kind: "invalid", title: "Unavailable PDF" });
});

it("gives restored duplicate PDF tabs separate view identities", () => {
  const pdf = { kind: "pdf", viewId: "same", filename: "paper.pdf", label: "Paper" };
  const raw = JSON.stringify({ tabs: [{ history: [pdf], pos: 0, pinned: false },
    { history: [pdf], pos: 0, pinned: false }], activeIndex: 0 });
  const tabs = parsePersistedSession(raw)?.snapshots.get("main")?.tabs;
  const first = tabs?.[0].history[0];
  const second = tabs?.[1].history[0];
  expect(first?.kind).toBe("pdf");
  expect(second?.kind).toBe("pdf");
  if (first?.kind === "pdf" && second?.kind === "pdf") expect(first.viewId).not.toBe(second.viewId);
});

it.each([
  ["a page no view can show is left out", { page: 5001, scale: 1.5 }, { scale: 1.5 }],
  ["the last page a view can show stays", { page: 5000 }, { page: 5000 }],
  ["a zoom outside the viewer's range is brought into it", { page: 2, scale: 0.1 }, { page: 2, scale: 0.2 }],
])("restores a PDF tab: %s", (_name, saved, shown) => {
  const tab = { kind: "pdf", viewId: "v", filename: "book.pdf", label: "Book" };
  const raw = JSON.stringify({ tabs: [{ history: [{ ...tab, ...saved }], pos: 0, pinned: false }], activeIndex: 0 });
  expect(parsePersistedSession(raw)?.snapshots.get("main")?.tabs[0].history[0]).toEqual({ ...tab, ...shown });
});

it("never gives a tab a page it could not restore", () => {
  expect(makePdfRoute("book.pdf", "Book", { page: 20000, viewId: "v" })).not.toHaveProperty("page");
});
