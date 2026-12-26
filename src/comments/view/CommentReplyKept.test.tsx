// A typed reply is kept until it is sent or cancelled, whatever stops drawing its box.
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { resetKeptTextsForTests } from "../../keptText";
import { render } from "solid-js/web";
import { createSignal, For, Show } from "solid-js";
import { CommentSurface } from "./CommentSurface";
import { Block } from "../../render/BlockView";
import { initParser, blockRegions } from "../../text/parse";
import { loadSingle } from "../../document/workingSet";
import { loadedPage, resetStore } from "../../document";
import { answerOpensFromDocument } from "../../document/host/documentHost.test.support";
import { bindTestHost } from "../../document/host/wiring.test.support";
import { persistCommentMarginHidden } from "../../prefs/commentMarginPref";
import { endEdit } from "../../document/editorController";
import { closeInPageFind, inPageFindActiveIndex, inPageFindMatches, openInPageFind, setInPageFindQuery, stepInPageFind } from "../../inpageFind";
import type { BlockDto } from "../../types";
import { reloadPage } from "../../document/workingSet";
import { doc } from "../../document/model";
import { corePage, outlineFile } from "../../document/coreKeys.test.support";

let dispose: (() => void) | undefined;
beforeAll(async () => { await initParser(); if (!Range.prototype.getClientRects) Range.prototype.getClientRects = () => [] as unknown as DOMRectList; HTMLElement.prototype.scrollIntoView = () => {}; });
beforeEach(async () => { answerOpensFromDocument(await bindTestHost()); persistCommentMarginHidden(false); });
afterEach(() => { resetKeptTextsForTests(); closeInPageFind({ restoreFocus: false }); setInPageFindQuery(""); endEdit("page-navigation"); dispose?.(); resetStore(); document.body.replaceChildren(); vi.restoreAllMocks(); });

const b = (id: string, raw: string, children: BlockDto[] = []): BlockDto => ({ id, raw, children, collapsed: raw.includes("collapsed:: true"),
  properties: blockRegions(raw, "md").properties.filter(p => p.primary).map(p => [p.key, p.value]) });
const [onPage, setOnPage] = createSignal(true);
function mount() {
  setOnPage(true);
  loadSingle({ name: "Review", title: "Review", id: "pages/Review.md", rev: "fixture", kind: "page", format: "md", pre_block: null, blocks: [
    b("o", "outer\ncollapsed:: true", [b("p", "first then last", [b("first", "Needle one\ntine.quote:: first")])]),
    b("tail", "Needle tail"),
  ] });
  show();
}
function show() {
  const pane = document.createElement("main"); pane.className = "main-content"; pane.dataset.paneId = "main"; document.body.append(pane);
  Object.defineProperty(pane, "clientWidth", { value: 1400 });
  dispose = render(() => <Show when={onPage()}><CommentSurface main page={loadedPage("Review")}>
    <For each={loadedPage("Review")?.roots}>{id => <Block id={id} />}</For>
  </CommentSurface></Show>, pane);
}
const box = () => document.querySelector<HTMLTextAreaElement>('textarea.comment-reply-draft[data-reply-root="first"]');
const type = (text: string) => { box()!.value = text; box()!.dispatchEvent(new Event("input", { bubbles: true })); };
const toggle = (id: string) => document.querySelector<HTMLElement>(`.ls-block[data-block-id="${id}"] > .block-main .collapse-toggle`)!.click();
const tick = () => new Promise(r => setTimeout(r, 60));
const openOuter = async () => { toggle("o"); await vi.waitFor(() => expect(box()).not.toBeNull()); };

it("keeps a typed reply when closing Find folds its thread away", async () => {
  mount();
  openInPageFind(); setInPageFindQuery("Needle");
  await vi.waitFor(() => expect(box()).not.toBeNull());
  type("half a reply");
  stepInPageFind(1);
  expect(inPageFindMatches()[inPageFindActiveIndex()]?.blockId).toBe("tail");
  await tick();
  closeInPageFind({ restoreFocus: false });
  await tick();
  expect(box()).toBeNull();
  await openOuter();
  expect(box()!.value).toBe("half a reply");
});

it("keeps a typed reply through a fold by hand and through leaving the page", async () => {
  mount();
  await openOuter();
  type("kept");
  toggle("o"); await tick();
  expect(box()).toBeNull();
  await openOuter();
  expect(box()!.value).toBe("kept");
  setOnPage(false); await tick();
  setOnPage(true);
  await vi.waitFor(() => expect(box()).not.toBeNull());
  expect(box()!.value).toBe("kept");
});

it("does not bring back a sent or a cancelled reply", async () => {
  mount();
  await openOuter();
  const cancel = () => { box()!.focus(); box()!.closest(".comment-composer")!.querySelector<HTMLButtonElement>(".comment-composer-footer button")!.click(); };
  const send = () => box()!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
  for (const end of [cancel, send]) {
    type("gone");
    end();
    await tick();
    setOnPage(false); await tick();
    setOnPage(true);
    await vi.waitFor(() => expect(box()).not.toBeNull());
    expect(box()!.value).toBe("");
  }
});

const thread = (name: string) => `${name}\ntine.quote:: first`;
const file = (first: string[], second: string[] = []) => outlineFile(
  [["first then last", first], ["second passage", second]].map(([text, threads]) =>
    [text as string, (threads as string[]).map(name => [thread(name)] as const)] as const));
const boxOf = (name: string) => {
  const id = Object.values(doc.byId).find(n => n.raw === thread(name))?.id;
  return document.querySelector<HTMLTextAreaElement>(`textarea.comment-reply-draft[data-reply-root="${id}"]`);
};

it.each([
  ["another thread is put above it", file(["new", "mine"])],
  ["it moves away and another thread takes its place", file(["new"], ["mine"])],
])("keeps a reply on its own thread after an outside change: %s", async (_, after) => {
  // The keys are the core's own, as a page changed outside gets them.
  const core = await corePage("pages/Review.md", file(["mine"]));
  try {
    loadSingle(core.read() as never);
    show();
    await vi.waitFor(() => expect(boxOf("mine")).not.toBeNull());
    boxOf("mine")!.value = "half a reply";
    boxOf("mine")!.dispatchEvent(new Event("input", { bubbles: true }));
    reloadPage(core.outside(after) as never);
    await vi.waitFor(() => expect(boxOf("new")).not.toBeNull());
    await vi.waitFor(() => expect(boxOf("mine")?.value).toBe("half a reply"));
    expect(boxOf("new")!.value).toBe("");
  } finally { core.graph.free(); }
});
