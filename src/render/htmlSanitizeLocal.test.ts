// @vitest-environment jsdom
import { describe, it, expect } from "vitest";
import { rawHtmlLocalImagePath } from "../names";
import { rawHtmlPresentation } from "./htmlSanitize";

/** Paths for exactly the sanitized image sequence (the DOM owner of presentation). */
const rawHtmlLocalImages = (text: string): (string | null)[] => rawHtmlPresentation(text).localImages;

describe("rawHtmlLocalImagePath — classify a raw-HTML <img> src", () => {
  it("web / data / blob URLs are not local", () => {
    expect(rawHtmlLocalImagePath("https://x.com/a.png")).toBeNull();
    expect(rawHtmlLocalImagePath("http://x.com/a.png")).toBeNull();
    expect(rawHtmlLocalImagePath("data:image/png;base64,AAAA")).toBeNull();
    expect(rawHtmlLocalImagePath("blob:abcd")).toBeNull();
  });
  it("relative and protocol-relative paths are not local (nothing to resolve against)", () => {
    expect(rawHtmlLocalImagePath("img/rel.png")).toBeNull();
    expect(rawHtmlLocalImagePath("//host/share/a.png")).toBeNull();
  });
  it("absolute unix paths", () => {
    expect(rawHtmlLocalImagePath("/home/m/a.png")).toBe("/home/m/a.png");
  });
  it("file:// URLs are stripped to a filesystem path", () => {
    expect(rawHtmlLocalImagePath("file:///home/m/a.png")).toBe("/home/m/a.png");
  });
  it("percent-encoding is decoded", () => {
    expect(rawHtmlLocalImagePath("file:///home/m/a%20b.png")).toBe("/home/m/a b.png");
  });
  it("windows drive + UNC paths", () => {
    expect(rawHtmlLocalImagePath("C:\\pics\\a.png")).toBe("C:\\pics\\a.png");
    expect(rawHtmlLocalImagePath("file:///C:/pics/a.png")).toBe("C:/pics/a.png");
    expect(rawHtmlLocalImagePath("\\\\host\\share\\a.png")).toBe("\\\\host\\share\\a.png");
  });
});

describe("rawHtmlLocalImages — aligns 1:1 with <img> document order", () => {
  it("mixes external and local, preserving order and nulls", () => {
    const text = '<img src="https://x/a.png"/> mid <img src="/home/m/b.png"/> end <img src="data:image/png;base64,Z"/>';
    expect(rawHtmlLocalImages(text)).toEqual([null, "/home/m/b.png", null]);
  });
  it("no <img> → empty", () => {
    expect(rawHtmlLocalImages("<ins>x</ins> and <kbd>C</kbd>")).toEqual([]);
  });
  it("single-quoted and unquoted srcs", () => {
    expect(rawHtmlLocalImages("<img src='/a/b.png'>")).toEqual(["/a/b.png"]);
    expect(rawHtmlLocalImages("<img src=/a/b.png>")).toEqual(["/a/b.png"]);
  });
});

it("D29: comments and quoted attribute delimiters cannot redirect local images", () => {
  expect(rawHtmlLocalImages('<!-- <img src="/tmp/phantom.png"> --><img src="https://example.test/real.png">')).toEqual([null]);
  expect(rawHtmlLocalImages('<img title=">" src="/tmp/real.png">')).toEqual(["/tmp/real.png"]);
});
