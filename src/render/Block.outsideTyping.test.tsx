// GH #964: another program changes the page, or the very block, its user is
// typing in. The host joins both; the page shows them with the caret beside the
// user's own words, the code body still open, and a composed word left alone.
import { afterEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { flushPage, isDirty } from "../document";
import { pageToDto } from "../document/convert";
import { doc, loadedPage } from "../document/model";
import { endEdit, startEditing } from "../document/editorController";
import { carriedOffset, loadRoutedPage } from "../document/workingSet";
import { answerOpensFromDocument } from "../document/host/documentHost.test.support";
import { bindTestHost, mailPage } from "../document/host/wiring.test.support";
import { backend } from "../interface/backend";
import type { PageDto } from "../types";
import { installBlockEditorLifecycle, mount } from "../tests/blockEditorTestkit";
import { editorIn } from "../tests/editorDriver";
import { onBothEditors } from "../tests/editorKind";
import { Block } from "./BlockView";

installBlockEditorLifecycle();
afterEach(() => { endEdit("page-navigation"); vi.restoreAllMocks(); });

const KEY = "pages/Note.md";
const page = (raws: string[], rev: string): PageDto & { id: string } => ({ id: KEY, name: "Note", title: "Note", kind: "page", format: "md",
  pre_block: null, rev, blocks: raws.map((raw, i) => ({ id: `b${i}`, raw, collapsed: false, children: [] })) });
const raws = () => loadedPage("Note")!.roots.map((id) => doc.byId[id].raw);

async function editing(blocks: string[], caret = 0) {
  loadRoutedPage(page(blocks, "r1"));
  const host = await bindTestHost();
  answerOpensFromDocument(host);
  const submit = vi.spyOn(backend(), "pageSubmit").mockResolvedValue(null);
  vi.spyOn(backend(), "pageWait").mockResolvedValue(false);
  startEditing("b0", caret);
  const { root, dispose } = mount(() => <For each={loadedPage("Note")!.roots}>{(id) => <Block id={id} />}</For>);
  await vi.waitFor(() => editorIn(root));
  let version = 1;
  return { root, dispose, submit, editor: () => editorIn(root),
    /** The host takes what was sent; its save joins it with the file, which makes the page `blocks`. */
    async joined(...blocks: string[]) {
      const sent = submit.mock.calls.length;
      void flushPage("Note");
      await vi.waitFor(() => expect(submit.mock.calls.length).toBeGreaterThan(sent));
      const id = submit.mock.calls.at(-1)![1];
      version += 1;
      host.deliver({ key: KEY, answer: { id, version, took: true, outcome: { kind: "applied" } },
        page: mailPage(version, null, { risk: true, disk: { kind: "file", rev: "r1" }, text: { kind: "unchanged" } }) });
      version += 1;
      host.deliver({ key: KEY, answer: null, page: mailPage(version, page(blocks, `r${version}`)) });
    } };
}

onBothEditors(() => {
  it.each([
    ["another block", "one mine", 8, ["one mine", "two theirs"], 8],
    ["words before the caret", "one mine", 8, ["theirs one mine", "two"], 15],
    ["words after the caret", "one mine two", 8, ["one mine two theirs", "two"], 8],
    ["words on both sides of the caret", "one mine two", 8, ["theirs one mine and two", "two"], 15],
    ["a line above the caret's", "one\nmine", 8, ["one\ntheirs\nmine", "two"], 15],
  ])("%s: the caret stays at what was typed", async (_, typed, caret, both, at) => {
    const t = await editing(["one", "two"]);
    try {
      t.editor().input(typed, caret);
      await t.joined(...both);
      await vi.waitFor(() => expect(raws()).toEqual(both));
      await vi.waitFor(() => expect([t.editor().value(), ...t.editor().selection()]).toEqual([both[0], at, at]));
      expect(isDirty("Note")).toBe(false);
    } finally { t.dispose(); }
  });

  // A save leaves out the blank just typed at the end of a block.
  it.each([
    ["elsewhere on the page", ["qa", "two theirs"], ["qa ", "two theirs"], 3],
    ["in this block", ["theirs qa", "two"], ["theirs qa ", "two"], 10],
  ])("a write %s keeps the blank typed last, and is saved without it", async (_, file, shown, at) => {
    const t = await editing(["one", "two"]);
    try {
      t.editor().input("qa ", 3);
      await t.joined(...file);
      await vi.waitFor(() => expect(raws()).toEqual(shown));
      await vi.waitFor(() => expect([t.editor().value(), ...t.editor().selection()]).toEqual([shown[0], at, at]));
      expect([isDirty("Note"), pageToDto("Note")!.blocks[0].raw]).toEqual([false, file[0]]);
      t.editor().input(`${shown[0]}qb`, at + 2);
      await t.joined(`${shown[0]}qb`, file[1]);
      expect(raws()[0]).toBe(`${shown[0]}qb`);
    } finally { t.dispose(); }
  });

  it("an open code body stays open, with the caret in the same line", async () => {
    const t = await editing(["```js\nlet a = 1;\n```", "two"], 8);
    try {
      await vi.waitFor(() => expect(t.editor().value()).toBe("let a = 1;"));
      t.editor().input("let a = 1;\nmine", 15);
      await t.joined("```js\nlet a = 1;\nmine\n```", "two theirs");
      await vi.waitFor(() => expect(raws()[1]).toBe("two theirs"));
      expect([t.editor().value(), ...t.editor().selection()]).toEqual(["let a = 1;\nmine", 15, 15]);
      t.editor().input("let a = 1;\nmine on", 18);
      await t.joined("```js\nlet z = 0;\nlet a = 1;\nmine on\n```", "two theirs");
      await vi.waitFor(() => expect([t.editor().value(), ...t.editor().selection()])
        .toEqual(["let z = 0;\nlet a = 1;\nmine on", 29, 29]));
    } finally { t.dispose(); }
  });

  it("a word being composed is not touched; both texts are there afterwards", async () => {
    const t = await editing(["one", "two"]);
    try {
      t.editor().input("one mine", 8);
      const compose = (text: string) => t.editor().input(text, text.length, { inputType: "insertCompositionText", isComposing: true });
      const joining = t.joined("theirs one mine", "two theirs");
      t.editor().compositionStart();
      compose("one mineに");
      await joining;
      compose("one mineにほ");
      expect(t.editor().value()).toBe("one mineにほ");
      t.editor().compositionEnd("にほ");
      t.editor().input("one mineにほ", 10);
      const sent = t.submit.mock.calls.length;
      void flushPage("Note");
      await vi.waitFor(() => expect(t.submit.mock.calls.length).toBeGreaterThan(sent));
      const [, , , dto, version, , , from] = t.submit.mock.calls.at(-1)!;
      // Typed on what this window had sent, which the host joins with the rest.
      expect([dto.blocks.map(({ raw }) => raw), from?.blocks.map(({ raw }) => raw) ?? version])
        .toEqual([["one mineにほ", "two"], 2]);
    } finally { t.dispose(); }
  });
});

it("carriedOffset: beside the same words", () => {
  for (const [was, now] of [
    ["one| two", "one| two three"], ["one| two", "zero one| two"], ["one two|", "one 2 two|"], ["a|b", "xa|by"],
    ["one mine| two", "1 mine| 2"], ["|one", "|zero one"], ["gone| here", "| there"], ["", ""],
  ]) expect(carriedOffset(was.replace("|", ""), now.replace("|", ""), Math.max(0, was.indexOf("|"))), was).toBe(Math.max(0, now.indexOf("|")));
});
