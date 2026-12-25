// @vitest-environment jsdom
import { createRoot } from "solid-js";
import { expect, it } from "vitest";
import { isDirty, node, resetStore, undoTopTag } from "../document";
import { setDoc } from "../document/model";
import { bindFoldRow, copyIn, folded, setFolds, shownFolds } from "./fold";

it("shows a row open in memory only, keeps the stopped branch, and yields to a fold by hand", () => {
  resetStore();
  setDoc({
    byId: {
      root: { id: "root", raw: "parent\ncollapsed:: true", collapsed: true, parent: null, page: "P", children: ["kid"] },
      kid: { id: "kid", raw: "kid", collapsed: false, parent: "root", page: "P", children: [] },
    },
    pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: ["root"], format: "md", readOnly: false, guide: false }],
    feed: ["P"], loaded: true,
  });
  const el = document.createElement("div");
  const dispose = createRoot((d) => { bindFoldRow("root", el, () => copyIn(null, "root")); return d; });
  const isFolded = () => folded(copyIn(null, "root"));
  const find = shownFolds();

  find.openAbove("kid", [el]);
  expect(isFolded()).toBe(false);
  expect([node("root")!.collapsed, isDirty("P"), undoTopTag() ?? null]).toEqual([true, false, null]);
  find.end(null);
  expect(isFolded()).toBe(true);

  find.openAbove("kid", [el]);
  find.end("kid");
  expect(isFolded()).toBe(false);

  // Folding it by hand ends the showing without a write: the file already says folded.
  expect(setFolds([copyIn(null, "root")], true, "collapse")).toBe(true);
  expect([isFolded(), isDirty("P")]).toEqual([true, false]);

  // Where the reader is may be no block of the source: a result surface drawn inside the row's
  // children, or a selected sheet cell there. Both keep the row open for the session that opened it only.
  setFolds([copyIn(null, "root")], true, "collapse");
  for (const [attribute, value] of [["data-inpage-find-surface", "hit"], ["class", "sheet-cell sheet-cell-selected"]]) {
    el.className = "ls-block";
    el.dataset.blockId = "root";
    el.innerHTML = '<div class="ls-block" data-block-id="drawn"></div>';
    const inside = document.createElement("div");
    inside.setAttribute(attribute, value);
    if (attribute === "class") inside.dataset.blockId = "cell";
    el.firstElementChild!.append(inside);
    document.body.append(el);
    const other = shownFolds();
    find.openAbove("kid", [el]);
    other.openAbove("kid", [el]);
    find.end(null, attribute === "class" ? null : inside);
    other.end(null);
    expect(isFolded()).toBe(false);
    setFolds([copyIn(null, "root")], true, "collapse");
    el.remove();
  }
  dispose();
  resetStore();
});
