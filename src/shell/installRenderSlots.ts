import "./installPageActions";
import { installRenderSlots } from "../render";
import { BeginQuery } from "../query/BeginQuery";
import { QueryMacro } from "../query/QueryMacro";
import { blocksContainEdit, createMembershipResource } from "../query/resultMembership";
import { childrenSheetConfig, createTagTableAvailabilityResource, createTagTableResource, SheetBoard, SheetContainer, SheetGrid, SheetTable } from "../sheet";
import { AliasGroupHeader, BlockRefCountBadge, BlockReferences, createShownOccurrence, editOccurrence, JournalSectionsHeader, LinkedReferences, LiveRefGroup, NamespaceCrumb, NamespaceHierarchy, NamespaceMacro, OccurrenceHostContext, occurrenceEditable, queueReferenceCommit, QuickShareAll, removeOccurrence, ShareIcon, TaggedPages, TodaySections, TodayTaskSummary, UnlinkedReferences, useOccurrenceOwner } from "../references";
import { AuthorChip, authorSiblingNeighbors, CommentBelowChip, CommentComposer, commentFacts, CommentHeader, CommentMessages, CommentQuoteHeader, CommentResolutionScope, CommentSurface, createMarginSurface, MarginContext, MarginMarker, marginOutline, QuoteHighlightContext, QuoteHighlightProvider, quoteInGroup, revealCommentMarginFor } from "../comments";
import { HL_COLOR_BG, HL_COLOR_SOLID, openAnnotationPdf, PdfAreaImage } from "../pdf";
import { acceptsPluginColor, pluginManager } from "../plugins";
import { cm6EditorEnabled } from "../editor";
import { Editor } from "../editor/ClassicBlockEditor";

installRenderSlots({
  QueryMacro, BeginQuery, blocksContainEdit, createMembershipResource,
  childrenSheetConfig, SheetContainer, SheetGrid, SheetTable, SheetBoard, createTagTableAvailabilityResource, createTagTableResource,
  LiveRefGroup, OccurrenceHostContext, createShownOccurrence, useOccurrenceOwner, occurrenceEditable, editOccurrence, removeOccurrence, BlockRefCountBadge, BlockReferences, queueReferenceCommit, NamespaceMacro, NamespaceCrumb, NamespaceHierarchy, QuickShareAll, ShareIcon, AliasGroupHeader, LinkedReferences, UnlinkedReferences, TaggedPages, JournalSectionsHeader, TodaySections, TodayTaskSummary,
  authorSiblingNeighbors, QuoteHighlightContext, AuthorChip, CommentBelowChip, CommentComposer, CommentHeader, CommentMessages, CommentQuoteHeader, MarginMarker, QuoteHighlightProvider, commentFacts, marginOutline, quoteInGroup, CommentResolutionScope, CommentSurface, MarginContext, createMarginSurface, revealCommentMarginFor,
  HL_COLOR_BG, HL_COLOR_SOLID, PdfAreaImage, openAnnotationPdf,
  acceptsPluginColor, hasDeclarativeDecoration: id => pluginManager.hasDeclarativeDecoration(id), declarativeDecorationSetting: (id, key) => pluginManager.declarativeDecorationSetting(id, key),
  Editor, cm6EditorEnabled,
});
