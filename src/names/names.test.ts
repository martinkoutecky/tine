import { describe, expect, it } from "vitest";
import { parseBlock } from "../render/parse";
import {
  adopt, adoptsPathRead, authored, externalReloadPath, filters, fromFile, fromGuide,
  fromJournalTitle, fromNamedPage, fromRow, hasTagMember, highlight, highlightAssetOrName,
  matches, names, namespaceAncestors, open, operation, parseHighlight, presentPageRead, restore,
  tagMemberKey, tags,
  type AdmittedSlot, type BoundPage, type BrandedPageTarget, type CaptureCommand,
  type ExactAuthoredId, type FileTarget, type FilterAddress, type HighlightName,
  type PageKey, type WrittenIntent,
} from "./index";

describe("src/names private brands and negative construction checks", () => {
  it("rejects forged object literals at compile time", () => {
    const consumeTarget = (_target: BrandedPageTarget) => {};
    const consumeFile = (_target: FileTarget) => {};
    const consumeWritten = (_intent: WrittenIntent) => {};
    const consumeKey = (_key: PageKey) => {};
    const consumeFilter = (_addr: FilterAddress) => {};
    const consumeCmd = (_cmd: CaptureCommand) => {};
    const consumeAdmitted = (_slot: AdmittedSlot) => {};
    const consumeBound = (_page: BoundPage) => {};
    const consumeExactId = (_id: ExactAuthoredId) => {};
    const consumeHighlight = (_hl: HighlightName) => {};

    // @ts-expect-error forged PageTarget literal lacks private intentBrand
    consumeTarget({ name: "Alpha", pageKind: "page" });
    // @ts-expect-error forged FileTarget literal lacks private fileBrand/intentBrand
    consumeFile({ name: "Alpha", pageKind: "page", path: "pages/Alpha.md" });
    // @ts-expect-error forged WrittenIntent literal lacks private intentBrand
    consumeWritten({ origin: "written", text: "Alpha" });
    // @ts-expect-error raw string is not a branded PageKey
    consumeKey("alpha");
    // @ts-expect-error forged FilterAddress lacks private filterBrand
    consumeFilter({ storageKey: "Alpha", canonical: (s: string) => s, resolveMap: (m) => m });
    // @ts-expect-error forged CaptureCommand lacks private commandBrand
    consumeCmd({ action: "capture-typed", name: "Alpha", pageKind: "page", followAdmitted: true });
    // @ts-expect-error forged BoundPage literal lacks private boundPageBrand
    consumeBound({ page: "Alpha", pageKind: "page", isCurrent: () => true, postings: { read: () => undefined } });
    // @ts-expect-error raw string is not a branded ExactAuthoredId
    consumeExactId("6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f");
    // @ts-expect-error forged HighlightName literal lacks private highlightBrand
    consumeHighlight({ pageName: "hls__paper", asset: "paper" });
    // @ts-expect-error forged AdmittedSlot lacks private admittedBrand
    consumeAdmitted({ name: "Alpha", kind: "page", path: "pages/Alpha.md" });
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

  it("decodes persisted records with explicit Keep/Clear/Set path semantics and strips card-only state", () => {
    const kept = restore({ name: "Notes", pageKind: "page", collapsed: true });
    expect(kept.ok).toBe(true);
    if (kept.ok) {
      expect(kept.pathUpdate).toEqual({ op: "keep" });
      expect("collapsed" in kept.target).toBe(false);
      expect(kept.target.path).toBeUndefined();
    }

    const clearedEmpty = restore({ name: "Notes", pageKind: "page", path: "" });
    expect(clearedEmpty.ok && clearedEmpty.pathUpdate).toEqual({ op: "clear" });
    if (clearedEmpty.ok) expect(clearedEmpty.target.path).toBeUndefined();

    const clearedUndef = restore({ name: "Notes", pageKind: "page", path: undefined });
    expect(clearedUndef.ok && clearedUndef.pathUpdate).toEqual({ op: "clear" });

    const setPath = restore({ name: "Notes", pageKind: "page", path: "pages/Notes.md", collapsed: true });
    expect(setPath.ok && setPath.pathUpdate).toEqual({ op: "set", path: "pages/Notes.md" });
    if (setPath.ok) {
      expect(setPath.target.path).toBe("pages/Notes.md");
      expect("collapsed" in setPath.target).toBe(false);
    }

    expect(restore({ pageKind: "page" })).toEqual({ ok: false, reason: "missing-identity" });
    expect(restore({ name: "Notes", pageKind: "page", path: 42 })).toEqual({ ok: false, reason: "invalid-path" });
  });

  it("preserves N1 operation semantics for capture commands and filter storage keys", () => {
    expect(operation("capture-typed", "Inbox")).toMatchObject({ pageKind: "page", followAdmitted: true });
    expect(operation("capture-computed", "exports")).toMatchObject({ pageKind: "page", followAdmitted: false });
    expect(operation("capture-legacy-journal", "Jan 2nd, 2026")).toMatchObject({ pageKind: "journal", followAdmitted: false });

    expect(filters("Alpha", false).storageKey).toBe("Alpha");
    expect(filters("Alpha", true).storageKey).toBe("unlinked\0Alpha");
  });

  it("keeps placement port, read adoption, slot matching, and Guide fallback coherent", () => {
    const placed: unknown[] = [];
    open(fromGuide("Tine Guide"), "tab", {
      place: (resolved, where) => { placed.push([resolved, where]); },
    });
    expect(placed).toEqual([[expect.objectContaining({ name: "Tine-guide/Tine Guide", pageKind: "page" }), "tab"]]);

    const exact = fromFile("pages/Alpha.md", "Alpha", "page");
    expect(matches({ name: "Alpha", kind: "page", id: "pages/Alpha.md" }, exact)).toBe(true);
    expect(matches({ name: "Alpha", kind: "page", id: "pages/Other.md" }, exact)).toBe(false);

    const adopted = adopt(exact, {
      id: "pages/Alpha.md", name: "Alpha", title: "Alpha", kind: "page", pre_block: null, blocks: [],
    });
    expect("kind" in adopted && adopted.kind === "page").toBe(true);
    expect(adopt(exact, {
      id: "pages/Other.md", name: "Other", title: "Other", kind: "page", pre_block: null, blocks: [],
    })).toEqual({ kind: "refused", reason: "path-mismatch" });

    expect(adoptsPathRead(
      { kind: "page", name: "Alpha", pageKind: "page", path: "pages/alpha.md" },
      { id: "pages/Alpha.md", name: "Alpha", title: "Alpha", kind: "page", pre_block: null, blocks: [] },
    )).toBe(true);

    expect(presentPageRead("Alpha", { id: "pages/Alpha.md" }, () => ({ id: "guide" }))).toEqual({ id: "pages/Alpha.md" });
    expect(presentPageRead("Alpha", null, () => ({ id: "guide" }))).toEqual({ id: "guide" });

    expect(externalReloadPath({ name: "Alpha", path: "pages/Alpha.md" }, "Alpha", { day: 20261102 }, false)).toBe("pages/Alpha.md");
    expect(externalReloadPath({ name: "Alpha", path: "pages/Alpha.md" }, "Alpha", {}, false)).toBeNull();
    expect(externalReloadPath({ name: "Alpha", path: "pages/Alpha.md" }, "Alpha", {}, true)).toBe("pages/Alpha.md");

    expect(names.isGuide(fromGuide("Intro").name)).toBe(true);
    expect(fromNamedPage("Welcome").pageKind).toBe("page");
    expect(fromJournalTitle("Oct 26th, 2026").pageKind).toBe("journal");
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
    const hl = highlight("paper_1");
    expect(hl.pageName).toBe("hls__paper_1");
    expect(hl.asset).toBe("paper_1");
    expect(parseHighlight("hls__paper_1")?.asset).toBe("paper_1");
    expect(parseHighlight("regular")).toBeNull();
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
