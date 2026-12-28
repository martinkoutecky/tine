import { beforeAll, expect, it } from "vitest";
import { editBlock, initParser } from "../text/parse";
beforeAll(() => initParser());

type Case = [format: "md" | "org", raw: string, request: object, answer: string | { refused: string }];
const half = "a\ud83d", kept = "a\ufffd";
const invalid = { refused: "Invalid structural operation" };

/** What the browser module answers to each kind of request, its left-out and null values, and half a surrogate pair. */
const cases: Case[] = [
  ["md", "T", { kind: "fold", value: true }, "T\ncollapsed:: true"],
  ["md", "T\ncollapsed:: true", { kind: "fold", value: false }, "T\ncollapsed:: false"],
  ["md", "T\ncollapsed:: true", { kind: "fold", value: null }, "T"],
  ["md", "T\ncollapsed:: true", { kind: "fold", value: undefined }, "T"],
  ["md", "T\ncollapsed:: true", { kind: "fold" }, "T"],
  ["md", "T", { kind: "property", key: "k", value: "v", exact: false }, "T\nk:: v"],
  ["md", "T", { kind: "property", key: "k", value: half }, `T\nk:: ${kept}`],
  ["md", "T\nk:: v", { kind: "property", key: "k", value: "", exact: undefined }, "T\nk:: "],
  ["md", "T\nk:: v", { kind: "property", key: "k", value: null, exact: null }, "T"],
  ["md", "T\nk:: v", { kind: "property", key: "k", value: undefined }, "T"],
  ["md", "T\nk:: v", { kind: "property", key: "k" }, "T"],
  ["md", "T", { kind: "property", key: "due date", value: "v", exact: true }, "T\ndue-date:: v"],
  ["md", "T", { kind: "planning", which: "Scheduled", value: "<2026-11-24 Tue>" }, "T\nSCHEDULED: <2026-11-24 Tue>"],
  ["md", "T\nSCHEDULED: <2026-11-24 Tue>", { kind: "planning", which: "Scheduled", value: null }, "T"],
  ["md", "T\nSCHEDULED: <2026-11-24 Tue>", { kind: "planning", which: "Scheduled" }, "T"],
  ["md", "T\nid:: x\ntemplate:: n", { kind: "strip_copy", template: true }, "T"],
  ["md", "T\nid:: x\ntemplate:: n", { kind: "strip_copy", template: false }, "T\ntemplate:: n"],
  ["md", "T\nid:: x\ntemplate:: n", { kind: "strip_copy" }, "T\ntemplate:: n"],
  ["md", "T\nid:: x\nbody", { kind: "visible" }, "T\nbody"],
  ["md", "T\nbody\nSCHEDULED: <2026-11-24 Tue>", { kind: "normalize_planning" }, "T\nSCHEDULED: <2026-11-24 Tue>\nbody"],
  ["md", "T", { kind: "title", heading: "2", marker: "TODO", priority: "A", append: half }, `## TODO [#A] T ${kept}`],
  ["md", "## TODO [#A] T", { kind: "title", heading: undefined, marker: "", priority: undefined, append: undefined }, "## [#A] T"],
  ["md", "## TODO [#A] T", { kind: "title" }, "## TODO [#A] T"],
  ["md", "id:: x\nTODO T", { kind: "title_first" }, "TODO T\nid:: x"],
  ["md", "SCHEDULED: <2026-11-24 Tue> TODO T", { kind: "title_first" }, "TODO T\nSCHEDULED: <2026-11-24 Tue>"],
  ["md", "  T\n\n> q", { kind: "title_first" }, "T\n\n> q"],
  ["md", "T", { kind: "drawer_row", name: "LOGBOOK", value: "CLOCK: x" }, "T\n:LOGBOOK:\nCLOCK: x\n:END:"],
  ["org", "T", { kind: "reattach_properties", hidden: ":id: x" }, "T\n:PROPERTIES:\n:id: x\n:END:"],
  ["org", "T", { kind: "reattach_properties" }, "T"],
  ["md", "T", { kind: "property", key: "a b\nc", value: "v" }, { refused: "Invalid property edit" }],
  ["md", "T", { kind: "planning", which: "never", value: "x" }, { refused: "Invalid planning kind" }],
  ["md", "T", { kind: "unheard" }, invalid],
  ["md", "T", { kind: "clock_out", value: "x" }, invalid],
  ["md", "T", { kind: "properties", values: [["k", "v"]] }, invalid],
  ["md", "T", {}, invalid],
];

it.each(cases)("%s %j %j", (format, raw, request, answer) => {
  let got: unknown;
  try {
    got = editBlock(raw, format, request);
  } catch (e) {
    got = { refused: e instanceof Error ? e.message : e };
  }
  expect(got).toEqual(answer);
});
