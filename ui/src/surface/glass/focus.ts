// What a letter or a command goes to: a cursor, a selection of blocks, or nothing (W2). CodeMirror always has a selection of
// its own; it counts only while this says "cursor".
import { Annotation, type ChangeDesc, EditorSelection, EditorState, type Extension, StateEffect, StateField, Transaction, type TransactionSpec } from "@codemirror/state";
import type { ViewUpdate } from "@codemirror/view";
import type { BlockId, PageId } from "../../channel";
import type { DrawBox } from "./slots";
import { drawn, layoutField, layoutOf, type Layout, type Group, whole, withinRows } from "./layout";

/** Whole blocks, as a list: what comes to stand between them is not in it (W3). */
export interface Blocks {
  readonly section: number;
  readonly blocks: readonly BlockId[];
  /** Where the selection was begun: perhaps under one of the blocks. */
  readonly anchor: BlockId;
  /** The one of the blocks at which it goes on. */
  readonly head: BlockId;
}
export type Focus = "cursor" | "nothing" | Blocks;

export const setFocus: ReturnType<typeof StateEffect.define<Focus>> = StateEffect.define<Focus>();
/** The change comes from us, not from the user's hand. */
export const ours: ReturnType<typeof Annotation.define<true>> = Annotation.define<true>();

export const focusOf = (state: EditorState): Focus => state.field(focusField);

/** The rows of a selection from one row to another in the same section: the uppermost ones; each stands for all under it. An
 *  embed is chosen by the block that holds it (W14). */
export function blocksBetween(layout: Layout, anchor: number, head: number): Blocks | "nothing" {
  const { groups } = layout;
  if (!groups[anchor] || !groups[head]) return "nothing";
  const a = whole(groups[anchor]);
  const roots: Group[] = [];
  for (const g of groups.slice(Math.min(anchor, head), Math.max(anchor, head) + 1)) {
    if (whole(g).section === a.section && g.state !== "Head" && !(roots.length && g.depth > roots.at(-1)!.depth)) roots.push(g);
  }
  const blocks = [...new Set(roots.map((g) => whole(g).block))];
  const last = head < anchor ? blocks[0] : blocks.at(-1);
  return last === undefined ? "nothing" : { section: a.section, blocks, anchor: a.block, head: last };
}

/** The selection goes on from where it was begun to this row; what has come between its blocks meanwhile stays out of it (W3). */
export function stretchedTo(layout: Layout, now: Blocks, to: number): Blocks | "nothing" {
  const head = layout.findWhole(now.section, now.head) ?? to;
  const anchor = layout.findWhole(now.section, now.anchor) ?? head;
  const [before, next] = [blocksBetween(layout, anchor, head), blocksBetween(layout, anchor, to)];
  if (next === "nothing" || before === "nothing") return next;
  const between = new Set(before.blocks.filter((b) => !now.blocks.includes(b)));
  const blocks = next.blocks.filter((b) => !between.has(b));
  const last = to < anchor ? blocks[0] : blocks.at(-1);
  return last === undefined ? "nothing" : { ...next, blocks, head: last };
}
/** Those of these blocks that are there, from the first to the last. */
export function chosenOf(layout: Layout, section: number, all: readonly BlockId[]): Blocks | null {
  const rows = all.flatMap((block) => layout.findWhole(section, block) ?? []).sort((a, b) => a - b);
  const blocks = [...new Set(rows.map((row) => whole(layout.groups[row]!).block))];
  return blocks.length ? { section, blocks, anchor: blocks[0]!, head: blocks.at(-1)! } : null;
}

/** Of a row: is its block one of those selected? What only stands under one is not. */
export function isChosen(focus: Focus): (g: Group) => boolean {
  if (typeof focus === "string") return () => false;
  const blocks = new Set(focus.blocks);
  return (g) => whole(g).section === focus.section && blocks.has(whole(g).block);
}

/** One block more, or one less if it goes back to where it was begun: always with all that is under it. */
export function stretched(layout: Layout, now: Blocks, down: boolean): Focus {
  const { groups } = layout;
  const isMine = (g: Group): boolean => whole(g).section === now.section;
  const head = layout.findWhole(now.section, now.head)!;
  const anchor = layout.findWhole(now.section, now.anchor) ?? head;
  let to = head + (down ? 1 : -1);
  if (down) {
    const { depth } = groups[head]!;
    while (groups[to] && !(isMine(groups[to]!) && groups[to]!.depth <= depth)) to++;
    if (head < anchor && !(to <= anchor)) to = head + 1; // begun under this block: it goes, its children stay
  }
  while (groups[to] && !isMine(groups[to]!)) to += down ? 1 : -1;
  return groups[to] ? stretchedTo(layout, now, to) : now;
}

/** What Select all takes next: the block over those that are selected; over the uppermost there is the whole section. */
export function withMore(layout: Layout, now: Blocks): Focus {
  const chosen = isChosen(now);
  const uppermost = layout.groups.reduce((up, g, row) => (chosen(g) && !(layout.groups[up]!.depth <= g.depth && chosen(layout.groups[up]!)) ? row : up), 0);
  const parent = layout.kin(uppermost, "parent");
  // a selection stays in its section: the row over the others of an embed is chosen as the block that holds it, which is elsewhere
  const isHere = parent !== undefined && whole(layout.groups[parent]!).section === now.section;
  return isHere ? blocksBetween(layout, parent, parent) : allOf(layout, now.section);
}

export function allOf(layout: Layout, section: number): Focus {
  const rows = [...layout.groups.keys()].filter((r) => whole(layout.groups[r]!).section === section && layout.groups[r]!.state !== "Head");
  return rows.length ? blocksBetween(layout, rows[0]!, rows.at(-1)!) : "nothing";
}

/** Those of them that are still there; if none is, but they stand in another section, they were moved there: rather in one
 *  that the column was given than in an embed. Else there is no selection. */
function remaining(before: Focus, layout: Layout): Focus {
  if (typeof before === "string") return before;
  const rows = layout.groups.map(whole).filter((g) => before.blocks.includes(g.block));
  const isGiven = (section: number): boolean => layout.groups.some((g) => g.within === section);
  const other = rows.some((g) => g.section === before.section) ? undefined : (rows.find((g) => isGiven(g.section)) ?? rows[0]);
  const focus = other ? { ...before, section: other.section } : before;
  const there = new Set(rows.filter((g) => g.section === focus.section).map((g) => g.block));
  const blocks = focus.blocks.filter((b) => there.has(b));
  if (blocks.length === focus.blocks.length) return focus;
  const end = (b: BlockId): BlockId => (there.has(b) ? b : blocks[0]!);
  return blocks.length ? { ...focus, blocks, anchor: end(focus.anchor), head: end(focus.head) } : "nothing";
}

/** The cursor goes, and so does the page: no row is drawn anew for it. */
export const leavesAll: ReturnType<typeof StateEffect.define<null>> = StateEffect.define<null>();
/** Something else than the heights may look otherwise by this. */
export const looksAnew = (u: ViewUpdate): boolean => u.docChanged || u.selectionSet || u.viewportChanged || u.transactions.some((tr) => tr.effects.some((e) => !e.is(leavesAll)));

export const focusField: StateField<Focus> = StateField.define<Focus>({
  create: () => "nothing",
  update(before, tr) {
    for (const e of tr.effects) {
      if (e.is(setFocus)) return e.value;
      if (e.is(leavesAll)) return "nothing";
    }
    if (tr.effects.some((e) => e.is(drawn))) return remaining(before, tr.state.field(layoutField));
    return before;
  },
});

/** The two ends of what is selected in the text; null: nobody writes. */
type Written = { readonly anchor: number; readonly head: number } | null;
const writes = (state: EditorState): Written => (focusOf(state) === "cursor" ? state.selection.main : null);
const moved = (at: Written, changes: ChangeDesc): Written => at && { anchor: changes.mapPos(at.anchor), head: changes.mapPos(at.head) };

/** The mouse is pressed in the text, or is let go. */
export const setPressed: ReturnType<typeof StateEffect.define<boolean>> = StateEffect.define<boolean>();
/** `before`: where somebody wrote when the mouse was pressed. `reads`: it was let go, and has selected words of a row that nobody
 *  writes in: that row goes on looking as it is read, until a key or a click does something there (chapter 02). null: neither. */
interface Pressed {
  readonly before: Written;
  readonly reads: boolean;
}
export const pressedField: StateField<Pressed | null> = StateField.define<Pressed | null>({
  create: () => null,
  update(held, tr) {
    const before = held && moved(held.before, tr.changes);
    for (const e of tr.effects) {
      if (!e.is(setPressed)) continue;
      if (e.value) return { before: held?.reads ? null : moved(writes(tr.startState), tr.changes), reads: false };
      return held && !held.reads && hasWordsBeside(tr.state, before) ? { before: null, reads: true } : null;
    }
    if (!held?.reads) return held && tr.docChanged ? { before, reads: false } : held;
    // the user's own hand goes on there; what a command does to the words leaves them as they look
    if (!tr.annotation(ours)) return tr.docChanged || tr.selection ? null : held;
    return hasWordsBeside(tr.state, null) ? held : null;
  },
});
/** Words are selected in another row than this one. */
function hasWordsBeside(state: EditorState, before: Written): boolean {
  const now = writes(state);
  if (!now || now.anchor === now.head) return false;
  const row = (at: number): number | undefined => layoutOf(state).place(state.doc, at)?.row;
  return !before || row(before.head) !== row(now.head);
}
/** Are words selected in a row that nobody writes in? */
export const onlyReads = (state: EditorState): boolean => state.field(pressedField)?.reads ?? false;

/**
 * Where somebody writes, for how the rows look: there the signs show. As long as the mouse is pressed that is where it was, or the
 * words would move away under it, and what is selected would be others than those it goes over.
 */
export function writtenAt(state: EditorState): Written {
  const held = state.field(pressedField);
  return held ? held.before : writes(state);
}
export function writtenRow(state: EditorState): number | undefined {
  const at = writtenAt(state);
  return at ? layoutOf(state).place(state.doc, at.head)?.row : undefined;
}

/** What can be done with the page, on a button behind its title. */
export interface Offer {
  readonly page: PageId;
  readonly words: string;
  /** All there is to say, for who stays on it. */
  readonly hint?: string;
  /** It says that something has happened to the page, and is to be seen; the others are quiet. */
  readonly isSign?: boolean;
  /** Drawn small right behind the title, without its words. */
  readonly picture?: "star" | "more";
  /** It is so now, and shows it. */
  readonly isOn?: boolean;
  readonly does: (button: HTMLElement) => void;
}
export const areSameOffers = (a: readonly Offer[], b: readonly Offer[]): boolean => a.length === b.length && a.every((one, i) => one.page === b[i]?.page && one.words === b[i]?.words && one.isOn === b[i]?.isOn);

/** All that a row says, or only the query in it. */
export type StandsFor = "row" | "query" | null;

/** A part of the column with rows of its own: a page, a day, a block with what is under it; or an embed in one. */
export interface Section {
  /** null: no rows, only the box. */
  readonly section: number | null;
  /** Its rows stand among those of another section, and nothing above them but the box of one that was put there. */
  readonly isEmbed: boolean;
  /** The name of the page it comes from, if nothing beside it says that. */
  readonly from?: string | undefined;
  readonly title: string | null;
  /** That stands over the column already: only what is offered is drawn, if something is. */
  readonly isNamed?: boolean;
  /** The page with that title is a day. */
  readonly isDay: boolean;
  readonly isToday: boolean;
  /** It is a part of this answer: all its parts, one after the other, stand in one box. */
  readonly answer: string | null;
  /** That box has no line round it. */
  readonly isPlain?: boolean;
  /** Only with a title. */
  readonly offers: readonly Offer[];
  /** It may only be read, so there is no cursor in it (T14). The words say why; they stand above the title. */
  readonly readOnly: string | null;
  /** The row under which it was put, with others in the order they are told; `instead`: for what of that
   *  row's text its box stands, as long as nobody writes there. */
  readonly under: { readonly section: number; readonly block: BlockId; readonly instead: StandsFor } | null;
  /** What somebody else draws between the title and the first row. */
  readonly over: { readonly name: string; readonly draw: DrawBox } | null;
  /** What somebody else draws above all that. One of the same name stays as it was drawn. */
  readonly box: { readonly name: string; readonly draw: DrawBox } | null;
}
export const setSections: ReturnType<typeof StateEffect.define<readonly Section[]>> = StateEffect.define<readonly Section[]>();
export const sectionsField: StateField<readonly Section[]> = StateField.define<readonly Section[]>({
  create: () => [],
  update: (before, tr) => tr.effects.reduce((v, e) => (e.is(setSections) ? e.value : v), before),
});
export const sectionsOf = (state: EditorState): readonly Section[] => state.field(sectionsField);

/** Was it put under a row, as the answer of a query is? It stands among its holder's rows as an embed does, but is none. */
export const isPutUnder = (state: EditorState, section: number): boolean => sectionsOf(state).some((s) => s.section === section && s.under !== null);

export const isReadOnly = (sections: readonly Section[], section: number): boolean => (sections.find((s) => s.section === section)?.readOnly ?? null) !== null;

/** What the user's hand may do to the document: write where the cursor is, within one row (W2, W3). */
const hand = (isPointed: () => boolean): Extension => EditorState.transactionFilter.of((tr: Transaction): TransactionSpec | readonly TransactionSpec[] => {
  if (tr.annotation(ours) || (!tr.docChanged && !tr.selection)) return tr;
  const [layout, doc] = [layoutOf(tr.startState), tr.startState.doc];
  if (!layout.groups.length) return tr; // the page is on its way, and what is composed meanwhile waits here (W6)
  if (tr.docChanged) return focusOf(tr.startState) === "cursor" && withinRows(tr.startState, tr.changes) ? tr : [];
  // when the text gets the focus back, the browser may put a cursor of its own somewhere: selected blocks stay
  if (typeof focusOf(tr.startState) !== "string" && tr.annotation(Transaction.userEvent) === "select" && !isPointed()) return [];
  const { anchor, head } = tr.newSelection.main;
  const [from, to] = [layout.place(doc, anchor)!.row, layout.place(doc, head)!.row];
  const where = from !== to ? blocksBetween(layout, from, to) : isReadOnly(sectionsOf(tr.startState), layout.groups[to]!.section) ? "nothing" : "cursor";
  const selection = from === to ? tr.newSelection : EditorSelection.single(head);
  return [tr, { selection, effects: setFocus.of(where), sequential: true }];
});

/** `isPointed`: the mouse or a finger was the last to do something here, not a key and not the way back to it. */
export const focus = (isPointed: () => boolean): Extension => [layoutField, focusField, pressedField, sectionsField, hand(isPointed), EditorState.allowMultipleSelections.of(false)];
