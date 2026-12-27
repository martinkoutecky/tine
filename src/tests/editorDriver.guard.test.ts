import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

/**
 * Ratchet for the editor-neutral test driver (src/tests/editorDriver.ts, CM6
 * stage 1, D-20261025-BW): component tests reach the block editor only through
 * the driver, so an alternative editor can run the same suite. A file whose
 * textarea is NOT the block editor (a formula field, a settings input) is
 * listed in OTHER_TEXTAREAS with its reason.
 */

/** Test files whose textarea is a different control than the block editor. */
const OTHER_TEXTAREAS = new Map<string, string>([
  ["src/blockKeyboardCommands.test.tsx", "Standalone selected-text search fixture; mounted block-editor access uses the driver."],
  ["src/render/Block.mobileSelectionToolbar.test.tsx", "Standalone competing-focus textarea; native selection getter tests are textarea-kind guarded."],
  ["src/sheet/SheetBoard.test.tsx", "Standalone data-outside-editor focus fixture; block-editor access uses the driver."],
  ["src/query/QueryMacro.ir.test.tsx", "Standalone query-text-pane-input (QueryBuilderView.tsx); block-editor focus uses the driver."],
  ["src/render/Block.marginComment.test.tsx", "Standalone comment-reply-draft (CommentParts.tsx); block-editor access uses the driver."],
  ["src/render/Block.commentEditing.test.tsx", "Standalone comment-reply-draft (CommentParts.tsx); both block editors are driven through editorIn."],
  ["src/render/Block.freezeFold.test.tsx", "Standalone comment-reply-draft (CommentParts.tsx); both block editors are driven through editorIn."],
  ["src/comments/view/CommentGroups.test.tsx", "Standalone comment-reply-draft (CommentParts.tsx); no direct block-editor access."],
  ["src/comments/view/CommentResolution.test.tsx", "Standalone comment-reply-draft (CommentParts.tsx); dated comment and reply block editing uses editorIn in both suites."],
  ["src/comments/view/MarginTiers.test.tsx", "Standalone comment-reply-draft in the live preview; block-editor access uses editorIn."],
  ["src/comments/commentNamePrompt.test.tsx", "Standalone comment-reply-draft (CommentParts.tsx) of the reply composer; no block editor is mounted or driven."],
  ["src/comments/commentMargin.test.tsx", "Standalone comment-reply-draft (CommentParts.tsx); no block editor is touched."],
  ["src/comments/view/CommentReplyKept.test.tsx", "Standalone comment-reply-draft (CommentParts.tsx) for the kept-draft checks; no block editor is mounted or driven."],
  ["src/comments/view/CommentMessages.test.tsx", "Standalone comment-reply-draft (CommentParts.tsx) for the fold/draft checks; message body editing uses editorIn in both editors."],
  ["src/assetLanding.test.ts", "Inert AssetEditorToken identity fixture; no mounted editor or textarea state is accessed."],
  ["src/query/QueryCrossingNotice.test.tsx", "Standalone query-text-pane-input (QueryBuilderView.tsx)."],
  ["src/query/QueryWorkspace.test.tsx", "Standalone query-text-pane-input (QueryBuilderView.tsx)."],
  ["src/textareaPrimarySelection.test.tsx", "Standalone PRIMARY-selection fixtures; the block-editor placeholder assertion is textarea-kind guarded."],
  ["src/render/RefBlocks.orgBody.test.tsx", "Readonly export-preview payload (ExportModal.tsx)."],
  ["src/components/CssEditor.test.tsx", "Standalone custom CSS settings editor (CssEditor.tsx)."],
  ["src/query/typedQuery.test.tsx", "Standalone query-text-pane-input; no block editor is driven."],
  ["src/keptBoxes.test.tsx", "Standalone comment-reply-draft, formula-editor-textarea and query-text-pane-input; no block editor is driven."],
  ["src/keptSequences.test.tsx", "Standalone comment-reply-draft, formula-editor-textarea and query-text-pane-input; no block editor is driven."],
  ["src/components/DiagnosticsTab.test.tsx", "Readonly diagnostics report preview (DiagnosticsTab.tsx)."],
  ["src/references/view/ExportModal.memory.test.tsx", "Readonly export-preview payload (ExportModal.tsx)."],
  ["src/references/view/ExportModal.comments.test.tsx", "Readonly export-preview payload (ExportModal.tsx)."],
  ["src/references/view/ExportModal.ogFront.test.tsx", "Readonly export-preview payload (ExportModal.tsx)."],
  ["src/references/view/ExportModal.qd6.test.tsx", "Readonly export-preview payload (ExportModal.tsx)."],
  ["src/references/view/ExportModal.test.tsx", "Readonly export-preview payload (ExportModal.tsx)."],
  ["src/components/FormulaEditor.test.tsx", "Standalone formula-editor-textarea (FormulaEditor.tsx)."],
  ["src/references/view/LinkedReferences.copy.test.tsx", "Readonly export-preview payload (ExportModal.tsx)."],
  ["src/components/GraphVerification.test.tsx", "Graph report comparison input (GraphVerification.tsx)."],
  ["src/query/QueryTextPane.test.tsx", "Standalone query-text-pane-input (QueryBuilderView.tsx)."],
  ["src/components/graphResourceEpoch.test.tsx", "Standalone query-text-pane-input (QueryBuilderView.tsx)."],
]);

const DIRECT = /textarea\.block-editor|querySelector(?:All)?(?:<[^>]*>)?\(["']textarea["']\)|HTMLTextAreaElement/u;

describe("block-editor tests go through the editor driver", () => {
  const tests = readdirSync("src", { recursive: true, encoding: "utf8" })
    .filter((f) => /\.test\.tsx?$/u.test(f))
    .map((f) => `src/${f}`)
    .filter((f) => f !== "src/tests/editorDriver.guard.test.ts");
  const direct = tests.filter((f) => DIRECT.test(readFileSync(f, "utf8"))).sort();

  it("adds no new direct textarea access", () => {
    expect(direct.filter((f) => !OTHER_TEXTAREAS.has(f))).toEqual([]);
  });

  it("drops files from the list once they stop touching a textarea", () => {
    expect([...OTHER_TEXTAREAS.keys()].filter((f) => !direct.includes(f))).toEqual([]);
  });
});
