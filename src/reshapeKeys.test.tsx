import { afterEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { installBlockEditorLifecycle, mount } from "./tests/blockEditorTestkit";
import { editorIn } from "./tests/editorDriver";
import { Block } from "./render/BlockView";
import { doc, loadedPage } from "./document/model";
import { endEdit, startEditing } from "./document/editorController";
import { loadRoutedPage } from "./document/workingSet";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { loadBrowserCore } from "./interface/browserCore";
import { backend } from "./interface/backend";
import { blockPickItems, acceptBlockRefPick } from "./editor/blockRefPick";
import { deleteSelection, selectionMarkdown, topSelected } from "./actions/selection";
import { beginDrag } from "./actions/blockGestures";
import { copyBlockOutline } from "./actions/clipboard";
import { resolveRouteBlock } from "./navigation/router";
import { buildClipboardPayload, deleteBlock, pasteClipboardPayload, peekClipboardPayload, resolveBlockRef } from "./document";
import { closePageProps, openBlockProps } from "./ui";
import { PageProps } from "./render/PageProps";
import type { PageRead } from "./types";

installBlockEditorLifecycle();
afterEach(() => { endEdit("blur"); vi.useRealTimers(); vi.restoreAllMocks(); });
const tick = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const roots = () => loadedPage("Note")!.roots;
const texts = () => roots().map(id => doc.byId[id].raw);

/** Type a line that the save turns into a block of its own; `typed` runs before that save. */
async function split(org: boolean, delay = 0, typed?: (root: HTMLElement) => Promise<unknown>, last = "gamma", line = org ? "beta\n* nested" : "beta\n- nested") {
  const { BrowserGraph } = await loadBrowserCore();
  const path = org ? "pages/Note.org" : "pages/Note.md";
  const bytes = org ? "* alpha\n* beta\n* gamma\n" : `- alpha\n- beta\n- ${last}\n`;
  const graph = new BrowserGraph([path], [new TextEncoder().encode(bytes)], '{"editable":true}');
  const read = (): PageRead => ({ ...JSON.parse(graph.get_page_by_path_json(path)).page, rev: String(graph.version(path)) });
  const first = read();
  if (!org) {
    first.blocks.reverse();
    graph.submit_page_json(path, JSON.stringify(first), graph.version(path));
  }
  vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"] });
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  vi.spyOn(backend(), "getPage").mockImplementation(async () => read());
  loadRoutedPage(read());
  const host = await bindTestHost();
  const files: string[] = [];
  let exact = false;
  installDiskHost({ ...host, deliver(mail) {
    if (!mail.answer?.took || !mail.page || exact) return host.deliver(mail);
    const dto = read();
    setTimeout(() => host.deliver({ ...mail, page: { ...mail.page!, text: { kind: "page", dto } } }), delay);
  } }, { read, write(key, dto) {
    const { written } = JSON.parse(graph.submit_page_json(key, JSON.stringify(dto), graph.version(key)));
    files.push(written.text);
    exact = written.exact;
    return read().rev!;
  } });
  const [, beta, gamma] = roots();
  startEditing(beta, 4);
  const { root, dispose } = mount(() => <For each={roots()}>{id => <Block id={id} />}</For>);
  await tick(1);
  editorIn(root).input(line);
  if (org) startEditing(gamma, 5);
  await typed?.(root);
  await tick(413);
  return { root, graph, files, read, close() { dispose(); graph.free(); } };
}

it.each([0, 100])("Escape selects gamma, and Delete deletes it and never the new Org sibling (delay %i)", async delay => {
  const { root, files, close } = await split(true, delay);
  try {
    expect(editorIn(root).value()).toBe("gamma");
    editorIn(root).keydown({ key: "Escape", bubbles: true, cancelable: true });
    if (delay) expect(selectionMarkdown()).toContain("gamma");
    await tick(delay + 2);
    expect(texts()).toEqual(["alpha", "beta", "nested", "gamma"]);
    expect.soft(topSelected().map(id => doc.byId[id].raw)).toEqual(["gamma"]);
    deleteSelection();
    await tick(420);
    expect(texts()).toEqual(["alpha", "beta", "nested"]);
    expect(files).toEqual(["* alpha\n* beta\n* nested\n* gamma\n", "* alpha\n* beta\n* nested\n"]);
  } finally { close(); }
});

it("a published block reference or embed pick stamps its own block, before and after the split shows", async () => {
  const { graph, files, read, close } = await split(false);
  try {
    expect(texts()).toEqual(["gamma", "beta\n- nested", "alpha"]);
    const items = blockPickItems(JSON.parse(graph.search_json("gamma", 5)), roots()[1]);
    const pick = items.find(item => item.label === "gamma")!.blockRef!;
    const insert = vi.fn();
    const choose = () => acceptBlockRefPick(pick, { intended: () => true, current: () => true,
      triggerOpen: () => true, sourcePage: () => "Note", insert });
    expect(files).toEqual(["- gamma\n- beta\n  - nested\n- alpha\n"]);
    expect(roots()[0]).toBe(pick.uuid);
    choose();
    await tick(450);
    expect(insert).toHaveBeenCalledOnce();
    endEdit("blur");
    await tick(4);
    expect(roots()[0]).toBe(read().blocks[0].id);
    expect(roots()[0]).toBe(pick.uuid);
    choose();
    await tick(450);
    expect(insert.mock.calls[1]).toEqual(insert.mock.calls[0]);
    expect(read().blocks[0].raw).toContain(insert.mock.calls[0][0].slice(2, -2));
    expect(read().blocks[2].raw).toBe("alpha");
  } finally { close(); }
});

it("a drag, a zoom, a sidebar card and a pressed element keep their block when the split shows", async () => {
  const { root, files, close } = await split(false);
  try {
    const [gamma, beta, alpha] = roots(), row = (id: string) => root.querySelector<HTMLElement>(`[data-block-id="${id}"]`)!;
    const pressed = row(alpha).querySelector(".block-main")!, card = { uuid: beta, page: "Note", pageKind: "page" as const };
    expect(doc.byId[beta].raw).toBe("beta\n- nested"); // held: the editor is still open in it
    beginDrag(alpha, new MouseEvent("mousedown", { clientX: 0, clientY: 0 }));
    document.elementFromPoint = () => row(gamma);
    document.dispatchEvent(new MouseEvent("mousemove", { clientX: 0, clientY: 9 }));
    await tick(4);
    expect(texts()).toEqual(["gamma", "beta", "alpha"]);
    expect(pressed.isConnected).toBe(true);
    expect(resolveRouteBlock({ kind: "page", name: "Note", pageKind: "page", block: beta })).toBe(beta);
    expect(resolveBlockRef(card, { navigation: true })).toBe(beta);
    document.dispatchEvent(new MouseEvent("mouseup", { clientX: 0, clientY: 9 }));
    await tick(450);
    expect(files.at(-1)).toBe("- gamma\n- alpha\n- beta\n  - nested\n");
  } finally { delete (document as Partial<Document>).elementFromPoint; close(); }
});

it.each([["beta plain", "- beta plain"], ["beta\n- nested", "- beta\n  - nested"]])("a block cut before %j is saved is still a move when it is pasted", async (text, saved) => {
  const id = "11111111-1111-4111-8111-111111111111";
  const { files, close } = await split(false, 0, async root => {
    editorIn(root).input(text);
    const cut = roots()[0], target = roots()[2];
    expect(doc.byId[cut].raw).toContain(id);
    const payload = buildClipboardPayload([cut])!;
    await copyBlockOutline("cut", "gamma", payload);
    deleteBlock(cut);
    endEdit("blur");
    const pasted = pasteClipboardPayload(target, peekClipboardPayload()!);
    await tick(900);
    await pasted;
  }, `gamma\n  id:: ${id}`);
  try {
    await tick(450);
    expect(files.at(-1)).toBe(`${saved}\n- alpha\n- gamma\n  id:: ${id}\n`);
  } finally { close(); }
});

const drawer = (value: string, key = "key") => `:PROPERTIES:\n:${key}: ${value}\n:END:`;
// [what happens to the line the panel shows, Org, the block's text, what is typed, the blocks after]
it.each([
  ["moves to the split-off block", false, "beta\n- nested\nkey:: v", "typed", ["gamma", "beta", "nested\nkey:: v", "alpha"]],
  ["stays on the first block", false, "beta\nkey:: v\n- nested", "typed", ["gamma", "beta\nkey:: typed", "nested", "alpha"]],
  ["moves, and an earlier one stays", false, "beta\nkey:: old\n- nested\nkey:: v", "typed", ["gamma", "beta\nkey:: old", "nested\nkey:: v", "alpha"]],
  ["moves, and an earlier equal one stays", false, "beta\nkey:: v\n- nested\nkey:: v", "typed", ["gamma", "beta\nkey:: v", "nested\nkey:: v", "alpha"]],
  ["moves, and an earlier one stays; the value is cleared", false, "beta\nkey:: old\n- nested\nkey:: v", "", ["gamma", "beta\nkey:: old", "nested\nkey:: v", "alpha"]],
  ["moves, and an earlier one in other capitals stays", false, "beta\nKEY:: old\n- nested\nkey:: v", "typed", ["gamma", "beta\nKEY:: old", "nested\nkey:: v", "alpha"]],
  ["moves, and an earlier Org drawer stays", true, `beta\n${drawer("old")}\n* nested\n${drawer("v")}`, "typed", ["alpha", `beta\n${drawer("old")}`, `nested\n${drawer("v")}`, "gamma"]],
  ["stays in the first Org drawer", true, `beta\n${drawer("v")}\n* nested`, "typed", ["alpha", `beta\n${drawer("typed")}`, "nested", "gamma"]],
])("a property panel is open while a save splits its block, and the line it shows %s", async (_, org, line, typed, after) => {
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
  const field = () => document.querySelector<HTMLInputElement>(".pp-row-head + .pp-input")!;
  let panel!: ReturnType<typeof mount>;
  const type = (value: string) => { field().value = value; field().dispatchEvent(new InputEvent("input", { bubbles: true })); };
  const { close } = await split(org, 0, async () => {
    endEdit("blur");
    panel = mount(() => <PageProps />);
    openBlockProps(roots()[1], 20, 20);
    expect(field().value).toBe("v");
    type(typed.slice(0, 3));
  }, "gamma", line);
  try {
    await tick(450);
    type(typed);
    document.querySelector<HTMLElement>(".pp-done")!.click();
    await tick(450);
    const all = (ids: readonly string[]): string[] => ids.flatMap(id => [doc.byId[id].raw, ...all(doc.byId[id].children)]);
    expect(all(roots())).toEqual(after);
    const moved = _.startsWith("moves");
    expect(field()?.value).toBe(moved ? typed : undefined);
    expect(confirm).toHaveBeenCalledTimes(moved ? 1 : 0);
    if (moved && typed) { // Remove takes the draft away, not the other line of that name
      document.querySelector<HTMLElement>(".pp-remove")!.click();
      expect(all(roots())).toEqual(after);
    }
  } finally { closePageProps(); panel.dispose(); close(); }
});
