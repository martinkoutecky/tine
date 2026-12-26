import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { For } from "solid-js";
import { CommentSurface } from "./CommentSurface";
import { Block } from "../../render/BlockView";
import { initParser, blockRegions } from "../../text/parse";
import { loadSingle } from "../../document/workingSet";
import { expandAncestors, isDirty, loadedPage, node, resetStore, undoTopTag } from "../../document";
import { answerOpensFromDocument } from "../../document/host/documentHost.test.support";
import { bindTestHost } from "../../document/host/wiring.test.support";
import { changeCommentsInPopup, persistCommentMarginHidden } from "../../prefs/commentMarginPref";
import { endEdit } from "../../document/editorController";
import { current } from "../../navigation";
import { fromRow } from "../../names";
import { closeInPageFind, openInPageFind, paintInPageFindNow, setInPageFindQuery } from "../../inpageFind";
import type { BlockDto } from "../../types";
// One answer to "bring this block on screen" (`revealOutlineBlock` with `ask`): a search result, a link and Find show a comment
// wherever its thread is drawn: the margin, a popup beside its passage, or the bottom sheet of a phone. Find keeps
// the caret in its own box. A note without a quoted passage is an ordinary block of the outline (`whole`).
let dispose: (() => void) | undefined;
beforeAll(async () => { await initParser(); if (!Range.prototype.getClientRects) Range.prototype.getClientRects = () => [] as unknown as DOMRectList; HTMLElement.prototype.scrollIntoView = () => {}; });
beforeEach(async () => { answerOpensFromDocument(await bindTestHost()); persistCommentMarginHidden(false); });
afterEach(() => { closeInPageFind(); endEdit("page-navigation"); dispose?.(); resetStore(); changeCommentsInPopup(false); document.body.replaceChildren(); vi.restoreAllMocks(); });
const b = (id: string, raw: string, children: BlockDto[] = [], collapsed = false): BlockDto => ({ id, raw, children, collapsed,
  properties: blockRegions(raw, "md").properties.filter(p => p.primary).map(p => [p.key, p.value]) });
function mount(width: number, popup: boolean, outer = "outer") {
  changeCommentsInPopup(popup);
  loadSingle({ name: "Review", title: "Review", id: "pages/Review.md", rev: "fixture", kind: "page", format: "md", pre_block: null, blocks: [
    b("o", outer, [b("p", "first then last", [b("first", "Needle one\ntine.quote:: first", [b("reply", "haystack")]), b("closed", "Shutneedle\ntine.quote:: then\ntine.resolved:: true")])], true),
    b("q", "plain words", [b("whole", "Wholeblock comment\ntine.author:: Ann")]),
  ] });
  current().openPageTarget(fromRow({ name: "Review", pageKind: "page" }));
  const pane = document.createElement("main"); pane.className = "main-content"; pane.dataset.paneId = "main"; document.body.append(pane);
  current().setScrollerElement(pane); // as App.tsx does for a pane's scroller
  Object.defineProperty(pane, "clientWidth", { value: width });
  const box = document.createElement("input"); box.id = "box"; document.body.append(box);
  dispose = render(() => <CommentSurface main page={loadedPage("Review")}><For each={loadedPage("Review")?.roots}>{id => <Block id={id} />}</For></CommentSurface>, pane);
}
const views = [[1400, false], [800, false], [1400, true], [390, false]] as const;
for (const [width, popup] of views) for (const id of ["first", "reply", "closed", "whole"]) {
  it(`a search result: ${id} at width ${width}, popup ${popup}`, async () => {
    mount(width, popup);
    current().openPageAtBlock(fromRow({ name: "Review", pageKind: "page", block: id }));
    await vi.waitFor(() => expect(document.querySelector(`.ls-block[data-block-id="${id}"].block-flash`)).not.toBeNull());
    await new Promise(r => setTimeout(r, 60));
    expect(document.querySelector(`.ls-block[data-block-id="${id}"]`)).not.toBeNull();
    expect(document.querySelectorAll(".comment-thread-popup").length).toBe(width === 1400 && !popup || id === "whole" ? 0 : 1);
  });
  it(`Find: ${id} at width ${width}, popup ${popup}`, async () => {
    mount(width, popup);
    document.getElementById("box")!.focus();
    openInPageFind(); setInPageFindQuery({ first: "Needle one", reply: "haystack", closed: "Shutneedle", whole: "Wholeblock" }[id]!);
    await vi.waitFor(() => expect(document.querySelector(`.ls-block[data-block-id="${id}"]`)).not.toBeNull());
    await new Promise(r => setTimeout(r, 60));
    expect(document.querySelector(`.ls-block[data-block-id="${id}"]`)).not.toBeNull();
    expect(paintInPageFindNow().drawn).toBe(true);
    expect(document.activeElement?.id).toBe("box");
  });
}
const settle = () => new Promise(r => setTimeout(r, 120));
const popups = () => document.querySelectorAll(".comment-thread-popup").length;
for (const [width, popup] of views.slice(1)) {
  it(`the popup Find opened goes when the hit moves out of it: width ${width}, popup ${popup}`, async () => {
    mount(width, popup);
    document.getElementById("box")!.focus();
    openInPageFind(); setInPageFindQuery("Needle one");
    await vi.waitFor(() => expect(popups()).toBe(1));
    setInPageFindQuery("haystack"); await settle();
    expect(popups()).toBe(1);
    setInPageFindQuery("plain words"); await settle();
    expect(popups()).toBe(0);
    expect(document.activeElement?.id).toBe("box");
  });
}
it("the popup Find opened goes when the next hit is a query result", async () => {
  mount(390, false);
  document.querySelector("main")!.insertAdjacentHTML("beforeend", '<div data-inpage-find-surface="row">queryword</div>');
  document.getElementById("box")!.focus();
  openInPageFind(); setInPageFindQuery("Needle one");
  await vi.waitFor(() => expect(popups()).toBe(1));
  setInPageFindQuery("queryword"); await settle();
  expect(popups()).toBe(0);
  expect(document.activeElement?.id).toBe("box");
});
it("a popup the reader opened stays when Find goes to plain text", async () => {
  mount(390, false); expandAncestors("p");
  await vi.waitFor(() => expect(document.querySelector(".margin-marker")).not.toBeNull());
  document.querySelector<HTMLElement>(".margin-marker")!.click();
  await vi.waitFor(() => expect(popups()).toBe(1));
  openInPageFind(); setInPageFindQuery("plain words"); await settle();
  expect(popups()).toBe(1);
});

for (const [width, popup] of views.slice(1)) it(`Find shows a comment under a folded block without writing: width ${width}, popup ${popup}`, async () => {
  mount(width, popup, "outer\ncollapsed:: true");
  document.getElementById("box")!.focus();
  openInPageFind(); setInPageFindQuery("Needle one");
  await vi.waitFor(() => expect(popups()).toBe(1));
  await settle();
  expect([node("o")!.raw, node("o")!.collapsed, isDirty("Review"), undoTopTag() ?? null]).toEqual(["outer\ncollapsed:: true", true, false, null]);
  closeInPageFind();
  expect(node("o")!.raw).toBe("outer\ncollapsed:: true");
});
