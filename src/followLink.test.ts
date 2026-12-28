import { fromRow } from "./names";
import { afterEach, describe, expect, it, vi } from "vitest";
import { followLinkUnderCaret, openLinkUnderCaretInSidebar } from "./actions/followLink";
import { current as currentRouter } from "./navigation";
import * as navigation from "./navigation/open";
import { backend } from "./interface/backend";
import { setToasts, toasts } from "./toasts";
import { setFileNameFormat } from "./text";

const read = (text: string, caret: number, format: "md" | "org" = "md") => () => ({ text, caret, format });

afterEach(() => { vi.restoreAllMocks(); setToasts([]); });

// GH #274. OG parity: :editor/follow-link (mod+o) and
// :editor/open-link-in-sidebar (mod+shift+o).
describe("follow the link at the caret", () => {
  it("routes cached Org file links with the current graph filename format in the page and sidebar", () => {
    const go = vi.spyOn(navigation, "open").mockImplementation(() => {});
    const deps = { read: read("see [[file:./Ten___Child.org][ten]]", 12, "org") };
    try {
      for (const [codec, target] of [["legacy", "Ten___Child"], ["triple-lowbar", "Ten/Child"], ["legacy", "Ten___Child"]] as const) {
        setFileNameFormat(codec);
        expect(followLinkUnderCaret(deps)).toBe(true);
        expect(go).toHaveBeenLastCalledWith({ name: target, pageKind: "page" }, "here", { written: target });
        expect(openLinkUnderCaretInSidebar(deps)).toBe(true);
        expect(go).toHaveBeenLastCalledWith({ name: target, pageKind: "page" }, "sidebar", { written: target });
      }
    } finally {
      setFileNameFormat("legacy");
    }
  });

  it("navigates to a page ref", () => {
    const openPage = vi.spyOn(navigation, "open").mockImplementation(() => {});
    expect(followLinkUnderCaret({ read: read("see [[Some Page]] here", 8) })).toBe(true);
    expect(openPage).toHaveBeenCalledWith({ name: "Some Page", pageKind: "page" }, "here", { written: "Some Page" });
  });

  it("navigates to a tag's page, hash stripped", () => {
    const openPage = vi.spyOn(navigation, "open").mockImplementation(() => {});
    expect(followLinkUnderCaret({ read: read("a #project note", 4) })).toBe(true);
    expect(openPage).toHaveBeenCalledWith({ name: "project", pageKind: "page" }, "here", { written: "project" });
  });

  it("opens a URL externally instead of navigating", () => {
    const openExternal = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
    const openPage = vi.spyOn(navigation, "open").mockImplementation(() => {});
    expect(followLinkUnderCaret({ read: read("docs at https://example.test/a", 12) })).toBe(true);
    expect(openExternal).toHaveBeenCalledWith("https://example.test/a");
    expect(openPage).not.toHaveBeenCalled();
  });

  it("does nothing when the block holds no link", () => {
    const openPage = vi.spyOn(navigation, "open").mockImplementation(() => {});
    expect(followLinkUnderCaret({ read: read("just prose", 4) })).toBe(false);
    expect(openPage).not.toHaveBeenCalled();
  });

  it("does nothing when nothing is being edited", () => {
    expect(followLinkUnderCaret({ read: () => null })).toBe(false);
  });
});

describe("open the link at the caret in the sidebar", () => {
  it("opens a page ref in the sidebar, not in place", () => {
    const go = vi.spyOn(navigation, "open").mockImplementation(() => {});
    expect(openLinkUnderCaretInSidebar({ read: read("see [[Some Page]]", 8) })).toBe(true);
    expect(go.mock.calls).toEqual([[{ name: "Some Page", pageKind: "page" }, "sidebar", { written: "Some Page" }]]);
  });

  it("ignores URLs — a URL has no sidebar representation, as in OG", () => {
    const openExternal = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
    const sidebar = vi.spyOn(navigation, "open").mockImplementation(() => {});
    expect(openLinkUnderCaretInSidebar({ read: read("docs at https://example.test/a", 12) })).toBe(false);
    expect(openExternal).not.toHaveBeenCalled();
    expect(sidebar).not.toHaveBeenCalled();
  });
});

describe("follow a block ref at the caret", () => {
  it("resolves a bare ((uuid)) through the shared block-ref resolver and opens its page", async () => {
    const uuid = "6a1b2c3d-0000-4000-8000-000000000001";
    vi.spyOn(backend(), "resolveBlocks").mockResolvedValue([
      { page: "Owner", kind: "page", blocks: [] },
    ] as never);
    const openAt = vi.spyOn(navigation, "open").mockImplementation(() => {});
    expect(followLinkUnderCaret({ read: read(`x ((${uuid}))`, 3) })).toBe(true);
    await vi.waitFor(() => expect(openAt).toHaveBeenCalled());
    expect(openAt).toHaveBeenCalledWith({ name: "Owner", pageKind: "page", block: uuid }, "here", { show: "in-page" });
  });
});

describe("I-20/I-9: a block-ref follow is owned by the surface that asked", () => {
  const uuid = "6a1b2c3d-0000-4000-8000-000000000002";
  it("does not navigate after the user moved to another route", async () => {
    let finish!: (groups: never) => void;
    vi.spyOn(backend(), "resolveBlocks").mockImplementation(() => new Promise((resolve) => { finish = resolve as never; }));
    const openAt = vi.spyOn(navigation, "open").mockImplementation(() => {});
    expect(followLinkUnderCaret({ read: read(`x ((${uuid}))`, 3) })).toBe(true);
    await vi.waitFor(() => expect(finish).toBeTypeOf("function"));
    currentRouter().openPageTarget(fromRow({ name: "Elsewhere", pageKind: "page" }));
    finish([{ page: "Owner", kind: "page", blocks: [] }] as never);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(openAt).not.toHaveBeenCalled();
  });
  it("reports a failed resolver read as a failure, not as a missing block", async () => {
    vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(1);
    vi.spyOn(backend(), "resolveBlocks").mockRejectedValue(new Error("io:Broken"));
    // A fresh id: the resolver memoizes answers per id.
    const failing = "6a1b2c3d-0000-4000-8000-000000000003";
    expect(followLinkUnderCaret({ read: read(`x ((${failing}))`, 3) })).toBe(true);
    await vi.waitFor(() => expect(toasts().some((t) => t.kind === "error")).toBe(true));
    await new Promise((resolve) => setTimeout(resolve, 20));
    const messages = toasts().map((t) => t.message);
    expect(messages).toContain("Couldn't resolve block references. Try again.");
    expect(messages).not.toContain("Couldn't find the referenced block");
  });
});

describe("OG-DUPD1 caret dispatch", () => {
  it("does not navigate from code and strips tag punctuation before routing", () => {
    const openPage = vi.spyOn(navigation, "open").mockImplementation(() => {});
    expect(followLinkUnderCaret({ read: read("`[[Hidden]]`", 4) })).toBe(false);
    expect(openPage).not.toHaveBeenCalled();
    expect(followLinkUnderCaret({ read: read("#foo,", 2) })).toBe(true);
    expect(openPage).toHaveBeenCalledWith({ name: "foo", pageKind: "page" }, "here", { written: "foo" });
  });

  it("uses the editing page's format: Org code is literal, the same text in Markdown is a link", () => {
    const openPage = vi.spyOn(navigation, "open").mockImplementation(() => {});
    expect(followLinkUnderCaret({ read: read("~[[Hidden]]~", 4, "org") })).toBe(false);
    expect(openPage).not.toHaveBeenCalled();
    expect(followLinkUnderCaret({ read: read("~[[Hidden]]~", 4, "md") })).toBe(true);
    expect(openPage).toHaveBeenCalledTimes(1);
  });
});
