// A macro is drawn by its exact name, and the picture and size of an {{img}}
// macro are its arguments as the parser split them.
import { beforeAll, describe, expect, it } from "vitest";
import { render } from "solid-js/web";
import { initParser } from "../text/parse";
import { InlineText } from "./inline";
import { AncestorCrumb } from "./AncestorCrumb";
import { renderedBlockText } from "./renderedText";

const PLAIN = { typographicGlyphs: false, stripLinks: false, removeTags: false, removeProperties: false };

beforeAll(() => initParser());

function draw(text: string) {
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <InlineText text={text} />, host);
  const img = host.querySelector("img");
  const out = {
    src: decodeURI(img?.getAttribute("src") ?? ""),
    width: (host.querySelector(".inline-image-wrap") as HTMLElement | null)?.style.width ?? "",
    height: img?.style.height ?? "",
  };
  dispose();
  host.remove();
  return out;
}

describe("{{img}}", () => {
  it.each([
    ["{{img https://example.com/a.png, 200}}", "https://example.com/a.png", "200px", ""],
    ["{{img https://example.com/a b.png, 200}}", "https://example.com/a b.png", "200px", ""],
    ["{{img https://example.com/a.png, 200, 100}}", "https://example.com/a.png", "200px", "100px"],
    ["{{img https://example.com/a.png 100 80}}", "https://example.com/a.png", "100px", "80px"],
  ])("%s", (text, src, width, height) => {
    expect(draw(text)).toEqual({ src, width, height });
  });
});

describe("an unknown macro is drawn as written", () => {
  it.each(["{{Embed [[Page]]}}", "{{embed-x [[Page]]}}", "{{embed[[Page]]}}"])("%s", text => {
    const host = document.createElement("div");
    const dispose = render(() => <InlineText text={text} />, host);
    expect(host.querySelector("span.macro")?.textContent).toBe(text);
    dispose();
  });
});

// A line already taken out of its block is not read as a block again.
describe("a trail or preview line keeps the hashes its block shows", () => {
  const shows = (view: () => unknown) => {
    const host = document.createElement("div");
    const dispose = render(view as () => Element, host);
    const text = host.textContent;
    dispose();
    return text;
  };
  it.each([
    ["TODO ## foo", "## foo"],
    ["#\t## Example", "## Example"],
    ["# ## Example", "## Example"],
    ["## foo", "foo"],
    ["status:: open\n## Results", "Results"],
  ])("the trail of %j", (raw, want) => {
    expect(shows(() => <AncestorCrumb id="a" raw={raw} />)).toBe(want);
  });
  it.each(["## foo", "TODO TODO buy", "> quoted"])("the line %j is drawn as written", text => {
    expect(shows(() => <InlineText text={text} />)).toBe(text);
  });
  it("Find reads a property value as the row draws it", () => {
    expect(renderedBlockText("x\nnote:: ## **a**", "md", PLAIN, "find").text).toContain("## a");
  });
});

describe("Replace writes a PDF mark that starts with a heading", () => {
  it.each(["## ", "#\t", ""])("%j", hashes => {
    const raw = `${hashes}needle here\nls-type:: annotation\nhl-page:: 3`;
    for (const output of ["find", "pieces"] as const) {
      const found = renderedBlockText(raw, "md", PLAIN, output);
      expect(found.text).toBe("needle here");
    }
    const [piece] = renderedBlockText(raw, "md", PLAIN, "pieces").pieces;
    expect([piece.write, piece.span]).toEqual(["any", [hashes.length, hashes.length + "needle here".length]]);
  });
});
