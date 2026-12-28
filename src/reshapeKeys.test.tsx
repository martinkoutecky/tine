import { afterEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { installBlockEditorLifecycle, mount } from "./tests/blockEditorTestkit";
import { editorIn } from "./tests/editorDriver";
import { Block } from "./render/BlockView";
import { doc, loadedPage } from "./document/model";
import { endEdit, startEditing } from "./document/editorController";
import { loadRoutedPage, untakenTexts } from "./document/workingSet";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { loadBrowserCore } from "./interface/browserCore";
import { backend } from "./interface/backend";
import { blockPickItems, acceptBlockRefPick } from "./editor/blockRefPick";
import { deleteSelection, selectionMarkdown, topSelected } from "./actions/selection";
import { beginDrag } from "./actions/blockGestures";
import { copyBlockOutline } from "./actions/clipboard";
import { resolveRouteBlock } from "./navigation/router";
import { answerRead, beginPageHeaderEdit, readPageProperty, resetStore, undo, buildClipboardPayload, deleteBlock, pasteClipboardPayload, peekClipboardPayload, resolveBlockRef } from "./document";
import { closePageProps, openBlockProps, openPageProps } from "./ui";
import { setToasts, toasts } from "./toasts";
import { PageProps } from "./render/PageProps";
import type { PageRead, WireGroup } from "./types";

installBlockEditorLifecycle();
afterEach(() => { endEdit("blur"); vi.useRealTimers(); vi.restoreAllMocks(); });
const tick = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const roots = () => loadedPage("Note")!.roots;
const texts = () => roots().map(id => doc.byId[id].raw);

/** What the host's read of the page passes through. */
let reading = (page: PageRead): PageRead => page;
afterEach(() => { reading = page => page; });

/** Type a line that the save turns into a block of its own; `typed` runs before that save. */
async function split(org: boolean, delay = 0, typed?: (root: HTMLElement) => Promise<unknown>, last = "gamma", line = org ? "beta\n* nested" : "beta\n- nested", at = 1) {
  const { BrowserGraph } = await loadBrowserCore();
  const path = org ? "pages/Note.org" : "pages/Note.md";
  const bytes = org ? "* alpha\n* beta\n* gamma\n" : `- alpha\n- beta\n- ${last}\n`;
  const graph = new BrowserGraph([path], [new TextEncoder().encode(bytes)], '{"editable":true}');
  const read = (): PageRead => reading({ ...JSON.parse(graph.get_page_by_path_json(path)).page, rev: String(graph.version(path)) });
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
  const gamma = roots()[2];
  startEditing(roots()[at], 4);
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
    const items = blockPickItems(await answerRead(async () => JSON.parse(graph.search_json("gamma", 5)) as WireGroup[]), roots()[1]);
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
const field = (key = "key") => [...document.querySelectorAll(".pp-field")].find(el => el.querySelector(".pp-label")?.textContent?.toLowerCase() === key)
  ?.querySelector<HTMLInputElement>(".pp-input");
const enter = (el: HTMLInputElement, value: string, how: InputEventInit = {}) => { el.value = value; el.dispatchEvent(new InputEvent("input", { bubbles: true, ...how })); };
const outline = (ids: readonly string[] = roots()): string[] => ids.flatMap(id => [doc.byId[id].raw, ...outline(doc.byId[id].children)]);
const around = (org: boolean, ...blocks: string[]) => org ? ["alpha", ...blocks, "gamma"] : ["gamma", ...blocks, "alpha"];
const refusals = () => toasts().filter(toast => toast.kind === "error").map(toast => toast.message);
const kept = () => untakenTexts().map(({ text }) => text.toLowerCase()); // a row is labelled as the first line of its name spells it
const addKey = () => document.querySelector<HTMLInputElement>(".pp-add-key")!;
const press = (el: HTMLInputElement, key: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
const done = async () => { document.querySelector<HTMLElement>(".pp-done")!.click(); await tick(450); };

type Panel = { confirm: { mock: { calls: unknown[][] } }; files: string[]; remount: () => void };
/** Opens the properties panel on the block of `line`, or on the page whose first block it is; `before` runs in it, then the
 *  save splits the block, then `after` runs. */
async function panelSplit(org: boolean, line: string, before: () => void, after: (panel: Panel) => Promise<void>, ofPage = false) {
  setToasts([]);
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
  let panel!: ReturnType<typeof mount>;
  const { files, close } = await split(org, 0, async () => {
    endEdit("blur");
    panel = mount(() => <PageProps />);
    if (ofPage) openPageProps("Note", 20, 20); else openBlockProps(roots()[1], 20, 20);
    before();
  }, "gamma", line, ofPage ? 0 : 1);
  const remount = () => { panel.dispose(); panel = mount(() => <PageProps />); };
  try { await tick(450); await after({ confirm, files, remount }); } finally { closePageProps(); panel.dispose(); close(); setToasts([]); }
}

/** The panel is locked: a letter, Remove and Add change neither what it holds nor the outline, and the fields can be read and copied. */
async function expectLocked(holds: string[]) {
  const before = outline(), shown = () => [...document.querySelectorAll<HTMLInputElement>(".pp-input")].map(el => el.value), was = shown();
  expect(document.querySelector<HTMLFieldSetElement>(".pp-fields")!.disabled).toBe(false);
  expect(document.querySelector(".page-props-panel > .pp-hint"), "the read-only page's hint would be false").toBeNull();
  for (const input of document.querySelectorAll<HTMLInputElement>(".pp-input")) {
    expect([input.readOnly, input.disabled]).toEqual([true, false]);
    enter(input, "other");
    press(input, "x");
  }
  for (const button of document.querySelectorAll<HTMLButtonElement>(".pp-remove, .pp-add-commit, .pp-bool input")) expect(button.disabled).toBe(true);
  press(addKey(), "Enter");
  await tick(450);
  expect(shown()).toEqual(was);
  expect(kept()).toEqual(holds.length ? [holds.join("\n")] : []);
  expect(outline()).toEqual(before);
}

// [the panel at the split, Org, the block's text, what was typed before the split, the letters after it, locked, the blocks after]
type Typed = Record<string, string>;
it.each<[string, boolean, string, Typed, string[], boolean, string[]]>([
  ["nothing typed, the line stays", false, "beta\nkey:: v\n- nested", {}, ["typed"], false, ["beta\nkey:: typed", "nested"]],
  ["nothing typed, the line stays", true, `beta\n${drawer("v")}\n* nested`, {}, ["typed"], false, [`beta\n${drawer("typed")}`, "nested"]],
  ["nothing typed, the line goes", false, "beta\n- nested\nkey:: v", {}, ["typed"], true, ["beta", "nested\nkey:: v"]],
  ["nothing typed, the line goes", true, `beta\n* nested\n${drawer("v")}`, {}, ["typed"], true, ["beta", `nested\n${drawer("v")}`]],
  ["nothing typed, the line goes, an earlier one stays", false, "beta\nkey:: old\n- nested\nkey:: v", {}, ["typed"], true, ["beta\nkey:: old", "nested\nkey:: v"]],
  ["nothing typed, the line goes, an earlier one stays", true, `beta\n${drawer("old")}\n* nested\n${drawer("v")}`, {}, ["typed"], true, [`beta\n${drawer("old")}`, `nested\n${drawer("v")}`]],
  ["the line stays", false, "beta\nkey:: v\n- nested", { key: "typ" }, ["type", "typed"], false, ["beta\nkey:: typed", "nested"]],
  ["the line stays", true, `beta\n${drawer("v")}\n* nested`, { key: "typ" }, ["type", "typed"], false, [`beta\n${drawer("typed")}`, "nested"]],
  ["the line goes", false, "beta\n- nested\nkey:: v", { key: "typ" }, ["type", "typed"], true, ["beta", "nested\nkey:: v"]],
  ["the line goes", true, `beta\n* nested\n${drawer("v")}`, { key: "typ" }, ["type", "typed"], true, ["beta", `nested\n${drawer("v")}`]],
  ["the line goes, an earlier one stays", false, "beta\nkey:: old\n- nested\nkey:: v", { key: "typ" }, ["typed"], true, ["beta\nkey:: old", "nested\nkey:: v"]],
  ["the line goes, an earlier one stays", true, `beta\n${drawer("old")}\n* nested\n${drawer("v")}`, { key: "typ" }, ["typed"], true, [`beta\n${drawer("old")}`, `nested\n${drawer("v")}`]],
  ["the line goes, an earlier equal one stays", false, "beta\nkey:: v\n- nested\nkey:: v", { key: "typ" }, ["typed"], true, ["beta\nkey:: v", "nested\nkey:: v"]],
  ["the line goes, cleared, an earlier one stays", false, "beta\nkey:: old\n- nested\nkey:: v", { key: "" }, [""], true, ["beta\nkey:: old", "nested\nkey:: v"]],
  ["the line goes, one in other capitals stays", false, "beta\nKEY:: old\n- nested\nkey:: v", { key: "typ" }, ["typed"], true, ["beta\nKEY:: old", "nested\nkey:: v"]],
  ["the line goes, one in other capitals stays", true, `beta\n${drawer("old", "KEY")}\n* nested\n${drawer("v")}`, { key: "typ" }, ["typed"], true, [`beta\n${drawer("old", "KEY")}`, `nested\n${drawer("v")}`]],
  ["letters pass through the earlier value", false, "beta\nkey:: type\n- nested\nkey:: v", { key: "typ" }, ["type", "typed"], true, ["beta\nkey:: type", "nested\nkey:: v"]],
  ["letters pass through the earlier value", true, `beta\n${drawer("type")}\n* nested\n${drawer("v")}`, { key: "typ" }, ["type", "typed"], true, [`beta\n${drawer("type")}`, `nested\n${drawer("v")}`]],
  ["letters pass through the earlier value in other capitals", false, "beta\nKEY:: type\n- nested\nkey:: v", { key: "typ" }, ["type", "typed"], true, ["beta\nKEY:: type", "nested\nkey:: v"]],
  ["cleared and typed again", false, "beta\nkey::\n- nested\nkey:: v", { key: "typ" }, ["", "t", "typed"], true, ["beta\nkey::", "nested\nkey:: v"]],
  ["cleared and typed again", true, `beta\n${drawer("type")}\n* nested\n${drawer("v")}`, { key: "typ" }, ["type", "", "typed"], true, [`beta\n${drawer("type")}`, `nested\n${drawer("v")}`]],
  ["two values, the line of one stays", false, "beta\nother:: w\n- nested\nkey:: v", { key: "typ", other: "new" }, ["type", "typed"], true, ["beta\nother:: w", "nested\nkey:: v"]],
  ["two values, the line of one stays", true, `beta\n${drawer("w", "other")}\n* nested\n${drawer("v")}`, { key: "typ", other: "new" }, ["type", "typed"], true, [`beta\n${drawer("w", "other")}`, `nested\n${drawer("v")}`]],
])("a save splits the block of an open properties panel: %s (Org %s)", (_, org, line, typed, letters, locked, after) => panelSplit(org, line, () => {
  expect(field()!.value).toBe("v");
  for (const [key, value] of Object.entries(typed)) enter(field(key)!, value);
}, async ({ confirm }) => {
  const some = Object.keys(typed).length > 0;
  expect(refusals(), "said at the lock when a value was typed").toHaveLength(locked && some ? 1 : 0);
  for (const letter of letters) enter(field()!, letter);
  expect(refusals(), "said once").toHaveLength(locked ? 1 : 0);
  if (locked) {
    expect(refusals()[0].toLowerCase()).toContain("key");
    for (const [key, value] of Object.entries({ key: "v", ...typed })) expect(field(key)!.value).toBe(value);
    await expectLocked(Object.entries(typed).map(([key, value]) => `${key}:: ${value}`));
  }
  await done();
  expect(outline()).toEqual(around(org, ...after));
  expect(confirm.mock.calls).toHaveLength(locked && some ? 1 : 0);
  expect(field()?.value).toBe(locked && some ? typed.key : undefined);
  expect(refusals()).toHaveLength(locked ? 1 : 0);
}));

it.each([false, true])("an input method composes across the split of a panel's block: the letters after it are not taken (Org %s)", org => {
  const [first, rest] = org ? [`beta\n${drawer("type")}`, drawer("v")] : ["beta\nkey:: type", "key:: v"];
  const composing: InputEventInit = { isComposing: true, inputType: "insertCompositionText" };
  return panelSplit(org, `${first}\n${org ? "*" : "-"} nested\n${rest}`, () => {
    field()!.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
    enter(field()!, "typ", composing);
  }, async () => {
    enter(field()!, "type", composing);
    enter(field()!, "typed", composing);
    field()!.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "typed" }));
    field()!.dispatchEvent(new Event("blur"));
    await done();
    expect(field()!.value).toBe("typ");
    expect(outline()).toEqual(around(org, first, `nested\n${rest}`));
  });
});

it.each([[false, false], [false, true], [true, false], [true, true]])("only the Add row is filled at the split (Org %s, a line goes %s)", (org, goes) => {
  const line = org ? `beta\n* nested${goes ? `\n${drawer("v")}` : ""}` : `beta\n- nested${goes ? "\nkey:: v" : ""}`;
  return panelSplit(org, line, () => {
    enter(addKey(), "reviewer");
    enter(document.querySelector<HTMLInputElement>(".pp-add-value")!, "eva");
    expect(kept(), "Add was not pressed").toEqual([]);
  }, async ({ confirm }) => {
    const nested = line.split(/\n[-*] /)[1];
    if (goes) {
      await expectLocked(["reviewer:: eva"]);
      await done();
      expect(confirm.mock.calls).toHaveLength(1);
      return expect(outline()).toEqual(around(org, "beta", nested));
    }
    press(addKey(), "Enter");
    await tick(450);
    expect(outline()).toEqual(around(org, org ? `beta\n${drawer("eva", "reviewer")}` : "beta\nreviewer:: eva", nested));
  });
});

it.each([
  ["", "- alias:: old\n  - nested\n- beta\n- alpha\n"],
  ["\nalias:: v", "- alias:: old\n  - nested\n  alias:: v\n- beta\n- alpha\n"],
])("a page's panel: its first block splits and becomes the page's header; the value typed in the empty field does not replace it (%j)", (rest, file) => {
  const alias = () => document.querySelector<HTMLInputElement>('.pp-input[placeholder="comma, separated"]')!;
  return panelSplit(false, `alias:: old\n- nested${rest}`, () => {
    expect(alias().value).toBe("");
    enter(alias(), "typed");
  }, async ({ confirm, files }) => {
    expect(refusals()).toHaveLength(1);
    await expectLocked(["alias:: typed"]);
    await done();
    expect(confirm.mock.calls).toHaveLength(1);
    expect(alias().value).toBe("typed");
    expect(files.at(-1)).toBe(file);
  }, true);
});

it("a locked panel stays locked in the next window that draws it, and an undo of the split does not open it", () =>
  panelSplit(false, "beta\nkey:: old\n- nested\nkey:: v", () => enter(field()!, "typ"), async ({ remount }) => {
    remount();
    await expectLocked(["key:: typ"]);
    undo();
    await tick(450);
    await expectLocked(["key:: typ"]);
    expect(refusals()).toHaveLength(1);
  }));

it.each([false, true])("a split that leaves the block without its key refuses the value and closes the panel (Org %s)", org => {
  const mine = org ? `beta\n${drawer("v")}` : "beta\nkey:: v";
  let block = "";
  return panelSplit(org, `${mine}\n${org ? "*" : "-"} nested`, () => {
    block = roots()[1];
    enter(field()!, "typed");
    // `keep_written_ids` gives none when the lines do not add up; the reader then makes a new one.
    reading = page => ({ ...page, blocks: page.blocks.map(b => b.id === block ? { ...b, id: "22222222-2222-4222-8222-222222222222" } : b) });
  }, async () => {
    expect(doc.byId[block], "the key went").toBeUndefined();
    await done();
    expect(refusals()).toHaveLength(1);
    expect(document.querySelector(".page-props-panel")).toBeNull();
    expect(outline()).toEqual(around(org, mine, "nested"));
  });
});

it.each([["the header text", "owner:: ann", "task"], ["the first bullet", null, "owner:: ann"]])("an undo of what a page's panel wrote in %s shows in the panel and does not lock it", (_, pre_block, raw) => {
  setToasts([]);
  loadRoutedPage({ id: "pages/P.md", rev: "r1", name: "P", title: "P", kind: "page", format: "md", pre_block,
    blocks: [{ id: "a", raw, collapsed: false, children: [] }] } as unknown as PageRead);
  const panel = mount(() => <PageProps />);
  try {
    openPageProps("P", 20, 20);
    enter(field("owner")!, "bob");
    field("owner")!.dispatchEvent(new Event("blur"));
    expect(readPageProperty("P", "owner")).toBe("bob");
    undo();
    expect([field("owner")!.value, field("owner")!.readOnly]).toEqual(["ann", false]);
    enter(field("owner")!, "eva");
    field("owner")!.dispatchEvent(new Event("blur"));
    expect(readPageProperty("P", "owner")).toBe("eva");
    expect(refusals()).toEqual([]);
  } finally { closePageProps(); panel.dispose(); resetStore(); }
});

it.each([["a listed key", "owner:: ann", "Remove"], ["a preset field", "alias:: ann", "clear"], ["a switched-on box", "public:: true", "box"]])(
  "a page's panel that removes the header's last property stays open for the next one: %s", (_, pre_block, how) => {
    setToasts([]);
    loadRoutedPage({ id: "pages/P.md", rev: "r1", name: "P", title: "P", kind: "page", format: "md", pre_block,
      blocks: [{ id: "a", raw: "Body", collapsed: false, children: [] }] } as unknown as PageRead);
    const header = beginPageHeaderEdit("P")!;
    expect(loadedPage("P")!.roots).toEqual([header, "a"]);
    const panel = mount(() => <PageProps />);
    try {
      openPageProps("P", 20, 20);
      if (how === "Remove") document.querySelector<HTMLButtonElement>(".pp-remove")!.click();
      else if (how === "box") [...document.querySelectorAll<HTMLInputElement>(".pp-bool input")].find(box => box.checked)!.click();
      else { enter(field("aliases")!, ""); field("aliases")!.dispatchEvent(new Event("blur")); }
      expect(loadedPage("P")!.roots, "the header went with its last property").toEqual(["a"]);
      expect(readPageProperty("P", pre_block.split("::")[0])).toBeNull();
      expect(document.querySelectorAll(".page-props-panel [readonly], .page-props-panel .pp-bool input:disabled")).toHaveLength(0);
      enter(field("tags")!, "next");
      field("tags")!.dispatchEvent(new Event("blur"));
      expect([readPageProperty("P", "tags"), doc.byId.a.raw, refusals()]).toEqual(["next", "Body", []]);
    } finally { closePageProps(); panel.dispose(); resetStore(); }
  });
