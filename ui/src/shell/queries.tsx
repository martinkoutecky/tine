// The answer of a query, where the query stands (chapter 08): the core says which blocks or pages, the column shows each block
// as rows to write in, and here is what stands round them: the head, the names of the pages, the ways down to the blocks.
import { computed } from "./computed";
import { filterOff, filterOn } from "./computed-error";
import { type Accessor, createSignal, For, type JSX, type Setter, Show as When } from "solid-js";
import { isPublished } from "../channel";
import type { Answer, AnswerLabels, AnswerLook, Arranged, AskedQuery, BlockId, Core, Field, FieldRow, Group, Half, Hit, LeftOut, LookChange, Name as Named, NotRun, PageId, PageName as Name, QueryRow, QueryText, Search, Section, SortBy } from "../channel";
import { compareWords, say, sayCount, sayNumber } from "../speech";
import { type Column, type Part, said, searchFor } from "../surface";
import { AnswerTable, CellOf, type Staying, TotalsOf } from "./answer-table";
import { Conditions } from "./builder";
import { boxed, GroupHead, Lacks, More, PageName, sectionsOf, Way } from "./entries";
import type { Frame, How } from "./frame";
import { howOf } from "./how";
import { answerTo, type Live, once, standsIn } from "./leading";
import { downFirst, isSameField, nameOfField, type ShownQuery, wayOf } from "./look";
import { isSamePage } from "./names";
import { type Owner, boxOf, IconButton, pointOf, WrittenLine } from "./parts";
import "./queries.css";
import "./entries.css";

/** So many results are shown at first, and twice as many each time one asks for more. */
const FIRST = 50;

/** More than any graph has. */
const ALL = 1_000_000_000;

/** So many levels of the results of a query are open, by where it stands, until Tine is closed (chapter 08). */
const levelsOf = new Map<Stands["key"], number>();
/** Deeper than anybody writes. */
const DEEPEST = 1000;

const keyOf = ({ section, block }: Pick<QueryRow, "section" | "block">): string => `${section} ${block}`;
/** What of its row its answer stands for. */
const standsFor = ({ is_all }: QueryRow): "row" | "query" => (is_all ? "row" : "query");

/** Where a query stands, as it is written there now, and what can be done with it there. */
export interface Stands {
  /** No other query has it. */
  readonly key: BlockId | string;
  readonly query: QueryText;
  readonly folded: boolean;
  /** Every page stands there once, with all of its results, where the first of them would. */
  readonly gathers?: true;
  /** The block it is written in, which is never found, and the page on which it was seen. */
  readonly within: [PageId, BlockId] | null;
  /** `isRun`: what it asks can be asked; else one is to see how it is written. */
  readonly show: (parts: readonly Part[], isRun: boolean) => void;
  readonly fold: () => void;
  readonly unfold: (levels: number) => void;
  readonly copy: (coming: Promise<string | null>) => Promise<void>;
  /** Its block, which says how the answer looks; null: it stands in none, and can only be read. */
  readonly written: {
    readonly section: number;
    /** Its conditions are changed as rows, from beside its text. */
    readonly isBuilt: (isSo: boolean) => void;
    readonly arrange: (ofPages: boolean, change: LookChange) => Promise<boolean>;
    readonly entitle: (title: string) => void;
    readonly showText: () => void;
  } | null;
}

/** What is asked in one place, with its answers: of a query that finds pages beside its blocks there are two (07), of any other one. */
export class Answers {
  private readonly frame: Frame;
  private readonly core: Core;
  private readonly told: () => void;
  stands: Stands;
  private queries: readonly Query[] = [];
  private parts: (readonly Part[])[] = [];

  /** `told`: after each time that they show something else, or nothing. */
  constructor(frame: Frame, core: Core, stands: Stands, told: () => void = () => {}) {
    [this.frame, this.core, this.stands, this.told] = [frame, core, stands, told];
    this.begin();
  }

  private begin(): void {
    const halves = halvesOf(this.stands.query);
    this.parts = halves.map(() => []);
    this.queries = halves.map((half, at) => {
      const show = (stands: Stands, its: readonly Part[]): void => {
        this.parts[at] = its;
        stands.show(this.parts.flat(), !this.queries.some((query) => query.notRun()));
        this.told();
      };
      return new Query(this.frame, this.core, this.stands, half, show, () => (at ? this.queries[0]! : null));
    });
  }

  /** It stands elsewhere now, or is written otherwise. */
  take(stands: Stands): void {
    this.stands = stands;
    if (halvesOf(stands.query).length === this.queries.length) return this.queries.forEach((query) => query.take(stands));
    this.end();
    this.begin();
  }

  elsewhere(): void {
    for (const query of this.queries) query.elsewhere();
  }
  isSilent(): boolean {
    return this.queries.every((query) => query.isSilent());
  }
  hasUnread(): boolean {
    return this.queries.some((query) => query.hasUnread());
  }
  /** Of two that of the blocks. */
  get last(): Query {
    return this.queries.at(-1)!;
  }

  end(): void {
    for (const query of this.queries) query.end();
  }
}

/** What a block asks that comes into the column only if there is something to say. */
export interface Ahead {
  isSilent(): boolean;
  /** So it is written now. */
  take(query: QueryText, folded: boolean): void;
  end(): void;
}

/** Nothing is found, and nothing is to be said about it. Of what shows without being asked for, that takes no room. */
export function saysNothing(answer: Answer | null): boolean {
  if (!answer) return true;
  if (answer.arranged?.filter_off || "NotRun" in answer.rows || answer.left_out.some(({ why }) => why !== "NotBuilt")) return false;
  return answer.arranged ? !answer.arranged.results : !answer.more;
}

/** The queries that one column shows. */
export class Queries {
  private readonly frame: Frame;
  private readonly core: Core;
  private readonly column: Column;
  private readonly shown = new Map<string, Answers>();
  private readonly ahead = new Map<BlockId, Answers>();
  /** Those that stand in a list of results or of links: there they are only named. */
  private readonly named = new Map<string, QueryRow>();

  constructor(frame: Frame, core: Core, column: Column) {
    [this.frame, this.core, this.column] = [frame, core, column];
  }

  /** Perhaps another page is in view. */
  elsewhere(): void {
    for (const answers of new Set([...this.shown.values(), ...this.ahead.values()])) answers.elsewhere();
  }

  /** Asks it before its row is there; when that comes, it shows the same answer. */
  askAhead(page: PageId, block: BlockId, query: QueryText, folded: boolean, changed: () => void): Ahead {
    const nowhere = (query: QueryText, folded: boolean): Stands => ({ key: block, query, folded, within: [page, block], show: () => {}, fold: () => {}, unfold: () => {}, copy: async () => {}, written: null });
    let wasSilent = true;
    const told = (): void => {
      if (answers.isSilent() === wasSilent) return;
      wasSilent = !wasSilent;
      changed();
    };
    const answers = new Answers(this.frame, this.core, nowhere(query, folded), told);
    this.ahead.set(block, answers);
    const isShown = (): boolean => [...this.shown.values()].includes(answers);
    return {
      isSilent: () => answers.isSilent(),
      take: (query, folded) => isShown() || answers.take(nowhere(query, folded)), // else its row says it
      end: () => {
        if (this.ahead.get(block) === answers) this.ahead.delete(block);
        if (!isShown()) answers.end();
      },
    };
  }

  /** Others stand on the screen now or near it, or one is written otherwise. */
  given(): void {
    const byKey = (rows: readonly QueryRow[]): ReadonlyMap<string, QueryRow> => new Map(rows.map((row) => [keyOf(row), row]));
    this.name(byKey(this.column.told.queries.filter((row) => !this.column.stands.isAsked(row))));
    const now = byKey(this.column.told.queries.filter((row) => this.column.stands.isAsked(row)));
    for (const [key, answers] of this.shown) if (!now.has(key)) this.leaves(key, answers);
    for (const [key, row] of now) {
      const stands = this.standing(row);
      const isTaken = new Set(this.shown.values());
      const ahead = this.ahead.get(row.block);
      const answers = this.shown.get(key) ?? (ahead && !isTaken.has(ahead) ? ahead : new Answers(this.frame, this.core, stands));
      this.shown.set(key, answers);
      if (answers.stands !== stands) answers.take(stands);
    }
  }

  /** Its row has gone. */
  private leaves(key: string, answers: Answers): void {
    const { stands } = answers;
    this.shown.delete(key);
    if ([...this.ahead.values()].includes(answers)) answers.take({ ...stands, show: () => {} });
    else answers.end();
    if (!this.column.told.grids.some((grid) => keyOf(grid) === key)) stands.show([], true);
  }

  private name(now: ReadonlyMap<string, QueryRow>): void {
    for (const [key, row] of this.named) {
      if (now.has(key)) continue;
      this.column.foot(row, []);
      this.named.delete(key);
    }
    for (const [key, row] of now) {
      this.named.set(key, row);
      this.column.foot(row, [{ key: `named ${row.query.title ?? ""}`, box: boxed(26, () => this.onlyNamed(row)), shows: null, levels: null }], standsFor(row));
    }
  }

  private onlyNamed(row: QueryRow): JSX.Element {
    const go = (how: How): void => {
      const page = this.column.nameAt(row.section);
      if (page !== null) this.frame.goToBlock(page, row.block, how);
    };
    return (
      <div class="query">
        <button class="query-name elsewhere" title={say("query.answered")} onClick={(e) => go(howOf(e))} onAuxClick={(e) => e.button === 1 && go("tab")}>
          {row.query.title ?? say("query.title")}
        </button>
        <span class="none">{say("query.notHere")}</span>
      </div>
    );
  }

  private standing(row: QueryRow): Stands {
    const { column } = this;
    const page = column.pageOf(row.section);
    return {
      key: row.block,
      query: row.query,
      folded: row.folded,
      within: page === undefined ? null : [page, row.block],
      show: (parts, isRun) => column.foot(row, parts, isRun ? standsFor(row) : null),
      fold: () => column.folds.fold(row), // the file keeps it
      unfold: (levels) => column.unfoldFeet(row, levels),
      copy: (coming) => column.transfer.copyText(coming),
      written: {
        section: row.section,
        isBuilt: (isSo) => column.told.changedBeside(row, isSo),
        arrange: (ofPages, change) => column.arrange(row, ofPages, change),
        entitle: (title) => column.entitle(row, title),
        showText: () => column.showText(row.section, row.block),
      },
    };
  }

  /** The one he is in, or in whose answer. */
  here(): ShownQuery | null {
    const row = this.column.told.queryHere();
    return (row && this.shown.get(keyOf(row))?.last) ?? null;
  }

  end(): void {
    for (const answers of this.ahead.values()) answers.end();
    this.ahead.clear();
    for (const [key, answers] of this.shown) this.leaves(key, answers);
    this.name(new Map());
  }
}

const halvesOf = (query: QueryText): readonly (Half | null)[] => (query.looks.pages_too === null || query.language === "Under" ? [null] : ["Pages", "Blocks"]);

export class Query implements ShownQuery {
  private readonly frame: Frame;
  readonly core: Core;
  stands: Stands;
  private readonly half: Half | null;
  private readonly show: (stands: Stands, parts: readonly Part[]) => void;
  /** The answer of the same query that stands above this one, if it has two. */
  private readonly above: () => Query | null;
  private here: Name | null;
  private readonly withoutTransform = createSignal<string | null>(null);
  /** The head of a page that stands right under that of the answer; its box stays while others come before it. */
  private readonly firstHead = createSignal<string | null>(null);
  private most = FIRST;
  /** So many it has asked for: none while it is folded, only how many there are. */
  private wanted = FIRST;
  /** Another number draws another sample; the same one as long as it stands on the screen. */
  private draws = Math.floor(Math.random() * 2 ** 32);
  private readonly answer: Live;
  private readonly written: Accessor<QueryText>;
  private readonly building: Accessor<boolean>;
  private readonly setBuilding: Setter<boolean>;
  private readonly setWritten: Setter<QueryText>;
  private readonly folded: Accessor<boolean>;
  private readonly setFolded: Setter<boolean>;
  /** Results of which a parent was opened in place: which. */
  private readonly opened = new Map<string, BlockId>();
  /** Pages and groups whose results are folded, by their keys; only as long as it is on the screen. */
  private readonly foldedHeads = new Set<string>();
  /** He has sorted the table only to look: no file says so. */
  private readonly sorted: Accessor<SortBy | null>;
  private readonly setSorted: Setter<SortBy | null>;
  /** The results of the answer, by page and block. */
  private hits: ReadonlyMap<string, Hit> = new Map();
  /** What its pages are called: a box stays when its page gets another name. */
  private called: ReadonlyMap<PageId, Name> = new Map();
  /** As it is written, `:collapsed? true`, until somebody opens it. */
  private startsFolded: boolean;

  constructor(frame: Frame, core: Core, stands: Stands, half: Half | null, show: Query["show"], above: Query["above"]) {
    [this.frame, this.core, this.stands, this.half, this.show, this.above] = [frame, core, stands, half, show, above];
    this.here = frame.pageInView;
    this.answer = answerTo(core, { changed: () => this.draw(), accepts: (answer) => this.accepts(answer) });
    [this.written, this.setWritten] = createSignal(stands.query);
    [this.building, this.setBuilding] = createSignal(false);
    [this.sorted, this.setSorted] = createSignal<SortBy | null>(null);
    this.startsFolded = stands.query.collapsed;
    // it stays no longer, unless other results have it still
    this.hearsNoMore = frame.drafts.onRenamed(({ old }) => this.forget({ Property: old }));
    [this.folded, this.setFolded] = createSignal(stands.folded || this.startsFolded);
    this.ask();
  }

  /** The same one, perhaps with another text or fold. */
  take(stands: Stands): void {
    const before = this.stands;
    this.stands = stands;
    if (before.query.text !== stands.query.text || before.query.language !== stands.query.language) this.withoutTransform[1](null);
    this.setWritten(stands.query);
    this.setFolded(stands.folded || this.startsFolded);
    const asked = ({ query }: Stands): string => JSON.stringify([query.text, query.language, query.looks]);
    if (asked(before) !== asked(stands)) {
      this.seen = [];
      this.askAnother();
    }
    else this.draw();
  }

  elsewhere(): void {
    const here = this.frame.pageInView;
    if (here && this.here ? isSamePage(here, this.here) : here === null && this.here === null) return;
    this.here = here;
    if (this.stands.query.asks_here) this.ask();
  }

  end(): void {
    this.hearsNoMore();
    this.forgetRows();
    this.answer.end();
    this.stands.written?.isBuilt(false);
  }

  /** Neither an answer nor a reason why there is none: nothing is to be seen of it where nobody has asked. */
  isSilent(): boolean {
    return !this.answer.failed() && saysNothing(this.answer());
  }
  /** Pages that could not be read, in which there may be more. */
  hasUnread(): boolean {
    return !!this.answer()?.not_read.length;
  }

  /** As it is asked now. */
  asked = (): AskedQuery => {
    const { text, language, looks } = this.stands.query;
    const by = this.sorted();
    const sort = by && { sort: [by] };
    const now = sort ? { ...looks, blocks: { ...looks.blocks, ...sort }, pages: { ...looks.pages, ...sort } } : looks;
    return { text: this.withoutTransform[0]() ?? text, language, looks: now, here: this.here, within: this.stands.within, draw: this.draws, half: this.half, seen: [...this.seen], stays: this.rows.map(({ page, block }) => [page, block]) };
  };

  private readonly hearsNoMore: () => void;
  /** The columns of the last answer. */
  private seen: readonly Field[] = [];
  /** The rows in which he writes: they stay till he has left the table or asks something else (design/24, TB3). */
  private rows: readonly FieldRow[] = [];
  /** That with the focus. */
  private hand: FieldRow | null = null;
  private question = 0;
  /** That to which the answer on the screen belongs. */
  private answered = 0;
  private readonly stays: Staying = {
    question: () => (this.answer(), this.answered),
    writes: (rows) => {
      const all = new Map([...this.rows, ...rows].map(({ page, block }) => [`${page} ${block}`, { page, block }]));
      if (all.size === this.rows.length) return;
      this.rows = [...all.values()];
      this.ask();
    },
    hand: (row) => (this.hand = row),
    left: () => {
      const had = this.rows.length > 0;
      this.forgetRows();
      if (had) this.ask();
      if (!this.arranged()?.results) this.draw();
    },
  };
  private forgetRows(): void {
    [this.rows, this.hand] = [[], null];
  }
  /** Somebody else has changed it, so that it fits no more: an answer to the same question had it, and this one doesn't. */
  private losesHand(answer: Answer): boolean {
    const { hand } = this;
    const has = (answer: Answer | null): boolean => hand !== null && answer !== null && hasRow(answer, hand);
    return this.answered === this.question && has(this.answer()) && !has(answer) && !this.rows.some(({ page, block }) => page === hand!.page && block === hand!.block);
  }

  /** Something else than before: whoever asks that waits for no row in which he has written. */
  private askAnother(): void {
    this.forgetRows();
    this.question++;
    this.ask();
  }
  /** The old answer stays until the new one is there; of the same question, but for what is to stay, what was found is used. */
  private ask(): void {
    this.answer.replace({ Query: this.asked() }, (this.wanted = this.wants()));
  }

  private accepts(answer: Answer): boolean {
    if (this.losesHand(answer)) {
      queueMicrotask(() => this.hand && this.stays.writes([this.hand])); // if it is deleted, the next answer doesn't have it either
      return false;
    }
    const columns = answer.arranged?.columns ?? [];
    // one that was seen stays till the question is another; the answer without it is not drawn
    const isWithout = answer.arranged?.view === "Table" && !answer.arranged.chosen && this.seen.some((one) => !columns.some((field) => isSameField(field, one)));
    if (columns.length && !isWithout) this.seen = columns;
    if (isWithout) {
      queueMicrotask(() => this.ask());
      return false;
    }
    this.hits = new Map(sectionsOf(answer).flatMap((s) => s.blocks.map((hit) => [`${s.page} ${hit.block}`, hit] as const)));
    this.called = new Map(sectionsOf(answer).map((s) => [s.page, s.name]));
    this.answered = this.question;
    return true;
  }

  /** Also from an answer that is on its way and was made before. */
  forget = (gone: Field): void => {
    const drops = (): void => {
      const seen = this.seen.filter((field) => !isSameField(field, gone));
      if (seen.length === this.seen.length) return;
      this.seen = seen;
      this.ask();
    };
    drops();
    this.core.answersStand(drops);
  };

  // --- what its menu does (`look.tsx`)

  readonly isSearch = false;
  build = (): void => {
    const above = this.above();
    if (above) return above.build();
    this.setBuilding((was) => !was);
    this.stands.written?.isBuilt(true);
  };

  get isRead(): boolean {
    return isPublished || !this.stands.written;
  }
  get isUnder(): boolean {
    return this.stands.query.language === "Under";
  }

  arranged = (): Arranged | null => this.answer()?.arranged ?? null;

  showsBlocks = (): boolean => this.arranged() !== null && this.arranged()!.view !== "Table" && !this.ofPages();

  ofPages = (): boolean => "Names" in (this.answer()?.rows ?? {});

  change = (change: LookChange): Promise<boolean> => {
    const plain = this.arranged()?.plain;
    if ("Sort" in change) this.setSorted(null);
    return this.stands.written?.arrange(this.ofPages(), plain ? unlessSo(change, plain) : change) ?? Promise.resolve(false);
  };

  search = (): Search => {
    const { text, language, looks } = this.stands.query;
    return { asks: searchFor(text, language), looks, here: this.here };
  };

  drawAgain = (): void => {
    this.draws = (this.draws + 1) % 2 ** 32;
    this.askAnother();
  };

  openLevels = (levels: number | "all"): void => {
    const now = levels === "all" ? DEEPEST : levels;
    levelsOf.set(this.stands.key, now);
    this.stands.unfold(now);
  };

  copy = (): Promise<void> => {
    const text = once(this.core, { QueryAsText: this.asked() }, ALL, this.frame.window.signal).then((answer) => (answer && "Text" in answer.rows ? answer.rows.Text : null));
    return this.stands.copy(text);
  };

  /** By this field, then the other way round, then as before. */
  private readonly sortHere = (field: SortBy["field"]): void => {
    const now = this.sorted();
    const isBy = now !== null && isSameField(now.field, field);
    const first = downFirst(field);
    this.setSorted(isBy && now.descending !== first ? null : { field, descending: isBy ? !first : first });
    this.askAnother();
  };

  private readonly moreRows = (): void => this.answer.most((this.wanted = this.most *= 2));
  private wants(): number {
    return this.folded() ? 0 : this.most;
  }
  private draw(): void {
    if (this.wanted !== this.wants()) this.answer.most((this.wanted = this.wants()));
    const parts = this.parts();
    this.show(this.stands, this.isUnder ? parts : parts.map((part) => ({ ...part, boxed: String(this.stands.key) })));
  }

  private fold(): void {
    if (this.startsFolded) {
      this.startsFolded = false;
      if (!this.stands.folded) return this.take(this.stands);
    }
    this.stands.fold();
  }

  private parts(): Part[] {
    const plain = (key: string, high: number, view: () => JSX.Element): Part => ({ key, box: boxed(high, view), shows: null, levels: null });
    if (this.isUnder && this.folded()) return []; // its block says it, with the arrow that it has
    const parts = this.half === "Blocks" ? [] : [this.isUnder ? plain("head", 26, () => this.headOfTable()) : plain("head", this.stands.gathers ? 20 : 31, () => this.head())];
    if (this.half) parts.push(plain(`half ${this.half}`, 26, () => this.headOfHalf()));
    const answer = this.answer();
    const arranged = this.arranged();
    if (!answer || !arranged || this.folded() || (answer.more && !this.isThere(answer))) return parts;
    if (arranged.view === "Table") {
      // W5: where he writes stays till he leaves it, or his next letters would have no place
      if (arranged.results || this.isUnder || this.hand) parts.push(plain(`table ${this.half}`, 30 * (arranged.cells.length + 1), () => this.table()));
    } else if (arranged.groups.length) this.inGroups(parts, plain, answer, arranged);
    else if ("Names" in answer.rows) this.names(parts, plain, answer.rows.Names, arranged.heads, "");
    else this.blocks(parts, plain, this.stands.gathers ? gathered(sectionsOf(answer)) : sectionsOf(answer), arranged, "");
    if (answer.more) parts.push(plain(`more ${this.half}`, 26, () => <More left={this.answer()?.more ?? 0} show={this.moreRows} />));
    return parts;
  }

  private inGroups(parts: Part[], plain: Plain, answer: Answer, arranged: Arranged): void {
    let at = 0;
    const names = "Names" in answer.rows ? answer.rows.Names : [];
    const sections = [...sectionsOf(answer)];
    for (const group of arranged.groups) {
      if (!group.shown) return;
      const key = `group ${this.half} ${group.key}`;
      parts.push(plain(key, 38, () => this.groupHead(key)));
      const isFolded = this.foldedHeads.has(key);
      if (this.ofPages()) {
        const to = at + group.shown;
        if (!isFolded) this.names(parts, plain, names.slice(at, to), arranged.heads.slice(at, to), `${key} `);
        at = to;
        continue;
      }
      // no section goes over the end of a group
      const its: Section[] = [];
      for (let left = group.shown; left > 0 && sections.length; left -= its.at(-1)!.blocks.length) its.push(sections.shift()!);
      if (!isFolded) this.blocks(parts, plain, its, arranged, `${key} `);
    }
  }

  /** Pages, each with what stands on it before its blocks, to write in. `within`: before the keys, as it can stand in several groups. */
  private names(parts: Part[], plain: Plain, names: readonly Named[], heads: readonly (BlockId | null)[], within: string): void {
    names.forEach(({ name, page }, at) => {
      const view = (): JSX.Element => (
        <div class="pages">
          <PageName frame={this.frame} name={name} />
        </div>
      );
      const part = plain(`${within}name ${name}`, 26, view);
      const head = heads[at] ?? null;
      parts.push(page !== null && head !== null ? { ...part, shows: { page, block: head } } : part);
    });
  }

  private blocks(parts: Part[], plain: Plain, sections: readonly Section[], arranged: Arranged, within: string): void {
    // under a group that is a page its name would stand twice
    const hasPages = (arranged.by_page || this.stands.gathers === true) && arranged.view !== "Excerpts" && arranged.group !== "Page";
    const high = this.stands.gathers ? ([29, 37] as const) : ([36, 38] as const);
    const seen = new Set<PageId>();
    sections.forEach(({ page, name, blocks }, at) => {
      // sorted, a page may stand there more than once
      const key = `${within}page ${page}${seen.has(page) ? ` ${at}` : ""}`;
      seen.add(page);
      if (hasPages) {
        if (at === 0 && !within) this.firstHead[1](key);
        parts.push(plain(key, high[at === 0 && !within ? 0 : 1], () => this.pageHead(key, page, name)));
        if (this.foldedHeads.has(key)) return;
      }
      for (const hit of blocks) parts.push(this.result(page, name, hit, arranged, within, hasPages || arranged.group === "Page"));
    });
  }

  private result(page: PageId, name: Name, hit: Hit, { ways, view }: Arranged, within: string, isUnderPage: boolean): Part {
    const id = `${page} ${hit.block}`;
    const key = `${within}${view} ${id}`;
    const open = (above: BlockId): void => {
      this.opened.set(key, above);
      this.draw();
    };
    const inside = view === "Excerpts" ? hit.inside.length : 0;
    const stands = (): JSX.Element => (
      <div classList={{ excerpt: !isUnderPage }}>
        <When when={!isUnderPage && ways}>
          <PageName frame={this.frame} name={this.nameOf(page, name)} />
        </When>
        <When when={ways}>
          <Way hit={(this.answer(), this.hits.get(id))} open={open} />
        </When>
        <When when={inside}>
          <span class="none">{sayCount("query.inside", inside)}</span>
        </When>
      </div>
    );
    const has = (ways && (!isUnderPage || hit.above.length > 0)) || inside > 0;
    const levels = levelsOf.get(this.stands.key) ?? (view === "Excerpts" ? 0 : "asThere");
    const high = isUnderPage ? 24 : ways && hit.above.length ? 32 : 29;
    return { key, box: has ? boxed(high, stands) : null, shows: { page, block: this.opened.get(key) ?? hit.block }, levels };
  }

  // --- what is drawn

  /** Not only their number, as it was asked while it was folded. */
  private isThere(answer: Answer): boolean {
    return "Names" in answer.rows ? answer.rows.Names.length > 0 : sectionsOf(answer).length > 0;
  }

  /** How many there are; empty: that is not known yet, or it was not run. */
  private count(): string {
    const arranged = this.arranged();
    if (this.written().asks_nothing) return say("query.empty");
    if (!arranged || this.answer()!.whole === "StillLooking") return "";
    const { results, matches } = arranged;
    return results < matches ? say("query.sampled", { n: results, of: matches }) : sayCount("query.count", results);
  }

  /** Null: that is not said by a number alone. */
  private results(): number | null {
    const arranged = this.arranged();
    return !this.written().asks_nothing && arranged && this.answer()!.whole !== "StillLooking" && arranged.results >= arranged.matches ? arranged.results : null;
  }

  notRun(): NotRun | null {
    const rows = this.answer()?.rows;
    return rows && "NotRun" in rows ? rows.NotRun : null;
  }

  private head(): JSX.Element {
    return (
      <header class="query" onContextMenu={(e) => (e.preventDefault(), this.frame.menu("query", say("query.look"), { query: this }, pointOf(e)))}>
        {this.title()}
        <When when={!this.half}>
          <Count words={this.count()} number={this.results()} />
        </When>
        <button class="fold" aria-label={say("query.fold")} aria-expanded={!this.folded()} onClick={() => this.fold()} />
        <When when={!this.isRead}>
          <button class="quiet edit" onClick={() => this.showText()}>
            {say("query.edit")}
          </button>
          <button class="quiet build" aria-expanded={this.building()} onClick={() => this.frame.buildQuery(this)}>
            {say("command.query/build")}
          </button>
        </When>
        <When when={!this.half}>{this.said()}</When>
        <When when={this.building()}>
          <Conditions core={this.core} frame={this.frame} section={this.stands.written!.section} query={(this.written(), this.asked())}
            empty={this.arranged()?.matches === 0} text={() => this.showText()} close={() => this.build()} />
        </When>
      </header>
    );
  }

  /** Over the rows of a block that is a table: its own words stand above it. */
  private headOfTable(): JSX.Element {
    const count = (): string => (this.arranged() ? sayCount("query.rows", this.arranged()!.results) : "");
    return (
      <header class="query of-table" onContextMenu={(e) => (e.preventDefault(), this.frame.menu("query", say("query.look"), { query: this }, pointOf(e)))}>
        <span class="none count">{count()}</span>
        {this.said()}
      </header>
    );
  }

  /** Pages and blocks are found apart, and each is counted and looks as it is wanted. */
  private headOfHalf(): JSX.Element {
    return (
      <header class="query half" onContextMenu={(e) => (e.preventDefault(), this.frame.menu("query", say("query.look"), { query: this }, pointOf(e)))}>
        <strong>{say(this.half === "Pages" ? "seek.ofPages" : "seek.ofBlocks")}</strong>
        <span class="none count">{this.count()}</span>
        {this.said()}
      </header>
    );
  }

  /** What is said of an answer beside how many there are. */
  private said(): JSX.Element {
    return (
      <>
        <IconButton of="settings" words={say(this.isUnder ? "query.lookOfTable" : "query.look")} does={(e) => this.frame.menu("query", say("query.look"), { query: this }, boxOf(e.currentTarget))} />
        {/* in the line of the head: a line of its own would move the heading away from who presses it twice */}
        <When when={this.sorted()}>
          {(by) => (
            <p class="here">
              {say("query.sortedHere", { field: nameOfField(by().field), way: wayOf(by()) })}{" "}
              <button class="quiet" onClick={() => (this.setSorted(null), this.askAnother())}>
                {say("query.notSorted")}
              </button>
            </p>
          )}
        </When>
        <Lacks answer={this.answer()} failed={this.answer.failed()} again={this.answer.retry} />
        <When when={isSameReason(this.above()?.notRun() ?? null, this.notRun()) ? null : this.notRun()}>{(why) => <p class="problem">{whyNot(why())}</p>}</When>
        <When when={this.withoutTransform[0]()}>
          <p class="here">
            {say("query.isWithoutTransform")}{" "}
            <button class="quiet" onClick={() => (this.withoutTransform[1](null), this.askAnother())}>
              {say("query.withTransform")}
            </button>
          </p>
        </When>
        <When when={filterOn(this.answer())}>
          {(words) => (
            <button class="quiet" disabled={this.isRead} onClick={() => computed(this.frame, this)}>
              {words()}
            </button>
          )}
        </When>
        <When when={filterOff(this.answer())}>{(why) => <p class="problem">{why()}</p>}</When>
        <For each={this.answer()?.left_out}>{(part) => <p class="problem">{whyLeftOut(part)}</p>}</For>
        <Alternatives frame={this.frame} query={this} answer={this.answer()} run={(text) => (this.withoutTransform[1](text), this.askAnother())} />
        <When when={this.arranged()?.view !== "Table" && this.arranged()?.totals.length}>
          <TotalsOf totals={this.arranged()!.totals} />
        </When>
      </>
    );
  }

  /** A click makes it a line to write in. */
  private title(): JSX.Element {
    const [isWritten, setWritten] = createSignal(false);
    const begin = (): void => {
      // whose signs can't be read has no place for a title: there the words have to be put right first
      if (this.notRun()?.why === "NotWhole") this.showText();
      else setWritten(true);
    };
    const end = (title: string | null): void => {
      setWritten(false);
      if (title !== null && title.trim() !== (this.written().title ?? "")) this.stands.written?.entitle(title);
    };
    /** Where it stood is out of sight, or the query is no more. */
    const gone = (): Owner | null => {
      const [within, before, { window }] = [this.stands.within, this.written().title ?? "", this.frame];
      return within && {
        stands: () => standsIn(this.core, ...within),
        hands: (title) => {
          if (title.trim() === before) return;
          void window.wishToHear({ SetQueryTitle: { page: within[0], block: within[1], title } }).then((why) => why !== null && window.around.homeless(title));
        },
      };
    };
    if (this.isRead) return <strong class="query-name">{this.written().title ?? say("query.title")}</strong>;
    return (
      <When
        when={isWritten()}
        fallback={
          <button class="query-name" title={say("query.rename")} onClick={begin}>
            {this.written().title ?? say("query.title")}
          </button>
        }
      >
        <WrittenLine words={this.written().title ?? ""} empty={say("query.title")} label={say("query.rename")} gone={gone} end={end} />
      </When>
    );
  }

  private showText(): void {
    this.setBuilding(false);
    this.stands.written?.showText();
  }

  private nameOf(page: PageId, before: Name): Name {
    this.answer();
    return this.called.get(page) ?? before;
  }

  private pageHead(key: string, page: PageId, name: Name): JSX.Element {
    const [folded, fold] = this.folding(key);
    return <GroupHead isFirst={this.firstHead[0]() === key} frame={this.frame} name={this.nameOf(page, name)} folded={folded()} fold={fold} />;
  }

  private groupHead(key: string): JSX.Element {
    const [folded, fold] = this.folding(key);
    const group = (): Group | undefined => this.arranged()?.groups.find((one) => `group ${this.half} ${one.key}` === key);
    const words = (): string => (group()?.of.length ? wordsOf(group()!) : say("query.nothing", { field: nameOfField(this.arranged()!.group!) }));
    return (
      <When when={group()}>
        {(group) => (
          <div class="group of-answer">
            <button class="fold" aria-label={say("query.foldGroup", { group: words() })} aria-expanded={!folded()} onClick={fold} />
            <strong>{group().of.length ? <CellOf frame={this.frame} cell={group().of} /> : words()}</strong>
            <span class="none">{say("query.results", { n: group().results })}</span>
            <TotalsOf totals={group().totals.filter((total) => total.of !== "Count")} />
          </div>
        )}
      </When>
    );
  }

  private folding(key: string): readonly [Accessor<boolean>, () => void] {
    const [folded, setFolded] = createSignal(this.foldedHeads.has(key));
    const fold = (): void => {
      if (!this.foldedHeads.delete(key)) this.foldedHeads.add(key);
      setFolded(this.foldedHeads.has(key));
      this.draw();
    };
    return [folded, fold];
  }

  private table(): JSX.Element {
    const written = this.stands.written;
    const page = written && this.frame.window.pageOf(written.section)?.name;
    const under = this.isUnder && page && this.stands.within ? { on: this.stands.within, page } : null;
    return (
      <AnswerTable
        frame={this.frame}
        answer={this.answer}
        sort={this.sortHere}
        more={() => this.answer()?.more && this.arranged()!.cells.length >= this.most && this.moreRows()}
        stays={this.stays}
        {...(written ? { query: this } : {})}
        {...(under ? { adds: { ...under, all: () => this.answer.most((this.wanted = this.most = ALL)) } } : {})}
      />
    );
  }
}

/** What is said of the answer as a whole, and other questions that are offered where this one is not run as it is written. */
export function Alternatives(props: { readonly frame: Frame; readonly query: ShownQuery; readonly answer: Answer | null; readonly run?: (text: string) => void }): JSX.Element {
  const ask = ([action, asks]: Answer["alternatives"][number]): void => {
    // another question is looked at as a search; the same without its sort is run here
    if (action === "WithoutTransform" && props.run && "Query" in asks) props.run(asks.Query.text);
    else props.frame.go({ View: { name: "search", about: { Search: { ...props.query.search(), asks } } } }, "front");
  };
  return (
    <>
      <When when={props.answer?.mismatched}>{(count) => <p class="problem">{sayCount("query.mismatched", count())}</p>}</When>
      <When when={props.answer?.alternatives.length}>
        <p class="problem ways-out">
          <For each={props.answer!.alternatives}>{(one) => <button onClick={() => ask(one)}>{say(`query.${one[0]}`)}</button>}</For>
        </p>
      </When>
    </>
  );
}

const hasRow = (answer: Answer, { page, block }: FieldRow): boolean => (block === null ? "Names" in answer.rows && answer.rows.Names.some((name) => name.page === page) : sectionsOf(answer).some((s) => s.page === page && s.blocks.some((hit) => hit.block === block)));

/** Each page once: the days first, that with the nearest date before the others, then the pages by their names. */
function gathered(sections: readonly Section[]): readonly Section[] {
  const pages = new Map<PageId, Section>();
  for (const section of sections) {
    const before = pages.get(section.page);
    pages.set(section.page, before ? { ...before, blocks: [...before.blocks, ...section.blocks] } : section);
  }
  return [...pages.values()].sort((a, b) => Number(b.is_day) - Number(a.is_day) || (a.is_day ? 0 : compareWords(said(a.name), said(b.name))));
}

/** Only the number is seen; the words are there for who listens, and on pointing. */
function Count(props: { readonly words: string; readonly number: number | null }): JSX.Element {
  return (
    <span class="none count" classList={{ bare: props.number !== null }} title={props.words} data-number={props.number === null ? undefined : sayNumber(props.number)}>
      {props.words}
    </span>
  );
}

type Plain = (key: string, high: number, view: () => JSX.Element) => Part;

/** The change; without a line for what is so anyway. */
export function unlessSo(change: LookChange, plain: AnswerLook): LookChange {
  const line = <T,>(wanted: T | null, is: T): T | null => (JSON.stringify(wanted) === JSON.stringify(is) ? null : wanted);
  if ("View" in change) return { View: line(change.View, plain.view ?? "List") };
  if ("Sort" in change) return { Sort: line(change.Sort, plain.sort ?? []) };
  if ("Group" in change) return { Group: line(change.Group, plain.group ?? "Nothing") };
  if ("LargestFirst" in change) return { LargestFirst: line(change.LargestFirst, plain.largest_first ?? false) };
  if ("Sample" in change) return { Sample: line(change.Sample, plain.sample ?? 0) };
  if ("Totals" in change) return { Totals: line(change.Totals, plain.totals ?? []) };
  if ("Ways" in change) return { Ways: line(change.Ways, plain.ways ?? true) };
  return change; // what is written of columns is always what was chosen
}

const wordsOf = ({ of }: Group): string => of.map((piece) => piece.words).join("");

/** Two answers of one query are mostly not there for one reason, which is said once. */
export const isSameReason = (a: NotRun | null, b: NotRun | null): boolean => a !== null && b !== null && a.part === b.part && a.why === b.why;
export const whyNot = ({ part, why }: NotRun): string => say(`queries.NotRun.${why}`, { part });
const NOT_RUN = ["DoesNotFit", "NotBuilt", "NotKnown", "NotWhole", "TooDeep"] as const;
const LEFT_OUT = ["AsInLogseq", "AsksNothing", "InGroups", "NotBuilt", "SwitchedOff"] as const;
/** What is said of an answer that leaves Tine, as a piece or on paper: the core puts it there. */
export const answerLabels = (): AnswerLabels => ({
  pages: say("seek.ofPages"),
  blocks: say("seek.ofBlocks"),
  count_one: say("query.count.one"),
  count_other: say("query.count.other", { n: "{n}" }),
  sampled: say("query.sampled", { n: "{n}", of: "{of}" }),
  not_counted: say("take.label.notCounted", { n: "{n}" }),
  too_many: say("take.label.cutQueries"),
  not_run: say("take.label.queryNotRun"),
  not_run_why: Object.fromEntries(NOT_RUN.map((why) => [why, whyNot({ why, part: "{part}" })])),
  filter_off: say("computed.off", { reason: "" }).trim(),
  left_out_why: Object.fromEntries(LEFT_OUT.map((why) => [why, whyLeftOut({ why, part: "{part}" })])),
  digits: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(sayNumber).join(""),
  thousands: sayNumber(1000).replace(/\p{Nd}/gu, ""),
});
export const whyLeftOut = ({ part, why }: LeftOut): string => say(`queries.LeftOut.${why}`, { part });
