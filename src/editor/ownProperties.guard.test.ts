import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

// I-12, twin 13 (outline-kernel DESIGN §10): the editor-text projection has one
// owner, the kernel's `editor_text` (crates/tine-text/src/editor_text.rs),
// which reads lsdoc's own-property regions. The window only delegates.
const source = readFileSync(new URL("../text/properties.ts", import.meta.url), "utf8");
const projection = source.slice(source.indexOf("export function splitProps"), source.indexOf("/** Save an edit session's"));
const session = source.slice(source.indexOf("export function joinSession"), source.indexOf("/** First value for"));

it("I-12: hidden-property splitting is the kernel's editor_text; exemplar text/properties.ts::splitProps", () => {
  expect(projection).toContain("editorText(raw, format, policyText(hide))");
  expect(projection).toContain("editorOffsetOfRaw(raw, format, policyText(hide), rawOffset)");
  // No second classifier: the window never decides which lines are metadata.
  expect(source).not.toMatch(/function classifyLines|LineClass|splitPropsInternal/);
  expect(projection).not.toMatch(/\.split\("\\n"\)|\.test\(|\.exec\(|RegExp|p\.primary/);
});

it("I-12: Org reattachment and hide policies are the kernel's; exemplar text/properties.ts::joinProps", () => {
  expect(source).not.toMatch(/orgBlockDrawerRange|orgLinesWithNewDrawer|BUILTIN_HIDDEN/);
  const join = projection.slice(projection.indexOf("export function joinProps"));
  expect(join).toContain("editorTextJoin(visible, hidden, format)");
  expect(join).not.toMatch(/\.test\(|\.exec\(|RegExp|startsWith\(\"(?:SCHEDULED|DEADLINE|CLOSED|:PROPERTIES:)/);
  const hides = source.slice(source.indexOf("export function hides"), source.indexOf("export function hides") + 200);
  expect(hides).toContain("hidePolicyHides(policyText(policy), key, properties)");
  // One edit session's join also says what stays visible; the editor's session only holds that answer.
  expect(session).toContain("own.some(p => hides(hide, p.key, properties))");
  expect(session).not.toMatch(/\.split\("\\n"\)|\.test\(|\.exec\(|RegExp/);
  const holder = readFileSync(new URL("../document/propertySession.ts", import.meta.url), "utf8");
  expect(holder).not.toMatch(/seedFacets|cache\.set|regionCache\.set|\bhides\(|blockRegions/);
});
