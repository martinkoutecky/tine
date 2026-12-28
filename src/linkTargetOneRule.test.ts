// The scheme route has one rule, in core (crates/tine-index/src/link_scheme.rs);
// the TypeScript policy only names its answers. The media kind has one
// classifier, src/media.ts (wasm-free, so a stored asset's reference never
// waits on the parser); the link-target owner answers no media kind.
import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { parseBlock } from "./text/parse";
import { anchorDecision, linkOpening, linkScheme, localTarget, previewResourceDecision, rememberableLinkScheme } from "./names";
import { mediaMime } from "./media";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const source = (name: string) => readFileSync(path.join(root, name), "utf8");

describe("one local asset owner", () => {
  it("keeps raw requests and AssetName casts in the typed door", () => {
    const files = readdirSync(path.join(root, "src"), { recursive: true, encoding: "utf8" });
    for (const file of files) {
      if (!/\.tsx?$/.test(file) || /\.test\.|\.d\.ts$|lsdoc_wasm_bytes/.test(file) || file === "names/link.ts") continue;
      expect(source(path.join("src", file)), file).not.toMatch(/\blocal_target_json\b|\bas\s+AssetName\b/);
    }
  });

  it("leaves icon path interpretation to core and macro addresses to dispatch", () => {
    const pathRule = /\bdecodeURI(?:Component)?\b|\.pop\(|\.split\(["']\/|["'](?:file:|assets|png|jpe?g)["']|\.lastIndexOf\(["']\./;
    for (const file of ["src/pageIconImage.ts", "src/render/PageIcon.tsx", "src/names/link.ts"]) {
      expect(source(file), file).not.toMatch(pathRule);
    }
    const inline = source("src/render/inline.tsx");
    const drawing = inline.match(/function \w+\(parts: string\[\], source: MediaSource,[\s\S]*?\n\}/)?.[0];
    expect(drawing).toMatch(/const \[\s*,/);
    expect(drawing).not.toMatch(/\blocalTarget\b|\[0\]|\.shift\(|new URL\(/);
  });
});

describe("one media classifier", () => {
  it("is Rust media_mime via MEDIA_MIME; media.ts and link target keep no extension tables", () => {
    expect(source("src/media.ts")).not.toMatch(/IMAGE_EXTS|VIDEO_EXTS|AUDIO_EXTS|\bfunction mediaKind\b/);
    expect(source("src/media.ts")).toMatch(/MEDIA_MIME/);
    const owner = source("crates/tine-names/src/link/target.rs");
    for (const own of [/MEDIA_EXTS/, /fn media_kind/, /fn media_inventory/, /enum Media\b/]) expect(owner).not.toMatch(own);
    expect(source("crates/lsdoc-wasm/src/lib.rs")).not.toMatch(/media_inventory/);
  });

  it("the owner answers no media kind, so it cannot disagree with the renderer's", () => {
    const link = JSON.stringify(parseBlock("![x](https://example.test/clip.mKv)", false)).match(/"url":(\{[^}]*\})/);
    const answer = localTarget({ url: JSON.parse(link![1]) }, "md-embed");
    expect(answer).not.toHaveProperty("media");
    expect(answer.route.kind).toBe("web");
    const url = "https://example.test/clip.mKv?x=1#play";
    expect(localTarget({ text: url }, "md-embed").route).toEqual({ kind: "web", path: "https://example.test/clip.mKv", url });
    expect(mediaMime("https://example.test/clip.mKv")).toBe("video/x-matroska");
  });
});

describe("one scheme-route rule", () => {
  it("src/names/link.ts parses no scheme and lists no route of its own", () => {
    const policy = source("src/names/link.ts");
    for (const own of [/["'](?:https?|mailto|data)["']/, /\\u0000/, /\.exec\(/, /\[a-z\]\):/]) {
      expect(policy).not.toMatch(own);
    }
  });

  it("names core's answers", () => {
    expect(anchorDecision(" \tHTTPS://x")).toBe("web");
    expect(anchorDecision("mailto:a@b")).toBe("mail");
    expect(anchorDecision("C:/x")).toBe("drive");
    expect(anchorDecision("tel:1")).toBe("defer");
    expect(anchorDecision("java\nscript:alert(1)")).toBe("drop");
    expect(anchorDecision("j ava script:x")).toBe("drop");
    expect(anchorDecision(" file:/x")).toBe("file");
    expect(anchorDecision("docs/a.png")).toBe("relative");
    expect(linkScheme("C:/x")).toBeNull();
    expect(linkScheme(" TEL:1")).toBe("tel");
    expect(previewResourceDecision("data:image/png;base64,x")).toBe("browser");
    expect(previewResourceDecision("C:/x.png")).toBe("local-candidate");
    expect(previewResourceDecision("tel:1")).toBe("drop");
    expect(["zotero", "http", "mailto", "file", "tine", "javascript"].map(rememberableLinkScheme))
      .toEqual([true, false, false, false, false, false]);
  });

  it("answers how a link opens in one place", () => {
    expect(linkOpening("https://x")).toEqual({ kind: "open" });
    expect(linkOpening("mailto:a@b")).toEqual({ kind: "open" });
    expect(linkOpening("tine://x")).toEqual({ kind: "open" });
    expect(linkOpening("docs/a.png")).toEqual({ kind: "open" });
    expect(linkOpening(" file:/x")).toEqual({ kind: "file" });
    expect(linkOpening("Zotero://x")).toEqual({ kind: "ask", scheme: "zotero" });
    expect(linkOpening("javascript:alert(1)")).toEqual({ kind: "refused", scheme: "javascript" });
    expect(linkOpening("j ava script:x")).toEqual({ kind: "refused", scheme: null });
  });

  it("reads only the bounded prefix: long inputs keep their answer", () => {
    const query = "q=" + "a".repeat(20_000);
    expect(anchorDecision(`https://example.test/x?${query}`)).toBe("web");
    expect(previewResourceDecision(`data:image/png;base64,${"A".repeat(20_000)}`)).toBe("browser");
    expect(anchorDecision(`docs/a b.pdf?${query}`)).toBe("relative");
    expect(linkScheme(`zotero://select/${query}`)).toBe("zotero");
    // Undecided within the bound (a scheme hidden past it): refused, never opened.
    expect(anchorDecision(`${" ".repeat(600)}javascript:alert(1)`)).toBe("drop");
    expect(previewResourceDecision(`${" ".repeat(600)}javascript:alert(1)`)).toBe("drop");
  });
});
