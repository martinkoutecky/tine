import { For } from "solid-js";
import { expect, it } from "vitest";
import { loadedPage, resetStore } from "../document";
import { startEditing } from "../document/editorController";
import { doc } from "../document/model";
import { loadSingle } from "../document/workingSet";
import { editorIn } from "../tests/editorDriver";
import { blk, installBlockEditorLifecycle, mount, page, pressEditorEnter } from "../tests/blockEditorTestkit";
import { Block } from "./BlockView";

installBlockEditorLifecycle();

function enterAt(raw: string, at: number, format: "md" | "org") {
  resetStore();
  loadSingle({ ...page("Box", [blk("box-1", raw)]), format });
  startEditing("box-1", 0);
  const { root, dispose } = mount(() => <For each={loadedPage("Box")?.roots ?? []}>{(id) => <Block id={id} />}</For>);
  try {
    pressEditorEnter(editorIn(root), at);
    return loadedPage("Box")!.roots.map((id) => doc.byId[id].raw);
  } finally { dispose(); }
}

// Logseq's Enter adds a line anywhere in a #+BEGIN box (its thing-at-point "admonition-block").
it.each([["md", "NOTE"], ["org", "TIP"], ["md", "QUOTE"], ["org", "EXPORT html"]] as const)("Enter in a %s %s box adds a line to it", (format, name) => {
  const end = `#+END_${name.split(" ")[0]}`, raw = `#+BEGIN_${name}\none\ntwo\n${end}`;
  const at = raw.indexOf("one") + 3;
  expect(enterAt(raw, at, format)).toEqual([`${raw.slice(0, at)}\n${raw.slice(at)}`]);
});

it.each([
  ["indented", "md", "title\n  #+BEGIN_NOTE\n  one\n  #+END_NOTE"],
  // Directly under the item's text the parser counts positions from the item, so that box still splits.
  ["in a list item", "md", "title\n\n* item\n\n  #+BEGIN_NOTE\n  one\n  #+END_NOTE"],
  ["in a list item", "org", "title\n\n- item\n\n  #+BEGIN_NOTE\n  one\n  #+END_NOTE"],
] as const)("Enter in a box %s (%s) adds a line to it", (_place, format, raw) => {
  const at = raw.indexOf("one") + 3;
  expect(enterAt(raw, at, format)).toEqual([`${raw.slice(0, at)}\n${raw.slice(at)}`]);
});

it("Enter after a box, before it, or in one that is never closed splits the block", () => {
  const raw = "a\n#+BEGIN_NOTE\none\n#+END_NOTE";
  expect(enterAt(raw, raw.length, "md")).toEqual([raw, ""]);
  expect(enterAt(raw, 1, "md")).toEqual(["a", "#+BEGIN_NOTE\none\n#+END_NOTE"]);
  expect(enterAt("#+BEGIN_NOTE\none", 16, "md")).toEqual(["#+BEGIN_NOTE\none", ""]);
});
