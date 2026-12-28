import { blockNow, pageNow } from "./tests/shownNow.test.support";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { initParser } from "./text/parse";
import { blockSubtreeMarkdown, deleteBlock, flushPage, isDirty, resetStore, setBlockProperty, setCollapsed, splitBlock, storedFold } from "./document";
import { markDirty } from "./document/host/wiring";
import { clearSelection, deleteSelection, moveSelection, selectBlock, selectedIds } from "./actions";
import { type FeedPage, type Node } from "./document/model";
import { doc, setDoc } from "./document/model";
import { bindTestHost } from "./document/host/wiring.test.support";
import { backend } from "./interface/backend";

beforeAll(() => initParser());

beforeEach(() => {
  resetStore();
  clearSelection();
});

function page(name: string, roots: string[], format: "md" | "org" = "md", readOnly = false): FeedPage {
  return { name, kind: "page", title: name, preBlock: null, roots, format, readOnly, guide: false, ...pageNow() };
}

function node(
  id: string,
  raw: string,
  pageName: string,
  parent: string | null = null,
  children: string[] = [],
  collapsed = false,
): Node {
  return { id, raw, page: pageName, parent, children, collapsed, ...blockNow() };
}

describe("editing/collapse boundary regressions", () => {
  it("read-only pages reject collapse, property, direct delete, and selection delete mutations", () => {
    setDoc({
      byId: { p: node("p", "Parent", "Org", null, ["c"]), c: node("c", "Child", "Org", "p") },
      pages: [page("Org", ["p"], "org", true)], feed: ["Org"], loaded: true,
    });
    const before = JSON.stringify(doc);
    setCollapsed("p", true);
    setBlockProperty("p", "heading", "2");
    deleteBlock("c");
    selectBlock("c");
    deleteSelection();
    expect(JSON.stringify(doc)).toBe(before);
    expect(isDirty("Org")).toBe(false);
  });

  it("read-only pages cannot enter the dirty/save pipeline even through a direct call", async () => {
    setDoc({
      byId: { p: node("p", "Parent", "Org") },
      pages: [page("Org", ["p"], "org", true)], feed: ["Org"], loaded: true,
    });
    await bindTestHost();
    const open = vi.spyOn(backend(), "pageOpen");
    const save = vi.spyOn(backend(), "pageSubmit");
    markDirty("Org", "save-block");
    expect(isDirty("Org")).toBe(false);
    expect(await flushPage("Org")).toBe(true);
    // Not even opened in the page host: the host never holds a read-only page for this window.
    expect(open).not.toHaveBeenCalled();
    expect(save).not.toHaveBeenCalled();
  });

  it("selection in a collapsed zoom scope includes rendered children and excludes page siblings", () => {
    setDoc({
      byId: {
        a: node("a", "A\ncollapsed:: true", "P", null, ["a1"], true),
        a1: node("a1", "A1", "P", "a"), b: node("b", "B", "P"),
      },
      pages: [page("P", ["a", "b"])], feed: [], loaded: true,
    });
    const zoomScope = { roots: ["a"], forceExpandedRoot: "a" };
    (selectBlock as unknown as (id: string, scope: typeof zoomScope) => void)("a1", zoomScope);
    expect(selectedIds()).toEqual(["a1"]);
    moveSelection(1, true);
    expect(selectedIds()).toEqual(["a1"]);
    deleteSelection();
    expect(doc.byId.a.children).toEqual([]);
    expect(doc.byId.b.raw).toBe("B");
  });

  it("Enter at the head of a zoom root creates an in-scope child like OG", () => {
    setDoc({
      byId: {
        a: node("a", "Root\ncollapsed:: true", "P", null, ["old"], true),
        old: node("old", "Old child", "P", "a"),
        b: node("b", "Outside sibling", "P"),
      },
      pages: [page("P", ["a", "b"])], feed: [], loaded: true,
    });
    splitBlock("a", 0, true, true);
    const created = doc.byId.a.children[0];
    expect(doc.byId.a.raw).toBe("Root\ncollapsed:: true");
    expect(doc.byId[created].raw).toBe("");
    expect(doc.byId[created].parent).toBe("a");
    expect(doc.pages[0].roots).toEqual(["a", "b"]);
  });

  it("persists collapse in an Org drawer and removes it without Markdown syntax", () => {
    setDoc({
      byId: {
        p: node("p", "Parent\n:PROPERTIES:\n:owner: Martin\n:END:", "Org", null, ["c"]),
        c: node("c", "Child", "Org", "p"),
      },
      pages: [page("Org", ["p"], "org")], feed: ["Org"], loaded: true,
    });
    setCollapsed("p", !storedFold("p"));
    expect(doc.byId.p.raw).toBe("Parent\n:PROPERTIES:\n:owner: Martin\n:collapsed: true\n:END:");
    expect(doc.byId.p.raw).not.toContain("collapsed::");
    setCollapsed("p", !storedFold("p"));
    expect(doc.byId.p.raw).toBe("Parent\n:PROPERTIES:\n:owner: Martin\n:END:");
  });

  it("creates and removes a built-in-only Org collapse drawer canonically", () => {
    setDoc({
      byId: { p: node("p", "Parent", "Org", null, ["c"]), c: node("c", "Child", "Org", "p") },
      pages: [page("Org", ["p"], "org")], feed: ["Org"], loaded: true,
    });
    setCollapsed("p", !storedFold("p"));
    expect(doc.byId.p.raw).toBe("Parent\n:PROPERTIES:\n:collapsed: true\n:END:");
    setCollapsed("p", !storedFold("p"));
    expect(doc.byId.p.raw).toBe("Parent");
  });

  it("copies an Org subtree as OG-style Markdown while stripping real IDs but retaining literal source content", () => {
    setDoc({
      byId: {
        p: node("p", "Parent\n:PROPERTIES:\n:id: real-parent\n:END:\n#+BEGIN_SRC text\n:id: literal-code\n#+END_SRC", "Org", null, ["c"]),
        c: node("c", "Child\n:PROPERTIES:\n:id: real-child\n:END:", "Org", "p"),
      },
      pages: [page("Org", ["p"], "org")], feed: ["Org"], loaded: true,
    });
    const copied = blockSubtreeMarkdown("p", 0, true);
    expect(copied).toContain("- Parent");
    expect(copied).toContain("\t- Child");
    expect(copied).toContain(":id: literal-code");
    expect(copied).not.toContain(":id: real-parent");
    expect(copied).not.toContain(":id: real-child");
  });

  it("splits an ordered Org block without introducing Markdown properties", () => {
    setDoc({
      byId: { item: node("item", "Hello world\n:PROPERTIES:\n:logseq.order-list-type: number\n:END:", "Org") },
      pages: [page("Org", ["item"], "org")], feed: ["Org"], loaded: true,
    });
    splitBlock("item", 5);
    const next = doc.pages[0].roots[1];
    expect(doc.byId[next].raw).toContain(":logseq.order-list-type: number");
    expect(doc.byId[next].raw).not.toContain("logseq.order-list-type::");
  });

  it("keeps metadata-only ordered Org splits canonical at the head and end", () => {
    const ordered = "Item\n:PROPERTIES:\n:logseq.order-list-type: number\n:END:";
    setDoc({
      byId: { item: node("item", ordered, "Org") },
      pages: [page("Org", ["item"], "org")], feed: ["Org"], loaded: true,
    });
    splitBlock("item", 0);
    const head = doc.pages[0].roots[0];
    expect(doc.byId[head].raw).toBe(":PROPERTIES:\n:logseq.order-list-type: number\n:END:");

    resetStore();
    setDoc({
      byId: { item: node("item", ordered, "Org") },
      pages: [page("Org", ["item"], "org")], feed: ["Org"], loaded: true,
    });
    splitBlock("item", "Item".length);
    const end = doc.pages[0].roots[1];
    expect(doc.byId[end].raw).toBe(":PROPERTIES:\n:logseq.order-list-type: number\n:END:");
  });
});

// GH #361: Enter at a source-line boundary (caret immediately after an
// in-block newline) turns the new line into a new block WITHOUT retaining the
// boundary break as an empty line in either block — Logseq's behavior. The
// fix is in the editor's split calculation; parser/round-trip untouched.
describe("splitBlock at an in-block line boundary (GH #361)", () => {
  it("consumes the boundary newline when the caret is at the end of the first line", () => {
    setDoc({
      byId: { b: node("b", "line1\nline2", "M") },
      pages: [page("M", ["b"])], feed: ["M"], loaded: true,
    });
    splitBlock("b", 5); // caret immediately before the in-block newline
    expect(doc.byId.b.raw).toBe("line1");
    const next = doc.pages[0].roots[1];
    expect(doc.byId[next].raw).toBe("line2");
  });

  it("consumes the boundary newline: neither block keeps an empty line", () => {
    setDoc({
      byId: { b: node("b", "line1\nline2", "M") },
      pages: [page("M", ["b"])], feed: ["M"], loaded: true,
    });
    splitBlock("b", 6); // caret exactly after the in-block newline
    expect(doc.byId.b.raw).toBe("line1");
    const next = doc.pages[0].roots[1];
    expect(doc.byId[next].raw).toBe("line2");
  });

  it("keeps an intentional blank second line with the new block", () => {
    setDoc({
      byId: { b: node("b", "line1\n\nline2", "M") },
      pages: [page("M", ["b"])], feed: ["M"], loaded: true,
    });
    splitBlock("b", 6); // caret on the blank line (right after the first \n)
    expect(doc.byId.b.raw).toBe("line1");
    const next = doc.pages[0].roots[1];
    expect(doc.byId[next].raw).toBe("\nline2");
  });

  it("leaves ordinary mid-line splits untouched", () => {
    setDoc({
      byId: { b: node("b", "line1\nline2", "M") },
      pages: [page("M", ["b"])], feed: ["M"], loaded: true,
    });
    splitBlock("b", 3);
    expect(doc.byId.b.raw).toBe("lin");
    const next = doc.pages[0].roots[1];
    expect(doc.byId[next].raw).toBe("e1\nline2");
  });

  it("leaves the caret-at-very-start empty-block-before behavior untouched", () => {
    setDoc({
      byId: { b: node("b", "line1\nline2", "M") },
      pages: [page("M", ["b"])], feed: ["M"], loaded: true,
    });
    splitBlock("b", 0);
    expect(doc.pages[0].roots).toHaveLength(2);
    const emptyId = doc.pages[0].roots[0];
    expect(emptyId).not.toBe("b");
    expect(doc.byId[emptyId].raw).toBe("");
    expect(doc.byId.b.raw).toBe("line1\nline2");
  });

  it("consumes a blank prefix when the boundary is after the first newline", () => {
    setDoc({
      byId: { b: node("b", "\nline2", "M") },
      pages: [page("M", ["b"])], feed: ["M"], loaded: true,
    });
    splitBlock("b", 1);
    expect(doc.pages[0].roots).toHaveLength(2);
    const emptyId = doc.pages[0].roots[0];
    expect(emptyId).not.toBe("b");
    expect(doc.byId[emptyId].raw).toBe("");
    expect(doc.byId.b.raw).toBe("line2");
  });

  it("preserves hidden properties while consuming a whitespace-only prefix", () => {
    setDoc({
      byId: { b: node("b", "  \nline2\nid:: durable", "M") },
      pages: [page("M", ["b"])], feed: ["M"], loaded: true,
    });
    splitBlock("b", 3);
    expect(doc.pages[0].roots).toHaveLength(2);
    expect(doc.byId[doc.pages[0].roots[0]].raw).toBe("");
    expect(doc.byId.b.raw).toBe("line2\nid:: durable");
  });

  it("behaves identically in Org pages", () => {
    setDoc({
      byId: { b: node("b", "line1\nline2", "Org") },
      pages: [page("Org", ["b"], "org")], feed: ["Org"], loaded: true,
    });
    splitBlock("b", 6);
    expect(doc.byId.b.raw).toBe("line1");
    const next = doc.pages[0].roots[1];
    expect(doc.byId[next].raw).toBe("line2");
  });
});
