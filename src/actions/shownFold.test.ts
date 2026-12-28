// @vitest-environment jsdom
import { expect, it } from "vitest";
import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { isDirty, node, resetStore, undoTopTag } from "../document";
import { setDoc } from "../document/model";
import { replaceCellSelection } from "./cellSelection";
import { copyIn, folded, setFolds, shownFolds } from "./fold";
import { clearCellSelection } from "./selection";

it("shows a row open in memory only, keeps the stopped branch, and yields to a fold by hand", () => {
  resetStore();
  setDoc({
    byId: {
      root: { id: "root", raw: "parent\ncollapsed:: true", collapsed: true, parent: null, page: "P", children: ["kid"], ...blockNow() },
      kid: { id: "kid", raw: "kid", collapsed: false, parent: "root", page: "P", children: [], ...blockNow() },
    },
    pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: ["root"], format: "md", readOnly: false, guide: false, ...pageNow() }],
    feed: ["P"], loaded: true,
  });
  const isFolded = () => folded(copyIn(null, "root"));
  const find = shownFolds();

  find.openAbove("kid");
  expect(isFolded()).toBe(false);
  expect([node("root")!.collapsed, isDirty("P"), undoTopTag() ?? null]).toEqual([true, false, null]);
  find.end(null);
  expect(isFolded()).toBe(true);

  // Under an outline's own root only.
  find.openAbove("kid", { surface: "main", roots: ["elsewhere"] });
  expect(isFolded()).toBe(true);
  find.openAbove("kid", { surface: "main", roots: ["root"] });
  find.end("kid");
  expect(isFolded()).toBe(false);

  // Folding it by hand ends the showing without a write: the file already says folded.
  expect(setFolds([copyIn(null, "root")], true, "collapse")).toBe(true);
  expect([isFolded(), isDirty("P")]).toEqual([true, false]);

  // Where the reader is may be no block of the source: a result surface drawn inside the row's
  // children, or selected sheet cells there. Both keep the row open for the session that opened it only.
  const el = document.createElement("div");
  el.className = "ls-block";
  el.dataset.blockId = "root";
  el.innerHTML = '<div class="ls-block" data-block-id="drawn"><div></div></div>';
  const inside = el.firstElementChild!.firstElementChild!;
  for (const reader of ["surface", "cells"]) {
    const other = shownFolds();
    find.openAbove("kid");
    other.openAbove("kid");
    if (reader === "cells") replaceCellSelection({ kind: "cell", gridId: "root", surfaceId: "main", row: 0, col: 0 });
    find.end(null, reader === "surface" ? inside : null);
    clearCellSelection();
    other.end(null);
    expect(isFolded()).toBe(false);
    setFolds([copyIn(null, "root")], true, "collapse");
  }
  resetStore();
});
