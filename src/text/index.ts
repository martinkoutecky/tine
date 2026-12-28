/** The window's block-text reader: which bytes of a block's or a page's text are properties, drawers, the page
 * header, outline lines, code fences and inline literals, task markers, planning and repeaters, and query macros,
 * and the small text edits over them. This file is the only door; production code outside src/text imports from
 * here (`npm run check:window`). SURFACE.txt lists every export. */
export { type MacroExtent, EMPTY_QUERY_MACRO, EMPTY_QUERY_MACRO_CARET, QUERY_MACRO_NAMES, formFamilyForMacroName, formatMacroLiteral, formatQueryMacro, isQueryMacroName, queryMacroExtent, queryMacroExtentAtSpan, queryMacroExtents } from "./queryMacro";
export { shownBody } from "./shownBody";
export { offsetInLiteral, rangeInLiteral } from "./inlineLiteral";
export { propertiesByIdentity, propertyKeyCanCreate, propertyKeyIdentities } from "./propertyKey";
export { type LiteralContainer, caretInDisplayMath, caretInFence, caretOnOpeningFence, codeBodyEnd, codeFences, codeSourceCaret, isCalcLang, languageEntry, lineStartsInFence } from "./fences";
export { BUILTIN_HIDE, FORM_MANAGED, HIDE_ALL, HIDE_ID, type HidePolicy, PAGE_PROP_SPECS, type PagePropSpec, type PropFormat, SHEET_CELL_HIDE, acceptedPropertyLine, editorHidePolicy, enterAddsLine, firstBlockSourceLine, hasLogbookDrawer, headerForFold, hideKeys, hides, isEditablePropertyKey, isEditorEmpty, isPageHeaderPropertiesOnly, isPropertiesOnly, joinProps, joinSession, literalBlockLine, multilineExitTrim, openingSegments, pagePartsWithProperty, pageIconEntry, pagePropertyEntries, propertyValuePosition, rawOffsetToVisibleOffset, readPropertyValue, rendersAsPageHeader, splitLogbook, splitPagePreamble, splitProps, titleSpan, visibleOffsetToRawByte, withoutLeadingBlankLines } from "./properties";
export { AUTHOR_KEY, COMMENT_DATE_KEY, COMMENT_QUOTE_KEY, COMMENT_QUOTE_PREFIX_KEY, COMMENT_QUOTE_SUFFIX_KEY, COMMENT_RESOLVED_KEY, type QuoteSelector, authorOf, commentDateOf, commentEditorHide, isCommentBlock, isCommentPresentationKey, quoteSelectorOf, storedAuthorOf } from "./commentProperties";
export { previewDate, resolveDateOrdinal } from "./dateExpr";
export { fileNameFormat, linkTargetName, setFileNameFormat } from "./pageRefs";
export { AGGREGATE_FNS, SCHEMA_PROP_TYPES, SHEET_BUILTIN_FIELDS, type AggregateFn, type AggregateSegment, type FieldId, type FieldSpec, type FieldType, type SheetConfig, type SheetView, childrenSheetConfig, decodeAggregateSegment, decodeFormulaExpr, fieldIdentity, firstFieldsByIdentity, isAggregateFn, isSheetBuiltinField, parseAuthoredFields, parseFields, schemaByIdentity, schemaScalar, sheetConfig, visitFieldSchema } from "./sheetConfig";
export { utf16ToUtf8ByteOffset, utf8ByteLength, utf8ByteToUtf16Offset } from "./utf16Cursor";
export { OUTLINE_MAX_SOURCE_CHARS, type OutlineNode, fitsUnderDepthCap, parseOutline, pastedPlainBlocks } from "./outline";
export { nextMarker, setMarker } from "./marker";
export { type RepMode, cycleMarkerSmart, markerLabelClickable, parseRepeater, planningTimestamp, scheduleParts, toggleMarkerLabel, toggleTaskDone } from "./repeat";
export { type Edit, type InlineFormat, insertLink, isPasteableUrl, killLineAfter, killLineBefore, killWordBackward, killWordForward, setPriority, toggleInlineFormat, toggleWrap, trimBlockTrailingSpace, wordBackward, wordForward, wrapLink } from "./format";
export { type CalcLine, calcSource, evalCalc, serializeCalcExitCommit, wrapCalc } from "./calc";
export { EMPTY_FACETS, type Facets, authoredIdOf, clearSeededFacets, effectiveHeadingLevel, facetsFromDto, facetsOf, headingPropertyFacets, isAnnotationProperties, parseBody, renderedProperties, stripPlanningLines } from "./facets";
export { acquireSeededFacets, flushFacetOwners } from "./seededFacets";
export { labelText } from "./labelText";
export { nestedRef } from "./nestedRef";
export { searchFold } from "./searchFold";
export { nameFolds } from "./nameFolds";
export { type TypoSeg, typoTypeReplace, typographic, typographicSegments } from "./typography";
export { type TextDirection, arrowLeave, blockDirAttr, blockTextDirection, firstStrongDirection } from "./textDirection";
export { listLineAt, literalBlockOfLine } from "./literalLines";
export { offsetThroughRewrite } from "./caretThroughRewrite";
