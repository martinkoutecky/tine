// Another program changes the block that is being edited: the editor stays on it, the caret and a selection stay
// between the same letters, and the next key lands there. Both editors, blocks as the core reads them.
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { Show } from "solid-js";
import { render } from "solid-js/web";
import { endEdit, editingId, isDirty, loadRoutedPage, loadedPage, resetStore, startEditing } from "./document";
import { corePage, type CorePage } from "./document/coreKeys.test.support";
import { doc } from "./document/model";
import { reloadPage } from "./document/workingSet";
import { Block, SurfaceContext } from "./render/BlockView";
import { editorIn } from "./tests/editorDriver";
import { onBothEditors } from "./tests/editorKind";
import { initParser } from "./text/parse";

let core: CorePage | undefined, dispose: (() => void) | undefined;
beforeAll(async () => {
  await initParser();
  Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect ??= () => new DOMRect();
});
afterEach(() => { endEdit("blur"); dispose?.(); dispose = undefined; vi.restoreAllMocks(); resetStore(); document.body.replaceChildren(); core?.graph.free(); core = undefined; });

/** The file's block `raw`, with a block above and one below it. */
const file = (raw: string) => `- above\n- ${raw.replaceAll("\n", "\n  ")}\n- below\n`;
const ticks = () => new Promise(resolve => setTimeout(resolve, 20));

async function edit(marked: string) {
  const [start, end] = [marked.indexOf("|"), marked.lastIndexOf("|") - (marked.indexOf("|") === marked.lastIndexOf("|") ? 0 : 1)];
  core = await corePage("pages/P.md", file(marked.replaceAll("|", "")));
  loadRoutedPage(core.read() as never);
  const id = loadedPage("P")!.roots[1], root = document.body.appendChild(document.createElement("div"));
  startEditing(id, start, null, "main");
  dispose = render(() => <SurfaceContext.Provider value="main"><Show when={doc.byId[id]}><Block id={id} /></Show></SurfaceContext.Provider>, root);
  await ticks();
  editorIn(root).focus();
  editorIn(root).select(start, end);
  return { id, root };
}
async function outside(to: string) {
  reloadPage(core!.outside(file(to)) as never);
  await ticks();
}
const marked = (root: HTMLElement) => {
  const editor = editorIn(root), [start, end] = editor.selection(), text = editor.value();
  return start === end ? `${text.slice(0, start)}|${text.slice(start)}` : `${text.slice(0, start)}|${text.slice(start, end)}|${text.slice(end)}`;
};

onBothEditors(() => {
  it.each([
    ["a link gets longer before it", "see [[Old]] about it| all", "see [[A new name]] about it| all"],
    ["a state in front", "call Ann| today", "TODO call Ann| today"],
    ["a link before, a word behind", "see [[Old]] and| it", "see [[A new name]] and| it soon"],
    ["the word at the caret, and one before", "ring Ann tod|ay", "call Ann tod|ay please"],
    ["Chinese", "今天给安娜|打电话", "明天给安娜|打电话吧"],
    ["a selection", "ring |Ann today| please", "TODO call |Ann today| soon"],
    ["a selection, with a link in it that gets longer", "see |[[Old]] now| please", "do see |[[A new name]] now| please"],
  ])("stays between the same letters, and the next key lands there: %s", async (_, before, after) => {
    const { id, root } = await edit(before);
    await outside(after.replaceAll("|", ""));
    expect(editingId()).toBe(id);
    expect(marked(root)).toBe(after);
    expect(isDirty("P")).toBe(false);
    editorIn(root).type("x");
    expect(doc.byId[id].raw).toBe(after.replace(/\|.*\||\|/s, "x"));
  });

  it("a property that comes, which the editor does not show, moves nothing", async () => {
    const { id, root } = await edit("call Ann| today");
    await outside("ring call Ann today\nid:: 6a3b0c1e-1111-4111-8111-111111111111");
    expect(marked(root)).toBe("ring call Ann| today");
    editorIn(root).type("x");
    expect(doc.byId[id].raw).toBe("ring call Annx today\nid:: 6a3b0c1e-1111-4111-8111-111111111111");
  });
});
