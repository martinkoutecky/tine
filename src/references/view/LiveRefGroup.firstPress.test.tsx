import { maybeEditorIn } from "../../tests/editorDriver";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../../interface/backend";
import { ensurePageLoaded, node, resetStore, ResultsTicket } from "../../document";
import { editingId, endEdit, startEditing } from "../../document/editorController";
import { initParser } from "../../text/parse";
import type { BlockDto, PageRead } from "../../types";
import { LiveRefGroup } from "./LiveRefGroup";

// A result row is on screen before the page it comes from is loaded. The press in that gap opens the editor
// when the page arrives, in the row that was pressed.
beforeAll(initParser);
afterEach(() => { endEdit("blur"); resetStore(); vi.restoreAllMocks(); document.body.replaceChildren(); });

const child: BlockDto = { id: "child", raw: "Child of the row", collapsed: false, children: [] };
const body: BlockDto = { id: "body", raw: "Ordinary [[Target]] tail", collapsed: false, children: [child] };
const source = (blocks = [body], more: Partial<PageRead> = {}): PageRead => ({ id: "pages/Source.md", name: "Source", title: "Source",
  kind: "page", format: "md", pre_block: null, blocks, rev: "s0", stamp: "s0", ...more }) as PageRead;
const press = (el: Element, init: MouseEventInit = {}) => {
  const event = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, ...init });
  el.dispatchEvent(event);
  return event;
};
const settle = () => new Promise(resolve => setTimeout(resolve, 20));

function mount(surface: "query" | "ref" | "embed" | "preview", rows = [body]) {
  let answer!: (page: PageRead | null) => void, fail!: (error: Error) => void;
  const read = vi.spyOn(backend(), "getPage").mockImplementation(() => new Promise((resolve, reject) => { answer = resolve; fail = reject; }));
  if (surface === "query") ResultsTicket.capture().adopt(rows);
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <LiveRefGroup page="Source" kind="page" format="md" blocks={rows} stamp="s0" surface={surface} eager />, root);
  const row = (id: string) => root.querySelector<HTMLElement>(`.ls-block[data-block-id="${id}"]`)!;
  return { root, dispose, read, row, content: (id: string) => row(id).querySelector<HTMLElement>(".block-content")!,
    async answer(page: PageRead | null = source()) { await vi.waitFor(() => expect(read).toHaveBeenCalled()); answer(page); await settle(); },
    async fail() { await vi.waitFor(() => expect(read).toHaveBeenCalled()); fail(new Error("unreadable")); await settle(); } };
}

it.each(["query", "ref", "embed", "preview"] as const)("%s: one press before the source page has loaded opens the editor when it arrives", async surface => {
  const group = mount(surface);
  try {
    expect(group.row("body").classList).toContain("ref-block");
    press(group.content("body"));
    expect(maybeEditorIn(group.root)).toBeNull();
    await group.answer();
    expect(group.row("body").classList).not.toContain("ref-block");
    const editor = maybeEditorIn(group.root, "body");
    expect(editor?.value()).toBe(body.raw);
    expect(document.activeElement).toBe(editor!.element);
    editor!.type("X");
    expect(node("body").raw).toContain("X");
    expect(group.read).toHaveBeenCalledTimes(1);
  } finally { group.dispose(); }
});

it("the caret goes where the press was", async () => {
  const group = mount("query");
  const pointer = document as unknown as { caretRangeFromPoint?: () => Range };
  try {
    const text = group.content("body").querySelector("[data-so]")!.firstChild!;
    pointer.caretRangeFromPoint = () => { const range = document.createRange(); range.setStart(text, 3); return range; };
    press(group.content("body"));
    await group.answer();
    expect(maybeEditorIn(group.root, "body")?.selection()).toEqual([3, 3]);
  } finally { delete pointer.caretRangeFromPoint; group.dispose(); }
});

it("a press on a nested row opens that row, and only in the row that was pressed", async () => {
  // The child matches too, so it stands twice: under its parent and as its own row.
  const group = mount("ref", [body, child]);
  try {
    press(group.row("body").querySelector('[data-block-id="child"] .block-content')!);
    await group.answer();
    expect(group.root.querySelectorAll('[data-block-id="child"]')).toHaveLength(2);
    expect(maybeEditorIn(group.row("body"), "child")?.value()).toBe(child.raw);
    expect(group.root.querySelectorAll(".authored-editor")).toHaveLength(1);
  } finally { group.dispose(); }
});

it.each<[string, (group: ReturnType<typeof mount>) => void]>([
  ["a later press elsewhere", () => { press(document.body); }],
  ["a later key", () => { document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true })); }],
])("%s drops the held press", async (_name, act) => {
  const group = mount("query");
  try {
    press(group.content("body"));
    act(group);
    await group.answer();
    expect(group.row("body").classList).not.toContain("ref-block");
    expect(editingId()).toBeNull();
  } finally { group.dispose(); }
});

it("an editor opened meanwhile keeps its place", async () => {
  ensurePageLoaded(source([{ id: "other", raw: "Other", collapsed: false, children: [] }], { id: "pages/Other.md", name: "Other", title: "Other" }));
  const group = mount("query");
  try {
    press(group.content("body"));
    startEditing("other", 0);
    await group.answer();
    expect(editingId()).toBe("other");
  } finally { group.dispose(); }
});

it("a press never opens another block that took the row's place", async () => {
  const group = mount("ref");
  try {
    press(group.content("body"));
    await group.answer(source([{ ...body, raw: "A stranger" }], { stamp: "s1", rev: "s1" }));
    expect(editingId()).toBeNull();
  } finally { group.dispose(); }
});

it("links, modified presses and rows that wait for no page keep the browser's press", async () => {
  const group = mount("query");
  try {
    for (const event of [press(group.row("body").querySelector(".page-ref")!), press(group.content("body"), { shiftKey: true }),
      press(group.content("body"), { ctrlKey: true }), press(group.content("body"), { button: 2 })]) expect(event.defaultPrevented).toBe(false);
    await group.fail();
    expect(group.row("body").classList).toContain("ref-block");
    expect(press(group.content("body")).defaultPrevented).toBe(false);
    expect(editingId()).toBeNull();
  } finally { group.dispose(); }
});
