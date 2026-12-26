// A macro is drawn by its exact name, and the picture and size of an {{img}}
// macro are its arguments as the parser split them.
import { beforeAll, describe, expect, it } from "vitest";
import { render } from "solid-js/web";
import { initParser } from "../text/parse";
import { InlineText } from "./inline";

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
