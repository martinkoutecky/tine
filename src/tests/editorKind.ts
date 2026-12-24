import { afterEach, beforeEach, describe } from "vitest";
import { setCm6EditorEnabled } from "../editor/cm6Setting";
import type { EditorKind } from "./editorDriver";
import { preloadCm6Editor } from "../editor/EditorGate";

/** Run the enclosing `describe` on one editor engine. Call it inside
 * `describe.each<EditorKind>(["textarea", "cm6"])`, or with "textarea" alone,
 * beside the reason the test needs the old text box. A test that names no editor
 * runs on CM6, the product default (testSetup.render.ts); this restores it. */
export function useEditorKind(kind: EditorKind): void {
  beforeEach(async () => {
    if (kind === "cm6") await preloadCm6Editor();
    setCm6EditorEnabled(kind === "cm6");
    await Promise.resolve();
  });
  afterEach(() => setCm6EditorEnabled(true));
}

/** Run `body` once on each engine: for a test that asserts or does something
 * that only one of them shows. */
export function onBothEditors(body: () => void): void {
  describe.each<EditorKind>(["textarea", "cm6"])("%s editor", (kind) => {
    useEditorKind(kind);
    body();
  });
}
