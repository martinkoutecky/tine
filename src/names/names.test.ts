import { describe, expect, it } from "vitest";
import { parseBlock } from "../text/parse";
import {
  adoptsPathRead, authored, externalReloadPath, filters, fromFile, fromRow,
  guideNameFor, hasTagMember, highlight, highlightAssetOrName,
  isGuide, matches, namespaceAncestors, operation, presentPageRead,
  tagMemberKey, tags,
  type BoundPage, type BrandedPageTarget, type CaptureCommand,
  type ExactAuthoredId, type FileTarget, type FilterAddress,
} from "./index";
import type { PageKey } from "../pageIdentity";

describe("src/names private brands and negative construction checks", () => {
  it("rejects forged object literals at compile time", () => {
    const consumeTarget = (_target: BrandedPageTarget) => {};
    const consumeFile = (_target: FileTarget) => {};
    const consumeKey = (_key: PageKey) => {};
    const consumeFilter = (_addr: FilterAddress) => {};
    const consumeCmd = (_cmd: CaptureCommand) => {};
    const consumeBound = (_page: BoundPage) => {};
    const consumeExactId = (_id: ExactAuthoredId) => {};

    // @ts-expect-error forged PageTarget literal lacks private intentBrand
    consumeTarget({ name: "Alpha", pageKind: "page" });
    // @ts-expect-error forged FileTarget literal lacks private fileBrand/intentBrand
    consumeFile({ name: "Alpha", pageKind: "page", path: "pages/Alpha.md" });
    // @ts-expect-error raw string is not a branded PageKey
    consumeKey("alpha");
    // @ts-expect-error forged FilterAddress lacks private filterBrand
    consumeFilter({ storageKey: "Alpha", canonical: (s: string) => s, resolveMap: (m) => m });
    // @ts-expect-error forged CaptureCommand lacks private commandBrand
    consumeCmd({ action: "capture-typed", name: "Alpha", pageKind: "page", followAdmitted: true });
    // @ts-expect-error forged BoundPage literal lacks private boundPageBrand
    consumeBound({ page: "Alpha", pageKind: "page", postings: { read: () => undefined } });
    // @ts-expect-error raw string is not a branded ExactAuthoredId
    consumeExactId("6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f");
    // @ts-expect-error literal empty path is forbidden on fromFile
    expect(() => fromFile("", "Alpha", "page")).toThrow(/blank/);

    expect(typeof consumeTarget).toBe("function");
  });

  it("rejects blank widened file paths at runtime in fromFile", () => {
    const blank: string = "";
    const spaces: string = "   \t ";
    expect(() => fromFile(blank, "Alpha", "page")).toThrow(/blank/);
    expect(() => fromFile(spaces, "Alpha", "page")).toThrow(/blank/);
    const ok = fromFile("pages/Alpha.md", "Alpha", "page");
    expect(ok).toMatchObject({ path: "pages/Alpha.md", name: "Alpha", pageKind: "page" });
  });

  it("normalizes empty/blank row paths to pathless targets in fromRow", () => {
    expect(fromRow({ name: "Alpha", pageKind: "page", path: "" })).not.toHaveProperty("path");
    expect(fromRow({ name: "Alpha", pageKind: "page", path: "   " })).not.toHaveProperty("path");
    expect(fromRow({ name: "Alpha", pageKind: "page", path: undefined })).not.toHaveProperty("path");
    expect(fromRow({ name: "Alpha", pageKind: "page", path: "pages/Alpha.md" })).toMatchObject({
      name: "Alpha", pageKind: "page", path: "pages/Alpha.md",
    });
  });

  it("preserves N1 operation semantics for capture commands and filter storage keys", () => {
    expect(operation("capture-typed", "Inbox")).toMatchObject({ pageKind: "page", followAdmitted: true });
    expect(operation("capture-computed", "exports")).toMatchObject({ pageKind: "page", followAdmitted: false });
    expect(operation("capture-legacy-journal", "Jan 2nd, 2026")).toMatchObject({ pageKind: "journal", followAdmitted: false });

    expect(filters("Alpha", false).storageKey).toBe("Alpha");
    expect(filters("Alpha", true).storageKey).toBe("unlinked\0Alpha");
  });

  it("keeps slot matching, read adoption, and Guide fallback coherent", () => {
    const exact = fromFile("pages/Alpha.md", "Alpha", "page");
    expect(matches({ name: "Alpha", kind: "page", id: "pages/Alpha.md" }, exact)).toBe(true);
    expect(matches({ name: "Alpha", kind: "page", id: "pages/Other.md" }, exact)).toBe(false);

    expect(adoptsPathRead(
      { kind: "page", name: "Alpha", pageKind: "page", path: "pages/alpha.md" },
      { id: "pages/Alpha.md", name: "Alpha", title: "Alpha", kind: "page", pre_block: null, blocks: [] },
    )).toBe(true);

    expect(presentPageRead("Alpha", { id: "pages/Alpha.md" }, () => ({ id: "guide" }))).toEqual({ id: "pages/Alpha.md" });
    expect(presentPageRead("Alpha", null, () => ({ id: "guide" }))).toEqual({ id: "guide" });

    expect(externalReloadPath({ name: "Alpha", path: "pages/Alpha.md" }, "Alpha", { day: 20261102 }, false)).toBe("pages/Alpha.md");
    expect(externalReloadPath({ name: "Alpha", path: "pages/Alpha.md" }, "Alpha", {}, false)).toBeNull();
    expect(externalReloadPath({ name: "Alpha", path: "pages/Alpha.md" }, "Alpha", {}, true)).toBe("pages/Alpha.md");

    expect(isGuide(guideNameFor("Intro"))).toBe(true);
    expect(fromRow({ name: "Welcome", pageKind: "page" }).pageKind).toBe("page");
    expect(fromRow({ name: "Oct 26th, 2026", pageKind: "journal" }).pageKind).toBe("journal");
  });

  it("owns facet tag membership, PDF highlight names, DTO authored IDs, and namespace ancestors (Phase E)", () => {
    // N1: tag membership folds case only (no NFC, no slash removal), preserving first spelling.
    const parsed = parseBlock("#Alpha #alpha #Café #Cafe\u0301 #[[/a/b/]] #a/b", false);
    const members = tags(parsed);
    expect(members.list).toEqual(["Alpha", "Café", "Cafe\u0301", "/a/b/", "a/b"]);
    expect(members.has("ALPHA")).toBe(true);
    expect(hasTagMember(members.list, "café")).toBe(true);
    expect(tagMemberKey("Café")).not.toBe(tagMemberKey("Cafe\u0301"));
    expect(tagMemberKey("/a/b/")).not.toBe(tagMemberKey("a/b"));

    // T15: HighlightName round-trip via Rust tine_names::HighlightName.
    expect(highlight("paper_1")).toBe("hls__paper_1");
    expect(highlightAssetOrName("hls__paper_1")).toBe("paper_1");
    expect(highlightAssetOrName("regular")).toBe("regular");

    // T11: Authored DTO projection via Rust tine_text::authored.
    expect(authored({ id: "rt", properties: [["Id", "  "], ["ID", " custom-id "]] })).toEqual({
      primary: "custom-id",
      external: "custom-id",
    });
    expect(authored({ id: "rt", properties: undefined })).toEqual({
      primary: null,
      external: "rt",
    });

    // T16: namespace ancestors via Rust tine_names::namespace_prefixes.
    expect(namespaceAncestors("a/b/c")).toEqual(["a", "a/b"]);
    expect(namespaceAncestors("plain")).toEqual([]);
  });
});
