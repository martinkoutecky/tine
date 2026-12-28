export { captureRenderedCommentSelection, collapseComments, commentFromEditor, commentOnPaletteSelection, noteRenderedCommentCell, openSelectedComment, rememberEditorSelectionForPalette } from "./commentActions";
export { type CommentChildren } from "./commentChildren";
export { authorKey, initCommentIdentity } from "./commentIdentity";
export { type CommentIndex, createCommentChildren } from "./commentIndex";
export { revealCommentMarginFor, toggleCommentMargin } from "./commentMargin";
export { changeCommentsInPopup, commentMarginHidden, commentsInPopup } from "../prefs/state";
export { initCommentNamePrompt, probeGraphGit } from "./commentNamePrompt";
export { stepPageComment } from "./commentReview";
export { openCommentReviewForFocusedPage, openCommentReviewInSidebar, openThreadsMacroBody, setCommentReviewAuthor } from "./commentReviewQuery";
export { anchorQuote, resolvedOf } from "./comments";
export { COMMENTS_PROPERTY, saveExportComments, stageExportComments } from "./exportComments";
export { CommentBelowChip } from "./view/CommentBelowChip";
export { quoteInGroup } from "./view/CommentGroup";
export { CommentMessages } from "./view/CommentMessages";
export { CommentNamePrompt } from "./view/CommentNamePrompt";
export { AuthorChip, CommentComposer, CommentHeader, CommentQuoteHeader, MarginMarker, QuoteHighlightProvider } from "./view/CommentParts";
export { CommentResolutionScope } from "./view/CommentResolutionScope";
export { CommentSurface } from "./view/CommentSurface";
export { createMarginSurface } from "./view/MarginColumn";
export { commentEditorHide, commentFacts, marginNavigation, marginOutline } from "./view/blockComments";
export { MarginContext } from "./view/marginContext";
export { type AuthorNeighbors, type ListRun, authorSiblingNeighbors } from "./authorRuns";
export { QuoteHighlightContext, type QuotedRange } from "./quoteHighlight";
import { registerCommands, registerMenuSection } from "../actions";
import { heldBlocks, node as docNode, threadRootOf } from "../document";
import { registerCommentHost } from "../editor";
import { msg } from "../i18n";
import { captureRenderedCommentSelection, collapseComments, commentFromEditor, commentOnPaletteSelection, openSelectedComment, rememberEditorSelectionForPalette } from "./commentActions";
import { toggleCommentMargin } from "./commentMargin";
import { stepPageComment } from "./commentReview";
import { openCommentReviewForFocusedPage, openCommentReviewInSidebar } from "./commentReviewQuery";
import { marginNavigation } from "./view/blockComments";

registerCommands("comments", {
  "comment/on-selection": commentOnPaletteSelection,
  "comment/next": () => stepPageComment(1),
  "comment/previous": () => stepPageComment(-1),
  "comment/review": openCommentReviewForFocusedPage,
  "comment/review-graph": () => openCommentReviewInSidebar("graph"),
  "ui/toggle-comment-margin": toggleCommentMargin,
  "comment/remember-palette-selection": rememberEditorSelectionForPalette,
  "comment/capture-rendered-selection": captureRenderedCommentSelection,
});
registerMenuSection("block-comments", ({ multi, commentParent, commentSelection }: { multi: boolean; commentParent: string; commentSelection: ReturnType<typeof captureRenderedCommentSelection> }, may = heldBlocks()) => [
  ...(!multi && docNode(commentParent)?.children.some(child => threadRootOf(child) === child) ? [{ label: msg("comment-collapse-all"), run: () => { if (may([commentParent], "tree")) collapseComments(commentParent); } }] : []),
  ...(commentSelection && !multi ? [{ label: msg("command-comment-on-selection"), run: () => openSelectedComment(commentSelection) }] : []),
]);
registerCommentHost({ marginNavigation, commentFromEditor });
