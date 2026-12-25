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
  const find = shownFolds("find");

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
  dispose();
  resetStore();
});
