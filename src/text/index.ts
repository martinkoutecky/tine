/** The window's block-text reader: which bytes of a block's or a page's text are properties, drawers, the page
 * header, outline lines, code fences and inline literals, task markers, planning and repeaters, and query macros,
 * and the small text edits over them. This file is the only door; production code outside src/text imports from
 * here (`npm run check:window`). SURFACE.txt lists every export. */
export { type MacroExtent, EMPTY_QUERY_MACRO, EMPTY_QUERY_MACRO_CARET, QUERY_MACRO_NAMES, formFamilyForMacroName, formatMacroLiteral, formatQueryMacro, isQueryMacroName, queryMacroExtent, queryMacroExtentAtSpan, queryMacroExtents } from "./queryMacro";
export { offsetInLiteral, rangeInLiteral } from "./inlineLiteral";
export { propertiesByIdentity, propertyKeyCanCreate, propertyKeyIdentities } from "./propertyKey";
export { type LiteralContainer, caretInDisplayMath, caretInFence, caretOnOpeningFence, codeFences, lineStartsInFence } from "./fences";
export { BLOCK_SCOPED_PROPERTY_KEYS, BUILTIN_HIDE, FORM_MANAGED, HIDE_ALL, HIDE_ID, type HidePolicy, PAGE_PROP_SPECS, type PagePropSpec, type PropFormat, SHEET_CELL_HIDE, acceptedPropertyLine, canonicalPageHeaderDraft, caretOnPropertyLine, editorHidePolicy, hasLogbookDrawer, hideKeys, hides, isEditablePropertyKey, isEditorEmpty, isPageHeaderPropertiesOnly, isPropertiesOnly, joinProps, multilineExitTrim, openingSegments, pageHeaderBadLine, pagePartsWithProperty, pagePropertyEntries, propertyValuePosition, rawOffsetToVisibleOffset, readPropertyValue, rendersAsPageHeader, splitLogbook, splitPagePreamble, splitProps, visibleOffsetToRawByte, withoutLeadingBlankLines } from "./properties";
export { commentEditorHide } from "./commentProperties";
export { OUTLINE_MAX_SOURCE_CHARS, type OutlineNode, outlineDepth, outlineMaxDepth, parseOutline, pastedPlainBlocks } from "./outline";
export { nextMarker, setMarker } from "./marker";
export { type RepMode, cycleMarkerSmart, markerLabelClickable, parseRepeater, planningTimestamp, scheduleParts, toggleMarkerLabel, toggleTaskDone } from "./repeat";
export { type Edit, type InlineFormat, insertLink, isPasteableUrl, killLineAfter, killLineBefore, killWordBackward, killWordForward, setPriority, toggleInlineFormat, toggleWrap, trimBlockTrailingSpace, videoPasteMacro, wordBackward, wordForward, wrapLink } from "./format";
