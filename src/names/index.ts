export { PageRefCue, type PageRefCueProps } from "./cue";
export {
  authored, authoredOfProperties, bindLivePage, exactAuthoredId, exactClaims,
  type AuthoredIds, type BoundPage, type ExactAuthoredId, type LiveClaims, type LivePagePostings,
} from "./authored";
export {
  highlight, highlightAssetOrName, parseHighlight,
  type HighlightName,
} from "./highlight";
export {
  namespaceAncestors, namespaceTree,
  type NamespaceNode,
} from "./namespace";
export {
  hasTagMember, tagMemberKey, tags, tagsFromVisible,
  type TagMembers,
} from "./tags";
export {
  DEFERRED_HREF, anchorDecision, anchorKeepsHref, assetDestination, classifyExternalPdf,
  classifyFileLink, filePathUrl, iconName, isExternalPdf, isSchemeLess, linkScheme, localTarget,
  mediaHttpUrl, mediaSource, previewResourceDecision, publishedAssetUrl, rawHtmlLocalImagePath,
  refusedLinkScheme, rememberableLinkScheme, resolveFileTarget, resolveRelativePdfUrl,
  verifyBrowserHandoff, webUrlPrefix,
  type AnchorDecision, type AssetName, type FileLinkTarget, type LocalDestination,
  type LocalPdf, type LocalRoute, type LocalTarget, type LocalTargetOrigin, type MediaSource,
} from "./link";
export {
  GUIDE_DISPLAY_PREFIX, canonicalDisplay, canonicalLink, describeWritten, guideNameFor,
  guideTitleFrom, iconOwnerPath, isGuide, namespaceEntryRow, namespaceEntryTarget,
  ownerFileOf, ownerFilePath, pageOwnerPath, presentPageRead, registerGuideTitles,
  replacementHome, resolveGuideLinkName, rowOpening, writtenDestination,
} from "./inventory";
export {
  adopt, adoptsPathRead, describe, duplicateFeedRoute, externalReloadPath, filters,
  fromBlockRef, fromDay, fromEntityRow, fromFile, fromGuide, fromJournalTitle,
  fromNamedPage, fromRow, fromStoredRoute, isObsoleteJournal, isObsoletePlaceholder,
  matches, missingTargetDisposition, open, operation, pageKey, resolveForPlacement,
  restore, sameDestination, written,
} from "./selection";
export type {
  AdmittedBrand, AdmittedSlot, BrandedPageTarget, CaptureAction, CaptureCommand,
  CommandBrand, Description, FileBrand, FileTarget, FilterAddress, FilterBrand,
  IntentBrand, KeyBrand, LoadedSlotLike, MissingTargetDisposition, NamedPageLocation,
  NameIntent, NameRefusal, NonEmptyPath, PageKey, PageRouteLike, PathUpdate,
  PlacementPort, PlacementWhere, RestoredRecord, RowInput, WrittenIntent,
} from "./types";

import { authored, exactClaims } from "./authored";
import { highlight, highlightAssetOrName, parseHighlight } from "./highlight";
import { namespaceAncestors, namespaceTree } from "./namespace";
import { hasTagMember, tagMemberKey, tags } from "./tags";
import {
  anchorDecision, anchorKeepsHref, assetDestination, classifyExternalPdf, classifyFileLink,
  filePathUrl, iconName, isExternalPdf, isSchemeLess, linkScheme, localTarget, mediaHttpUrl,
  mediaSource, previewResourceDecision, publishedAssetUrl, rawHtmlLocalImagePath,
  refusedLinkScheme, rememberableLinkScheme, resolveFileTarget, resolveRelativePdfUrl,
  verifyBrowserHandoff, webUrlPrefix,
} from "./link";
import {
  canonicalDisplay, canonicalLink, describeWritten, guideNameFor, guideTitleFrom,
  iconOwnerPath, isGuide, namespaceEntryRow, namespaceEntryTarget, ownerFileOf,
  ownerFilePath, pageOwnerPath, presentPageRead, registerGuideTitles, replacementHome,
  resolveGuideLinkName, rowOpening, writtenDestination,
} from "./inventory";
import {
  adopt, adoptsPathRead, describe, duplicateFeedRoute, externalReloadPath, filters,
  fromBlockRef, fromDay, fromEntityRow, fromFile, fromGuide, fromJournalTitle,
  fromNamedPage, fromRow, fromStoredRoute, isObsoleteJournal, isObsoletePlaceholder,
  matches, missingTargetDisposition, open, operation, pageKey, resolveForPlacement,
  restore, sameDestination, written,
} from "./selection";

/** Single window consumer facade for names, target construction, matching, and presentation. */
export const names = {
  written,
  fromRow,
  fromEntityRow,
  fromDay,
  fromFile,
  fromGuide,
  fromNamedPage,
  fromJournalTitle,
  fromBlockRef,
  fromStoredRoute,
  restore,
  describe,
  describeWritten,
  writtenDestination,
  canonicalDisplay,
  canonicalLink,
  rowOpening,
  namespaceEntryRow,
  namespaceEntryTarget,
  ownerFileOf,
  ownerFilePath,
  pageOwnerPath,
  iconOwnerPath,
  replacementHome,
  presentPageRead,
  isGuide,
  guideNameFor,
  guideTitleFrom,
  resolveGuideLinkName,
  registerGuideTitles,
  resolveForPlacement,
  open,
  adopt,
  adoptsPathRead,
  matches,
  sameDestination,
  isObsoleteJournal,
  isObsoletePlaceholder,
  missingTargetDisposition,
  externalReloadPath,
  duplicateFeedRoute,
  filters,
  operation,
  pageKey,
  link: localTarget,
  localTarget,
  mediaSource,
  iconName,
  linkScheme,
  refusedLinkScheme,
  rememberableLinkScheme,
  anchorDecision,
  isSchemeLess,
  anchorKeepsHref,
  assetDestination,
  previewResourceDecision,
  webUrlPrefix,
  mediaHttpUrl,
  verifyBrowserHandoff,
  rawHtmlLocalImagePath,
  classifyFileLink,
  resolveFileTarget,
  filePathUrl,
  classifyExternalPdf,
  resolveRelativePdfUrl,
  isExternalPdf,
  publishedAssetUrl,
  tags,
  tagMemberKey,
  hasTagMember,
  highlight,
  parseHighlight,
  highlightAssetOrName,
  authored,
  exactClaims,
  ancestors: namespaceAncestors,
  namespaceTree,
} as const;
