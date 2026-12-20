import { maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { endEdit, startEditing } from "../editorController";
import { carryUnfinished, ensureEmptyBlock, flushPage, loadFeed, moveDayBlocks, pageByName, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { bindTestHost } from "../document/host/wiring.test.support";
import { installDiskHost } from "../diskHost.test.support";
import { initParser } from "../text/parse";
import { Block } from "./BlockView";
import { journalTitle, localDayKey } from "../journal";
import { loadedDayDestination } from "../navigation/routeTypes";
import type { PageDto, PageRead } from "../types";

// A day move or a carry into a page whose only block is its blank bullet drops that bullet. While an IME
// composition runs in it (Android keyboards, CJK input), the word being typed exists only in the editor, so the
// store still reads the bullet as blank: the move must keep the bullet, and the word lands when the
// composition ends. Both editors run this file: the textarea and CodeMirror each hold a composition.

let dispose: (() => void) | undefined;
let disk: Map<string, PageDto & { rev: string }>;
beforeAll(() => initParser());
beforeEach(() => { vi.spyOn(document, "hasFocus").mockReturnValue(true); });
afterEach(() => { dispose?.(); dispose = undefined; endEdit("page-navigation"); resetStore(); vi.restoreAllMocks(); document.body.replaceChildren(); });

const page = (name: string, path: string, raws: string[], day?: number): PageRead & { rev: string } => ({
  name, title: name, kind: day === undefined ? "page" : "journal", id: path, rev: "r0", pre_block: null, format: "md", day,
  blocks: raws.map((raw, i) => ({ id: `${name}-${i}`, raw, collapsed: false, children: [] })),
});
const raws = (name: string) => (pageByName(name)?.roots ?? []).map(id => doc.byId[id].raw);

/** The pages on a fake disk behind a bound page host; each save replaces the file's DTO. */
async function host(pages: (PageRead & { rev: string })[]) {
  disk = new Map(pages.map(p => [p.id, structuredClone(p)]));
  let rev = 0;
  installDiskHost(await bindTestHost(), {
    read: key => structuredClone(disk.get(key.split("\0")[0]) ?? null),
    write: (key, dto) => { disk.set(key.split("\0")[0], { ...structuredClone(dto), rev: `r${++rev}` }); return `r${rev}`; },
  });
}

/** Show `name`'s blank bullet (the view seeds it), open the editor on it and begin a composition of `word`
 *  through the editor's own composition events: the word is in the editor, not in the store. */
function composeInBullet(name: string, word: string): EditorDriver {
  const bullet = ensureEmptyBlock(name, { afterProperties: true })!;
  startEditing(bullet, 0);
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(() => <For each={pageByName(name)?.roots ?? []}>{id => <Block id={id} />}</For>, root);
  const editor = maybeEditorIn(root)!;
  editor.compositionStart();
  editor.input(word, word.length, { inputType: "insertCompositionText", data: word, isComposing: true });
  expect(raws(name)).toEqual([""]);
  return editor;
}

async function endComposition(editor: EditorDriver, word: string) {
  editor.compositionEnd(word);
  await Promise.resolve(); await Promise.resolve();
}

it("a day move into a page keeps the word being composed in its blank bullet", async () => {
  const P = page("P", "pages/P.md", []), src = page("Src", "pages/Src.md", ["moved note"]);
  await host([P, src]);
  expect(loadSingle(src)).toBeNull();
  expect(loadSingle(P)).toBeNull();
  const editor = composeInBullet("P", "hello");
  const { moved, persisted } = moveDayBlocks("Src", "P", "Moved to [[P]]");
  expect(moved).toBe(1);
  // Judged and applied in the call itself: the bullet stays, the note lands below it.
  expect(raws("P")).toEqual(["", "moved note"]);
  expect(await persisted).toBeTruthy();
  await endComposition(editor, "hello");
  expect(raws("P")).toEqual(["hello", "moved note"]);
  expect(await flushPage("P")).toBe(true);
  expect(disk.get("pages/P.md")!.blocks.map(b => b.raw)).toEqual(["hello", "moved note"]);
});

it("a carry into today's journal keeps the word being composed in its blank bullet", async () => {
  const today = page(journalTitle(new Date()), "journals/today.md", [], localDayKey());
  const donor = page("Older", "journals/older.md", ["TODO carry me", "note"], 20260925);
  await host([today, donor]);
  expect(loadFeed([today, donor])).toBe("published");
  const editor = composeInBullet(today.name, "hello");
  const { moved, persisted } = carryUnfinished(loadedDayDestination(today)!, [loadedDayDestination(donor)!], true, null);
  expect(moved).toBe(1);
  expect(raws(today.name)).toEqual(["", "TODO carry me"]);
  expect(await persisted).toBe(true);
  await endComposition(editor, "hello");
  expect(raws(today.name)).toEqual(["hello", "TODO carry me"]);
  expect(raws("Older")).toEqual(["note"]);
  expect(await flushPage(today.name)).toBe(true);
  expect(disk.get("journals/today.md")!.blocks.map(b => b.raw)).toEqual(["hello", "TODO carry me"]);
});

it("with no composition, the day move and the carry still drop the blank bullet, in the call that judges it", async () => {
  const today = page(journalTitle(new Date()), "journals/today.md", [], localDayKey());
  const donor = page("Older", "journals/older.md", ["TODO carry me"], 20260925);
  const P = page("P", "pages/P.md", []), src = page("Src", "pages/Src.md", ["moved note"]);
  await host([today, donor, P, src]);
  expect(loadFeed([today, donor])).toBe("published");
  expect(loadSingle(src)).toBeNull();
  expect(loadSingle(P)).toBeNull();
  for (const name of [today.name, "P"]) ensureEmptyBlock(name, { afterProperties: true });
  startEditing(pageByName("P")!.roots[0], 0); // an editor open on the bullet, without a composition
  // No await between the call and the check: the placeholder is judged and dropped in one turn.
  const carried = carryUnfinished(loadedDayDestination(today)!, [loadedDayDestination(donor)!], true, null);
  expect(raws(today.name)).toEqual(["TODO carry me"]);
  const dayMove = moveDayBlocks("Src", "P", "Moved to [[P]]");
  expect(raws("P")).toEqual(["moved note"]);
  expect([await carried.persisted, !!(await dayMove.persisted)]).toEqual([true, true]);
});
