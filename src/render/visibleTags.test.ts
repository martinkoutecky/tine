import { expect, it } from "vitest";
import { parseBlock, visibleTagsOf } from "../text/parse";

const blockLines: readonly (readonly [string, string, string?, (readonly string[])?])[] = [
  ["plain", "Plain text"],
  ["task", "TODO [#A] Do it"],
  ["heading", "## Heading", "** Heading"],
  ["page link", "go [[Page]]"],
  ["labelled link", "go [Label](https://example.test/a)", "go [[https://example.test/a][Label]]"],
  ["URL", "go https://example.test/a"],
  ["tag", "go #work", undefined, ["work"]],
  ["bracketed tag", "go #[[work item]]", undefined, ["work item"]],
  ["nested reference", "go [[one [[two]]]]"],
  ["block reference", "go ((00000000-0000-4000-8000-000000000001))"],
  ["embed", "{{embed ((00000000-0000-4000-8000-000000000001))}}"],
  ["macro", "before {{cloze hide}}"],
  ["query", "{{query (task TODO)}}", "#+BEGIN_QUERY\n{:query []}\n#+END_QUERY"],
  ["code", "before `let x = 1`", "before ~let x = 1~"],
  ["math", "before $x+y$"],
  ["bold and italic", "before **bold** *italic*", "before *bold* /italic/"],
  ["strikethrough", "before ~~strike~~", "before +strike+"],
  ["highlight", "before ==highlight=="],
  ["footnote", "before [^one]", "before [fn:one]"],
  ["HTML", "before <span>raw</span>"],
  ["image", "![alt](image.png)", "[[file:image.png]]"],
  ["property", "custom:: value", ":PROPERTIES:\n:CUSTOM: value\n:END:"],
  ["drawer", "body\n:PROPERTIES:\n:CUSTOM: value\n:END:"],
  ["collapsed property", "collapsed:: true", ":PROPERTIES:\n:collapsed: true\n:END:"],
  ["ID property", "id:: 00000000-0000-4000-8000-000000000001", ":PROPERTIES:\n:id: 00000000-0000-4000-8000-000000000001\n:END:"],
  ["quote", "> quote", "#+BEGIN_QUOTE\nquote\n#+END_QUOTE"],
  ["fence", "```js\ncode\n```", "#+BEGIN_SRC js\ncode\n#+END_SRC"],
  ["empty", ""],
  ["whitespace", "  \t "],
  ["long line", "0123456789".repeat(40)],
  ["multiple lines", "first\nsecond #tag\nthird", undefined, ["tag"]],
  ["right-to-left", "עברית"],
  ["leading neutral", "123 — العربية English"],
  ["leading link", "[[English]] العربية"],
  ["leading emoji", "😀 العربية English"],
  ["mixed direction across lines", "[[English]]\nالعربية"],
  ["direction mark", "\u200f English"],
];

const cases = blockLines.map(([label, md, org = md, names = []]) => ({ label, md, org, names }));
it.each(cases)("reads visible tags in $label in Markdown and Org", ({ md, org, names }) => {
  expect(visibleTagsOf(parseBlock(md, false)).map(([name]) => name)).toEqual(names);
  expect(visibleTagsOf(parseBlock(org, true)).map(([name]) => name)).toEqual(names);
});

it.each([
  ["md", "before `#literal`", []],
  ["md", "custom:: #property", []],
  ["md", "😀 **#Équipe** #[[multi word]] #Équipe", ["multi word", "Équipe"]],
  ["md", "[a #link](https://example.test/) #tail", ["tail"]],
  ["md", "^[note] [^one]\n[^one]: note #ship", ["ship"]],
  ["org", "Heading :alpha:beta:", ["alpha", "beta"]],
  ["org", "before ~#literal~", []],
] as const)("%s %j gives visible tag names in visit order", (format, raw, names) => {
  expect(visibleTagsOf(parseBlock(raw, format === "org")).map(([name]) => name)).toEqual(names);
});

it("reports raw UTF-8 spans across the parsed runs", () => {
  const raw = "  😀 #Équipe #[[multi word]]\nnext #Équipe";
  const bytes = new TextEncoder().encode(raw);
  const tags = visibleTagsOf(parseBlock(raw, false));
  expect(tags.map(([name, span]) => [
    name,
    span && new TextDecoder().decode(bytes.slice(...span)),
  ])).toEqual([
    ["Équipe", "#Équipe"],
    ["multi word", "#[[multi word]]"],
    ["Équipe", "#Équipe"],
  ]);
});
