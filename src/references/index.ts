export { collapseDeepestLevel, copyTargetBlockRefs, duplicateTargetBlocks, insertChildIntoTarget, mergeSelectedBlocks, removeAuthor, removeAuthorTarget, runSetDepth, searchSelectedText, setTargetChildrenCollapsed } from "./blockRefActions";
export { blockRefCount } from "./blockRefCounts";
export { OccurrenceHostContext, createShownOccurrence, editOccurrence, occurrenceEditable, removeOccurrence, replaceOccurrenceWithEmbed, replaceOccurrenceWithTargetText, useOccurrenceOwner } from "./refOccurrence";
export { queueReferenceCommit } from "./referenceAdmission";
export { createKeyedGroupCollapse } from "./referenceGroupCollapse";
export { referenceKey, referenceRevision } from "./referenceKeys";
export { AliasGroupHeader } from "./view/AliasGroup";
export { AllPages } from "./view/AllPages";
export { ExportModal, blockDtosToExportNodes } from "./view/ExportModal";
export { FolderExportMembership } from "./view/FolderExportMembership";
export { InPageFind } from "./view/InPageFind";
export { LinkedReferences } from "./view/LinkedReferences";
export { LiveRefGroup } from "./view/LiveRefGroup";
export { NamespaceCrumb, NamespaceHierarchy, NamespaceMacro } from "./view/Namespace";
export { Namespaces } from "./view/Namespaces";
export { QuickShareAll } from "./view/QuickShareAll";
export { QuickShareDialog } from "./view/QuickShareDialog";
export { QuickShareExportActions } from "./view/QuickShareExportActions";
export { QuickSwitcher } from "./view/QuickSwitcher";
export { SearchResultRow, buildSearchExcerpt } from "./view/SearchResultRow";
export { ShareDialog } from "./view/ShareDialog";
export { ShareIcon } from "./view/ShareIcon";
export { TaggedPages } from "./view/TaggedPages";
export { JournalSectionsHeader, TodaySections } from "./view/TodaySections";
export { TodayTaskSummary } from "./view/TodayTaskSummary";
export { UnlinkedReferences } from "./view/UnlinkedReferences";
export { BlockRefCountBadge } from "./BlockRefCountBadge";
export { BlockReferences } from "./BlockReferences";
import { registerCommands, registerMenuSection } from "../actions";
import { msg } from "../i18n";
import { type FoldTargets, collapseDeepestLevel, copyTargetBlockRefs, duplicateTargetBlocks, insertChildIntoTarget, mergeSelectedBlocks, removeAuthor, removeAuthorTarget, runSetDepth, searchSelectedText, setTargetChildrenCollapsed } from "./blockRefActions";
import { editOccurrence, removeOccurrence, replaceOccurrenceWithEmbed, replaceOccurrenceWithTargetText } from "./refOccurrence";
import type { OwnedOccurrence } from "../ui";

registerCommands("references", {
  "go/search-selection": searchSelectedText,
  "select/copy-block-ref": () => { copyTargetBlockRefs(); },
  "editor/duplicate-block": () => void duplicateTargetBlocks(),
  "editor/duplicate-block-above": () => void duplicateTargetBlocks("above"),
  "editor/insert-child-block": () => { insertChildIntoTarget(); },
  "editor/merge-selected-blocks": () => { mergeSelectedBlocks(); },
  "editor/remove-author": () => removeAuthor(),
  "editor/collapse-children": () => { setTargetChildrenCollapsed(true); },
  "editor/collapse-one-level": (given?: FoldTargets) => { collapseDeepestLevel(given); },
  "editor/expand-children": () => { setTargetChildrenCollapsed(false); },
  "editor/set-depth": (depth: number) => { runSetDepth(depth); },
});
registerMenuSection("block-author", ({ ids }: { ids: string[] }) =>
  removeAuthorTarget(ids) !== null ? [{ label: msg("comment-remove-author"), run: () => removeAuthor(ids) }] : []);
registerMenuSection("block-ref-occurrence", ({ occurrence, uuid }: { occurrence?: OwnedOccurrence; uuid: string }) =>
  occurrence ? [
    { label: msg("ref-occurrence-edit"), run: () => void editOccurrence(occurrence, occurrence.owner) },
    { label: msg("ref-occurrence-remove-ref"), run: () => void removeOccurrence(occurrence) },
    { label: msg("ref-occurrence-replace-text"), run: () => void replaceOccurrenceWithTargetText(occurrence, uuid) },
    { label: msg("ref-occurrence-replace-embed"), run: () => void replaceOccurrenceWithEmbed(occurrence, uuid) },
  ] : []);
