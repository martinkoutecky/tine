// Pure support for the query macro (`Macro.tsx` re-exports what other modules import from there).
import type { Anchor, Diagnostic, PageRow, QueryReport, QueryResult, QueryStatistics } from "./index";
import type { Format, PageKind, QueryExecution, RefGroup } from "../types";
import { queryMacroExtents, type MacroExtent } from "../text";
import { columnKey } from "./legacyQueryTable";

export interface Row {
  page: string;
  kind: PageKind;
  path?: string;
  format: Format | null;
  text: string;
  props: Record<string, string>;
  /** `props` under OG's normalised column key (`columnKey`), first spelling wins. */
  byKey: Record<string, string>;
}

/** One cell of the legacy `:table? true` list view. */
export const cellText = (r: Row, c: string): string =>
  c === "block" ? r.text : c === "page" ? r.page : r.byKey[columnKey(c)] ?? r.props[c] ?? "";

/** A bounded excerpt of the ENGINE-PRINTED text a crossing save wrote (master
 *  `boundedFeature`, I-22). It is labelled as an excerpt, never as "the
 *  unsupported feature": nothing in the engine answers that question. */
export function boundedFeature(message: string): string | null {
  const single = message.replace(/\s+/g, " ").trim();
  if (!single) return null;
  return single.length > 120 ? `${single.slice(0, 119)}…` : single;
}

/** Remove the block a query is written in from that query's own results
 *  (GH #469; OG `query/result.cljs` "exclude the current one, otherwise it'll
 *  loop forever"). Only the block goes; its children are ordinary results. */
export function withoutHostBlock(groups: RefGroup[], hostBlockId: string | undefined): RefGroup[] {
  if (!hostBlockId) return groups;
  const hosts = (group: RefGroup) => group.blocks.some((block) => block.id === hostBlockId);
  if (!groups.some(hosts)) return groups;
  return groups
    .map((group) => (hosts(group) ? { ...group, blocks: group.blocks.filter((block) => block.id !== hostBlockId) } : group))
    .filter((group) => group.blocks.length > 0);
}

export interface QueryOperation {
  requestKey: string;
  groups: RefGroup[];
  pages: PageRow[] | null;
  diagnostics: Diagnostic[];
  report: QueryReport | null;
  statistics?: QueryStatistics;
  search: QueryExecution | null;
  matchedTotal: number | null;
  /** The day a day-relative answer was resolved for (`as_of_day`); null for a
   *  date-independent one (card hB3Lv8). */
  asOfDay: number | null;
  /** GH #619 item 9: "Pages and blocks" — both families of ONE query. The page
   *  family is the page-anchored reading and the block family the block-anchored
   *  one, whichever the macro's own text is. `null` for an ordinary query. */
  both: BothFamilies | null;
}
export interface BothFamilies {
  pages: PageRow[];
  pageTotal: number;
  /** Why the other anchor's reading of the same conditions did not apply. */
  pageNote: string | null;
  blockNote: string | null;
  /** Per family: rows the engine counted but a `sample` did not return. */
  pageMore: boolean;
  blockMore: boolean;
  /** The anchor the macro's own text has (the other family is the twin reading). */
  ownAnchor: Anchor;
}

/** True when a run counted more rows than it returned (a `sample` cut it). `matched_total` is the
 *  pre-sample count; the returned rows are counted BEFORE any host-block exclusion, which the count
 *  includes. An over-bound result never gets here: the engine rejects it (`result-too-large`). */
export function resultTruncated(result: QueryResult): boolean {
  if (result.matched_total === undefined) return false;
  const returned = result.anchor === "page"
    ? result.pages.length
    : result.groups.reduce((sum, group) => sum + group.blocks.length, 0);
  return result.matched_total > returned;
}
/** The host block property the "Pages and blocks" choice is stored in. The anchor
 *  itself lives only in the TQL text (`@page` / `@block`; an OG-form `{{query}}`
 *  infers it), so there is no OG key to reuse; OG ignores an unknown `tine.*`
 *  block property exactly as it ignores `tine.view`. */
export const RESULT_KINDS_PROPERTY = "tine.result-kinds";
export const PAGES_AND_BLOCKS = "pages-and-blocks";

/** One query macro in the text it was found in: the `at`th of `all`. */
export interface PlacedMacro { raw: string; all: MacroExtent[]; at: number }

/** The same macro after its text became `raw`: moved by other macros that came or went, or changed itself while they
 * stayed. Undefined when it is gone or cannot be told from another. O(raw bytes). */
export function followQueryMacro(before: PlacedMacro, raw: string): PlacedMacro | undefined {
  if (raw === before.raw) return before;
  const all = queryMacroExtents(raw), grown = all.length - before.all.length;
  const same = (was: MacroExtent | undefined, is: MacroExtent | undefined) =>
    !!was && !!is && before.raw.slice(was.start, was.end) === raw.slice(is.start, is.end);
  let head = 0, tail = 0;
  while (same(before.all[head], all[head])) head++;
  while (same(before.all.at(-1 - tail), all.at(-1 - tail))) tail++;
  const after = before.all.length - 1 - before.at;
  if (head > before.at || head === before.at && tail === after && grown === 0) return { raw, all, at: before.at };
  return tail > after ? { raw, all, at: before.at + grown } : undefined;
}
