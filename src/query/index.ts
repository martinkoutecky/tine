/** The window's query module: the TypeScript mirror of the query IR, the visual builder's model over it, query
 * display settings, the EDN reader client, date tokens and the friendly search grammar. This file is the only
 * door; production code outside src/query imports from here
 * (`npm run check:window`). SURFACE.txt lists every export. */
export { type AggFn, type Anchor, type Cardinality, type CmpOp, type Diagnostic, type ExecutionContext, type ExplainEmptyResult, type Filter, type FriendlyPageMatchScope, type ObservedType, type OgQueryHint, type PageRow, type ParsedQuery, type Query, type QueryPrintDialect, type QueryReport, type QueryResult, type QueryStatistics, type QueryTextDialect, type RegistryRow, type RegistrySnapshot, type Source, type Span, VIEW_KINDS, type ViewKind, type ViewSettings, isLeafLike, macroPrintDialect, macroTextDialect, pageRowFieldValue, sourceOptions, sourceOriginal, sourcePrintDialect } from "./queryIr";
export { type QueryAggFn, querySummary } from "./queryAggregate";
export { effectiveTypeOf, registryRowFor } from "./queryPropertyType";
export { type GroupChoice, addChild, builderRoot, filterChildren, groupSelected, groupWithPrevious, isDisabledAt, moveAcross, moveSibling, removeAt, replaceAt, setOp, toggleDisabledAt, unwrapAt, wrapAt } from "./queryTree";
export { DATE_PRESETS, previewDate, resolveDateToken } from "./dateExpr";
export { ADVANCED_PHRASE, BETWEEN_FIELDS, type BetweenField, type BuilderLeafKind, MARKERS, MAX_QUERY_BUILDER_DEPTH, PRIORITIES, type PhraseSegment, type PropertyLeafTest, type PropertyOperatorId, anyTaskFilter, betweenFilter, betweenRowField, builderLeafKind, contentFilter, encodePropertyLeaf, filterLabel, filterPhrase, filterValueLabel, journalFilter, namespaceFilter, onPageFilter, pageRefFilter, pageTagsFilter, planningFilter, priorityFilter, propertyFilter, propertyLeafTest, propertyOperatorArity, propertyOperatorLabel, propertyOperators, querySentence, searchFilter, taskFilter } from "./queryBuilder";
export { type QueryDisplayDraft, normalizeFriendlyPageMatchScope, normalizeQueryDisplayDraft, queryDisplaySettings } from "./queryDisplayDraft";
export { displayPropertyPatch, isLegacyBareColumnList, mergeQueryAggregateValue, queryScopedDisplayPropertyPatch } from "./queryViewProperties";
export { editEdnTitle, ednSlice, quoteEdnString, readEdn, readEdnOptions, readImageMetaSpans, splitTrailingMap, unquoteEdnString } from "./edn";
export { type QueryListOptions, queryListOptions } from "./queryListOptions";
export { searchFold } from "./searchFold";
export { SEARCH_SYNTAX, friendlySearchToDsl, friendlySearchToSavedDsl, matcherMatches, parseSearchQuery, savedDslToFriendlySearch, searchSubstringSpans } from "./searchQuery";
