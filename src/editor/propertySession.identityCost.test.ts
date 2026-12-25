import { beforeAll, afterEach, expect, it, vi } from "vitest";
import { propertyEditorSession } from "../document/propertySession";
import { clearSeededFacets, facetsFromDto, seedFacets } from "../text/facets";
import { loadSingle, resetStore } from "../document/workingSet";
import * as parser from "../text/parse";
import { blockExternalId, existingBlockId, resolveBlockRef } from "../document/edits/identity";
import { blockRefCount } from "../references/blockRefCounts";
import { readFileSync } from "node:fs";
import { authored } from "../names";
import { HIDE_ALL } from "../text";

beforeAll(() => parser.initParser());
it.each([
  ["md", "id:: \nid:: U", "id:: "],
  ["org", ":PROPERTIES:\n:id:\n:id: U\n:END:", ":PROPERTIES:\n:id:\n:END:"],
  ["md", ":PROPERTIES:\n:id: U\n:END:", ""],
  ["md", "id:: \n:PROPERTIES:\n:id: U\n:END:", "id:: "],
] as const)("keeps %s identity and refuses a destructive join of %s", (format, rows, replacement) => {
  const raw = "one\n" + rows;
  const session = propertyEditorSession();
  const { hidden } = session.split(raw, HIDE_ALL, format);
  expect(session.identity(raw, format).value).toBe("u"); // the case of an id does not count
  expect(authored({ id: "local", properties: [["id", ""], ["ID", "U"]] }).external).toBe("u");
  expect(() => session.join("two\n" + replacement, hidden, raw, HIDE_ALL, format)).toThrow();
  expect(session.join("two\n" + rows, hidden, raw, HIDE_ALL, format)).toBe("two\n" + rows);
});

it.each([
  ["md", "one", ["one\nid:: ", "one\nid:: 6", "one\nid:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f"]],
  ["md", "one", ["one\nID:: ", "one\nID:: 6", "one\nID:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f"]],
  ["md", "one", ["one\nid:: 6512", "one\nid:: 6512b", "one\nid:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f"]],
  ["md", "one", ["one\n:PROPERTIES:\n:id:\n:END:", "one\n:PROPERTIES:\n:id: 6\n:END:", "one\n:PROPERTIES:\n:id: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f\n:END:"]],
  ["org", "one", ["one\n:PROPERTIES:\n:id:\n:END:", "one\n:PROPERTIES:\n:id: 6\n:END:", "one\n:PROPERTIES:\n:id: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f\n:END:"]],
  ["md", "one: note", ["one: note\nid:: ", "one: note\nid:: 6", "one: note\nid:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f"]],
  ["md", "one\ncollapsed:: true", ["one\nid:: ", "one\nid:: 6", "one\nid:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f"]],
] as const)("accepts incremental id typing across consecutive session commits when %s block began without an id (%s)", (format, initial, steps) => {
  const session = propertyEditorSession();
  session.begin();
  let raw: string = initial;
  for (const visible of steps) {
    const { hidden } = session.split(raw, HIDE_ALL, format);
    raw = session.join(visible, hidden, raw, HIDE_ALL, format);
  }
  expect(raw).toContain("6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f");
  // Re-entering the editor protects the newly assigned id.
  session.begin();
  const { hidden } = session.split(raw, HIDE_ALL, format);
  const replaced = format === "org"
    ? "one\n:PROPERTIES:\n:id: 750e8400-e29b-41d4-a716-446655440000\n:END:"
    : "one\nid:: 750e8400-e29b-41d4-a716-446655440000";
  expect(() => session.join(replaced, hidden, raw, HIDE_ALL, format)).toThrow();
});

it("resets incremental id assignment if an external write stamps an id mid-session", () => {
  const session = propertyEditorSession();
  session.begin();
  let raw = session.join("one\nid:: 6", "", "one", HIDE_ALL, "md");
  expect(raw).toBe("one\nid:: 6");
  // External stamp changes raw out-of-band; split and join must protect the new id.
  const stamped = "one\nid:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
  const { hidden } = session.split(stamped, HIDE_ALL, "md");
  expect(() => session.join("one\nid:: 750e8400-e29b-41d4-a716-446655440000", hidden, stamped, HIDE_ALL, "md")).toThrow();
});
afterEach(() => { resetStore(); clearSeededFacets(); vi.restoreAllMocks(); });

it("uses the parser-owned absence fact for loaded rows without parsing every offscreen block", () => {
  const read = vi.spyOn(parser, "blockRegions");
  const blocks = Array.from({ length: 2000 }, (_, i) => ({
    id: `loaded-${i}`, raw: `Loaded row ${i}`, has_id: false, collapsed: false, children: [],
  }));
  loadSingle({ name: "Loaded", title: "Loaded", kind: "page", pre_block: null, format: "md", blocks });
  for (const { raw } of blocks) {
    expect(propertyEditorSession().identity(raw, "md")).toEqual({ raw, format: "md", value: null });
  }
  for (const { id, raw } of blocks) {
    expect(existingBlockId(raw, "md")).toBeNull();
    expect(blockExternalId(id)).toBe(id);
    expect(blockRefCount(id)).toBe(0);
  }
  expect(resolveBlockRef({ uuid: "loaded-0", page: "Loaded", pageKind: "page" })).toBe("loaded-0");
  expect(read.mock.calls.length, "I-12/I-25: every identity consumer reuses loaded lsdoc absence through existingBlockId; exemplar document/edits/identity.ts").toBe(0);
});

it("retains structural ownership for possible ids, edits, formats and older DTOs", () => {
  const session = propertyEditorSession();
  const raw = "Loaded row";
  seedFacets(raw, "md", facetsFromDto({ has_id: false }));
  const otherFormat = vi.spyOn(parser, "blockRegions");
  session.identity(raw, "org");
  expect(existingBlockId(raw, "org")).toBeNull();
  expect(otherFormat.mock.calls.length).toBe(2);
  otherFormat.mockRestore();
  expect(session.identity(raw + "\nid:: authored", "md").value).toBe("authored");
  expect(existingBlockId(raw + "\nid:: authored", "md")).toBe("authored");
  for (const [format, text] of [
    ["md", "Row\nid:: first\nid:: later"],
    ["org", "Row\n:PROPERTIES:\n:ID: owned\n:END:\nbody\n:PROPERTIES:\n:ID: body\n:END:"],
  ] as const) {
    const expected = parser.blockRegions(text, format).id?.value ?? null;
    seedFacets(text, format, facetsFromDto({ has_id: true }));
    expect(session.identity(text, format).value).toBe(expected);
    expect(existingBlockId(text, format)).toBe(expected);
  }
  expect(session.identity("Older DTO\nid:: older", "md").value).toBe("older");
  expect(existingBlockId("Older DTO\nid:: older", "md")).toBe("older");
  clearSeededFacets();
  const read = vi.spyOn(parser, "blockRegions");
  session.identity(raw, "md");
  existingBlockId(raw, "md");
  expect(read).toHaveBeenCalled();
});

it("keeps exact editor-owned identity authoritative and rejects mismatched buffers", () => {
  seedFacets("visible", "org", facetsFromDto({ has_id: false }));
  expect(existingBlockId("visible", "org", { raw: "visible", format: "org", value: "hidden" })).toBe("hidden");
  expect(() => existingBlockId("visible", "org", { raw: "other", format: "org", value: null })).toThrow("different buffer");
  expect(() => existingBlockId("visible", "org", { raw: "visible", format: "md", value: null })).toThrow("different buffer");
});

it("routes editor and badge identity through the shared answerer", () => {
  const editor = readFileSync(new URL("../document/propertySession.ts", import.meta.url), "utf8");
  const badges = readFileSync(new URL("../references/blockRefCounts.ts", import.meta.url), "utf8");
  expect(editor, "I-12: ordinary editor identity uses existingBlockId; exemplar document/edits/identity.ts").toContain("value: existingBlockId(raw, format)");
  expect(editor).not.toContain("knownIdentityAbsent");
  expect(badges, "I-12: badges use blockExternalId, which delegates to existingBlockId").toContain("blockExternalId(id)");
});
