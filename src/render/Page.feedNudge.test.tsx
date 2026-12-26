import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { PaneTree } from "../App";
import { layoutRoot, restorePaneLayout } from "../navigation/panes";
import { resetStore } from "../document";

afterEach(() => { document.body.innerHTML = ""; resetStore(); });

it("forces the relayout of a newly filled Journals feed on the scroller of its own pane", async () => {
  const snapshot = (history: ({ kind: "journals" } | { kind: "page"; name: string; pageKind: "page" })[]) =>
    ({ tabs: [{ history, pos: 0, pinned: false }], activeIndex: 0 });
  restorePaneLayout(
    { kind: "split", dir: "row", ratio: 0.5, children: [{ kind: "pane", paneId: "main" }, { kind: "pane", paneId: "pane-2" }] },
    new Map([["main", snapshot([{ kind: "page", name: "Left", pageKind: "page" }])], ["pane-2", snapshot([{ kind: "journals" }])]]),
    "main",
  );
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <PaneTree node={layoutRoot()} path={[]} />, root);
  try {
    const [first, feed] = [...root.querySelectorAll<HTMLElement>(".main-content")];
    const nudged = new Set<Node>();
    const observer = new MutationObserver((records) => records.forEach((record) => nudged.add(record.target)));
    for (const scroller of [first, feed]) observer.observe(scroller, { attributes: true, attributeFilter: ["style"] });
    await vi.waitFor(() => expect(nudged.has(feed)).toBe(true));
    expect(nudged.has(first)).toBe(false);
    observer.disconnect();
  } finally { dispose(); }
});
