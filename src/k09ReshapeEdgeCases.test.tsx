import { afterEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { installBlockEditorLifecycle, mount, blk, page } from "./tests/blockEditorTestkit";
import { editorIn } from "./tests/editorDriver";
import { Block } from "./render/BlockView";
import { doc, loadedPage } from "./document/model";
import { endEdit, editingId, startEditing } from "./document/editorController";
import { loadRoutedPage } from "./document/workingSet";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { blockRef, setRaw } from "./document";
import { toggleTaskAtSource } from "./render/SourceTaskCheckbox";
import { undo, redo } from "./document/history";
import { ResultsTicket } from "./document/queryResultsEpoch";
import { resolveResultRow } from "./document";
import type { PageDto } from "./types";

installBlockEditorLifecycle();
afterEach(() => { endEdit("blur"); vi.useRealTimers(); vi.restoreAllMocks(); });
const tick = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const roots = () => loadedPage("Note")!.roots;
const texts = () => roots().map(id => doc.byId[id].raw);
const outline = () => mount(() => <For each={roots()}>{id => <Block id={id} />}</For>);

async function fixture(org = false, delay = 0) {
  vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"] });
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  const format = org ? "org" : "md";
  const path = "pages/Note." + format;
  let disk: PageDto = { ...page("Note", [blk("p0", "TODO alpha"), blk("p1", "TODO beta"), blk("p2", "TODO gamma")]), format, rev: "old", stamp: "old" };
  loadRoutedPage({ ...disk, id: path });
  const host = await bindTestHost();
  const writes: PageDto[] = [];
  installDiskHost({ ...host, deliver(mail) {
    if (!mail.answer?.took || !mail.page) return host.deliver(mail);
    const parsed = disk;
    setTimeout(() => host.deliver({ ...mail, page: { ...mail.page!, text: { kind: "page", dto: parsed } } }), delay);
  } }, { read: () => disk, write(_key, dto) {
    writes.push(dto);
    // Mail fixture. The Rust live cells verify the actual split and the keys.
    const [a, b, c] = dto.blocks;
    const [first, child] = b.raw.split(org ? "\n* " : "\n- ");
    const parent = blk("p1", first);
    const nested = blk(org ? "p2" : "child", child);
    if (!org) parent.children = [nested];
    const blocks = child === undefined ? dto.blocks : org
      ? [a, parent, nested, blk("p3", c.raw)] : [a, parent, c];
    disk = { ...dto, blocks, rev: "v" + writes.length, stamp: "v" + writes.length };
    return disk.rev!;
  } });
  startEditing("p1", 9);
  const mounted = outline();
  await tick(1);
  const before = blk("p2", "TODO gamma");
  ResultsTicket.capture().adopt(before);
  const resolve = (dto = before, stamp = "old") => resolveResultRow({ page: "Note", path, kind: "page", id: dto.id, dto, stamp });
  expect(resolve()?.raw).toBe("TODO gamma");
  const editor = () => editorIn(mounted.root);
  editor().input("TODO beta" + (org ? "\n* nested" : "\n- nested"));
  return { ...mounted, editor, writes, resolve, disk: () => disk };
}

it.each([400, 1000])("keeps the open editor through the %i ms send and accepts the next key", async ms => {
  const { editor, writes, dispose, resolve } = await fixture();
  try {
    let value = "TODO beta\n- nested";
    if (ms === 1000) for (const key of "abcd") {
      await tick(200); editor().type(key); value += key;
    }
    await tick(ms === 400 ? 399 : 199);
    expect(writes).toHaveLength(0);
    await tick(12);
    expect(writes).toHaveLength(1);
    expect(editor().value()).toBe(value);
    expect(editor().selection()).toEqual([value.length, value.length]);
    expect(resolve()?.raw).toBe("TODO gamma"); // the page still shows it: a click acts there
    editor().type("x");
    await tick(412);
    expect(writes[1].blocks[1].raw).toBe(value + "x");
    endEdit("blur"); await tick(2);
    expect(doc.byId.child.raw).toBe(value.split("- ")[1] + "x");
    expect(resolve()).toBeNull();
  } finally { dispose(); }
});

it("keeps typing in gamma across an Org sibling split, and preserves both inverses", async () => {
  const { editor, writes, dispose, resolve, disk } = await fixture(true);
  try {
    startEditing("p2", 10); await tick(412);
    expect(editingId()).toBe("p2");
    expect(editor().value()).toBe("TODO gamma");
    editor().type("!");
    await tick(412);
    expect(writes[1].blocks[2].raw).toBe("TODO gamma!");
    endEdit("blur"); await tick(5);
    expect(texts()).toEqual(["TODO alpha", "TODO beta", "nested", "TODO gamma!"]);
    expect(resolve()).toBeNull();
    await tick(701);
    expect(ResultsTicket.capture().adopt(disk())).toBeDefined();
    expect(resolve(disk().blocks[3], disk().stamp)?.raw).toBe("TODO gamma!");
    expect(undo()).toBe(true);
    expect(texts()).toEqual(["TODO alpha", "TODO beta\n* nested", "TODO gamma"]);
    expect(undo()).toBe(true);
    expect(texts()).toEqual(["TODO alpha", "TODO beta", "TODO gamma"]);
    redo(); redo();
    expect(texts()).toEqual(["TODO alpha", "TODO beta", "nested", "TODO gamma!"]);
  } finally { dispose(); }
});

it("retains a typing undo after blur and a shared replacement in two panes", async () => {
  const { root, dispose } = await fixture();
  endEdit("blur");
  const other = outline();
  try {
    await tick(412);
    for (const pane of [root, other.root]) expect(pane.textContent).toContain("nested");
    expect(undo()).toBe(true);
    expect(doc.byId.p1.raw).toBe("TODO beta");
    expect(doc.byId.p1.children).toHaveLength(0);
    redo();
    expect(doc.byId.child.raw).toBe("nested");
  } finally { other.dispose(); dispose(); }
});

it("keeps input newer than a reshape in flight", async () => {
  const { editor, writes, dispose } = await fixture(false, 20);
  try {
    await tick(408); editor().type("!");
    await tick(421);
    expect(writes[1].blocks[1].raw).toBe("TODO beta\n- nested!");
    expect(editor().value()).toBe("TODO beta\n- nested!");
  } finally { dispose(); }
});

it("ending IME releases only the draft pin", async () => {
  const { editor, writes, dispose } = await fixture(false, 20);
  try {
    await tick(406); editor().compositionStart();
    editor().input("TODO beta\n- nested字", undefined, { isComposing: true });
    await tick(24); expect(editor().value()).toContain("字");
    editor().compositionEnd("字");
    await tick(430);
    expect(writes[1].blocks[1].raw).toBe("TODO beta\n- nested字");
    expect(editor().value()).toContain("字");
    endEdit("blur"); await tick(2);
    expect(doc.byId.child.raw).toBe("nested字");
  } finally { dispose(); }
});

it("an old result names its own block while the page is held, never the shifted sibling after release", async () => {
  const { dispose, disk, resolve } = await fixture(true);
  try {
    await tick(1150);
    const old = blk("p2", "TODO gamma");
    const result = (dto: typeof old, stamp = "old") => ({ id: dto.id, page: "Note", kind: "page" as const, path: "pages/Note.org", dto, stamp });
    expect(ResultsTicket.capture().adopt(old)).toBeUndefined();
    expect(resolve()?.raw).toBe("TODO gamma");
    endEdit("blur"); await tick(710);
    expect(await toggleTaskAtSource(blockRef("p2"), false, result(old))).toBe("stale");
    const fresh = disk().blocks[3];
    expect(ResultsTicket.capture().adopt(fresh)).toBeDefined();
    expect(await toggleTaskAtSource(blockRef(fresh.id), false, result(fresh, disk().stamp))).toBe("toggled");
    expect(doc.byId.p2.raw).toBe("nested");
    expect(doc.byId.p3.raw).toContain("DONE gamma");
  } finally { dispose(); }
});

it("undo during a hold supersedes the pending split", async () => {
  const { writes, dispose } = await fixture();
  try {
    await tick(410);
    expect(undo()).toBe(true);
    endEdit("blur");
    await tick(410);
    expect(doc.byId.p1.raw).toBe("TODO beta");
    expect(writes[1].blocks[1].raw).toBe("TODO beta");
    expect(doc.byId.child).toBeUndefined();
  } finally { dispose(); }
});

it("an outstanding redo crosses the rekey in the opposite direction", async () => {
  const { dispose } = await fixture(true);
  try {
    setRaw("p2", "TODO gamma again");
    expect(undo()).toBe(true);
    endEdit("blur"); await tick(420);
    expect(texts()).toEqual(["TODO alpha", "TODO beta", "nested", "TODO gamma"]);
    redo();
    expect(texts()).toEqual(["TODO alpha", "TODO beta\n* nested", "TODO gamma again"]);
    expect(undo()).toBe(true);
    expect(texts()).toEqual(["TODO alpha", "TODO beta", "nested", "TODO gamma"]);
  } finally { dispose(); }
});
