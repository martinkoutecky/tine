import { beforeAll, expect, it, vi } from "vitest";
import * as wasm from "./interface/wasm/lsdoc_wasm.js";
import { initParser } from "./text/parse";
import { iconImage, PAGE_ICON_PROPERTIES, PAGE_ICON_PROPERTY } from "./pageIconImage";
import { isStaticIconImage } from "./staticImage";

beforeAll(initParser);

it.each([7, 8])("validates the page-icon envelope for mode %i", mode => {
  const bind = wasm.local_target_json;
  const value = "../assets/null.png";
  const owner = "pages/A.org";
  for (const origin of [0, 1, 2, 3, 4, 5, 7, 999]) {
    expect(bind(mode, value, undefined, owner, origin)).toBe("null");
  }
  for (const page of [undefined, ""]) expect(bind(mode, value, undefined, page, 6)).toBe("null");
  for (const protocol of ["", "file"]) expect(bind(mode, value, protocol, owner, 6)).toBe("null");
  expect(bind(9, value, undefined, owner, 6)).toBe("null");
  expect(bind(mode, value, undefined, "pages/A.md", 6)).toBe(mode === 8 ? "null" : "null.png");
  expect(bind(mode, "file:" + value, undefined, owner, 6)).toBe(mode === 8 ? "null.png" : "");
  for (const token of ["", "../assets/%00.png", "../assets/\0.png", "../assets/%zz.jpg"]) {
    expect(bind(mode, token, undefined, owner, 6)).toBe("");
  }
});

it("keeps image syntax separate from refusal and binds once per eligible icon", () => {
  const format = vi.spyOn(wasm, "page_file_format");
  const parse = vi.spyOn(wasm, "parse_inline_json");
  const bind = vi.spyOn(wasm, "local_target_json");
  try {
    expect(iconImage("🚩", "A.md")).toBeNull();
    expect([format, parse, bind].map(f => f.mock.calls.length)).toEqual([0, 0, 0]);
    expect(iconImage("![](../assets/x.png)", "")).toEqual({ rel: null });
    expect(iconImage("![](https://example.com/x.png)", "A.md")).toEqual({ rel: null });
    expect([format, parse, bind].map(f => f.mock.calls.length)).toEqual([2, 2, 0]);
    expect(iconImage("![](../assets/x.png)", "A.md")).toEqual({ rel: null });
    expect(iconImage("![](../assets/x.png)", "pages/A.md")).toEqual({ rel: "x.png" });
    expect([format, parse, bind].map(f => f.mock.calls.length)).toEqual([4, 4, 2]);
  } finally {
    vi.restoreAllMocks();
  }
});

it("propagates traps and rejects invalid icon replies", () => {
  const read = () => iconImage("![](../assets/A.png)", "pages/A.md");
  const bind = vi.spyOn(wasm, "local_target_json");
  try {
    const trap = new WebAssembly.RuntimeError("test");
    bind.mockImplementationOnce(() => { throw trap; });
    expect(read).toThrow(trap);
    for (const invalid of ["null", null, undefined, 123]) {
      bind.mockReturnValueOnce(invalid as string);
      expect(read).toThrow("invalid icon request");
    }
  } finally {
    bind.mockRestore();
  }
});
// D-20261018-IC1: `tine.icon::` is the property Tine writes and documents; OG-compatible `icon::` is the fallback.
it("uses the shared property policy", () => {
  expect(PAGE_ICON_PROPERTY).toBe("tine.icon");
  expect(PAGE_ICON_PROPERTIES).toEqual(["tine.icon", "icon"]);
});
it.each([
  ["![](https://example.com/a.png)", "pages/A.md", true],
  ["![](../images/a.gif)", "pages/A.md", true],
  ["![](../assets/a.png)", "", true],
  ["[[file:https://example.com/a.png]]", "pages/A.org", true],
  ["[[../images/a.gif]]", "pages/A.org", true],
  ["[[Page]]", "pages/A.org", false],
  ["[label](../assets/a.png)", "pages/A.md", false],
  ["🚩", "pages/A.md", false],
  ["AB", "pages/A.md", false],
])("classifies %s independently of asset eligibility", (value, owner, image) => {
  expect(!!iconImage(value, owner)).toBe(image);
});
it.each([
  ["![](../assets/logo.png)", "pages/A.md", "logo.png"],
  ['![](../assets/logo.JPG){:width "90%" :height "9999"}', "pages/A.md", "logo.JPG"],
  ["![](../../assets/sub/a.JpEg)", "pages/nested/A.md", "sub/a.JpEg"],
  ["![](assets/logo.png)", "A.md", "logo.png"],
  ["![](../assets/a%20b.png)", "pages/A.md", "a b.png"],
  ["[[file:../assets/logo.png]]", "pages/A.org", "logo.png"],
  ["[[../assets/logo.png]]", "pages/A.org", "logo.png"],
])("accepts parser-owned assets link %s", (value, owner, expected) => {
  expect(iconImage(value, owner)?.rel ?? null).toBe(expected);
});
it.each([
  "![](../logo.png)", "![](../images/logo.png)", "![](../../assets/logo.png)",
  "![](../assets/../../logo.png)", "![](../assets/%2e%2e/logo.png)",
  "![](https://example.com/assets/logo.png)", "![](//example.com/assets/logo.png)",
  "![](data:image/png;base64,AAAA)", "![](file:../assets/logo.png)",
  "![](custom:../assets/logo.png)", "![](/assets/logo.png)",
  "![](../assets/a.gif)", "![](../assets/a.svg)", "![](../assets/a.webp)",
  "![](../assets/a.png?x=1)", "![](../assets/a.png#fragment)",
  "[label](../assets/a.png)", "`![](../assets/a.png)`", "text ![](../assets/a.png)",
  "![](../assets/a.png) ![](../assets/b.png)", "🚩", "AB", "",
  "[[file:https://example.com/assets/logo.png]]",
  "[[file:../assets/logo.png]]", "[[../assets/logo.png]]",
  "![](../assets/%ZZ.png)",
])("refuses %s without transport access", value => {
  expect(iconImage(value, "pages/A.md")?.rel ?? null).toBeNull();
});
const png = Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aFOkAAAAASUVORK5CYII="), c => c.charCodeAt(0));
it("permits static PNG/JPEG bytes and refuses animation and disguised formats", () => {
  expect(isStaticIconImage(png)).toBe(true);
  expect(isStaticIconImage(new Uint8Array([255, 216, 255, 224]))).toBe(true);
  const animated = new Uint8Array(png.length + 12);
  animated.set(png.subarray(0, 33));
  animated.set([0, 0, 0, 0, 97, 99, 84, 76, 0, 0, 0, 0], 33);
  animated.set(png.subarray(33), 45);
  expect(isStaticIconImage(animated)).toBe(false);
  expect(isStaticIconImage(png.subarray(0, 32))).toBe(false);
  expect(isStaticIconImage(new TextEncoder().encode("GIF89a"))).toBe(false);
  expect(isStaticIconImage(new TextEncoder().encode("<svg/>"))).toBe(false);
});
