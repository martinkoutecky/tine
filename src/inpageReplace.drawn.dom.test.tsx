// Replace writes only the source bytes of the hit Find highlights, or nothing
// (UI-INPAGE-FIND-REPLACE-208, UI-HIDDEN-PROPS-FIND-REPLACE). Each case mounts a
// page in the Find pane, opens Find, and replaces through Replace's public
// functions; "nothing" means the raw is unchanged.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { loadSingle } from "./document/workingSet";
import { emptyPage } from "./document/convert";
import { pageByName, resetStore, setCollapsedBlocks } from "./document";
import { doc } from "./document/model";
import { backend } from "./backend";
import { activateInPageFindIndex, closeInPageFind, inPageFindMatches, inPageFindPaneScopeId, openInPageFind, setInPageFindQuery } from "./inpageFind";
import { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } from "./inpageReplace";
import { resetPaneLayoutToSingle } from "./panes";
import { setToasts } from "./toasts";
import { installEditableEmojiPlatform } from "./editableEmoji";
import { initParser } from "./render/parse";
import { facetsOf } from "./render/facets";
import type { PaneSnapshot } from "./router";
import type { BlockDto } from "./types";
import { Block } from "./components/Block";
import { mount } from "./tests/blockEditorTestkit";
import { renderedBlocks, resetNearObserverForTests } from "./lazyObserve";

const NAME = "Notes";
const TARGET = "6a1b2c3d-0000-4000-8000-000000000001";
const pageSnapshot = (name: string): PaneSnapshot => ({ tabs: [{ history: [{ kind: "page", name, pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
const journalsSnapshot = (): PaneSnapshot => ({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
const settle = async () => { for (let k = 0; k < 6; k++) await new Promise((r) => setTimeout(r, 0)); await new Promise((r) => setTimeout(r, 40)); };
const raw = (id = "b0") => doc.byId[id].raw;
let dispose: (() => void) | undefined;

beforeAll(async () => { await initParser(); });
beforeEach(() => {
  setToasts([]);
  Object.defineProperty(Range.prototype, "getClientRects", { configurable: true, value: () => [] });
  const target = (u: string) => u === TARGET ? { page: "Target", kind: "page", blocks: [{ id: TARGET, raw: `Target needle text\nid:: ${TARGET}`, collapsed: false, children: [], properties: [["id", TARGET]] }] } : null;
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async (uuids: string[]) => uuids.map(target) as never);
  vi.spyOn(backend(), "resolveBlock").mockImplementation(async (u: string) => target(u) as never);
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  setInPageFindQuery("");
  closeInPageFind({ restoreFocus: false });
  resetPaneLayoutToSingle(journalsSnapshot());
  resetStore();
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

/** A loaded block as the backend ships it: its header facets come with it, read from its text. */
function dto(id: string, raw: string, fmt: "md" | "org", rest: Partial<BlockDto> = {}): BlockDto {
  const f = facetsOf(raw, fmt);
  return { id, raw, collapsed: false, children: [], marker: f.marker ?? undefined, priority: f.priority ?? undefined,
    heading_level: f.headingLevel ?? undefined, scheduled: f.scheduled ?? undefined, deadline: f.deadline ?? undefined,
    tags: f.tags, properties: f.properties, ...rest } as BlockDto;
}

/** Mount `blocks` as page Notes in the Find pane, open Find on `query`. */
async function onPage(blocks: (string | BlockDto)[], query: string, fmt: "md" | "org" = "md") {
  loadSingle({ ...emptyPage("Target", "page"), blocks: [dto(TARGET, `Target needle text\nid:: ${TARGET}`, "md")] });
  loadSingle({ ...emptyPage(NAME, "page", fmt), blocks: blocks.map((b, i) => typeof b === "string" ? dto(`b${i}`, b, fmt) : b) });
  resetPaneLayoutToSingle(pageSnapshot(NAME));
  dispose = mount(() => <div data-pane-id={inPageFindPaneScopeId()}><For each={pageByName(NAME)?.roots ?? []}>{(id) => <Block id={id} />}</For></div>).dispose;
  openInPageFind();
  setInPageFindQuery(query);
  await settle();
}

/** Single Replace on block b0's k-th match. */
async function single(text: string, query: string, k: number, replacement = "X", fmt: "md" | "org" = "md") {
  await onPage([text], query, fmt);
  const index = inPageFindMatches().findIndex((m) => m.blockId === "b0" && m.ordinalInBlock === k);
  if (index < 0) return { outcome: null, raw: raw() };
  activateInPageFindIndex(index);
  const outcome = replaceActiveInPageFindMatch(replacement);
  return { outcome, raw: raw() };
}

async function all(text: string, query: string, replacement = "X", fmt: "md" | "org" = "md") {
  await onPage([text], query, fmt);
  const outcome = replaceAllInPageFindMatches(replacement);
  return { outcome, raw: raw() };
}

async function each(cases: [string, string, number | "all", string][], fmt: "md" | "org" = "md") {
  const got: string[] = [];
  for (const [text, query, k] of cases) {
    got.push((k === "all" ? await all(text, query, "X", fmt) : await single(text, query, k, "X", fmt)).raw);
    dispose?.(); dispose = undefined; closeInPageFind({ restoreFocus: false }); resetStore(); document.body.innerHTML = "";
  }
  expect(got).toEqual(cases.map((c) => c[3]));
}

describe("the drawn hit is the one written (A1 to A9)", () => {
  it("A1: a query macro's own text is never written for the drawn word after it", async () => {
    expect((await single("{{query (and [[needle]])}} needle words", "needle", 0)).raw).toBe("{{query (and [[needle]])}} X words");
  });
  it("A2: a word drawn only in a query's results writes nothing", async () => {
    expect((await single("{{query (task TODO)}}", "TODO", 0)).raw).toBe("{{query (task TODO)}}");
    expect((await all("{{query (task TODO)}}", "TODO")).raw).toBe("{{query (task TODO)}}");
  });
  it("A3: a cloze's hidden body is never written for the visible word", async () => {
    expect((await single("{{cloze hidden needle}} visible needle", "needle", 0)).raw).toBe("{{cloze hidden needle}} visible X");
  });
  it("A4: an image's alt text is never written for the drawn word", async () => {
    expect((await single("![needle alt](https://e.org/i.png) needle", "needle", 0)).raw).toBe("![needle alt](https://e.org/i.png) X");
  });
  it("A5: a referenced block's drawn text writes nothing; the next hit is the block's own first word", async () => {
    const text = `((${TARGET})) needle needle`;
    const zero = await single(text, "needle", 0);
    expect(zero.raw).toBe(text);
    expect(zero.outcome).toMatchObject({ replaced: 0, skipped: 1 });
    dispose?.(); resetStore();
    expect((await single(text, "needle", 1)).raw).toBe(`((${TARGET})) X needle`);
  });
  it("A6: a hit drawn across a soft break writes nothing", async () => {
    expect((await single("a\nb later ab", "ab", 0)).raw).toBe("a\nb later ab");
  });
  it("A7 to A9: what Find counts but does not highlight (a task marker, a link address, an image address) writes nothing", async () => {
    await each([
      ["TODO task words", "TODO", 0, "TODO task words"],
      ["body\nsrc:: [label](https://e.org/x)", "https", 0, "body\nsrc:: [label](https://e.org/x)"],
      ["![](https://e.org/needle.png) z", "needle", 0, "![](https://e.org/needle.png) z"],
      ["TODO task words", "TODO", "all", "TODO task words"],
      ["![](https://e.org/needle.png) z", "needle", "all", "![](https://e.org/needle.png) z"],
    ]);
  });
});

describe("what develop already wrote right stays written (F2 to F8)", () => {
  it("F2: a tag, its name, its hash and the text up to it", async () => {
    await each([
      ["a #tag b", "#tag", 0, "a X b"],
      ["a #tag b", "tag", 0, "a #X b"],
      ["a #tag b", "#", 0, "a Xtag b"],
      ["a #tag b", "a #tag", 0, "X b"],
      ["a #tag", "a #tag", 0, "X"],
    ]);
    await each([["a #tag b", "#tag", 0, "a X b"], ["a #tag b", "tag", 0, "a #X b"]], "org");
  });
  it("F3: macro text drawn literally is written everywhere it is drawn", async () => {
    await each([
      ["see `{{query needle}}` here needle", "needle", "all", "see `{{query X}}` here X"],
      ["```\n{{query needle}}\n```", "needle", "all", "```\n{{query X}}\n```"],
      ["see \\{{query needle}} x", "needle", "all", "see \\{{query X}} x"],
      ["see [[{{query needle}}]] x", "needle", "all", "see [[{{query X}}]] x"],
      ["<b>{{query needle}}</b> x", "needle", "all", "<b>{{query X}}</b> x"],
      ["body\nnote:: \"{{query needle}}\"", "needle", "all", "body\nnote:: \"{{query X}}\""],
      ["[{{query needle}}](https://e.org/x) after", "needle", "all", "[{{query X}}](https://e.org/x) after"],
    ]);
    await each([
      ["see ={{query needle}}= x", "needle", "all", "see ={{query X}}= x"],
      ["#+BEGIN_SRC\n{{query needle}}\n#+END_SRC", "needle", "all", "#+BEGIN_SRC\n{{query X}}\n#+END_SRC"],
    ], "org");
  });
  it("F3: prose around an advanced query, and the query text it draws, are written (three hits)", async () => {
    const text = "before needle\n#+BEGIN_QUERY\n{:query [:find ?b :where [?b :block/content \"needle\"]]}\n#+END_QUERY\nafter needle";
    expect(await all(text, "needle")).toEqual({ outcome: { replaced: 3, skipped: 0 }, raw: text.replaceAll("needle", "X") });
  });
  it("F4: drawn property values are written; a hidden media address or a value's task or heading prefix is not", async () => {
    await each([
      ["body\nnote:: **needle** x", "needle", "all", "body\nnote:: **X** x"],
      ["body\nnote:: `needle` x", "needle", "all", "body\nnote:: `X` x"],
      ["body\nnote:: #needle", "needle", "all", "body\nnote:: #X"],
      ["body\nnote:: needle@example.org", "needle", "all", "body\nnote:: X@example.org"],
      ["needle body\nnote:: ![](https://example.org/needle.png)", "needle", "all", "X body\nnote:: ![](https://example.org/needle.png)"],
      ["TODO body\nnote:: TODO needle", "needle", "all", "TODO body\nnote:: TODO X"],
      ["TODO body\nnote:: TODO needle", "TODO", "all", "TODO body\nnote:: TODO needle"],
      ["body\nnote:: ## needle", "needle", "all", "body\nnote:: ## X"],
      ["body\nnote:: ## needle", "##", "all", "body\nnote:: ## needle"],
    ]);
    await each([["needle body\n:PROPERTIES:\n:note: [[assets/needle.png]]\n:END:", "needle", "all", "X body\n:PROPERTIES:\n:note: [[assets/needle.png]]\n:END:"]], "org");
  });
  it("F5: the raw outside the hit is byte-identical, whatever the replacement", async () => {
    expect((await single("needle text", "needle", 0, "")).raw).toBe(" text");
    dispose?.(); resetStore();
    expect((await single("plain", "plain", 0, " X")).raw).toBe(" X");
    dispose?.(); resetStore();
    expect((await single("body\nnote:: needle", "needle", 0, "")).raw).toBe("body\nnote:: ");
    dispose?.(); resetStore();
    expect((await single("foo bar", "foo", 0, "[[foo]]")).raw).toBe("[[foo]] bar");
    dispose?.(); resetStore();
    const hidden = "true story\ncollapsed:: true\nid:: 6501f00a-0000-4000-8000-000000000000";
    expect((await all(hidden, "true", "false")).raw).toBe(hidden.replace("true story", "false story"));
  });
  it("F6: emoji drawn as images are not written; a ligature is", async () => {
    await each([
      ["love ❤️ you", "❤", "all", "love ❤️ you"],
      ["a ☕️ b", "☕", "all", "a ☕️ b"],
      ["a ✈︎ b", "✈", "all", "a ✈︎ b"],
      ["a 1️⃣ b", "1", "all", "a 1️⃣ b"],
      ["a ﬁne b", "fi", "all", "a Xne b"],
    ]);
  });
  it("F6: with native emoji display the highlighted grapheme is written whole, and no selector outside it", async () => {
    installEditableEmojiPlatform("Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
    try {
      await each([
        ["a 1️⃣ b 1", "1", "all", "a X b X"],
        ["love ❤️ you ❤︎", "❤", 0, "love X you ❤︎"],
      ]);
    } finally {
      delete document.documentElement.dataset.editableEmoji;
    }
  });
  it("F7: lines of code blocks are written (CRLF, Org src and example, inside a quote or a list item)", async () => {
    await each([
      ["```\r\nabc needle\r\ndef\r\n```", "needle", "all", "```\r\nabc X\r\ndef\r\n```"],
      ["> ```\n> abc needle\n> ```", "needle", "all", "> ```\n> abc X\n> ```"],
      ["1. item\n   ```\n   abc needle\n   ```", "needle", "all", "1. item\n   ```\n   abc X\n   ```"],
    ]);
    await each([
      ["#+BEGIN_SRC python\nx = needle\n#+END_SRC", "needle", "all", "#+BEGIN_SRC python\nx = X\n#+END_SRC"],
      ["#+BEGIN_EXAMPLE\nx needle y\n#+END_EXAMPLE", "needle", "all", "#+BEGIN_EXAMPLE\nx X y\n#+END_EXAMPLE"],
    ], "org");
  });
  it("F8: a footnote's label and body are written together", async () => {
    await each([
      ["title\n[^needle]: needle", "needle", "all", "title\n[^X]: X"],
      ["title[^needle] and needle\n\n[^needle]: the note", "needle", "all", "title[^X] and X\n\n[^X]: the note"],
    ]);
    await each([["title\n[fn:needle] needle", "needle", "all", "title\n[fn:X] X"]], "org");
  });
});

describe("blocks that are not drawn, and blocks drawn literally", () => {
  it("F9: a quarantined block is drawn literally and never throws; other blocks are written", async () => {
    const quarantined = `${">".repeat(1025)} needle`;
    await onPage([quarantined, "plain needle"], "needle");
    expect(replaceAllInPageFindMatches("X")).toMatchObject({ replaced: 2, skipped: 0 });
    expect([raw("b0"), raw("b1")]).toEqual([`${">".repeat(1025)} X`, "plain X"]);
  });
  it("G1: blocks below the viewport and folded children are written as when drawn", async () => {
    // No intersection ever arrives: a body not yet scrolled near stays a placeholder.
    vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
    for (const id of ["b0", "b1", "c0"]) renderedBlocks.delete(id);
    const child = dto("c0", "child [[needle]] text", "md");
    try {
      await onPage([dto("b0", "parent needle", "md", { collapsed: true, children: [child] }), "below **needle**"], "needle");
    } finally {
      vi.unstubAllGlobals();
      resetNearObserverForTests();
    }
    setCollapsedBlocks(["b0"], true);
    expect(document.querySelector('[data-block-id="c0"]')).toBeNull();
    expect(document.querySelector('[data-block-id="b1"] .ast-deferred')).not.toBeNull();
    expect(inPageFindMatches().map((m) => m.blockId)).toEqual(["b0", "c0", "b1"]);
    expect(replaceAllInPageFindMatches("X")).toMatchObject({ replaced: 3, skipped: 0 });
    expect([raw("b0"), raw("c0"), raw("b1")]).toEqual(["parent X", "child [[X]] text", "below **X**"]);
  });
});
