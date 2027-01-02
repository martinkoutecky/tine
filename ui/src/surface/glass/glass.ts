import { EditorSelection, EditorState, findClusterBreak, type Transaction, type TransactionSpec } from "@codemirror/state";
import { type BlockInfo, BlockType, Direction as Reading, EditorView, keymap, dropCursor, type MouseSelectionStyle } from "@codemirror/view";
import { cursorDocEnd, cursorDocStart, standardKeymap } from "@codemirror/commands";
import type { BlockId, Caret, Holding, Incoming, Mark, MarkKind, Rows, Stamped } from "../../channel";
import type { Fault } from "../fallen";
import { type Later, isPlace } from "../later";
import type { Between, InRow, Mouse, Says, Transfer } from "./asks";
import { BothWays, pastWord } from "./both-ways";
import { drawAtRest, type Still } from "./at-rest";
import { Composing } from "./composing";
import { Copies } from "./copies";
import { cutsOf, TOO_LONG, withCuts } from "./cut";
import { type Due, DueWord } from "./due";
import { allOf, type Blocks, blocksBetween, chosenOf, focus, focusOf, type Focus, isChosen, isReadOnly, leavesAll, looksAnew, onlyReads, ours, type Section, sectionsOf, setFocus, setPressed, setSections, stretched, stretchedTo, withMore } from "./focus";
import { setOnlyCode, onlyCode, rowWithSigns } from "./only-code";
import { withoutFences } from "./fences";
import { coloursAnew, edgeInItsBox } from "./code";
import { acrossAt, guideAt, type Steps, stepsOf, textAt } from "./guides";
import { exchanges, hearsOwn, isAtOnce, readPending, readRightly } from "./input";
import { bringToEye, found, type FoundPart, placeOf, setFound } from "./found";
import { isLetter, Keys, nameOf, type Turn, type Waiting } from "./keys";
import { type Late, Overtaken } from "./overtaken";
import { type Bar, type Landing, landingAt, lineUnder, type RowOf, scrollsAt } from "./landing";
import { drawn, type Group, type Kin, Layout, layoutOf, type Place, whole, withItsRow } from "./layout";
import { type Looks, looks, titleAt } from "./look";
import { after, inOrder, redraw } from "./redraw";
import { pinHeight, pinned } from "./pinned";
import { answerWith } from "./answers";
import { clickOrDrag } from "./grip";
import { emptyPair, paired, type Paired, widenedBefore } from "./pairs";
import { type OnPicture, pictureOfBox, pictureUnder, pull } from "./picture";
import { Boxes, boxesAnew, type DrawSlot, isBeside, wordsOfBox } from "./slots";
import { Fit } from "./fit";
import type { Endings } from "./dress";
import { thread } from "./thread";
import { asks, bringTo, drawsCaretAnew, handOn, heldStill, isOpened, keepsInSight, shine, topmost, withoutRoom } from "./still";
import { boxOfLines, inBox, isBoxAt } from "./table";
import { type Copyable, Copying } from "./copying";
import { isBracket, isReference, markOf, pageOf, placeAt, referenceAround, typedAs } from "./words";

/** On the scroll bar of what is wider than its place. */
const isOnScrollBar = (e: MouseEvent): boolean => e.target instanceof HTMLElement && e.target.matches(".formula.wide, .code-box") && e.offsetY >= e.target.clientHeight;

/** What is to be drawn after something was done or heard. */
export interface Drawing {
  readonly rows: readonly Rows[];
  /** Where the cursor is afterwards; null: this column has none. */
  readonly caret: Caret | null;
  /** Where the letters end that are selected from there. */
  readonly anchor: number | null;
  /** Blocks that are selected now instead of a cursor, in this section and in no other that shows them; null: as it is. */
  readonly selected: { readonly section: number; readonly blocks: readonly BlockId[] } | null;
}

/** How the user wants to write (his settings). */
export interface Habits {
  /** Brackets and quotes close themselves. */
  readonly closesPairs: boolean;
  /** `->` and `--` are shown as real signs, become them as they are typed, or are left alone. */
  readonly arrows: "Shown" | "Turned" | "LeftAlone";
  /** Lines of code that are too long go on below; else the code scrolls sideways. */
  readonly wrapsCode: boolean;
  /** What the topmost row stands under stays in sight above it. */
  readonly pinsParents: boolean;
  /** The path from the cursor up to the outermost row is shown along the guide lines. */
  readonly showsPath: boolean;
  /** Enter adds a line and Shift+Enter begins a block, not the other way round. */
  readonly entersLines: boolean;
  /** Undo and Redo take only what was done on the page one is on. */
  readonly undoesHere: boolean;
  /** A picked link gets a blank behind it. */
  readonly blankBehindLink: boolean;
  /** What a link or tag shows of a nested name that is its only words, by the name; one that isn't there is shown whole.
   *  null: all are. Another map each time that something in it is otherwise. */
  readonly endings: Endings | null;
}

/** What was pressed with the mouse or a finger besides text. */
export type Pressed = { readonly arrow: Caret } | { readonly guide: Caret } | { readonly bullet: Holding } | { readonly beside: Caret; readonly what: string } | { readonly picture: OnPicture } | { readonly tick: Caret } | { readonly mark: MarkKind; readonly at: Caret };

/** Where on the screen, as an event of the mouse says it. */
export type Point = Pick<MouseEvent, "clientX" | "clientY">;

/** What the user's hand does; `glass` says only what, and draws what comes back. */
export interface Hands {
  readonly inRow: InRow;
  readonly says: Says;
  readonly stands: Between;
  readonly mouse: Mouse;
  readonly transfer: Transfer;
  /** The part from `at` to `to` of a row's text was exchanged for `text`. Told before the letters are drawn. */
  letters(at: Caret, to: number, text: string, composition: number | null): Drawing;
  /** The cursor was moved; `anchor`: with letters selected from here on. */
  caret(to: Caret | null, anchor: number | null): Drawing;
  /** By Escape there is neither cursor nor selection any more; this is where the next letter would have gone. */
  leftFrom(at: Caret): void;
  /** From now on nothing from elsewhere may come for this row. */
  composing(row: Caret): void;
  /** This stands in the row that is composed in, or was, whichever event has told of it (W4). */
  reads(row: Caret, text: string, composition: number | null): Drawing;
  /** The composition in the row is over. What waited for the row comes back. */
  composed(): Drawing;
  /** Backspace behind the signs with which a line of a list begins takes them all; false: there are none. */
  eraseSigns(): boolean;
  /** Backspace and Delete are asked for only at the edge of a row. False: the key means nothing here. */
  key(name: string): boolean;
  /** Asked before a key means anything else: a menu may stand under the cursor (W12). `time`: when it was pressed.
   *  "waits": keys wait from now on, and this is the first of them. */
  menuKey(name: string, time: number): boolean | "waits";
  /** Not null: of one block its words alone. */
  readonly isWords: boolean;
  /** The title of this section was clicked; false: that means nothing more than the row under it. */
  pressTitle(section: number): boolean;
  /** The text of a block is to be written in that shows another in its place (W9). */
  open(section: number, block: BlockId): Drawing;
  /** This was composed, and the place it was meant for has not come (W6) or takes nothing more (T14). It is to be offered back. */
  homeless(text: string): void;
  readonly drawSlot: DrawSlot;
  /** So many parents at most are pinned above the topmost row. */
  readonly pins: number;
  /** How this block is called there. */
  called(of: Holding): string;
  /** How the user wants to write, now. */
  habits(): Habits;
  /** A key waits for its target (W6). */
  keyWaits(): void;
  /** An Escape, pressed at this time; true: he has ended the wait. */
  endsBy(time: number): boolean;
  /** Keys that waited, behind one that gave the focus to something else: for that they were pressed. */
  leads(keys: readonly Turn[]): void;
  /** Does it. False: `near` has fallen before anything came of it, so it is to wait for the next one. */
  comesOf(does: () => void): boolean;
  /** What the hand has changed is told and drawn. */
  draws(does: () => void): void;
  /** A fault of ours that CodeMirror has caught (W17). */
  fails(why: Fault): void;
  /** Where one writes was clicked while keys wait. False: it is not to wait for them. */
  clickWaits(): boolean;
  /** This place, for what is done there later (W2). */
  stamped(at: Caret): Stamped | null;
  /** The turn of this has come. */
  plays(one: Later): void;
  /** Other rows are on the screen or near it, or in them stands something else than before; or the cursor is elsewhere. */
  seen(): void;
}

/** Letters of one row that are selected, from here to there. */
export type SelectedText = NonNullable<Target["part"]> & { readonly text: string };

/** A place in the block, from where the cursor stands. */
export type InBlock = "start" | "end" | "lineStart" | "lineEnd" | "wordBefore" | "wordBehind";

/** What a command goes to. */
export interface Target {
  readonly caret: Caret | null;
  readonly anchor: number | null;
  readonly blocks: readonly BlockId[];
  readonly section: number | null;
  /** What a command for whole blocks goes to: in an embed's first row not that block but the one that holds it (W14). */
  readonly whole: { readonly section: number; readonly blocks: readonly BlockId[] } | null;
  /** The letters that are selected in the row with the cursor. */
  readonly part: { readonly from: Caret; readonly to: number } | null;
}

/** CodeMirror's keys for moving and erasing in a text, without those that are commands here or reach beyond a row. */
const textKeys = standardKeymap.filter(({ key, run }) => key !== "Enter" && key !== "Mod-a" && run !== cursorDocStart && run !== cursorDocEnd);

/** What of a line and the boxes at it is at this height. */
const partAt = (line: BlockInfo, height: number): BlockInfo =>
  Array.isArray(line.type) ? (line.type as readonly BlockInfo[]).find((part) => height < part.bottom)! : line;

/** Pixels kept free above and below the cursor. */
const SOME_ROOM = 40;
/** So far under the upper edge comes a row that is brought to the eye. */
const FROM_EDGE = 60;

/** Where files go that are dropped: this place in a row, or a block of their own under all of a section, whose last row that is. */
type DropPlace = { readonly caret: Caret; readonly position: number } | { readonly under: number; readonly next: number | null; readonly row: number };

/** A column: rows on the screen, the cursor in them, and what the keyboard does to them. */
/** What is seen when something was drawn; whoever draws has to say it.
 *  `cursor`: the cursor comes into sight, wherever it was: his hand is at it, as when he types.
 *  `cursorIfMoved`: what is on the screen stands still, unless this puts the cursor elsewhere: then that is seen. For what comes
 *  from elsewhere, and for a menu or a button, which one may use far from the cursor.
 *  `stays`: what is on the screen stands still, wherever the cursor is.
 *  A row: this one stands still, for the hand is at it. */
export type Sees = "cursor" | "cursorIfMoved" | "stays" | RowOf;

export type Way = "up" | "down" | "left" | "right";

/** What `Glass.atRest` has drawn. */
export interface AtRest {
  draw(rows: Rows["rows"]): void;
  end(): void;
}

export class Glass {
  private readonly view: EditorView;
  private readonly hands: Hands;
  /** With nothing in it: what is at rest begins from here. */
  private readonly resting: EditorState;
  private readonly looks: Looks;
  private readonly keys: Keys;
  private readonly composing: Composing;
  private readonly dueWord: DueWord;
  private readonly overtaken: Overtaken;
  private readonly fit: Fit;
  /** While the mouse is pressed in the text: what is to end that. */
  private lets: AbortController | null = null;
  /** The letter that was clicked last, and on which side of the mouse it stands; null: it was no click into plain text. */
  private hit: { readonly pos: number; readonly assoc: -1 | 1 } | null = null;
  /** Where the line of text that was clicked last began and ended on the screen, before signs appeared in it; until something else happens. */
  private clicked: { readonly home: number; readonly end: number } | null = null;
  /** Where the mouse has put the cursor, and where it stands instead (`outsideSigns`): what is chosen from there on begins there. */
  private moved: { readonly from: number; readonly to: number } | null = null;
  private readonly copying: Copying;
  private readonly copies = new Copies(() => this.bringCopies());
  /** Keys waited when the word was begun that is being composed: its turn among them. */
  private wordWaits: number | null = null;
  /** There was a cursor when the mouse was pressed last. */
  private wasWriting = false;
  private isPointed = false;
  private sections: readonly number[] = [];
  private readonly boxes: Boxes;
  private toggled: ReadonlySet<number> = new Set();

  constructor(parent: HTMLElement, hands: Hands) {
    this.hands = hands;
    const asks = { says: hands.says, showsArrows: () => hands.habits().arrows === "Shown", endings: () => hands.habits().endings };
    this.looks = looks({
      inRow: hands.inRow,
      isLate: (g) => this.copies.has(g),
      isLeftAlone: (g) => this.composing.row?.block === g.block && this.composing.row.section === g.section,
      boxes: (this.boxes = new Boxes(hands.drawSlot, (row) => hands.stands.placeOf(row), asks)),
      isJustToggled: (g) => this.toggled.has(g.block),
      wrapsCode: () => hands.habits().wrapsCode,
      ...asks,
    });
    this.resting = EditorState.create({ extensions: [focus(() => false), this.looks.extension, found] });
    this.view = new BothWays({
      parent,
      state: EditorState.create({
        extensions: [
          focus(() => this.isPointed),
          this.looks.extension,
          found,
          pinned({
            most: () => hands.pins,
            called: (g) => hands.called(whole(g)),
            picked: (g) => this.scrollTo(g.section, g.block, 0, "shines"),
          }),
          readRightly,
          thread(() => hands.habits().showsPath),
          EditorState.transactionFilter.of((tr) => this.outsideSigns(tr)),
          EditorState.transactionFilter.of((tr) => this.keepsFences(tr)),
          EditorState.transactionExtender.of((tr) => this.intoCode(tr)),
          EditorView.inputHandler.of((_, from, to, text) => this.pair(from, to, text)),
          keymap.of(textKeys),
          // each line has a direction of its own (look.ts): Home, End, the arrows and a click go by it
          EditorView.perLineTextDirection.of(true),
          EditorView.lineWrapping,
          EditorView.exceptionSink.of((why: Fault) => hands.fails(why)),
          EditorView.mouseSelectionStyle.of((_, e) => this.clickedAgain(e)),
          EditorView.updateListener.of((u) => (u.viewportChanged || u.geometryChanged || u.transactions.length) && this.fit?.look()),
          EditorView.updateListener.of((u) => looksAnew(u) && hands.seen()),
          EditorView.cursorScrollMargin.of({ x: 5, y: SOME_ROOM }),
          EditorView.editorAttributes.of((view) => ({ class: `focus-${typeof focusOf(view.state) === "string" ? focusOf(view.state) : "blocks"}` })),
          EditorView.domEventHandlers({
            mousedown: (e) => this.mousedown(e) || this.isPressed(e),
            contextmenu: (e) => this.contextmenu(e),
            copy: (e) => this.hands.transfer.copy(e, false) || this.nothingChosen(e),
            cut: (e) => this.hands.transfer.copy(e, true) || this.nothingChosen(e),
            paste: (e) => {
              this.hands.transfer.pasting(e, this.wasWriting);
              return this.stopped(e);
            },
          }),
          dropCursor(),
        ],
      }),
      dispatchTransactions: (trs) => hands.draws(() => this.update(trs)),
    });
    this.fit = new Fit(this.view, () => this.cursor()?.row, () => !this.composing.row && !this.composing.isOn);
    this.keys = new Keys(this.view, (e) => this.press(e), (text) => this.typeWord(text), (e) => this.overtaken.takes(e), (one) => this.hands.plays(one), (time) => this.hands.endsBy(time), () => this.hands.keyWaits(), (keys) => this.hands.leads(keys), (does) => this.hands.comesOf(does));
    this.composing = new Composing(this.view, (isRowKnown) => this.beginComposing(isRowKnown), () => this.settle(), (word) => this.placeWord(word));
    this.dueWord = new DueWord(this.view, () => this.composing.number, (word, isDue) => this.wordGoesWithKeys(word, isDue), (due, word) => this.putBack(due, word), (word) => this.composing.end(word));
    this.overtaken = new Overtaken(this.view, () => this.composing.number, () => !this.composing.isOn && !this.dueWord.isDue, (late) => this.putBefore(late));
    for (const [type, isPointed] of [["pointerdown", true], ["keydown", false], ["blur", false]] as const) {
      this.view.contentDOM.addEventListener(type, () => void (this.isPointed = isPointed), true);
    }
    // An input method is about to write: WebKitGTK says 229 also for a word that comes without any key. Later is too late: it takes
    // what is selected away before it says that a composition begins, and the word would come beside it.
    hearsOwn(this.view, "keydown", (e) => e.keyCode === 229 && this.opensRow(), true);
    hearsOwn(this.view, "beforeinput", (e) => this.opensForText(e), true);
    // the steps of this text are the core's; WebKit has one list for the window, and would go on here when those of a field are used up
    hearsOwn(this.view, "beforeinput", (e) => e.inputType.startsWith("history") && e.preventDefault(), true);
    // A word is about to come in place of what was selected. If that took a sign away, the row is drawn anew, and WebKit, whose cursor
    // stood in what is gone, would write the word at the start of the row.
    hearsOwn(this.view, "input", (e) => {
      if ((e as InputEvent).inputType !== "deleteByComposition") return;
      readPending(this.view);
      this.paintCursor();
    });
    handOn(this.view);
    this.copying = new Copying(this.view.dom, this.view.scrollDOM, hands.says.forCopy, (e) => this.copyableAt(e));
    // The scrollbar's press has the scroller itself for its target. Like the wheel, it moves neither the focus nor the user to here.
    this.view.scrollDOM.addEventListener("mousedown", (e) => e.target === this.view.scrollDOM && (e.preventDefault(), e.stopPropagation()));
    // Whoever gave the focus back (a small window that closes): CodeMirror sets the browser's cursor only 10 ms later, and without it WebKit drops a letter.
    // Before the next key, but not within the focusing: there WebKit would bring the cursor into sight, away from what one sees.
    this.view.contentDOM.addEventListener("focus", () => queueMicrotask(() => this.isPointed || !this.view.hasFocus || this.view.focus()));
    this.view.contentDOM.addEventListener("blur", () => {
      this.composing.end(""); // WebKitGTK may never say it
      this.overtaken.look();
      this.settle();
    });
  }

  /** The sections of the column from top to bottom; their rows come with `draw`. `atTop`: as there. */
  /** A section at rest, outside of this editor and as it would look here. */
  atRest(into: HTMLElement, section: number): AtRest {
    const [outer, scroller, content] = [this.view.dom, this.view.scrollDOM, this.view.contentDOM].map(({ className }) => Object.assign(document.createElement("div"), { className }));
    into.append(outer!);
    outer!.append(scroller!);
    scroller!.append(content!);
    const draws = (): void => {
      const { decorations, wrappers } = (look ??= this.looks.atRest(view))();
      content!.replaceChildren();
      const old = undo;
      undo = drawAtRest(content!, view, decorations, wrappers);
      old(); // behind that: a box that stands in both is not drawn anew
    };
    const still: { -readonly [K in keyof Still]: Still[K] } = { state: this.resting, viewport: { from: 0, to: 0 }, dom: outer!, dispatch: draws, requestMeasure: () => {} };
    const view = still as EditorView;
    let look: ReturnType<Looks["atRest"]> | null = null;
    let undo = (): void => {};
    return {
      draw: (rows) => {
        const { layout, changes } = redraw(layoutOf(this.resting), this.resting.doc, after([], [{ section, at: 0, gone: 0, rows }], [section]), null);
        still.state = this.resting.update({ changes, effects: drawn.of(layout), annotations: ours.of(true) }).state;
        still.viewport = { from: 0, to: still.state.doc.length };
        draws();
      },
      end: () => (undo(), outer!.remove()),
    };
  }

  show(sections: readonly Section[], atTop = false): void {
    readPending(this.view);
    this.sections = sections.flatMap((s) => (s.isEmbed || s.section === null ? [] : [s.section]));
    const { groups } = layoutOf(this.view.state);
    const all = inOrder(this.copies.brought(groups), this.sections);
    const { row } = this.composing;
    if (row && !all.some((g) => g.section === row.section && g.block === row.block)) this.composing.release();
    this.put(all, this.asItIs(), "stays", sections, atTop);
    if (groups.length && !all.length) {
      withoutRoom(this.view.scrollDOM);
      this.view.scrollDOM.scrollTop = 0;
    }
    this.leaveReadOnly();
  }

  /** No cursor is here any more, and other pages are to come: what stands here is left as it looks until then. */
  leaves(): void {
    readPending(this.view);
    this.view.dispatch({ effects: leavesAll.of(null), annotations: ours.of(true) });
  }

  /** There is no cursor in a page that can only be read (T14); a word is composed to its end before it goes (W4). */
  private leaveReadOnly(): void {
    const row = this.cursor()?.row;
    if (row === undefined || this.composing.row || !isReadOnly(sectionsOf(this.view.state), layoutOf(this.view.state).groups[row]!.section)) return;
    this.view.dispatch({ effects: setFocus.of("nothing"), annotations: ours.of(true) });
  }

  // --- drawing

  /** Other rows, and the cursor or the selection where it is. */
  asItIs(rows: readonly Rows[] = []): Drawing {
    const { caret, anchor } = this.target;
    return { rows, caret, anchor, selected: null };
  }

  /** In the task of the key, never a frame later: the next letter would find the rows of before (W6).
   *  `atTop`: nor may the first row move, if one is at the very top.
   *  `seesTop`: he has put it in himself, perhaps far from the cursor: the topmost row he sees stays, wherever the cursor is. */
  draw(drawing: Drawing, sees: Sees, atTop = false, seesTop = false): void {
    readPending(this.view);
    const { state } = this.view;
    const { groups } = layoutOf(state);
    if (this.keys.wait && !groups.length && drawing.rows.length && state.doc.length) this.keys.add(state.doc.toString());
    const { caret, rows } = drawing;
    const now = rows.length || (caret && this.copies.has(caret)) ? this.copies.brought(groups) : groups;
    this.put(rows.length ? after(now, rows, this.sections) : now, drawing, sees, null, atTop, seesTop);
  }

  /** The rows on the screen, and some above and below. */
  onScreen(): readonly Group[] {
    const { state, viewport } = this.view;
    const layout = layoutOf(state);
    const [first, last] = [viewport.from, viewport.to].map((at) => layout.place(state.doc, at)?.row);
    return first === undefined || last === undefined ? [] : layout.groups.slice(first, last + 1);
  }

  /** So many rows are drawn of what this section shows. */
  countOf(section: number): number {
    return layoutOf(this.view.state).groups.filter((g) => g.within === section).length;
  }

  /** For reopening a page, count from the start of its section, including the rows of embeds. */
  rowInSection(section: number, block: BlockId): number {
    const layout = layoutOf(this.view.state);
    const row = layout.find(section, block);
    return row === undefined ? -1 : row - layout.firstRow(layout.groups[row]!.within)!;
  }

  /** Is there such a row? */
  has(section: number, block: BlockId): boolean {
    return layoutOf(this.view.state).find(section, block) !== undefined;
  }

  /** What comes of letters that are on the screen already. */
  private drawLetters(drawing: Drawing): void {
    const layout = layoutOf(this.view.state);
    if (this.copies.wait(drawing, layout, this.view.state.doc)) this.put(layout.groups, drawing, "cursor", null, false);
    else this.draw(drawing, "cursor");
  }

  private bringCopies(): void {
    if (!this.copies.areLate) return;
    readPending(this.view);
    this.put(this.copies.brought(layoutOf(this.view.state).groups), null, "stays", null, false);
  }

  /** `all`: the rows there are to be. `drawing` null: the cursor stays between the letters where it is. `sections`: they are others than before. */
  private put(all: readonly Group[], drawing: Drawing | null, sees: Sees, sections: readonly Section[] | null, atTop: boolean, seesTop = false): void {
    const { state } = this.view;
    const before = layoutOf(state);
    const focused = focusOf(state);
    const hasBlocks = typeof focused !== "string"; // then CodeMirror's own selection stands wherever somebody wrote last
    const cursor = this.cursor();
    const own = cursor && before.groups[cursor.row]!;
    const kept = this.composing.row ?? own;
    const next = redraw(before, state.doc, all, kept);
    const changes = state.changes(next.changes);
    const doc = changes.apply(state.doc);

    // a cursor at the very start of its row stays with the row when others are put in there, also behind it if it is empty. The
    // selection is named only where it is not what CodeMirror makes of it by itself: naming it ends a composition
    const ownNow = next.layout === before ? cursor?.row : own ? next.layout.find(own.section, own.block) : undefined;
    const ownEnd = ownNow === undefined ? Infinity : next.layout.end(doc, ownNow);
    const carried = (at: number): number => {
      const along = changes.mapPos(at, 1);
      return own && at === before.start(state.doc, cursor.row) && along <= ownEnd ? along : changes.mapPos(at, -1);
    };
    const { anchor, head } = state.selection.main;
    const mapped = EditorSelection.single(carried(anchor), carried(head));
    const caret = drawing?.caret;
    const same = drawing && this.stays(own, drawing);
    const row = same ? ownNow : caret ? next.layout.find(caret.section, caret.block) : undefined;
    const goal = caret && row !== undefined && !(this.composing.isOn && same) ? { row, at: caret.at } : null;
    const position = goal ? next.layout.position(doc, goal) : null;
    const selectedTo = goal && drawing?.anchor != null ? next.layout.position(doc, { ...goal, at: drawing.anchor }) : position;
    const moved = position !== null && (position !== mapped.main.head || selectedTo !== mapped.main.anchor || !cursor);
    const focus = drawing && this.focusAfter(next.layout, drawing.selected, row);
    if (next.layout === before && !moved && !focus && !sections) return;

    const change = (): void =>
      this.view.dispatch({
        changes,
        ...(moved ? { selection: { anchor: selectedTo!, head: position } } : mapped.eq(state.selection.map(changes)) ? {} : { selection: mapped }),
        effects: [drawn.of(next.layout), ...(sections ? [setSections.of(sections)] : []), ...(focus ? [setFocus.of(focus)] : [])],
        scrollIntoView: sees === "cursor" && (!hasBlocks || moved),
        annotations: ours.of(true),
      });
    const to = moved && caret ? before.find(caret.section, caret.block) : undefined;
    const atHand = typeof sees === "object" ? (before.find(sees.section, sees.block) ?? before.findWhole(sees.section, sees.block)) : undefined;
    const handRow = hasBlocks ? before.findWhole(focused.section, focused.head) : cursor?.row;
    if (sees !== "cursor" || hasBlocks) heldStill(this.view, seesTop ? [] : [atHand, to, handRow], sections ? 0 : firstChanged(before, next.layout), atTop, moved && sees === "cursorIfMoved" ? position : null, change);
    else change();
    if (sees === "cursor" && hasBlocks && !this.isHeadSeen()) this.seesHead();
    const now = this.cursor();
    // also if its line, which was there before, has only now become a row, as on a page without blocks
    if (now && (!cursor || before.groups[cursor.row]!.depth !== next.layout.groups[now.row]!.depth)) this.paintCursor();
  }

  /** The word that is being composed would end. */
  private paintCursor(): void {
    if (!this.composing.row) drawsCaretAnew(this.view);
  }

  private stays(own: Group | null, { caret }: Drawing): boolean {
    return own !== null && caret?.section === own.section && caret.block === own.block;
  }

  /** null: as it is. */
  private focusAfter(layout: Layout, selected: Drawing["selected"], row: number | undefined): Focus | null {
    const now = focusOf(this.view.state);
    if (row !== undefined) return now === "cursor" ? null : "cursor";
    const blocks = selected && chosenOf(layout, selected.section, selected.blocks);
    if (blocks) return blocks;
    return now === "cursor" && !this.composing.row ? "nothing" : null;
  }

  /** If all down to the cursor fits into the window, it is seen from the title on (Q45). At once, or it would be seen to jump. */
  fromTheTop(): void {
    const at = this.view.coordsAtPos(this.view.state.selection.main.head); // it has been scrolled to by now
    const box = this.view.scrollDOM;
    if (at && at.bottom - box.getBoundingClientRect().top + box.scrollTop <= box.clientHeight) {
      asks(this.view); // what stood there until the pages came is not to be brought back
      box.scrollTop = 0;
    }
    isOpened(this.view);
  }

  // --- what the hand does

  private update(trs: readonly Transaction[]): void {
    const hand = trs.filter((tr) => !tr.annotation(ours));
    const drawings = hand.flatMap((tr) => this.tell(tr));
    const [first, last] = [this.view.viewport.from, this.view.viewport.to].map((at) => trs.reduce((at, { changes }) => changes.mapPos(at), at));
    this.view.update(trs);
    const { head } = this.view.state.selection.main;
    const goesFar = trs.some((tr) => tr.scrollIntoView) && (head < first! || head > last!);
    if (hand.some((tr) => tr.docChanged)) this.clicked = null;
    for (const { changes } of trs) this.moved &&= { from: withItsRow(changes, this.moved.from), to: withItsRow(changes, this.moved.to) };
    for (const { changes } of trs) this.clicked &&= { home: withItsRow(changes, this.clicked.home), end: withItsRow(changes, this.clicked.end) };
    for (const { changes } of trs) this.hit &&= { ...this.hit, pos: changes.mapPos(this.hit.pos) };
    for (const { changes } of trs) for (const kept of [this.dueWord, this.overtaken]) kept.moves(changes);
    if (drawings.length) this.drawLetters(together(drawings));
    // a click or a finger has put the cursor into a copy that is late: its place is found again in the new text, and told then
    if (hand.some((tr) => tr.selection && this.isInCopy(this.view.state))) {
      this.bringCopies();
      this.draw(together(this.tellCursor(this.view.state, !hand.some((tr) => tr.docChanged))), "cursor");
    }
    this.leaveReadOnly();
    this.cutAnew();
    if (goesFar) this.view.lineBlockAtHeight(0); // CodeMirror scrolls now: else what it has drawn there costs a whole frame before it is seen
  }

  private tell(tr: Transaction): Drawing[] {
    if (!layoutOf(tr.startState).groups.length) return [];
    const before = layoutOf(tr.startState);
    const number = this.composing.number ?? this.dueWord.arrives ?? (isAtOnce(tr) ? this.composing.another() : null);
    const told = exchanges(tr).map((x) => this.hands.letters(this.caretAt(before, x.place), x.to, x.text, number));
    if (!tr.selection) return told;
    // `near` puts the cursor behind the letters; where the hand has put it elsewhere, that is told as well
    if (told.length && tr.newSelection.main.empty && behindLetters(tr) === tr.newSelection.main.head) return told;
    return this.isInCopy(tr.state) ? told : [...told, ...this.tellCursor(tr.state, !told.length)];
  }

  /** The cursor is in a row whose text is not yet drawn. */
  private isInCopy(state: EditorState): boolean {
    const layout = layoutOf(state);
    const place = layout.place(state.doc, state.selection.main.head);
    return place !== null && this.copies.has(layout.groups[place.row]!);
  }

  /** `alone`: no letters came with it. */
  private tellCursor(state: EditorState, alone: boolean): Drawing[] {
    const read = alone && !this.composing.isOn && this.composing.row ? this.composed() : [];
    return [...read, this.cursorIs(state)];
  }

  private cursorIs(state: EditorState): Drawing {
    const { caret, anchor } = this.targetIn(state);
    return this.hands.caret(caret, anchor);
  }

  /** True: done, or nothing for anybody else. */
  private press(e: KeyboardEvent): boolean {
    const name = nameOf(e);
    if (!isLetter(e)) {
      this.settle();
      this.bringCopies();
    }
    const { clicked } = this;
    this.clicked = null;
    const taken = this.hands.menuKey(name, e.timeStamp);
    if (taken === "waits") this.keys.add(e);
    if (taken) return true;
    const now = focusOf(this.view.state);
    if (now === "cursor" && isLetter(e)) return false; // where one writes, a letter is a letter, whatever it means elsewhere
    if (now === "cursor" && clicked && this.toEdge(name, clicked)) return true;
    if (now === "cursor") return this.pressInText(name) ?? this.hands.key(name);
    if (typeof now !== "string" && this.pressOnBlocks(name)) return true;
    if (now === "nothing" && /^mod\+(home|end)$/.test(name)) {
      asks(this.view);
      this.view.scrollDOM.scrollTop = name === "mod+home" ? 0 : this.view.scrollDOM.scrollHeight;
      return true;
    }
    if (this.hands.key(name)) return true;
    return !name.startsWith("mod+") && !(this.isPlaying && isLetter(e)); // a letter that has waited is not lost: it is offered back
  }

  /**
   * A click, or Up and Down, into a row whose signs are not drawn: at the begin and the end of a line the cursor stands before
   * and behind all of them, as it looks, or the next letter would be a part of the link. Words selected there: `Looks.selected`.
   */
  private outsideSigns(tr: Transaction): Transaction | readonly TransactionSpec[] {
    if (!tr.selection || tr.docChanged || !tr.isUserEvent("select") || tr.annotation(ours)) return tr;
    const { anchor, head, from, to: till, empty } = tr.selection.main;
    const isPointed = tr.isUserEvent("select.pointer");
    if (!empty && !isPointed) return tr;
    const chosen = empty ? null : this.looks.selected(this.view, from, till);
    if (chosen) {
      if (chosen.from === from && chosen.to === till) return tr;
      return [tr, { selection: anchor < head ? { anchor: chosen.from, head: chosen.to } : { anchor: chosen.to, head: chosen.from } }];
    }
    const line = tr.startState.doc.lineAt(head);
    const [home, end] = [this.looks.outside(this.view, head, false), this.looks.outside(this.view, head, true)];
    const to = end === line.to ? end : home === line.from ? home : head;
    // the mouse says the same place again while it is pressed, when the signs are drawn
    if (isPointed && to === head && head === this.moved?.from) return [tr, { selection: { anchor: this.moved.to } }];
    if (isPointed && to !== head) this.moved = { from: head, to };
    return to === head && empty ? tr : [tr, { selection: { anchor: to } }];
  }

  /** Backspace and Delete beside a fence leave it as it is (chapter 02). */
  private keepsFences(tr: Transaction): Transaction | readonly TransactionSpec[] {
    const { main } = tr.startState.selection;
    if (!tr.docChanged || !tr.isUserEvent("delete") || tr.annotation(ours) || !main.empty) return tr;
    const row = this.cursor()?.row;
    return row === undefined ? tr : (withoutFences(tr, this.looks.codeBlocks(this.view, row)) ?? tr);
  }

  /** A click into code whose block doesn't show its signs: it goes on without them, and he writes in the code alone. */
  private intoCode(tr: Transaction): Pick<TransactionSpec, "effects"> | null {
    if (!tr.selection || tr.docChanged || !tr.isUserEvent("select.pointer") || tr.annotation(ours)) return null;
    const { from, to, head } = tr.newSelection.main;
    const code = this.looks.codeAt(this.view, head);
    if (!code || from < code.from || to > code.to) return null;
    const row = layoutOf(tr.startState).place(tr.startState.doc, head)?.row;
    return rowWithSigns(tr.startState) === row ? null : { effects: setOnlyCode.of(code) };
  }

  /** The row shows its signs, as one writes in it, and not in its code alone. */
  isWhole({ section, block }: Caret): boolean {
    const { state } = this.view;
    const row = layoutOf(state).find(section, block);
    return row !== undefined && this.cursor()?.row === row && !onlyCode(state);
  }

  /** Home and End right after a click are for the line one saw when one clicked: the signs that appeared may have broken it anew. */
  private toEdge(name: string, { home, end }: NonNullable<Glass["clicked"]>): boolean {
    const key = name.replace("shift+", "");
    const { main } = this.view.state.selection;
    if ((key !== "home" && key !== "end") || !main.empty) return false;
    const head = key === "home" ? home : end;
    const { state } = this.view;
    if (layoutOf(state).place(state.doc, head)?.row !== this.cursor()?.row) return false; // no such key leads into another row
    this.view.dispatch({ selection: { anchor: key === name ? head : main.anchor, head }, userEvent: "select", scrollIntoView: true });
    return true;
  }

  /** false: the key is the editor's. undefined: it is no key of the text, but perhaps a command. */
  private pressInText(name: string): boolean | undefined {
    const { state } = this.view;
    const { main } = state.selection;
    const { row, at } = this.cursor()!;
    const layout = layoutOf(state);
    if (/(^|\+)(backspace|delete)$/.test(name) && this.opensRow()) return true; // nothing goes that one has not seen
    switch (name) {
      case "escape":
        this.select(blocksBetween(layout, row, row));
        return true;
      case "contextmenu":
      case "shift+f10": {
        const { left, bottom } = this.view.coordsAtPos(main.head) ?? { left: 0, bottom: 0 };
        this.hands.mouse.menu(whole(layout.groups[row]!), { clientX: left, clientY: bottom });
        return true;
      }
      case "shift+enter":
        if (this.hands.habits().entersLines) return this.hands.key(name);
        this.type("\n");
        return true;
      case "mod+home":
      case "mod+end":
      case "mod+shift+home":
      case "mod+shift+end": {
        const isEnd = name.endsWith("end");
        const to = layout.edge(row, isEnd);
        const head = isEnd ? layout.end(state.doc, to) : layout.start(state.doc, to);
        const anchor = name.includes("shift") ? main.anchor : head;
        this.view.dispatch({ selection: { anchor, head }, userEvent: "select", scrollIntoView: true });
        return true;
      }
      case "backspace":
        if (!main.empty) return false;
        if (at === 0 && layout.groups[row]!.state === "Empty") return this.leaveEmptyRow(row);
        return at === 0 ? this.hands.key(name) || true : this.eraseOverCut(at, true) || this.erasePair() || this.hands.eraseSigns();
      case "delete":
        if (!main.empty) return false;
        return main.head === layout.end(state.doc, row) ? this.hands.key(name) || true : this.eraseOverCut(at, false);
      case "up":
      case "down":
        return this.intoBox(row, name === "down") || undefined;
      default:
        return undefined;
    }
  }

  /** There is no block to take away: only the cursor goes back, and the row with it (W7). */
  private leaveEmptyRow(row: number): boolean {
    const { state } = this.view;
    const layout = layoutOf(state);
    if (layout.edge(row, false) === row) return true;
    this.view.dispatch({ selection: { anchor: layout.end(state.doc, row - 1) }, userEvent: "select", scrollIntoView: true });
    return true;
  }

  /** Where the screen breaks a line and the text does not, the letter beyond the break is meant (W10). */
  private eraseOverCut(at: number, back: boolean): boolean {
    const { doc, selection } = this.view.state;
    const layout = layoutOf(this.view.state);
    const { row } = this.cursor()!;
    const later = doc.lineAt(layout.position(doc, { row, at }));
    if (!layout.groups[row]!.cuts.includes(at) || selection.main.head !== (back ? later.from : later.from - 1)) return false;
    const earlier = doc.line(later.number - 1);
    const changes = back
      ? { from: earlier.from + findClusterBreak(earlier.text, earlier.length, false), to: earlier.to }
      : { from: later.from, to: later.from + findClusterBreak(later.text, 0, true) };
    this.view.dispatch({ changes, userEvent: "delete" });
    return true;
  }

  private pressOnBlocks(name: string): boolean {
    const now = focusOf(this.view.state) as Blocks;
    const layout = layoutOf(this.view.state);
    const row = (block: BlockId): number => layout.findWhole(now.section, block)!;
    switch (name) {
      case "escape": {
        const { doc, selection } = this.view.state;
        const [head, at] = [row(now.head), layout.place(doc, selection.main.head)];
        const end = layout.place(doc, layout.end(doc, head));
        const cursor = at?.row === head ? at : end;
        if (cursor) this.hands.leftFrom(this.caretAt(layout, cursor));
        const isStillThere = at !== null && layout.rowOver(at.row, isChosen(now)) !== undefined; // the selection has grown, or stayed
        this.select("nothing", cursor && !isStillThere ? layout.position(doc, cursor) : undefined);
        return true;
      }
      case "enter": {
        const { doc } = this.view.state;
        if (layout.groups[row(now.head)]!.section !== now.section) {
          this.showText(now.section, now.head);
          return true;
        }
        this.view.dispatch({ selection: { anchor: layout.end(doc, row(now.head)) }, userEvent: "select.enter", scrollIntoView: true });
        return true;
      }
      case "mod+home":
      case "mod+end":
      case "mod+shift+home":
      case "mod+shift+end": {
        let to = layout.edge(row(now.head), name.endsWith("end"));
        if (layout.groups[to]!.state === "Head") to++; // a selected one stands under it
        this.selectInSight(name.includes("shift") ? stretchedTo(layout, now, to) : blocksBetween(layout, to, to));
        return true;
      }
      case "up":
      case "down": {
        const from = row(now.head);
        const by = name === "up" ? -1 : 1;
        let to = from + by;
        while (layout.groups[to]?.state === "Head") to += by; // no block
        if (!layout.groups[to]) to = from;
        this.selectInSight(blocksBetween(layout, to, to));
        return true;
      }
      case "shift+up":
      case "shift+down":
        this.selectInSight(stretched(layout, now, name === "shift+down"));
        return true;
      case "contextmenu":
      case "shift+f10": {
        this.selectInSight(now);
        const line = this.view.coordsAtPos(layout.start(this.view.state.doc, row(now.head)), 1);
        this.hands.mouse.menu({ section: now.section, block: now.head }, { clientX: line?.left ?? 0, clientY: line?.bottom ?? 0 });
        return true;
      }
      default:
        return false;
    }
  }

  /** The code, the text, the block, the one over it, and so on to all of the section; without a cursor from the block that had it last. */
  selectMore(): boolean {
    const { state } = this.view;
    const [layout, now, { main }] = [layoutOf(state), focusOf(state), state.selection];
    const at = layout.place(state.doc, main.head);
    if (!at) return false;
    const [from, to] = [layout.start(state.doc, at.row), layout.end(state.doc, at.row)];
    const code = now === "cursor" ? this.looks.codeAt(this.view, main.head) : null;
    if (code && main.from >= code.from && main.to <= code.to && main.to - main.from < code.to - code.from) this.view.dispatch({ selection: { anchor: code.from, head: code.to }, userEvent: "select" });
    else if (now === "cursor" && (main.from > from || main.to < to)) this.view.dispatch({ selection: { anchor: from, head: to }, userEvent: "select" });
    else if (typeof now !== "string") this.select(withMore(layout, now));
    else if (layout.groups[at.row]!.state !== "Head") this.select(blocksBetween(layout, at.row, at.row));
    else this.select(allOf(layout, layout.groups[at.row]!.section));
    return true;
  }

  private selectInSight(focus: Focus): void {
    this.select(focus);
    this.seesHead();
  }
  /** Then nothing is scrolled: CodeMirror would lay the view anew by the heights it only thinks the rows above have. */
  private isHeadSeen(): boolean {
    const { state, scrollDOM } = this.view;
    const focus = focusOf(state);
    const layout = layoutOf(state);
    const row = typeof focus === "string" ? undefined : layout.findWhole(focus.section, focus.head);
    const at = row === undefined ? null : this.view.coordsAtPos(layout.start(state.doc, row));
    const box = scrollDOM.getBoundingClientRect();
    return at !== null && at.top >= box.top && at.bottom <= box.bottom;
  }
  /** The end of the selected blocks at which the selection goes on. */
  private seesHead(): void {
    const { state } = this.view;
    const focus = focusOf(state);
    if (typeof focus === "string") return;
    const head = layoutOf(state).findWhole(focus.section, focus.head)!;
    this.view.dispatch({ effects: EditorView.scrollIntoView(layoutOf(state).start(state.doc, head), { yMargin: SOME_ROOM }), annotations: ours.of(true) });
  }

  private select(blocks: Focus, head = this.view.state.selection.main.head): void {
    if (this.hands.isWords && typeof blocks !== "string") return; // only its words are here
    this.view.dispatch({ selection: { anchor: head }, effects: setFocus.of(blocks), annotations: ours.of(true) });
    this.draw(this.hands.caret(null, null), "stays"); // whoever selects by keys brings the end of it to the eye himself
  }

  private type(text: string): void {
    if (focusOf(this.view.state) !== "cursor") return;
    const { from, to } = this.view.state.selection.main;
    if (this.pair(from, to, text)) return;
    this.view.dispatch(this.view.state.replaceSelection(text), { userEvent: "input.type", scrollIntoView: true });
  }

  /** The text of the line round this part. */
  private around(from: number, to: number): { readonly before: string; readonly chosen: string; readonly behind: string } {
    const { doc } = this.view.state;
    return { before: doc.sliceString(doc.lineAt(from).from, from), chosen: doc.sliceString(from, to), behind: doc.sliceString(to, doc.lineAt(to).to) };
  }

  /** A bracket or a quote; true: it is done. Not in a row that the keyboard may still compose in (W4). */
  private pair(from: number, to: number, text: string): boolean {
    if (this.composing.row || this.composing.isOn) {
      if (/[【（]/.test(text)) this.composing.hasWide = true;
      return false;
    }
    if (focusOf(this.view.state) !== "cursor") return false;
    const { section } = layoutOf(this.view.state).groups[this.cursor()!.row]!;
    const new_ = paired(text, this.around(from, to), this.hands.habits().closesPairs, this.hands.inRow.kindAt(section) === "Org");
    if (new_) this.putPair(from, to, new_);
    return new_ !== null;
  }

  private putPair(from: number, to: number, { erase, before, behind }: Paired): void {
    const { anchor, head } = this.view.state.selection.main;
    if (from < to) {
      const by = before.length;
      const selection = anchor > head ? { anchor: to + by, head: from + by } : { anchor: from + by, head: to + by };
      this.view.dispatch({ changes: [{ from, insert: before }, { from: to, insert: behind }], selection, userEvent: "input.wrap", scrollIntoView: true });
      return;
    }
    if (!behind && this.view.state.doc.sliceString(from, from + erase[1]) === before) {
      this.view.dispatch({ selection: { anchor: from + erase[1] }, userEvent: "select", scrollIntoView: true }); // stepped over
      return;
    }
    const start = from - erase[0];
    this.view.dispatch({ changes: { from: start, to: to + erase[1], insert: before + behind }, selection: { anchor: start + before.length }, userEvent: "input.type", scrollIntoView: true });
  }

  private widen(): void {
    const { head, empty } = this.view.state.selection.main;
    if (!empty || focusOf(this.view.state) !== "cursor") return;
    const { before, behind } = this.around(head, head);
    const wide = widenedBefore(before, behind);
    if (!wide) return;
    if (!wide.name) return this.putPair(head, head, wide);
    const from = head - wide.erase[0];
    const insert = wide.before + wide.name;
    this.view.dispatch({ changes: { from, to: head + wide.erase[1], insert: insert + wide.behind }, selection: { anchor: from + insert.length }, userEvent: "input.type", scrollIntoView: true });
  }

  private erasePair(): boolean {
    const { head } = this.view.state.selection.main;
    const { before, behind } = this.around(head, head);
    const signs = emptyPair(before, behind, this.hands.habits().closesPairs);
    if (!signs) return false;
    this.view.dispatch({ changes: { from: head - signs, to: head + signs }, userEvent: "delete.backward", scrollIntoView: true });
    return true;
  }

  /** Draws everything on the screen once more: how it is to look has changed. */
  anew(): void {
    const change = (): void => this.view.dispatch({ effects: boxesAnew.of(null), annotations: ours.of(true) });
    heldStill(this.view, [this.cursor()?.row], 0, false, null, change); // a line may be broken elsewhere now
  }

  /** What he looks at stays where it is over a change of fonts, sizes or widths: see `still.ts`. */
  keepsInSight(): () => void {
    const back = keepsInSight(this.view);
    return () => {
      back();
      if (!this.composing.isOn) drawsCaretAnew(this.view);
    };
  }

  /** Where this part of a row stands on the screen; its first line, if it has more. */
  boxOf(from: Caret, to: number): { readonly left: number; readonly top: number; readonly right: number; readonly bottom: number } | null {
    const { doc } = this.view.state;
    const layout = layoutOf(this.view.state);
    const row = layout.find(from.section, from.block);
    if (row === undefined) return null;
    const first = this.view.coordsAtPos(layout.position(doc, { row, at: from.at }), 1);
    const last = this.view.coordsAtPos(layout.position(doc, { row, at: to }), -1);
    const { top, bottom } = this.view.scrollDOM.getBoundingClientRect();
    if (!first || !last || first.bottom <= top || first.top >= bottom) return null;
    const end = last.top < first.bottom ? last : first;
    return { left: Math.min(first.left, end.left), top: first.top, right: Math.max(first.right, end.right), bottom: Math.max(first.bottom, last.bottom) };
  }

  /** Composed where no cursor is: if its place was on its way when it was begun, it goes there; else it is no more than a letter there (W2). */
  private placeWord(word: string): void {
    if (this.keys.wait) this.keys.add(word, this.wordWaits ?? undefined);
    else if (this.wordWaits !== null) this.typeWord(word);
  }

  /**
   * A word belongs where it was begun, and behind keys that wait that is not where the cursor stands yet. WebKit brings so, without
   * a begin, also each letter of two units in UTF-16 that a key writes (𝒳, an emoji).
   */
  private wordGoesWithKeys(word: string, isDue: boolean): boolean {
    if (focusOf(this.view.state) !== "cursor" && (this.composing.isOn || isDue || this.composing.isHomeless)) return false; // `placeWord` has it
    if (!this.composing.isOn) {
      const isLate = isDue && this.wordWaits !== null; // its end was told before it came, and the keys it was begun behind may be written
      if (this.keys.wait) this.keys.add(word, isLate ? this.wordWaits! : undefined);
      else if (isLate) this.typeWord(word);
      return this.keys.wait || isLate;
    }
    if (this.wordWaits === null) return false;
    void this.composing.ended().then(() => this.placeWord(word));
    return true;
  }

  /** What was composed while its place was on its way. */
  private typeWord(text: string): void {
    if (focusOf(this.view.state) === "cursor") this.type(text);
    else this.hands.homeless(text);
  }

  /** A click has overtaken the word. The cursor, or whatever there is instead, stays where that has put it. */
  private putBack({ place, number }: Due, word: string): boolean {
    const { state } = this.view;
    if (focusOf(state) === "cursor" && state.selection.main.head === place) return false;
    const layout = layoutOf(state);
    const at = place === null ? undefined : layout.place(state.doc, place);
    if (place === null || !at || isReadOnly(sectionsOf(state), layout.groups[at.row]!.section)) {
      this.hands.homeless(word);
      return true;
    }
    const told = this.hands.letters(this.caretAt(layout, at), at.at, word, number);
    this.view.dispatch({ changes: { from: place, insert: word }, annotations: ours.of(true) });
    const back = this.cursorIs(this.view.state);
    this.draw({ ...told, caret: back.caret, anchor: back.anchor, selected: null }, "stays");
    this.draw(back, "stays");
    return true;
  }

  /** The word is taken up, the keys are pressed, and it is typed behind them. */
  private putBefore({ keys, place, number }: Late): void {
    readPending(this.view);
    const { state } = this.view;
    const { head, empty } = state.selection.main;
    const layout = layoutOf(state);
    const [from, to] = [layout.place(state.doc, place), layout.place(state.doc, head)];
    if (focusOf(state) !== "cursor" || !empty || !from || from.row !== to?.row || from.at > to.at) {
      // the cursor has gone elsewhere: only what is text still has its place
      const letters = keys.filter(isLetter).map((e) => e.key).join("");
      if (letters && from) this.view.dispatch({ changes: { from: place, insert: letters }, userEvent: "input.type" });
      return;
    }
    const word = state.doc.sliceString(place, head);
    const told = this.hands.letters(this.caretAt(layout, from), to.at, "", number);
    this.view.dispatch({ changes: { from: place, to: head }, annotations: ours.of(true) });
    this.draw(told, "stays");
    this.settle();
    this.keys.later([...keys, word]);
  }

  /** What stands before a row, if the mouse is there. By its depth, as the style sheet has it: its text may begin further right. */
  private across(e: MouseEvent): { readonly across: number; readonly steps: Steps } {
    const { contentDOM } = this.view;
    const steps = stepsOf(contentDOM);
    return { across: acrossAt(steps, contentDOM.getBoundingClientRect(), e.clientX), steps };
  }

  private sign(e: MouseEvent, g: Group): "arrow" | "bullet" | null {
    const { across, steps } = this.across(e);
    const before = textAt(steps, g.depth, answerWith(this.view.state, g)) - across;
    if (g.state === "Head" || before <= 0.1 || before > steps.sign + 0.1) return null;
    return before < steps.sign - 1 ? "bullet" : "arrow";
  }

  /** The row at whose sign the mouse is: that stands beside its first line, or beside what is drawn in the place of that. */
  private signAt(e: MouseEvent, position: number): { readonly g: Group; readonly sign: "arrow" | "bullet" } | null {
    const layout = layoutOf(this.view.state);
    const { number } = this.view.state.doc.lineAt(position);
    const row = layout.rowOfLine(number);
    if (row === undefined || number !== layout.firstLine(row)) return null;
    const g = layout.groups[row]!;
    const sign = this.sign(e, g);
    return sign && { g, sign };
  }

  /** Null: no sign is there. */
  private pressSign(e: MouseEvent, position: number, caret: Caret): boolean | null {
    const at = this.signAt(e, position);
    if (at && !at.g.folded && at.g.number === null && this.view.dom.closest(".document-mode")) return null; // none is drawn there
    if (at?.sign === "arrow" && e.button === 0) return this.hands.mouse.press({ arrow: caret }, e) && this.stopped(e);
    if (at?.sign !== "bullet") return null;
    const bullet = whole(at.g);
    clickOrDrag(e, () => this.hands.mouse.press({ bullet }, e), (now) => this.hands.mouse.drag(bullet, e.button, now));
    return this.stopped(e);
  }

  /** The box of a task, whoever writes beside it. */
  private pressTick(e: MouseEvent): boolean {
    const box = e.target instanceof Element && !inBox(e) ? e.target.closest(".tick.of-row") : null;
    if (!box) return false;
    const { state } = this.view;
    const layout = layoutOf(state);
    const place = layout.place(state.doc, this.view.posAtDOM(box));
    if (place && e.button === 0 && e.detail < 2) this.hands.mouse.press({ tick: this.caretAt(layout, place) }, e); // a double click means it once
    return place !== null && place !== undefined;
  }

  private pressGuide(e: MouseEvent, layout: Layout, row: number): boolean {
    if (this.view.dom.closest(".document-mode")) return false; // none is drawn there
    const { across, steps } = this.across(e);
    const of = guideAt(across, steps, layout, row, answerWith(this.view.state, layout.groups[row]!));
    return of !== null && this.hands.mouse.press({ guide: this.caretAt(layout, { row: of, at: 0 }) }, e);
  }

  /** The block whose menu is meant: by its bullet, or anywhere in one that is selected. */
  private meant(e: MouseEvent): Holding | null {
    if (!this.isOnRow(e)) return null;
    const { state } = this.view;
    const layout = layoutOf(state);
    const position = this.view.posAtCoords({ x: e.clientX, y: e.clientY }, false);
    const place = layout.place(state.doc, position);
    if (!place) return null;
    const chosen = layout.rowOver(place.row, isChosen(focusOf(state)));
    if (chosen !== undefined) return whole(layout.groups[chosen]!);
    const at = this.signAt(e, position);
    return at && whole(at.g);
  }

  /** Not on what stands between the rows, a title say, or beside them. */
  private isOnRow(e: Pick<MouseEvent, "clientY" | "target">): boolean {
    if (isBeside(e.target) && e.target.closest(".above.row")) return true;
    const height = e.clientY - this.view.documentTop;
    const line = this.view.lineBlockAtHeight(height);
    const type = height < line.bottom ? partAt(line, height).type : null;
    return type === BlockType.Text || type === BlockType.WidgetRange;
  }

  /** Nothing of the browser's own comes (chapter 10); what is of no row is the window's to answer. */
  private contextmenu(e: MouseEvent): boolean {
    if (e.button !== 2 && !e.ctrlKey) return this.stopped(e); // by a key, which has been heard as such
    const isForWords = this.menuIsForWords && e.button === 2;
    const block = isForWords ? null : this.meant(e);
    const picture = block || isForWords ? null : this.pictureAt(e.target);
    const link = block || isForWords ? undefined : this.markUnder(e);
    const page = pageOf(link);
    const reference = isReference(link) ? this.referenceAt(e, link!) : null;
    if (block) this.hands.mouse.menu(block, e);
    else if (picture) this.hands.mouse.menuOfPicture(picture, e);
    else if (page !== null) this.hands.mouse.menuOfPage(page, e);
    else if (reference) this.hands.mouse.menuOfReference(reference, e);
    else if (isForWords || this.isWritten(e)) this.inTurn({ menuAt: { clientX: e.clientX, clientY: e.clientY } });
    else return false;
    return this.stopped(e);
  }

  /** Where the reference stands in the text of its row that was pressed, or in whose words this link is. */
  private referenceAt(e: MouseEvent, link: Mark): Caret | null {
    const { state } = this.view;
    const layout = layoutOf(state);
    const [boxed, around] = [inBox(e), referenceAround(e.target)];
    const position = boxed ? this.view.posAtDOM(boxed.box) : around ? this.view.posAtDOM(around) : this.view.posAtCoords({ x: e.clientX, y: e.clientY }, false);
    const place = layout.place(state.doc, position);
    return place && this.caretAt(layout, boxed ? { ...place, at: ((around && markOf(around)) ?? link).from } : place);
  }

  /** In the words of a row in which one can write. */
  private isWritten(e: MouseEvent): boolean {
    const place = this.isOnRow(e) && !inBox(e) && layoutOf(this.view.state).place(this.view.state.doc, this.view.posAtCoords({ x: e.clientX, y: e.clientY }, false));
    return place ? !isReadOnly(sectionsOf(this.view.state), layoutOf(this.view.state).groups[place.row]!.section) : false;
  }

  /** The press before the menu was in words that are written in; what it changed may have moved them away from the mouse. */
  private menuIsForWords = false;

  /** The other button: in words the cursor goes there, unless they are selected; a menu's thing takes it from nowhere. */
  private pressForMenu(e: MouseEvent): boolean {
    this.menuIsForWords = false;
    const link = this.markUnder(e);
    if (this.meant(e) || pictureUnder(e.target) || pageOf(link) !== null || isReference(link)) return this.stopped(e);
    if (!this.isWritten(e)) return false;
    this.menuIsForWords = true;
    const waits = this.mustWait();
    const { state } = this.view;
    const at = this.view.posAtCoords({ x: e.clientX, y: e.clientY }, false);
    const { main } = state.selection;
    const isIn = focusOf(state) === "cursor" && !main.empty && at >= main.from && at <= main.to;
    if (waits) !isIn && this.goesTo(this.caretAt(layoutOf(state), layoutOf(state).place(state.doc, at)!));
    else if (!isIn) this.view.dispatch({ selection: { anchor: at }, userEvent: "select.pointer" });
    this.view.focus();
    return this.stopped(e);
  }

  /** A press on what changes when it is clicked was the begin of a pull: words or blocks are chosen from there, as from any word. */
  private pulls = false;
  onClick(press: MouseEvent, does: () => void): void {
    clickOrDrag(press, does, (now) => {
      const again = (type: string, { clientX, clientY, view }: MouseEvent): boolean =>
        this.view.contentDOM.dispatchEvent(new MouseEvent(type, { clientX, clientY, view, buttons: 1, detail: 1, bubbles: true, cancelable: true }));
      this.pulls = true;
      again("mousedown", press);
      this.pulls = false;
      again("mousemove", now); // it may be the only one: a busy page is told of the last alone
    });
  }

  private mousedown(e: MouseEvent): boolean {
    if (e.button === 2) return this.pressForMenu(e);
    if (e.button > 1) return false;
    this.wasWriting = focusOf(this.view.state) === "cursor";
    this.moved = null;
    this.bringLetters(this.keys.typedAfter(e.timeStamp));
    const cloze = e.button === 0 && e.target instanceof Element && e.target.closest(".mark.Cloze:not(.written, .open)");
    if (cloze) {
      cloze.classList.add("open");
      return this.stopped(e);
    }
    if (this.pressPicture(e) || this.pressTick(e)) return this.stopped(e);
    if (isOnScrollBar(e)) return true; // the browser scrolls, and the cursor stays
    const boxed = inBox(e);
    if (boxed) return this.pressInBox(boxed, e);
    const beside = isBeside(e.target) ? e.target.closest<HTMLElement>(".above.row") : null;
    if (beside) return this.pressBeside(beside, e);
    if (!e.shiftKey && this.pressBetween(e)) return this.stopped(e);
    if (e.detail > 1 && this.hit && e.button === 0 && !e.shiftKey) return false; // `clickedAgain`
    this.hit = null;
    const { state } = this.view;
    const layout = layoutOf(state);
    const position = this.view.posAtCoords({ x: e.clientX, y: e.clientY }, false);
    const place = layout.place(state.doc, position);
    if (!place) return false;
    const edge = (isEnd: boolean): number => edgeInItsBox(this.view, position, isEnd) ?? this.looks.outside(this.view, this.view.moveToLineBoundary(EditorSelection.cursor(position), isEnd).head, isEnd);
    this.clicked = e.button === 0 && e.detail === 1 && !e.shiftKey ? { home: edge(false), end: edge(true) } : null;
    const caret = this.caretAt(layout, place);
    const atSign = this.pressSign(e, position, caret);
    if (atSign !== null) return atSign;
    // what stands beside the words is no place for the cursor, whatever the press means there
    const besideWords = e.target instanceof HTMLElement && e.target.closest<HTMLElement>(".slot[data-source='']");
    if (besideWords && besideWords !== e.target) { // the space round it is of the row
      const at = layout.place(state.doc, this.view.posAtDOM(besideWords)) ?? place;
      if (e.button === 0) this.hands.mouse.press({ beside: this.caretAt(layout, at), what: besideWords.dataset["what"] ?? "" }, e);
      return this.stopped(e);
    }
    if (e.button === 0 && this.pressGuide(e, layout, place.row)) return this.stopped(e);
    const now = focusOf(state);
    const mark = this.markUnder(e);
    const pressesMark = (): boolean => mark !== undefined && !this.pulls && this.hands.mouse.press({ mark: mark.kind, at: caret }, e);
    if (e.button === 0 && e.shiftKey && now !== "cursor") {
      if (now === "nothing" && pressesMark()) return this.stopped(e); // a link opens in the side bar
      if (now === "nothing") this.view.dispatch({ selection: { anchor: position }, userEvent: "select.pointer" }); // there is nothing to stretch
      else this.select(blocksBetween(layout, layout.findWhole(now.section, now.anchor) ?? layout.findWhole(now.section, now.head)!, place.row));
      this.view.focus();
      return this.stopped(e);
    }
    if (pressesMark()) return this.stopped(e);
    // it was made after the keys that wait, so it comes after them
    const later = this.keys.wait && e.button === 0 && this.hands.clickWaits();
    if (!later && this.composing.isOn && e.button === 0) queueMicrotask(() => this.dueWord.isClicked(this.view)); // when the editor has done it
    if (!later) return this.pressFormula(e);
    this.goesTo(caret);
    this.view.focus();
    return this.stopped(e);
  }

  /** The editor puts the cursor there, and selects as the mouse goes on: until it is let go, the rows stay as they look now. */
  private isPressed(e: MouseEvent): boolean {
    if (e.button !== 0 || this.composing.isOn) return false;
    if (e.detail === 1 && !e.shiftKey) this.hit = this.view.posAndSideAtCoords({ x: e.clientX, y: e.clientY }, false);
    this.view.dispatch({ effects: setPressed.of(true), annotations: ours.of(true) });
    this.lets?.abort();
    const { signal } = (this.lets = new AbortController());
    const letsGo = (): void => void this.letsGo();
    window.addEventListener("mouseup", letsGo, { signal }); // behind the editor's own, which may still put the cursor there
    window.addEventListener("mousemove", (e) => e.buttons || letsGo(), { signal });
    for (const type of ["keydown", "blur"]) window.addEventListener(type, letsGo, { signal, capture: true });
    return false;
  }

  /** False: it was not pressed. */
  private letsGo(): boolean {
    if (!this.lets) return false;
    this.lets.abort();
    this.lets = null;
    this.view.dispatch({ effects: setPressed.of(false), annotations: ours.of(true) });
    return true;
  }

  /**
   * A second or third click in the same place means the word or the line that the first one hit: the signs that this one has
   * brought to sight may have moved it away from under the mouse.
   */
  private clickedAgain(click: MouseEvent): MouseSelectionStyle | null {
    const { hit, view } = this;
    if (click.detail < 2 || click.button !== 0 || click.shiftKey || !hit) return null;
    let start = hit;
    const isThere = (e: MouseEvent): boolean => Math.hypot(e.clientX - click.clientX, e.clientY - click.clientY) < 4;
    const all = ({ pos, assoc }: typeof hit): { readonly from: number; readonly to: number } => (click.detail === 2 ? groupAt(view.state, pos, assoc) : view.state.doc.lineAt(pos));
    return {
      update: (u) => void (start = { ...start, pos: u.changes.mapPos(start.pos) }),
      get: (e) => {
        const [a, b] = [all(start), all(isThere(e) ? start : view.posAndSideAtCoords({ x: e.clientX, y: e.clientY }, false))];
        const [from, to] = [Math.min(a.from, b.from), Math.max(a.to, b.to)];
        return EditorSelection.single(b.from < a.from ? to : from, b.from < a.from ? from : to);
      },
    };
  }

  /** The innermost mark here that means something when it is pressed. On the brackets of a link one is beside it, and writes. */
  private markUnder(e: MouseEvent): Mark | undefined {
    if (isBracket(e.target)) return undefined;
    const isIn = e.target instanceof HTMLElement && e.target.closest(".mark, .check") !== null;
    return markOf(e.target) ?? (isIn ? this.looks.markAt(this.view, this.view.posAtCoords({ x: e.clientX, y: e.clientY }, false)) : undefined);
  }

  /** The signs of the row are hidden, as it is only read or the mouse is still pressed: now it shows them, as where one writes. */
  private opensRow(): boolean {
    const wasPressed = this.letsGo();
    if (!onlyReads(this.view.state)) return wasPressed;
    this.view.dispatch({ effects: setPressed.of(false), annotations: ours.of(true) });
    return true;
  }
  /** The browser would write into the row as it was drawn before, so that is done here. As with the key, what erases only opens it. */
  private opensForText(e: InputEvent): void {
    const isText = e.inputType === "insertText" || e.inputType === "insertReplacementText";
    const isErased = e.inputType.startsWith("delete") && !e.inputType.includes("Composition");
    if (!(isText || isErased) || this.composing.isOn || !this.opensRow()) return;
    e.preventDefault();
    if (isText) this.typeWord(e.data ?? e.dataTransfer?.getData("text/plain") ?? "");
  }

  /** Code among words, or an address, in a row that one reads. */
  private copyableAt(e: MouseEvent): Copyable | null {
    const box = e.target instanceof Element ? e.target.closest(".mark.Code:not(.written), .mark.Address:not(.written)") : null;
    if (!box) return null;
    if (box.classList.contains("Code")) return { box, text: box.textContent ?? "" };
    const kind = this.markUnder(e)?.kind;
    return typeof kind === "object" && "Address" in kind ? { box, text: kind.Address } : null;
  }

  private pictureAt(target: EventTarget | null): OnPicture | null {
    const box = pictureUnder(target);
    if (!box) return null;
    const { state } = this.view;
    const layout = layoutOf(state);
    const inTable = boxOfLines(box);
    const { file, drawing, from, length } = pictureOfBox.get(box)!;
    const place = layout.place(state.doc, this.view.posAtDOM(inTable ?? box));
    if (!place) return null;
    const at = inTable ? from : place.at;
    return { at: this.caretAt(layout, { ...place, at }), to: at + length, file, drawing };
  }

  /** A click shows it large, wherever the cursor is; its grip pulls it larger or smaller. */
  private pressPicture(e: MouseEvent): boolean {
    const box = pictureUnder(e.target);
    if (!box || e.button !== 0 || e.shiftKey || e.ctrlKey || e.metaKey) return false;
    const now = (): OnPicture | null => this.pictureAt(box.querySelector("img, .grip"));
    if ((e.target as Element).matches(".grip")) {
      pull(box, e, (width) => {
        const picture = now();
        if (picture) this.hands.mouse.resize(picture, width);
      });
      return true;
    }
    clickOrDrag(e, () => {
      const picture = now();
      if (picture) this.hands.mouse.press({ picture }, e);
    }, () => {});
    return true;
  }

  /** On a box whose text has words between signs, a formula, the cursor goes among them: before them in its left half, else behind. */
  private pressFormula(e: MouseEvent): boolean {
    const box = e.target instanceof Element ? e.target.closest<HTMLElement>(".slot") : null;
    const words = box && wordsOfBox.get(box);
    if (!box || !words || e.button !== 0 || e.shiftKey) return false;
    const [first, last] = words;
    const { left, width } = box.getBoundingClientRect();
    const anchor = this.view.posAtDOM(box) + (e.clientX < left + width / 2 ? first : last);
    this.view.dispatch({ selection: { anchor }, userEvent: "select.pointer" });
    this.view.focus();
    return this.stopped(e);
  }

  /**
   * Beside the rows CodeMirror would take the nearest one, and that may be of another page. A title is of the row under it;
   * all other space is of the section above.
   */
  private pressBetween(e: MouseEvent): boolean {
    const { state } = this.view;
    const layout = layoutOf(state);
    if (!layout.groups.length || this.isOnRow(e)) return false;
    const under = this.rowUnder(e.clientY);
    const [above, next] = [layout.groups[under - 1], layout.groups[under]];
    if (next && e.button === 0 && titleAt(e.target) !== null && this.hands.pressTitle(next.section)) return true;
    const isOfNext = e.target instanceof HTMLElement && e.target.closest(".title, .only-read") !== null;
    this.view.focus();
    const underAll = above && !(next && isOfNext) ? this.hands.stands.pageUnder(above.within, next?.within ?? null) : null;
    if (next && isOfNext) this.goesTo({ section: next.section, block: next.block, at: 0 });
    else if (underAll !== null) this.inTurn({ underAll });
    return true;
  }

  /** The row under what stands between the rows there. */
  private rowUnder(y: number): number {
    const { state } = this.view;
    const layout = layoutOf(state);
    const height = y - this.view.documentTop;
    const line = this.view.lineBlockAtHeight(height);
    const part = height < line.bottom ? partAt(line, height) : null;
    return part?.type === BlockType.WidgetBefore ? layout.rowOfLine(state.doc.lineAt(line.from).number)! : layout.groups.length;
  }

  /** Letters that were meant for where the click goes, and came before it. */
  private bringLetters(text: string): void {
    const { doc, selection } = this.view.state;
    const { head } = selection.main;
    if (!text) return;
    if (focusOf(this.view.state) === "cursor") { // else they have gone nowhere yet
      if (doc.sliceString(head - text.length, head) !== text) return;
      this.view.dispatch({ changes: { from: head - text.length, to: head }, userEvent: "delete" });
    }
    queueMicrotask(() => [...text].forEach((letter) => this.type(letter))); // CodeMirror has moved the cursor by then
  }

  /** Beside a box: at the bullet of the row in whose place it stands, or in its text, which then shows. */
  private pressBeside(box: HTMLElement, e: MouseEvent): boolean {
    const layout = layoutOf(this.view.state);
    const position = this.view.posAtDOM(box);
    const place = box.matches(".further") ? null : layout.place(this.view.state.doc, position);
    if (!place) return this.stopped(e);
    const caret = this.caretAt(layout, place);
    if (this.pressSign(e, position, caret) === null && e.button === 0) this.showText(caret.section, caret.block);
    return this.stopped(e);
  }

  /** The cursor goes into the words of a row in whose place something else stands. */
  showText(section: number, block: BlockId): void {
    this.draw(this.hands.open(section, block), "cursor");
    this.view.focus();
  }

  /** On a box of whole lines: what is pressed there, or the cursor goes into the text of a cell or of the formula. */
  private pressInBox({ box, at }: NonNullable<ReturnType<typeof inBox>>, e: MouseEvent): boolean {
    const { state } = this.view;
    const layout = layoutOf(state);
    const position = this.view.posAtDOM(box);
    const place = layout.place(state.doc, position);
    if (!place || e.button > 1) return false;
    const atSign = this.pressSign(e, position, this.caretAt(layout, place));
    if (atSign !== null) return atSign;
    const mark = markOf(e.target);
    if (mark && this.hands.mouse.press({ mark: mark.kind, at: { ...this.caretAt(layout, place), at: mark.from } }, e)) return this.stopped(e);
    if (e.button === 0) this.view.dispatch({ selection: { anchor: layout.position(state.doc, { ...place, at: placeAt(e.clientX, e.clientY) ?? at ?? place.at }) }, userEvent: "select.pointer" });
    this.view.focus();
    return this.stopped(e);
  }

  /** The editor's arrows pass over a box of whole lines; ours go into its row. */
  private intoBox(row: number, down: boolean): boolean {
    const { state } = this.view;
    const layout = layoutOf(state);
    const next = row + (down ? 1 : -1);
    if (!layout.groups[next] || !isBoxAt(state, down ? layout.start(state.doc, next) : layout.end(state.doc, next))) return false;
    if (layout.place(state.doc, this.view.moveVertically(state.selection.main, down).head)?.row === row) return false; // there are more lines in this row
    this.view.dispatch({ selection: { anchor: down ? layout.start(state.doc, next) : layout.end(state.doc, next) }, userEvent: "select", scrollIntoView: true });
    return true;
  }

  private stopped(e: Event): boolean {
    e.preventDefault();
    return true;
  }

  // --- the clipboard

  /** With nothing chosen CodeMirror would take the whole line. */
  private nothingChosen(e: Event): boolean {
    return this.view.state.selection.main.empty && this.stopped(e);
  }

  get selectedText(): SelectedText | null {
    const { state } = this.view;
    const part = focusOf(state) === "cursor" ? this.part(state) : null;
    if (!part) return null;
    const layout = layoutOf(state);
    const row = layout.find(part.from.section, part.from.block)!;
    return { ...part, text: layout.text(state.doc, row).slice(part.from.at, part.to) };
  }

  /** The section of the row where the browser's cursor stands, also in a page that has none of ours (T14). */
  get standsIn(): number | null {
    const { doc, selection } = this.view.state;
    const layout = layoutOf(this.view.state);
    const place = layout.groups.length ? layout.place(doc, selection.main.head) : null;
    return place ? layout.groups[place.row]!.section : null;
  }

  /** What is done now would overtake keys, or a word that is composed (W4, W6). */
  private mustWait(): boolean {
    this.settle();
    return this.keys.wait || this.composing.isOn;
  }
  /** Comes when what the keys before it wait for is there, and the word that is composed is over. */
  inTurn(one: Later): void {
    if (!this.mustWait()) this.hands.plays(one);
    else if (this.keys.wait) this.keys.add(one);
    else void this.rest()!.then(() => this.inTurn(one));
  }
  /** The cursor goes to what stands here now. */
  private goesTo(caret: Caret): void {
    const goes = this.hands.stamped(caret);
    if (goes) this.inTurn({ goes });
  }

  /** Letters in place of what is selected, all at once. */
  write(text: string): void {
    if (focusOf(this.view.state) !== "cursor") return;
    this.view.dispatch(this.view.state.replaceSelection(text), { userEvent: "input.paste", scrollIntoView: true });
  }

  /** The same, for letters that had come `before` letters in front of the cursor, in the place of others, when `near` had fallen. */
  writesAgain(text: string, before: number, instead: string): void {
    const { state } = this.view;
    const cursor = this.cursor();
    if (!cursor || focusOf(state) !== "cursor") return this.hands.homeless(text);
    const layout = layoutOf(state);
    const from = cursor.at - before;
    const isThere = from >= 0 && layout.text(state.doc, cursor.row).startsWith(instead, from); // else somebody has changed it
    const [start, end] = (isThere ? [from, from + instead.length] : [cursor.at, cursor.at]).map((at) => layout.position(state.doc, { ...cursor, at })) as [number, number];
    this.view.dispatch({ changes: { from: start, to: end, insert: text }, selection: { anchor: start + text.length }, userEvent: "input.type", scrollIntoView: true });
  }
  /** `near` has fallen: what comes waits for the next one. */
  falls(): void {
    this.keys.falls();
  }
  get composes(): boolean {
    return this.composing.isOn;
  }
  /** Comes when no word is being composed. */
  wordEnds(): Promise<void> {
    return this.composing.ended();
  }
  /** What the row says by now. */
  textOf({ section, block }: Caret): string {
    const layout = layoutOf(this.view.state);
    const row = layout.find(section, block);
    return row === undefined ? "" : layout.text(this.view.state.doc, row);
  }

  // --- composition

  private beginComposing(isRowKnown: boolean): Group | null {
    this.wordWaits = this.keys.wait ? this.keys.turn() : null;
    const cursor = isRowKnown ? null : this.cursor();
    if (!cursor) return null;
    const layout = layoutOf(this.view.state);
    this.hands.composing(this.caretAt(layout, cursor));
    return layout.groups[cursor.row]!;
  }

  private composed(): Drawing[] {
    const read = this.readComposed();
    const { row } = this.composing;
    const { state } = this.view;
    const at = row && isReadOnly(sectionsOf(state), row.section) ? layoutOf(state).find(row.section, row.block) : undefined;
    if (at !== undefined) this.hands.homeless(layoutOf(state).text(state.doc, at)); // the page takes the word no more (T14)
    this.composing.release();
    return [...read, this.hands.composed()];
  }

  private readComposed(): Drawing[] {
    const { row } = this.composing;
    const { state } = this.view;
    const layout = layoutOf(state);
    const at = row ? layout.find(row.section, row.block) : undefined;
    return at === undefined ? [] : [this.hands.reads(this.caretAt(layout, { row: at, at: 0 }), layout.text(state.doc, at), this.composing.number)];
  }

  /** The window goes to the back: what the keyboard has written until now is told, also in the middle of a word (N13). */
  tellAll(): void {
    this.settle();
    readPending(this.view);
    for (const d of this.readComposed()) this.draw(d, "stays");
  }

  /** He changes the state of these tasks himself: for a moment they are drawn so that a style sheet of his can tell. */
  toggles(blocks: readonly number[]): void {
    const now = (this.toggled = new Set(blocks));
    setTimeout(() => {
      if (this.toggled !== now) return;
      this.toggled = new Set();
      if (this.view.dom.isConnected) this.view.dispatch({ effects: coloursAnew.of(null) });
    }, 1000);
  }

  /** If a composition is over, what waited for its row is drawn. While one is on, nothing: the word would be torn. So whoever must have it ended
   *  first (a button under a finger ends none) waits for `rest`. */
  settle(): void {
    const { row, hasWide } = this.composing;
    if (this.composing.isOn || !row) return;
    readPending(this.view);
    for (const d of this.composed()) this.draw(d, "cursorIfMoved");
    const stoodStill = this.hands.inRow.slots(row).length || this.hands.inRow.marks(row).some(({ kind }) => typedAs(kind) !== null);
    if (stoodStill) this.view.dispatch({ effects: boxesAnew.of(null), annotations: ours.of(true) });
    this.leaveReadOnly();
    if (hasWide) this.widen();
  }

  /**
   * Comes when no row is left alone. To be waited for before the page is exchanged: if the row goes while the keyboard still
   * composes in it, WebKit loses keys from then on, and Chromium writes the rest of the word into the next row. What the user
   * wishes himself calls `settle` before: a press of the mouse has ended the composition, so he never waits.
   */
  rest(): Promise<void> | null {
    return this.composing.row || this.composing.isOn ? this.composing.released() : null;
  }

  // --- long lines

  private cutAnew(): void {
    if (this.composing.row) return;
    const cursor = this.cursor();
    const { state } = this.view;
    if (!cursor || (state.doc.lineAt(state.selection.main.head).length <= TOO_LONG)) return;
    const layout = layoutOf(state);
    const old = layout.groups[cursor.row]!;
    const text = layout.text(state.doc, cursor.row);
    const cuts = cutsOf(text);
    const groups = layout.groups.slice();
    groups[cursor.row] = { ...old, cuts, lines: old.lines - old.cuts.length + cuts.length };
    const next = new Layout(groups);
    const changes = state.changes({ from: layout.start(state.doc, cursor.row), to: layout.end(state.doc, cursor.row), insert: withCuts(text, cuts) });
    this.view.dispatch({ changes, selection: { anchor: next.position(changes.apply(state.doc), { ...cursor, at: this.target.anchor ?? cursor.at }), head: next.position(changes.apply(state.doc), cursor) }, effects: drawn.of(next), annotations: ours.of(true) });
  }

  // --- for the column

  private caretAt(layout: Layout, { row, at }: Place): Caret {
    const { section, block } = layout.groups[row]!;
    return { section, block, at };
  }

  private cursor(): Place | null {
    const { state } = this.view;
    return focusOf(state) === "cursor" ? layoutOf(state).place(state.doc, state.selection.main.head) : null;
  }

  // --- what is dragged over it

  holds(element: Element | null): boolean {
    return this.view.dom.contains(element);
  }
  landingAt({ clientX, clientY }: Point, dragged: ReadonlySet<BlockId>, rootOf: (section: number) => BlockId | null): Landing | null {
    const to = landingAt(this.view, clientX, clientY, dragged, rootOf);
    return to && isReadOnly(sectionsOf(this.view.state), to.section) ? null : to;
  }
  /** Where files come that are let go here: in the words, beside a row at its end, under all blocks of a page in one of their own. */
  private placeForDrop({ clientX: x, clientY: y }: Point): DropPlace | null {
    const { state } = this.view;
    const layout = layoutOf(state);
    const target = document.elementFromPoint(x, y);
    if (!layout.groups.length) return null;
    const inRow = (row: number, at?: number): DropPlace => {
      const position = at ?? layout.end(state.doc, row);
      return { caret: this.caretAt(layout, layout.place(state.doc, position)!), position };
    };
    if (this.isOnRow({ clientY: y, target })) {
      const position = this.view.posAtCoords({ x, y }, false);
      const place = layout.place(state.doc, position);
      const there = this.view.coordsAtPos(position);
      const end = place && this.view.coordsAtPos(layout.end(state.doc, place.row));
      const isEnd = there?.left === end?.left && there?.top === end?.top; // behind the last words of a link stand signs that are not drawn
      const isInWords = there !== null && !isEnd && Math.abs(there.left - x) < this.view.defaultLineHeight;
      return place && inRow(place.row, isInWords ? position : undefined);
    }
    const next = this.rowUnder(y);
    const isOfNext = target?.closest(".title, .only-read") != null;
    if (isOfNext && next < layout.groups.length) return inRow(next, layout.start(state.doc, next));
    const [above, below] = [layout.groups[next - 1], layout.groups[next]];
    if (!above) return null;
    const isEmpty = layout.start(state.doc, next - 1) === layout.end(state.doc, next - 1);
    return isEmpty || !this.hands.stands.isUnderAll(above.within, below?.within ?? null) ? inRow(next - 1) : { under: above.within, next: below?.within ?? null, row: next - 1 };
  }

  /** Files are dropped here, and the cursor goes there. False: there is no place for them. */
  drops(files: readonly Incoming[], point: Point): boolean {
    const to = this.placeForDrop(point);
    if (!to) return false;
    const underAll = "under" in to ? this.hands.stands.pageUnder(to.under, to.next) : null;
    const at = "under" in to ? null : this.hands.stamped(to.caret);
    if (!at && underAll === null) return false;
    this.view.focus();
    this.hands.transfer.dropped(files, at ? { at } : { underAll: underAll! });
    return true;
  }

  /** What shows where they would come, on the screen. */
  signOfDrop(at: Point, rootOf: (section: number) => BlockId | null): Bar | null {
    const to = this.placeForDrop(at);
    if (!to) return null;
    if ("under" in to) return lineUnder(this.view, to.row, rootOf(to.under) !== null);
    const there = this.view.coordsAtPos(to.position, -1);
    return there && { left: there.left - 1, top: there.top, width: 2, height: there.bottom - there.top };
  }

  scrollAt({ clientY }: Point): boolean {
    return scrollsAt(this.view, clientY);
  }

  /** Where an arrow that way would lead: to another row, or nowhere, as there is none. null: it stays in the row. */
  arrowLeads(way: Way): "toRow" | "nowhere" | null {
    const { state } = this.view;
    const { main } = state.selection;
    const from = this.cursor();
    if (!from || !main.empty) return null;
    const isOver = way === "up" || way === "down";
    const isOn = isOver ? way === "down" : (way === "right") === (this.view.textDirectionAt(main.head) === Reading.LTR);
    const { head } = isOver ? this.view.moveVertically(main, isOn) : this.view.moveByChar(main, isOn);
    const to = layoutOf(state).place(state.doc, head);
    if (to && to.row !== from.row) return "toRow";
    const top = (at: number): number | undefined => this.view.coordsAtPos(at)?.top;
    return head === main.head || (isOver && top(head) === top(main.head)) ? "nowhere" : null; // from the first line CodeMirror goes to its begin
  }

  get target(): Target {
    return this.targetIn(this.view.state);
  }
  private targetIn(state: EditorState): Target {
    const focus = focusOf(state);
    const cursor = focus === "cursor" ? layoutOf(state).place(state.doc, state.selection.main.head) : null;
    const caret = cursor && this.caretAt(layoutOf(state), cursor);
    if (typeof focus !== "string") return { caret: null, anchor: null, blocks: focus.blocks, section: focus.section, whole: focus, part: null };
    if (!cursor || !caret) return { caret, anchor: null, blocks: [], section: null, whole: null, part: null };
    const { section, block } = whole(layoutOf(state).groups[cursor.row]!);
    const part = this.part(state);
    const anchor = part && (part.to === caret.at ? part.from.at : part.to);
    return { caret, anchor, blocks: [caret.block], section: caret.section, whole: { section, blocks: [block] }, part };
  }

  private part(state: EditorState): Target["part"] {
    const { doc, selection } = state;
    const { from, to, empty } = selection.main;
    const layout = layoutOf(state);
    const [start, end] = [layout.place(doc, from), layout.place(doc, to)];
    return empty || !start || end?.row !== start.row ? null : { from: this.caretAt(layout, start), to: end.at };
  }

  /** The block of the row above or below, as drawn, in the same section. */
  beside(at: Caret, by: 1 | -1): BlockId | null {
    const layout = layoutOf(this.view.state);
    const { groups } = layout;
    const row = layout.find(at.section, at.block);
    if (row === undefined) return null;
    // past the rows of embeds; one that stands in the place of a block's text stands for that block
    let other = row + by;
    while (groups[other]?.within === groups[row]!.within && whole(groups[other]!).section !== at.section) other += by;
    const found = groups[other];
    return found && whole(found).section === at.section ? whole(found).block : null;
  }

  /** To the end of the block that stands so to the one with the cursor; where there is none, it stays. False: no cursor. */
  goTo(kin: Kin): boolean {
    const cursor = this.cursor();
    if (!cursor) return false;
    const layout = layoutOf(this.view.state);
    const to = layout.kin(cursor.row, kin);
    if (to !== undefined) this.view.dispatch({ selection: { anchor: layout.end(this.view.state.doc, to) }, userEvent: "select", scrollIntoView: true });
    return true;
  }

  /** False: there is no cursor to go from. */
  goInBlock(to: InBlock): boolean {
    const anchor = this.placeInBlock(to);
    if (anchor !== null) this.view.dispatch({ selection: { anchor }, userEvent: "select", scrollIntoView: true });
    return anchor !== null;
  }
  /** What is selected goes, or what stands from the cursor to there; `all`: every letter of the block that is seen. */
  eraseTo(to: InBlock | "all"): boolean {
    const { main } = this.view.state.selection;
    const all = to === "all" ? [this.placeInBlock("start"), this.placeInBlock("end")] : main.empty ? [main.head, this.placeInBlock(to)] : [main.from, main.to];
    const [one, other] = all as [number | null, number | null];
    if (one === null || other === null || focusOf(this.view.state) !== "cursor") return false;
    if (one !== other) this.view.dispatch({ changes: { from: Math.min(one, other), to: Math.max(one, other) }, userEvent: "delete", scrollIntoView: true });
    return true;
  }
  /** Never beyond the row; at the end of a line of it the end of the next one. */
  private placeInBlock(to: InBlock): number | null {
    const { state } = this.view;
    const cursor = this.cursor();
    if (!cursor || focusOf(state) !== "cursor") return null;
    const { main } = state.selection;
    const layout = layoutOf(state);
    const [start, end] = [layout.start(state.doc, cursor.row), layout.end(state.doc, cursor.row)];
    const line = state.doc.lineAt(main.head);
    const by = (forward: boolean): number => pastWord(state, main.head, forward, start, end);
    const at = { start: () => start, end: () => end, lineStart: () => (main.head === line.from ? line.from - 1 : line.from), lineEnd: () => (main.head === line.to ? line.to + 1 : line.to), wordBefore: () => by(false), wordBehind: () => by(true) }[to]();
    return Math.min(Math.max(at, start), end);
  }

  /** Every row as it is seen, a tab for each level. */
  text(): string {
    this.bringCopies();
    const { state } = this.view;
    const layout = layoutOf(state);
    return layout.groups.map((g, row) => layout.text(state.doc, row).replace(/^/gm, "\t".repeat(g.depth))).join("\n");
  }

  /** The topmost row on the screen, and how many pixels of it are above the edge. */
  top(): { readonly section: number; readonly block: BlockId; readonly above: number } | null {
    const top = topmost(this.view);
    const group = top && layoutOf(this.view.state).groups[top.row];
    return group ? { section: group.section, block: group.block, above: top.above } : null;
  }

  /**
   * Brings a row to the upper edge, with so many of its pixels above it. `goal`: somebody goes there, so it stands under the
   * parents that are pinned then; `shines`: and is marked for a moment.
   */
  scrollTo(section: number, block: BlockId, above: number, goal: "shines" | "selected" | null = null): void {
    const layout = layoutOf(this.view.state);
    const row = layout.find(section, block);
    if (row === undefined) return;
    if (goal) above -= Math.min([...layout.over(row)].length, this.hands.pins) * pinHeight(this.view);
    const effects = EditorView.scrollIntoView(layout.start(this.view.state.doc, row), { y: "start", yMargin: -above });
    this.view.dispatch({ effects, annotations: ours.of(true) });
    bringTo(this.view, () => layoutOf(this.view.state).find(section, block), above, goal === "shines" ? shine : undefined);
  }

  /** Brings what somebody else draws between the rows to the eye: it stands above the next row, and is drawn only near the screen. */
  async toBox(name: string): Promise<HTMLElement | null> {
    const { state } = this.view;
    const layout = layoutOf(state);
    const sections = sectionsOf(state);
    const at = sections.findIndex((s) => s.box?.name === name);
    if (at < 0) return null;
    const row = sections.slice(at).map(({ section }) => (section === null ? -1 : layout.groups.findIndex((g) => g.section === section || g.within === section))).find((row) => row >= 0);
    const position = row === undefined ? state.doc.length : layout.start(state.doc, row);
    this.view.dispatch({ effects: EditorView.scrollIntoView(position, { y: "center" }), annotations: ours.of(true) });
    await new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)));
    const box = this.boxes.standing(name);
    box?.scrollIntoView({ block: "nearest" });
    return box;
  }

  /** Is this row on the screen; of that with the cursor, the cursor. */
  isInEye(section: number, block: BlockId): boolean {
    const { state, scrollDOM } = this.view;
    const layout = layoutOf(state);
    const row = layout.find(section, block);
    if (row === undefined) return false;
    const [box, at] = [scrollDOM.getBoundingClientRect(), this.view.coordsAtPos(this.hasCursor(row) ? state.selection.main.head : layout.start(state.doc, row))];
    return at !== null && at.top >= box.top && at.bottom <= box.bottom;
  }
  /** The rows that are on the screen; `isBegun`: with their first line. */
  inEye(): readonly { readonly section: number; readonly block: BlockId; readonly isBegun: boolean }[] {
    const { state, scrollDOM, viewport } = this.view;
    const top = topmost(this.view);
    if (!top) return [];
    const layout = layoutOf(state);
    const box = scrollDOM.getBoundingClientRect();
    const rows = [];
    for (let row = top.row; row < layout.groups.length; row++) {
      const start = layout.start(state.doc, row);
      if (start > viewport.to) break;
      const at = this.view.coordsAtPos(start);
      if (!at) continue;
      if (at.top >= box.bottom) break;
      const { section, block } = layout.groups[row]!;
      rows.push({ section, block, isBegun: at.top >= box.top && at.bottom <= box.bottom });
    }
    return rows;
  }
  private hasCursor(row: number): boolean {
    const { state } = this.view;
    return focusOf(state) === "cursor" && layoutOf(state).place(state.doc, state.selection.main.head)?.row === row;
  }

  /** What an Undo has changed is to be seen: brings the row to the eye, or the cursor if it is there, unless it is on the screen. */
  bringToEye(section: number, block: BlockId): void {
    const { state } = this.view;
    const row = layoutOf(state).find(section, block);
    if (row === undefined || this.isInEye(section, block)) return;
    const { head } = state.selection.main;
    if (this.hasCursor(row)) this.view.dispatch({ effects: EditorView.scrollIntoView(head, { y: "center" }), annotations: ours.of(true) });
    else this.scrollTo(section, block, -FROM_EDGE, "shines");
  }

  /** These letters are marked from now on, and no others; nothing moves. */
  mark(parts: readonly FoundPart[]): void {
    readPending(this.view);
    this.view.dispatch({ effects: setFound.of({ parts, alone: this.composing.row }), annotations: ours.of(true) });
  }
  /** Its row is there. */
  bringPartToEye(part: FoundPart): void {
    bringToEye(this.view, () => placeOf(this.view.state, part));
  }
  /** The place where one writes; null: nobody does. */
  bringCursorToEye(): void {
    if (this.cursor()) bringToEye(this.view, () => (this.cursor() ? this.view.state.selection.main.head : undefined));
  }
  /** Can it be seen at all, or does it stand in a side bar that is shut? */
  get isSeen(): boolean {
    return this.view.dom.getClientRects().length > 0 && getComputedStyle(this.view.dom).visibility !== "hidden";
  }

  /** As long as it is true, keys wait for their target (W6). */
  waits(on: boolean): void {
    this.keys.hold(on);
  }

  get keysWait(): boolean {
    return this.keys.wait;
  }
  get hasWaiting(): boolean {
    return this.keys.next !== null;
  }
  get hasFocus(): boolean {
    return this.view.hasFocus;
  }

  /** Keys that were pressed before this had the focus, and are for it (W6). */
  presses(keys: readonly Waiting[]): void {
    this.keys.later(keys);
  }
  /** These have waited in another column. */
  takesOver(keys: readonly Turn[]): void {
    this.keys.takesOver(keys);
  }

  /** Those that wait, from between these two turns, are not for here any more. */
  takeWaiting(after: number = 0, before: number = Infinity): readonly Turn[] {
    return this.keys.take(after, before);
  }
  /** When the next place comes that he chose himself; Infinity: none waits. */
  nextPlace(after: number = 0): number {
    return this.keys.turnOf(isPlace, after);
  }
  /** What was asked for at this turn has come. */
  comes(one: Later, turn: number): void {
    this.keys.add(one, turn);
  }
  turn(): number {
    return this.keys.turn();
  }
  /** The turn of the first that waits. */
  get next(): number | null {
    return this.keys.next;
  }
  get isNextAside(): boolean {
    return this.keys.isNextAside;
  }
  get isNextAimed(): boolean {
    return this.keys.isNextAimed;
  }
  /** Its turn has come, also if the others go on waiting. */
  playsNext(): void {
    this.keys.playsNext();
  }
  /** One of those that have waited is being done now. */
  get isPlaying(): boolean {
    return this.keys.isPlaying;
  }

  focus(): void {
    this.view.focus();
  }
  /** Its element stands elsewhere in the window now. WebKit has lost the cursor by it, unless a word is being composed; the editor has not. */
  standsElsewhere(): void {
    this.view.focus();
    if (this.composing.isOn) return;
    const { anchor, head } = this.view.state.selection.main;
    const [from, to] = [this.view.domAtPos(anchor), this.view.domAtPos(head)];
    getSelection()?.setBaseAndExtent(from.node, from.offset, to.node, to.offset);
  }

  destroy(): void {
    this.keys.end();
    this.lets?.abort();
    this.composing.release();
    this.copying.destroy();
    this.copies.forget();
    this.view.destroy();
  }
}

/** What one thing the hand did has brought about, as one drawing: only where the cursor is at the end counts. */
const together = (drawings: readonly Drawing[]): Drawing => ({ ...drawings.at(-1)!, rows: drawings.flatMap((d) => d.rows) });

/** The letters of one kind (of a word, blanks, signs) around the one before (-1) or behind this place, as the editor takes them for a double click. */
function groupAt(state: EditorState, pos: number, assoc: -1 | 1): { readonly from: number; readonly to: number } {
  const { from: start, text } = state.doc.lineAt(pos);
  const kind = state.charCategorizer(pos);
  const at = pos - start;
  const isBehind = at < text.length && (assoc > 0 || at === 0);
  let [from, to] = isBehind ? [at, findClusterBreak(text, at)] : [findClusterBreak(text, at, false), at];
  const own = kind(text.slice(from, to));
  for (let next = from; from > 0 && kind(text.slice((next = findClusterBreak(text, from, false)), from)) === own; ) from = next;
  for (let next = to; to < text.length && kind(text.slice(to, (next = findClusterBreak(text, to)))) === own; ) to = next;
  return { from: start + from, to: start + to };
}

/** Where the cursor stands if it stands behind what was put in. */
function behindLetters(tr: Transaction): number {
  let end = -1;
  tr.changes.iterChanges((_, __, ___, to) => void (end = to));
  return end;
}

/** The uppermost row that is not as it was. */
function firstChanged(before: Layout, after: Layout): number {
  const row = after.groups.findIndex((g, i) => g !== before.groups[i]);
  return row < 0 ? after.groups.length : row;
}
