import { describe, it, expect, vi } from "vitest";
import {
  mediaMime,
  assetMarkdown,
  assetFileName,
  captureAssetFileName,
  recordingExt,
  formatAssetName,
} from "./media";
import { DEFAULT_ASSET_NAME_FORMAT, STAMPED_ASSET_NAME_FORMAT } from "./prefs/assetSettings";

describe("media helpers", () => {
  it("mediaMime by extension from the single Rust table (case-insensitive, literal punctuation)", () => {
    expect(mediaMime("a.png")).toBe("image/png");
    expect(mediaMime("../assets/clip.MP4")).toBe("video/mp4");
    expect(mediaMime("voice.m4a")).toBe("audio/mp4");
    expect(mediaMime("doc.pdf")).toBe("application/octet-stream");
    expect(mediaMime("../assets/x?1.webm")).toBe("video/webm");
    expect(mediaMime("plain")).toBe("application/octet-stream");
    expect(mediaMime("favicon.ico")).toBe("image/x-icon");
    expect(mediaMime("anim.apng")).toBe("image/apng");
    expect(mediaMime("old.flv")).toBe("video/x-flv");
    expect(mediaMime("old.avi")).toBe("video/x-msvideo");
    expect(mediaMime("old.wma")).toBe("audio/x-ms-wma");
  });

  it("classifies double-extension diagram assets by their LAST extension (GH #38)", () => {
    // A convention-named editable SVG is an image (its last ext is .svg), so it
    // renders through the normal image pipeline.
    expect(mediaMime("../assets/flow.drawio.svg")).toBe("image/svg+xml");
    expect(mediaMime("sketch.excalidraw.svg")).toBe("image/svg+xml");
    expect(mediaMime("../assets/sketch.excalidraw.png")).toBe("image/png");
  });

  it("assetMarkdown: Logseq-compatible embeds for PDF and inline media", () => {
    expect(assetMarkdown("clip.mp4")).toBe("![](../assets/clip.mp4)");
    expect(assetMarkdown("song.mp3")).toBe("![](../assets/song.mp3)");
    expect(assetMarkdown("pic.png")).toBe("![](../assets/pic.png)");
    expect(assetMarkdown("paper.pdf")).toBe("![paper.pdf](../assets/paper.pdf)");
    expect(assetMarkdown("old.flv")).toBe("![](../assets/old.flv)");
    expect(assetMarkdown("old.avi")).toBe("![](../assets/old.avi)");
    expect(assetMarkdown("old.wma")).toBe("![](../assets/old.wma)");
    expect(assetMarkdown("a.ico")).toBe("[a.ico](../assets/a.ico)");
    expect(assetMarkdown("a.ico", { format: "org" })).toBe("[[../assets/a.ico][a.ico]]");
    expect(assetMarkdown("a.apng")).toBe("[a.apng](../assets/a.apng)");
    expect(assetMarkdown("a.apng", { format: "org" })).toBe("[[../assets/a.apng][a.apng]]");
  });

  it("assetMarkdown: keeps the original PDF label when a template renames the stored file", () => {
    expect(assetMarkdown("20300102-paper.pdf", {
      label: "Research paper.pdf",
      pagePath: "pages/Reading.md",
      format: "md",
    })).toBe("![Research paper.pdf](../assets/20300102-paper.pdf)");
  });

  it("assetMarkdown: resolves nested page paths and emits OG-compatible Org links", () => {
    expect(assetMarkdown("20300102-paper.pdf", {
      label: "Research paper.pdf",
      pagePath: "pages/projects/Reading.org",
      format: "org",
    })).toBe("[[../../assets/20300102-paper.pdf][Research paper.pdf]]");
  });

  it("assetFileName: default = plain (sanitized) original name; paste → stamp.png", () => {
    // Default template is %assetname.%ext (the bare original name), ext case kept.
    expect(assetFileName("My Holiday Clip.MP4")).toBe("My_Holiday_Clip.MP4");
    expect(assetFileName("a/b%c.png")).toBe("a_b_c.png");
    expect(assetFileName("draft [final](1)?.pdf")).toBe("draft_final_1.pdf");
    expect(assetFileName()).toMatch(/^\d{8}-\d{6}-\d{3}-\d+\.png$/); // paste has no name → unique stamp
    expect(assetFileName("noext")).toBe("noext");
  });

  it("captureAssetFileName: paste-style unique stem with the real capture ext", () => {
    vi.useFakeTimers();
    try {
      vi.setSystemTime(new Date(2030, 0, 2, 3, 4, 5, 6));
      const first = captureAssetFileName("jpg");
      const second = captureAssetFileName("jpg");
      // yyyymmdd- timestamp stem, real ext, counter uniqueness
      expect(first).toMatch(/^20300102-030405-006-\d+\.jpg$/);
      expect(second).toMatch(/^20300102-030405-006-\d+\.jpg$/);
      expect(second).not.toBe(first);
      // empty/dot-prefixed ext is sanitized (leading dots stripped, lowercased)
      expect(captureAssetFileName(".JPG")).toMatch(/-\d+\.jpg$/);
      expect(captureAssetFileName("")).toMatch(/-\d+\.bin$/);
      // COMPOUND extension (drawio's editable SVG) must survive intact — the name
      // has to end in `.drawio.svg` or the "Edit in draw.io" affordance is lost,
      // and the unique stem must prevent the backend de-dup from mangling it to
      // `.drawio_1.svg` (GH #38 regression).
      const d1 = captureAssetFileName("drawio.svg");
      const d2 = captureAssetFileName("drawio.svg");
      expect(d1).toMatch(/^20300102-030405-006-\d+\.drawio\.svg$/);
      expect(d2).not.toBe(d1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("recordingExt: MediaRecorder mimeType → asset ext (codecs tail ignored)", () => {
    expect(recordingExt("audio/webm")).toBe("webm");
    expect(recordingExt("audio/webm;codecs=opus")).toBe("webm");
    expect(recordingExt("audio/ogg;codecs=opus")).toBe("ogg");
    expect(recordingExt("audio/mp4")).toBe("m4a");
    expect(recordingExt("")).toBe("webm"); // unknown/empty → webm default
  });

  it("assetFileName: clipboard paste names are unique within the same second", () => {
    vi.useFakeTimers();
    try {
      vi.setSystemTime(new Date(2030, 0, 2, 3, 4, 5, 6));
      const first = assetFileName();
      const second = assetFileName();
      expect(first).toMatch(/^20300102-030405-006-\d+\.png$/);
      expect(second).toMatch(/^20300102-030405-006-\d+\.png$/);
      expect(second).not.toBe(first);
    } finally {
      vi.useRealTimers();
    }
  });

  const D = new Date(2030, 0, 2, 3, 4, 5); // 2030-01-02 03:04:05 → every token distinct

  it("formatAssetName: default template = sanitized original name", () => {
    expect(formatAssetName(DEFAULT_ASSET_NAME_FORMAT, "Holiday Photo.JPG", D)).toBe("Holiday_Photo.JPG");
    // A paste (no original) → the %assetname falls back to a sortable stamp.
    expect(formatAssetName(DEFAULT_ASSET_NAME_FORMAT, undefined, D)).toBe("20300102-030405.png");
  });

  it("formatAssetName: stamped preset prefixes date+time", () => {
    expect(formatAssetName(STAMPED_ASSET_NAME_FORMAT, "Holiday Photo.JPG", D)).toBe(
      "20300102-030405-Holiday_Photo.JPG"
    );
  });

  it("formatAssetName: granular + combined tokens substitute", () => {
    expect(formatAssetName("%yyyy-%MM-%dd_%HH%mm%ss-%assetname.%ext", "cat.png", D)).toBe(
      "2030-01-02_030405-cat.png"
    );
    expect(formatAssetName("%yyyymmdd.%ext", "cat.png", D)).toBe("20300102.png");
    expect(formatAssetName("%yy", "cat.png", D)).toBe("30.png"); // omitted %ext → ext kept
  });

  it("formatAssetName: never drops the extension, sanitizes separators, no hidden/traversal", () => {
    // Template without %ext still keeps the real extension (else media won't render).
    expect(formatAssetName("%assetname", "movie.mp4", D)).toBe("movie.mp4");
    // No extension on the source → no extension forced.
    expect(formatAssetName("%assetname.%ext", "README", D)).toBe("README");
    // A path-traversal-ish source name can't yield separators, `..`, or a hidden
    // leading dot — it stays a single safe filename ending in the real extension.
    const danger = formatAssetName("%assetname.%ext", "../../etc/passwd.png", D);
    expect(danger).not.toMatch(/[/\\]/);
    expect(danger).not.toContain("..");
    expect(danger.startsWith(".")).toBe(false);
    expect(danger.endsWith(".png")).toBe(true);
  });
});

// Review 70ef2b668 F1: the extension folds ASCII only, as the Rust table reads it, so a
// Kelvin-sign `.mKv` is no video on insertion either (it never plays as one).
it("reads extensions with ASCII-only case folding, as the Rust MIME table", () => {
  expect(mediaMime("clip.MKV")).toBe(mediaMime("clip.mkv"));
  expect(mediaMime("clip.mkv")).toMatch(/^video\//);
  expect(mediaMime("clip.m\u212Av")).toBe("application/octet-stream");
});
