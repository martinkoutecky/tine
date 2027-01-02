import type { About, Above, Accepted, Add, Alternative, Answer, AnswerLabels, AnswerLook, Answers, Area, Around, ArrangeToday, Arranged, Arrangement, Arrow, Arrows, AskedQuery, Asks, Attach, Attached, Author, AuthorMarks, BackupId, BackupIs, BackupList, BackupSeen, BeginDay, Begun, Beside, Block, BlockId, BlockLook, Boxed, Brought, Builder, Building, BySound, Capture, CaptureKey, Captures, Caret, Carry, Cause, Change, Check, Child, Children, Choice, Chosen, Clash, Clause, Clip, CodeHere, Colours, ColumnOff, Compared, Complete, Connect, Copied, Correct, CountedFrom, CreatePage, Cursor, Cut, Cycle, DateKind, Day, DayStayed, Delete, DeletePage, Device, DeviceSetting, Direction, Done, DraftLeft, DrawingKind, Dress, Duplicate, Edit, EditCondition, Embed, Ends, Enter, EnterInText, Erase, Expects, Expression, Fate, Field, FieldRow, Filter, Filters, Fold, Folding, Format, Formatting, Found, Fresh, FromDays, FromReader, FromWindow, GitAction, GitStatus, GitStop, GiveId, Given, GivenId, Grid, GridRow, Ground, Group, GroupBy, Half, Heading, Hello, Hit, Holding, Icon, InCell, InColumn, InItsPlace, InLanguage, InTrash, Indent, InsertTemplate, Instead, IsAt, Join, JoinLines, Keep, KeepSearch, Kept, KeptId, KeptText, Kind, Language, Leave, LeftOut, Letters, Line, LinePart, LinkMentions, LinkTo, LinkToDay, Listed, Look, LookChange, Looks, MadeTheme, MakeTemplate, Mark, MarkKind, Match, Matches, MayChange, Mentioned, MissingLinks, Mistake, Moment, Move, MoveNotes, MoveToEnd, Name, Nest, NeverCame, NewAt, NewBlock, NewCell, NewDate, News, NoColumnName, NoResult, NoTheme, NotInCell, NotRead, NotRun, Number, OfCore, Offered, OldText, OldTextSeen, OnClipboard, OpenHow, Opening, Opens, Outdent, Outline, OutlineOf, OutlineRow, Outside, OwnStyles, OwnTemplate, Page, PageId, PageName, PageNews, PagesBy, Parked, Part, Paste, PasteAs, PasteAt, Pastes, PdfFile, PdfPlace, PdfTone, Piece, Place, Placeholder, Planned, PluginCommand, PluginFailed, PluginShown, Predicate, Press, Print, PrintLabels, PrintMargins, PrintOutcome, PrintPage, PrintPayload, PrintRefusal, PrintRequest, PrintSides, PrintSize, PrintStart, PrintState, PrintTarget, Printable, Priority, PropertyKind, PropertyLinks, PropertyName, Proposal, PublishChoice, PublishRequest, PublishedSite, Publishing, PutBack, PutTitleBack, QueryRow, QueryText, Question, Quiet, Quotable, Quote, Quoted, ReadOnly, ReaderBounds, ReaderCommand, ReaderEvent, Reason, Refer, ReferencesOf, Refined, Refused, RemovePicture, RenameAlias, RenameField, RenamePage, Repeat, Replace, Resize, Restore, RestoreCut, Retitle, Rewrite, Row, RowState, Rows, Run, Search, SearchFor, Seat, Section, SectionLeft, SectionPage, Seen, Selected, Sender, Set, SetAnswerLook, SetCells, SetColour, SetDate, SetDirection, SetHeading, SetIcon, SetLanguage, SetPriority, SetProperty, SetQueryTitle, SetState, Setting, Settings, Shape, Shelf, Shift, Show, Shown, Side, SideBar, Signs, SitePlace, Size, Slot, SlotKind, Sort, SortBy, Sorted, Sought, Source, Span, Split, SplitLines, Spoken, Spot, Stamp, Stamped, Standing, Stands, State, Step, Stretch, Style, StylesHeld, StylesOf, StylesTrouble, StylesTyped, StylesWent, Subject, Submission, Switch, Tab, Take, TakeBack, TakeFormat, TakeFrom, TakeIndent, TakeLabels, TakeNote, TakeOut, TakeState, Taken, TestAs, Theme, Thread, ThreadColour, Tick, Time, ToPublish, ToReader, ToWindow, TodaySection, Told, Total, TotalOf, Totalled, Tray, TurnReference, Type, UndoWhich, Undone, Unit, Unsaved, Unsign, Used, ValueKind, View, Visit, Waiting, Waits, WaitsFor, Waypoint, Web, WebForm, WebLinks, WentFrom, What, When, Where, Who, Whole, WhyKept, WhyLeftOut, WhyNotInCell, WhyNotRun, WhyThere, Wish, Woken, Worked, Workspace, WorkspaceWish, Workspaces, WouldDelete, WouldRestore, Write, Written, Wrong, Zoomed } from "../../channel/generated/types";
/* tslint:disable */
/* eslint-disable */

/**
 * `Near` for TypeScript. Everything goes over as JSON; see `Near` for what the calls mean.
 */
export class Window {
  free(): void;
  [Symbol.dispose](): void;
  answers_stand(): Shown;
  arrow(): Arrow | null;
  begun(by_command: boolean): Begun | null;
  children(section: number, blocks: BlockId[]): Children[];
  code_at(at: Caret): CodeHere | null;
  code_in(section: number, first: Letters): string | null;
  copied(section: number, blocks: BlockId[]): Copied | null;
  day_named(name: PageName): Day | null;
  direction(section: number, block: BlockId): Direction | null;
  embeds(): Embed[];
  end_find(stopped: Holding | null): Shown;
  ends_code(at: Caret, to: number, text: string): boolean;
  enter(section: number, block: BlockId, now: Moment): Done;
  find(sections: readonly number[], sought: Sought, from: Caret | null): Matches;
  fold_here(section: number, shut: BlockId[], open: BlockId[], now: Moment): Done;
  folding(section: number, blocks: BlockId[], how: Folding, shuts_root: boolean): What | null;
  go(to: Caret | null, now: Moment): Done;
  go_to(section: number | null | undefined, place: Stamped, in_turn: boolean, now: Moment): Done | null;
  grids(section: number): Grid[];
  /**
   * Takes the JSON as it came over the channel: a page can be large.
   */
  hear(news: string): Shown;
  hide_all(sections: Uint32Array | number[]): void;
  hide(section: number): void;
  hold(section: number, block: BlockId): void;
  ids(section: number, blocks: BlockId[]): GivenId[] | null;
  is_numbered(block: BlockId): boolean;
  last_number(): number;
  leave_out(section: number, blocks: readonly BlockId[]): Shown;
  list_signs(_new: boolean): Part | null;
  marks(section: number, block: BlockId): Mark[];
  constructor(hello: Hello);
  open_embed(section: number, block: BlockId, now: Moment): Done;
  open_levels(section: number, levels?: number | null): Shown;
  own_template(section: number, block: BlockId): OwnTemplate | null;
  page(section: number): SectionPage | null;
  pages(): PageId[];
  part(at: Caret, to: number): Part | null;
  pasted_behind(section: number, blocks: BlockId[], brought: Brought): What | null;
  pasted(at: Caret, to: number, brought: Brought): Pastes | null;
  place_of(place: Stamped): Caret | null;
  planned(section: number, block: BlockId): Planned | null;
  put_under(section: number, block: BlockId, parts?: Uint32Array | number[] | null): Shown;
  queries(section: number): QueryRow[];
  reads(row: Caret, text: string, composition: number | null | undefined, pressed: number, now: Moment): Done;
  references(section: number, blocks: BlockId[], whole: boolean): string | undefined;
  release(): Shown;
  replacing(places: readonly Match[], text: string): What | null;
  row_for(section: number, block: BlockId): BlockId | null;
  rows(section: number): Row[];
  search_renamed(search: Search, old: PageName, _new: PageName): Search;
  seen(section: number, blocks: BlockId[]): Seen[];
  select(to: Caret, anchor: number, now: Moment): Done;
  shape(block: BlockId): Shape | null;
  show_as_there(page: PageId, block: BlockId): number;
  show_block(page: PageId, block: BlockId): number;
  show(page: PageId): number;
  show_for_find(rows: readonly Holding[], with_all: boolean, instead: boolean): Shown;
  show_sought(page: PageId, nth: number, print: Print, id: GivenId | null): number;
  /**
   * Only the words of this block, to write in a cell of a table.
   */
  show_words(page: PageId, block: BlockId): number;
  signed(section: number, blocks: BlockId[]): BlockId[];
  slots(section: number, block: BlockId): Slot[];
  sought(): Source[];
  stamped(at: Caret, anchor?: number | null): Stamped | null;
  stands(section: number, letters: Letters): [Caret, number] | null;
  typed(at: Caret, to: number, text: string, composition: number | null | undefined, pressed: number, now: Moment): Done;
  unanswered(): Submission[];
  waiting(): Waiting[];
  waits_no_longer(): Shown;
  way(section: number, block?: BlockId): Waypoint[];
  widen(section: number, root: BlockId): Shown;
  wish(what: What, expects: Expects, section: number | null | undefined, selected: BlockId[], now: Moment): Done;
  write_at_end(section: number, now: Moment): Done;
}

/**
 * The query that finds the pages which arrange it.
 */
export function arrangesToday(): QueryText;

/**
 * Does it begin with what was typed, or one of its parts after a slash (Q44)?
 */
export function begins(text: string, typed: string): boolean;

/**
 * What a day is called as a page, by a pattern of the settings file.
 */
export function dayTitle(day: Day, pattern: string): string;

/**
 * Does a name have in it what was typed? As the core's `Names` has it, but that accents never count.
 */
export function fits(name: string, typed: string): boolean;

/**
 * A text as it stands in a formula.
 */
export function formulaLiteral(text: string): string;

/**
 * What a new computed column would be called; nothing if it can't be called so.
 */
export function formulaName(typed: string): PropertyName | undefined;

/**
 * What is read again of a formula once it stands on its line.
 */
export function formulaSource(text: string): string;

/**
 * Of what stands in the page, or of a new one.
 */
export function givenId(said: string): GivenId;

/**
 * For lists of the window's own. Do all the words that were typed stand in it, as parts of words?
 */
export function holds(text: string, typed: string): boolean;

/**
 * As it is written in a file.
 */
export function idAsWritten(id: GivenId): string;

export function looksWith(looks: Looks, of_pages: boolean, change: LookChange): Looks;

/**
 * Two spellings of which this is the same are one name. Of an alias, or of a day written in another way, only the core knows.
 */
export function nameKey(name: PageName): string;

/**
 * Of what was typed, or of what a link in the page says.
 */
export function pageName(typed: string): PageName;

/**
 * What was typed, as the name of a property: it is one with every other spelling of it.
 */
export function propertyName(name: string): PropertyName;

/**
 * As it is shown.
 */
export function said(name: PageName | PropertyName): string;

/**
 * What this query asks, in plain words if they say it all.
 */
export function searchFor(text: string, language: Language): SearchFor;

/**
 * The query that asks the same.
 */
export function searchText(asks: SearchFor): { text: string, language: Language };

/**
 * What shows with today where no page arranges it (06).
 */
export function sectionsOfToday(settings: Settings, due: string, overdue: string): TodaySection[];

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
  readonly memory: WebAssembly.Memory;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
* Instantiates the given `module`, which can either be bytes or
* a precompiled `WebAssembly.Module`.
*
* @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
*
* @returns {InitOutput}
*/
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
* If `module_or_path` is {RequestInfo} or {URL}, makes a request and
* for everything else, calls `WebAssembly.instantiate` directly.
*
* @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
*
* @returns {Promise<InitOutput>}
*/
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
