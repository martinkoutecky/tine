export { PageRefCue, type PageRefCueProps } from "./cue";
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
} as const;
