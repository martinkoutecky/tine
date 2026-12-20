import { beforeAll, describe, expect, it } from "vitest";
import { initParser } from "../text/parse";
import { renderedBlockText, type RenderedTextOptions } from "./renderedText";
import { exportOutline } from "./export/exportText";

beforeAll(async () => {
  await initParser();
});

const O: RenderedTextOptions = {
  typographicGlyphs: true,
  stripLinks: false,
  removeTags: false,
  removeProperties: false,
};
const REF_ID = "11111111-1111-4111-8111-111111111111";

describe("renderedBlockText", () => {
  it("drops markup markers and applies typographic glyphs", () => {
    expect(renderedBlockText("**bold** and a -> b -- c", "md", O)).toBe("bold and a → b – c");
    expect(renderedBlockText("**bold** and a -> b", "md", { ...O, typographicGlyphs: false })).toBe(
      "bold and a -> b",
    );
  });

  it("keeps visible link brackets, honors stripLinks, and uses aliases", () => {
    expect(renderedBlockText("see [[Foo Bar]]", "md", O)).toBe("see [[Foo Bar]]");
    expect(renderedBlockText("see [[Foo Bar]]", "md", { ...O, stripLinks: true })).toBe("see Foo Bar");
    expect(renderedBlockText("see [alias]([[Foo Bar]])", "md", O)).toBe("see alias");
    expect(renderedBlockText("go to [site](https://x.example)", "md", O)).toBe("go to site");
  });

  it("keeps #tags visibly, honors removeTags", () => {
    expect(renderedBlockText("a #tag here", "md", O)).toBe("a #tag here");
    expect(renderedBlockText("a #tag here", "md", { ...O, removeTags: true })).toBe("a  here");
  });

  it("prefixes marker/priority like the rendered chips and keeps multi-line bodies", () => {
    expect(renderedBlockText("TODO [#A] fix it\nsecond line", "md", O)).toBe("TODO [#A] fix it\nsecond line");
  });

  it("renders entities as unicode and code as its text", () => {
    expect(renderedBlockText("\\Delta and `x->y`", "md", O)).toBe("Δ and x->y");
  });

  it("keeps math delimiters and only unicode-converts trivial inline math when asked", () => {
    expect(renderedBlockText("Euler $x^2$ and $$y$$", "md", O)).toBe("Euler $x^2$ and $$y$$");
    expect(renderedBlockText("$$E=mc^2$$", "md", O)).toBe("$$\nE=mc^2\n$$");
    expect(renderedBlockText("Euler $E=mc^2$ and $\\frac{1}{2}$", "md", { ...O, mathAsUnicode: true })).toBe(
      "Euler E=mc² and $\\frac{1}{2}$",
    );
  });

  it("flattens tables to cell rows and honors removeProperties", () => {
    expect(renderedBlockText("|a|b|\n|-|-|\n|1|2|", "md", O)).toBe("a | b\n1 | 2");
    expect(renderedBlockText("text\nkey:: val", "md", O)).toBe("text\nkey:: val");
    expect(renderedBlockText("text\nkey:: val", "md", { ...O, removeProperties: true })).toBe("text");
  });

  it("keeps refs and macros byte-compatible when no resolvers are supplied", () => {
    expect(renderedBlockText(`see ((${REF_ID})) and {{poem red, blue}}`, "md", O)).toBe(
      `see ${REF_ID} and {{poem red, blue}}`,
    );
  });

  // GH #589 (master 34272cf6b): an unresolved reference reads as its source
  // text, as OG shows it; `(((uuid)))` parses as the id `(uuid` followed by `)`.
  it("renders an unresolved block ref as its full source text", () => {
    const miss: RenderedTextOptions = { ...O, resolveBlockRef: () => null };
    expect(renderedBlockText(`see ((${REF_ID}))`, "md", miss)).toBe(`see ((${REF_ID}))`);
    expect(renderedBlockText(`(((${REF_ID})))`, "md", miss)).toBe(`(((${REF_ID})))`);
  });

  it("resolves bare block refs to the referenced rendered first line", () => {
    expect(
      renderedBlockText(`see ((${REF_ID}))`, "md", {
        ...O,
        resolveBlockRef: (uuid) =>
          uuid === REF_ID ? { raw: "**Referenced** first line\nsecond line", format: "md" } : null,
      }),
    ).toBe("see Referenced first line");
  });

  it("can resolve bare block refs to the referenced full body", () => {
    expect(
      renderedBlockText(`see ((${REF_ID}))`, "md", {
        ...O,
        resolveBlockRefsFully: true,
        resolveBlockRef: (uuid) =>
          uuid === REF_ID ? { raw: "**Referenced** first line\nsecond line", format: "md" } : null,
      }),
    ).toBe("see Referenced first line\nsecond line");
  });

  it("keeps labeled block refs as labels and does not consult the resolver", () => {
    let calls = 0;
    expect(
      renderedBlockText(`see [chosen](((${REF_ID})))`, "md", {
        ...O,
        resolveBlockRef: () => {
          calls++;
          return { raw: "wrong", format: "md" };
        },
      }),
    ).toBe("see chosen");
    expect(calls).toBe(0);
  });

  it("resolves user macros to rendered expanded text", () => {
    expect(
      renderedBlockText("{{poem red, blue}}", "md", {
        ...O,
        resolveMacro: (name, args) =>
          name === "poem" ? { raw: `Roses are ${args[0]}, violets are ${args[1]}.`, format: "md" } : null,
      }),
    ).toBe("Roses are red, violets are blue.");
  });

  it("keeps built-in macro names literal when the resolver returns null", () => {
    expect(
      renderedBlockText("{{query (task TODO)}}", "md", {
        ...O,
        resolveMacro: () => null,
      }),
    ).toBe("{{query (task TODO)}}");
  });

  it("resolves provider macros from warmed text leaves", () => {
    expect(
      renderedBlockText("{{video https://example.test/v.mp4}}", "md", {
        ...O,
        resolveMacro: (name, args) =>
          name === "video" ? { raw: "", format: "md", text: args.join(", ") } : null,
      }),
    ).toBe("https://example.test/v.mp4");
  });

  it("bails to the fallback at the resolver recursion cap", () => {
    expect(
      renderedBlockText(`((${REF_ID}))`, "md", {
        ...O,
        resolveBlockRef: (uuid) => ({ raw: `((${uuid}))`, format: "md" }),
      }),
    ).toBe(REF_ID);
  });
});

describe("exportOutline rendered mode", () => {
  it("renders the forest with indentation, defaulting md", () => {
    const nodes = [
      { raw: "**parent** -> x", children: [{ raw: "child [[P]]", children: [] }] },
    ];
    const text = exportOutline(nodes, {
      content: "rendered",
      indent: "dashes",
      stripLinks: false,
      removeEmphasis: false,
      removeTags: false,
      removeProperties: false,
      newlineAfterBlock: false,
      typographicGlyphs: true,
    });
    expect(text).toBe("- parent → x\n\t- child [[P]]");
  });

  it("keeps rendered export unchanged for code languages, property order, key case, duplicates, and raw values (F1)", () => {
    const opts = {
      content: "rendered" as const,
      indent: "dashes" as const,
      stripLinks: false,
      removeEmphasis: false,
      removeTags: false,
      removeProperties: false,
      newlineAfterBlock: false,
      typographicGlyphs: false,
    };
    expect(exportOutline([{ raw: "code\n```js\nvar x\n```", children: [] }], opts)).toBe("- code\n  var x");
    expect(exportOutline([{ raw: "#+BEGIN_SRC python\nprint(1)\n#+END_SRC", format: "org", children: [] }], opts)).toBe("- print(1)");
    expect(exportOutline([{ raw: "title\nFoo_Bar:: x\na:: 1\na:: 2", children: [] }], opts)).toBe("- title\n  Foo_Bar:: x\n  a:: 1\n  a:: 2");
    expect(exportOutline([{ raw: "title\nkey:: [x](https://a.com) **b** ((uuid))", children: [] }], opts)).toBe("- title\n  key:: [x](https://a.com) **b** ((uuid))");
    expect(exportOutline([{ raw: "title\nkey:: v\n```js\nx\n```", children: [] }], opts)).toBe("- title\n  key:: v\n  x");
  });
});

describe("renderedBlockText pieces provenance invariant", () => {
  const FIND_OPTS = { typographicGlyphs: false, stripLinks: false, removeTags: false, removeProperties: false };

  it("concatenates piece texts to the exact rendered string across every AST shape", () => {
    const samples: [string, "md" | "org"][] = [
      ["TODO [#A] **bold** *em* `code` [lbl](https://x.test) [[Page]] #tag $x$", "md"],
      ["![alt](a.png) [ref](((6501f00a-0000-4000-8000-000000000001))) {{cloze hi}} <b>hi</b>", "md"],
      ["go <https://a.com> https://b.com https", "md"],
      ["- one\n  - nested\n    multi line\n- two", "md"],
      ["| a | b |\n|---|---|\n| c | d |", "md"],
      ["> [!NOTE] title\n> body line", "md"],
      ["line\nkey:: val\nsecret:: hidden\ncollapsed:: true", "md"],
      ["```js\nconst x = 1;\n```\nafter", "md"],
      ["$$\na + b\n$$\n---\nfoot[^1]\n[^1]: note", "md"],
      ["#+BEGIN_QUERY\n{:query [:find ?b]}\n#+END_QUERY", "md"],
      ["body =verb= ~code~ [[p]] [[https://a.com]] [[https://a.com][lbl]]\n:PROPERTIES:\n:note: val\n:END:", "org"],
    ];
    for (const [raw, format] of samples) {
      const opts = { ...FIND_OPTS, hiddenProperties: ["secret"] };
      const plain = renderedBlockText(raw, format, opts);
      const { text, pieces } = renderedBlockText(raw, format, opts, "pieces");
      expect(text, raw).toBe(plain);
      expect(pieces.map(p => p.text).join(""), raw).toBe(text);
      let pos = 0;
      for (const p of pieces) {
        expect(p.start, raw).toBe(pos);
        expect(p.end, raw).toBe(pos + p.text.length);
        pos = p.end;
      }
      expect(pos, raw).toBe(text.length);
    }
  });

  it("separates content write spans from coarse/chrome anchors and keeps targets non-writable (H1, R1)", () => {
    const { pieces: linkPieces } = renderedBlockText("a [lbl](https://x.test) b", "md", FIND_OPTS, "pieces");
    expect(linkPieces.find(p => p.text === "lbl")?.meta.kind).toBe("plain");
    const { pieces: urlPieces } = renderedBlockText("go <https://a.com> https://b.com https", "md", FIND_OPTS, "pieces");
    const autolink = urlPieces.find(p => p.text === "https://a.com");
    expect(autolink?.meta.kind).toBe("coarse");
    expect(autolink?.meta.kind === "coarse" && autolink.meta.writeSpan).toBeUndefined();
    const bare = urlPieces.find(p => p.text === "https://b.com");
    expect(bare?.meta.kind).toBe("coarse");
    expect(bare?.meta.kind === "coarse" && bare.meta.writeSpan).toBeUndefined();
    const { pieces: imgPieces } = renderedBlockText("![alt](a.png) plain", "md", FIND_OPTS, "pieces");
    const alt = imgPieces.find(p => p.text === "alt");
    expect(alt?.meta.kind).toBe("coarse");
    expect(alt?.meta.kind === "coarse" && alt.meta.writeSpan).toEqual([2, 5]);
    const { pieces: refPieces } = renderedBlockText("[lbl](((6501f00a-0000-4000-8000-000000000001))) plain", "md", FIND_OPTS, "pieces");
    const refLbl = refPieces.find(p => p.text === "lbl");
    expect(refLbl?.meta.kind).toBe("coarse");
    expect(refLbl?.meta.kind === "coarse" && refLbl.meta.writeSpan).toEqual([1, 4]);
    const { pieces: mathPieces } = renderedBlockText("a $needle$ b", "md", FIND_OPTS, "pieces");
    const mathBody = mathPieces.find(p => p.text === "$needle$");
    expect(mathBody?.meta.kind).toBe("coarse");
    expect(mathBody?.meta.kind === "coarse" && mathBody.meta.writeSpan).toBeUndefined();
    const { pieces: propPieces } = renderedBlockText("a\nkey:: val", "md", FIND_OPTS, "pieces");
    const propValue = propPieces.find(p => p.text === "val");
    expect(propValue?.meta).toEqual({ kind: "chrome", selector: ".block-properties .prop-value", writeSpan: [8, 11] });
    const { pieces: codePieces } = renderedBlockText("```js\nvar js\n```", "md", FIND_OPTS, "pieces");
    expect(codePieces.find(p => p.text === "js")).toBeUndefined();
    const codeBody = codePieces.find(p => p.text === "var js");
    expect(codeBody?.meta.kind === "coarse" && codeBody.meta.fallbackSelector).toBe("code");
    expect(codeBody?.meta.kind === "coarse" && codeBody.meta.writeSpan).toEqual([6, 12]);
    const { pieces: tagPieces } = renderedBlockText("#tag plain", "md", FIND_OPTS, "pieces");
    const tag = tagPieces.find(p => p.text === "tag");
    expect(tag?.meta.kind).toBe("coarse");
    expect(tag?.meta.kind === "coarse" && tag.meta.writeSpan).toBeUndefined();
    const { pieces: calloutPieces } = renderedBlockText("> [!NOTE] title\n> body", "md", FIND_OPTS, "pieces");
    expect(calloutPieces.find(p => p.text.includes("NOTE"))?.meta.kind).toBe("coarse");
    expect(calloutPieces.find(p => p.text === "body")?.meta.kind).toBe("plain");
    const { pieces: queryPieces } = renderedBlockText("#+BEGIN_QUERY\nneedle\n#+END_QUERY", "md", FIND_OPTS, "pieces");
    expect(queryPieces.every(p => p.meta.kind === "coarse" && !p.meta.writeSpan)).toBe(true);
  });
});
