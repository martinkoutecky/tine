// A save puts the file's title lines in place of the typed ones and changes no other byte (`withTitleLines`).
import { beforeAll, describe, expect, it } from "vitest";
import { initParser } from "./parse";
import { withTitleLines } from "./properties";

beforeAll(async () => { await initParser(); });

describe("withTitleLines", () => {
  it.each<[string, "md" | "org", string, string, string]>([
    ["changed in its place", "md", "x:: y\ntitle:: New\nz:: 1", "title:: Old\nx:: y", "x:: y\ntitle:: Old\nz:: 1"],
    ["typed where there was none", "md", "x:: y\ntitle:: New\n\nprose", "", "x:: y\n\nprose"],
    ["the only line, where there was none", "md", "title:: New", "x:: y", ""],
    ["removed from the end", "md", "x:: y", "x:: y\ntitle:: Old", "x:: y\ntitle:: Old"],
    ["removed from the start", "md", "x:: y", "title:: Old\nx:: y", "title:: Old\nx:: y"],
    ["removed with all else", "md", "", "x:: y\ntitle:: Old", "title:: Old"],
    ["one of two lines changed", "md", "title:: Earlier\ntitle:: Né\nx:: ü", "title:: Earlier\ntitle:: Old", "title:: Earlier\ntitle:: Old\nx:: ü"],
    ["one of two lines removed", "md", "title:: Old\nx:: y", "title:: Earlier\nx:: y\ntitle:: Old", "title:: Earlier\nx:: y\ntitle:: Old"],
    ["typed twice", "md", "title:: A\nx:: y\ntitle:: B", "TITLE:: Old", "TITLE:: Old\nx:: y\n"],
    ["with the header's own line ends", "md", "x:: y\r\ntitle:: New\r\nz:: 1", "title:: Old\n", "x:: y\r\ntitle:: Old\r\nz:: 1"],
    ["Org", "org", "#+title: New\n#+x: y\n", "#+x: y\n#+title: Old\n", "#+title: Old\n#+x: y\n"],
    ["Org, both lines", "org", "#+title: New\n#+title: New\n", "#+title: A\n#+title: B\n", "#+title: A\n#+title: B\n"],
    ["Org drawer that is gone", "org", "#+x: y\n", ":PROPERTIES:\n:title: Old\n:END:\n#+x: y\n", "#+title: Old\n#+x: y\n"],
  ])("%s (%s)", (_, format, typed, file, sent) => {
    expect(withTitleLines(typed, file, format)).toBe(sent);
  });
});
