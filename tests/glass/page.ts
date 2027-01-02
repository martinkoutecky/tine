// The trial page: the real `glass` over a stand-in for `near`, which holds rows of letters with names, so that it can say
// after each trial what must stand where. Driven from outside through `window.T` (drive.mjs).
import "../../ui/src/shell/look.css";
import "../../ui/src/surface/glass/glass.css";
import { EditorView, type WidgetType } from "@codemirror/view";
import { type DrawBox, type Drawing, Glass, type Hands, type InRow, type Section } from "../../ui/src/surface/glass";
import { layoutOf } from "../../ui/src/surface/glass/layout";
import { RowBox } from "../../ui/src/surface/glass/row-box";
import type { Caret, Mark, Row, Rows, Slot, Stamped } from "../../ui/src/channel";

/** What was erased is remembered in its place. */
type Letter = { name: number; sign: string; erased?: true };
type Block = { block: number; depth: number; state: Row["state"]; letters: Letter[]; drawn: Letter[] | null; section: number; holder: Row["holder"]; isCopy: boolean };
interface Options {
  rows?: number;
  row?: number;
  text?: string;
  at?: number;
  /** The text of the row above. */
  above?: string;
  /** Enter is done here at once, or only when the "core" answers. */
  late?: number;
  /** These rows show the same block as the one with the cursor. */
  copies?: number[];
  /** The text of these rows is a table. */
  tables?: number[];
  /** The rows from here to there were put under the row before, with a box above them, one before that and one behind. */
  answer?: [number, number];
  /** The first of these stands in the place of that row's text. */
  instead?: boolean;
  /** The rows from here to there are an embed. */
  embed?: [number, number];
}

const SECTION = 1;
const EMBED = 2;
/** The block that holds the embed: it has no row. */
const HOLDER = 9_999_999;
const head = (section: number | null, title: string | null, name?: string): Section => ({ section, isEmbed: section === EMBED, title, isDay: false, answer: null, offers: [], readOnly: null, under: null, box: name === undefined ? null : { name, draw: drawAbove(name) } });
/** What stands under the page before this one, and under this one: parts by name. One in capitals is a box alone. */
let feet: readonly [readonly string[], readonly string[]] = [[], []];
/** The row under which something was put, and whether the first box of it stands in its place. */
let answered: Section["under"] = null;
/** By a part's name: how often its box was drawn. */
const drawnAbove = new Map<string, number>();
const partOf = (name: string): number | null => (name === name.toUpperCase() ? null : 1000 + name.codePointAt(0)!);
const partRows = (name: string): Row[] => ["", "2", "3"].map((n, i) => ({ section: partOf(name)!, holder: null, ends: null, worked: [], hidden: 0, id: null, block: partOf(name)! * 10 + i, depth: i, text: `part ${name}${n}`, folded: false, look: { ground: null, heading: null }, has_children: i < 2, state: "Block" }));
const textsOf = (names: readonly string[]): string[] => names.filter((n) => partOf(n) !== null).flatMap((n) => partRows(n).map((r) => r.text));
const answers = (): Section[] => (answered ? ([[null, "P"], [EMBED, "Q"], [null, "R"]] as const).map(([section, name]) => ({ ...head(section, null, name), isEmbed: true, under: answered })) : [head(EMBED, null)]);
const heads = (): Section[] => [...feet[0].map((n) => head(partOf(n), null, n)), head(SECTION, "A page"), ...answers(), ...feet[1].map((n) => head(partOf(n), null, n))];
const TABLE = "| a .b. | c |\n|---|---|\n| 1 | 2 |";
const WORDS = "path that goes round the lake and back";
let names = 0;
const letters = (text: string): Letter[] => [...text].flatMap((c) => c.split("")).map((sign) => ({ name: ++names, sign }));
const textOf = (l: readonly Letter[]): string => l.map((x) => (x.erased ? "" : x.sign)).join("");
const here = (l: readonly Letter[]): Letter[] => l.filter((x) => !x.erased);
/** How many letters stand before a cursor that is behind this one; it may have been erased since. */
const before = (l: readonly Letter[], behind: Letter | null): number => (behind ? here(l.slice(0, l.findIndex((x) => x.name === behind.name) + 1)).length : 0);

let blocks: Block[] = [];
/** `anchor`: letters are selected from behind this one on. */
let cursor: { block: number; behind: Letter | null; anchor?: Letter | null } | null = null;
let glass: Glass | null = null;
let late = 0;
let waiting = 0;
let log: [number, string, string][] = [];
const note = (what: string, more = ""): void => void log.push([Math.round(performance.now()), what, more]);

const drawnOf = (b: Block): Letter[] => here(b.drawn ?? b.letters);
/** The rows of other parts have plain words, without marks or pictures. */
const writtenIn = (block: number): string => {
  const b = blocks[at(block)];
  return b ? textOf(drawnOf(b)) : "";
};
const rowOf = (b: Block): Row => ({ section: b.section, holder: b.holder, ends: null, worked: [], hidden: 0, id: null, block: b.block, depth: b.depth, text: textOf(drawnOf(b)), folded: false, look: { ground: null, heading: null }, has_children: false, state: b.state, author: null });
const at = (block: number): number => blocks.findIndex((b) => b.block === block);

function caret(): Caret | null {
  const b = cursor && blocks[at(cursor.block)];
  if (!cursor || !b) return null;
  return { section: b.section, block: cursor.block, at: before(b.drawn ?? b.letters, cursor.behind) };
}
function anchor(): number | null {
  const b = cursor && blocks[at(cursor.block)];
  return b && cursor?.anchor !== undefined ? before(b.drawn ?? b.letters, cursor.anchor) : null;
}
const drawing = (rows: Rows[]): Drawing => ({ rows, caret: caret(), anchor: anchor(), selected: null });
const none = (): Drawing => drawing([]);
const changed = (from: number, gone: number, rows: Block[]): Rows => ({ section: SECTION, at: from, gone, rows: rows.map(rowOf) });

const copiesOf = (b: Block): Block[] => (b.isCopy ? blocks.filter((other) => other.isCopy && other !== b) : []);
/** In one piece from the first to the last, as `near` tells it. */
function drawnAll(all: Block[]): Rows[] {
  if (!all.length) return [];
  const places = all.map((b) => at(b.block));
  const [first, end] = [Math.min(...places), Math.max(...places) + 1];
  return [changed(first, end - first, blocks.slice(first, end))];
}
/** For Undo. */
let lately: { block: Block; letters: Letter[]; behind: Letter | null }[] = [];

function exchange(b: Block, from: number, to: number, text: string): void {
  const drawn = drawnOf(b);
  const [gone, fresh, behind] = [new Set(drawn.slice(from, to).map((l) => l.name)), letters(text), drawn[from - 1] ?? null];
  const put = (list: Letter[]): Letter[] => {
    const place = behind ? list.findIndex((l) => l.name === behind.name) + 1 : 0;
    return [...list.slice(0, place), ...fresh, ...list.slice(place)].map((l) => (gone.has(l.name) ? { ...l, erased: true } : l));
  };
  b.letters = put(b.letters);
  if (b.drawn) b.drawn = put(b.drawn);
  for (const other of copiesOf(b)) other.letters = b.letters;
  cursor = { block: b.block, behind: fresh.at(-1) ?? behind };
}

function split(): Drawing {
  const i = at(cursor!.block);
  const old = blocks[i]!;
  const place = cursor!.behind ? old.letters.findIndex((l) => l.name === cursor!.behind!.name) + 1 : 0;
  const next: Block = { block: ++names, depth: old.depth, state: "Block", letters: old.letters.slice(place), drawn: null, section: old.section, holder: null, isCopy: false };
  old.isCopy = false;
  old.letters = old.letters.slice(0, place);
  blocks.splice(i + 1, 0, next);
  cursor = { block: next.block, behind: null };
  return drawing([changed(i, 1, [old, next])]);
}

function join(): Drawing {
  const i = at(cursor!.block);
  if (i <= 0) return none();
  const [upper, lower] = [blocks[i - 1]!, blocks[i]!];
  cursor = { block: upper.block, behind: here(upper.letters).at(-1) ?? null };
  upper.letters = [...upper.letters, ...lower.letters];
  upper.isCopy = false;
  blocks.splice(i, 1);
  return drawing([changed(i - 1, 2, [upper])]);
}

/** What is drawn from now on is so high. */
let newHigh: number | null = null;
/** What was drawn into boxes, by who knows nothing of heights. */
const boxes = new Set<HTMLElement>();
/** The same above the sections. */
const above = new Set<HTMLElement>();
function drawInto(all: Set<HTMLElement>, box: HTMLElement, words: string): () => void {
  const drawn = document.createElement("span");
  drawn.textContent = words;
  box.replaceChildren(drawn);
  if (newHigh !== null) areHigh(new Set([drawn]), newHigh);
  all.add(drawn);
  return () => void all.delete(drawn);
}
function areHigh(all: ReadonlySet<HTMLElement>, pixels: number): void {
  for (const drawn of all) Object.assign(drawn.style, { display: "inline-block", height: `${pixels}px` });
}
function drawAbove(name: string): DrawBox {
  return (box) => {
    drawnAbove.set(name, (drawnAbove.get(name) ?? 0) + 1);
    return drawInto(above, box, `BOX ${name}`);
  };
}

const inRow: InRow = {
  kindAt: () => "Markdown",
  queryIn: () => null,
  marks({ block }) {
    const text = writtenIn(block);
    const found: Mark[] = [];
    for (const m of text.slice(0, 20_000).matchAll(/\.[^.\n]+\./g)) {
      const [from, to] = [m.index, m.index + m[0].length];
      found.push({ from, to, kind: "Bold" }, { from, to: from + 1, kind: "Sign" }, { from: to - 1, to, kind: "Sign" });
    }
    for (const m of text.slice(0, 20_000).matchAll(/`[^`\n]+`/g)) found.push({ from: m.index, to: m.index + m[0].length, kind: "Code" });
    for (const m of text.slice(0, 20_000).matchAll(/->/g)) found.push({ from: m.index, to: m.index + 2, kind: { Typed: "→" } });
    const table = /^\|.*\|\n\|-.*\|(?:\n\|.*\|)*/m.exec(text);
    if (table) {
      const from = table.index;
      found.push({ from, to: from + table[0].length, kind: { Table: { head: true, sides: [null, "Right"] } } });
      for (const cell of table[0].matchAll(/\|[^|\n]*[^-|\n][^|\n]*(?=\|)/g)) found.push({ from: from + cell.index, to: from + cell.index + cell[0].length, kind: "Cell" });
    }
    for (const line of text.matchAll(/^> .*$/gm)) found.push({ from: line.index, to: line.index + line[0].length, kind: "Quote" }, { from: line.index, to: line.index + 2, kind: "Sign" });
    return found.sort((a, b) => a.from - b.from || b.to - a.to);
  },
  direction({ block }) {
    const text = writtenIn(block).replace(/`[^`]+`/g, "");
    return /[\u0590-\u08ff]/.test(text) ? (/\p{L}/u.exec(text)![0] > "\u058f" ? "RightToLeft" : "LeftToRight") : null;
  },
  slots({ block }) {
    const text = writtenIn(block);
    const picture = (m: RegExpMatchArray): Slot => ({ from: m.index!, to: m.index! + m[0].length, what: { Picture: { file: m[2]!, name: m[1]!, size: "Own", drawing: null } } });
    return [...text.slice(0, 20_000).matchAll(/!\[(\w*)\]\(([^)]+)\)/g)].map(picture);
  },
};

const hands: Hands = {
  inRow,
  letters(c, to, text, composition) {
    note("letters", `${c.block} ${c.at}-${to} ${JSON.stringify(text.slice(0, 40))}${composition === null ? "" : ` composition ${composition}`}`);
    const b = blocks[at(c.block)]!;
    lately.push({ block: b, letters: b.letters, behind: drawnOf(b)[to - 1] ?? null });
    exchange(b, c.at, to, text);
    return drawing(drawnAll(copiesOf(b)));
  },
  caret(c, anchor) {
    note("caret", c ? `${c.block} ${c.at}` : "none");
    const behind = (place: number): Letter | null => drawnOf(blocks[at(c!.block)]!)[place - 1] ?? null;
    cursor = c && { block: c.block, behind: behind(c.at), ...(anchor === null ? {} : { anchor: behind(anchor) }) };
    return none();
  },
  composing(c) {
    note("hold", String(c.block));
    const b = blocks[at(c.block)]!;
    b.drawn = b.letters.slice();
  },
  reads(c, text) {
    const b = blocks[at(c.block)]!;
    note("reads", text.slice(0, 60));
    if (text !== textOf(b.drawn!)) note("LEFTOVER", `${text} for ${textOf(b.drawn!)}`);
    return none();
  },
  composed() {
    note("composed");
    const b = blocks.find((b) => b.drawn);
    if (!b) return none();
    const differs = textOf(b.letters) !== textOf(b.drawn!);
    b.drawn = null;
    return differs ? drawing([changed(at(b.block), 1, [b])]) : none();
  },
  eraseSigns: () => false,
  stands: { isUnderAll: () => false, placeOf: ({ section, block }) => `${section} ${block}`, pageUnder: (section, next) => (note("under", `${section} ${next}`), null) },
  says: { forCopy: () => ["Copy", "Copied"], notShown: () => null, boxName: (kind) => kind, tickName: String, dateName: String },
  habits: () => ({ closesPairs: true, arrows: "Shown", wrapsCode: true, entersLines: false, blankBehindLink: false, endings: null }),
  key(name) {
    note("key", name);
    if (name === "mod+a") return void glass!.selectMore();
    if (name === "enter" && !late) glass!.draw(split(), "cursor");
    else if (name === "enter") {
      waiting++;
      glass!.waits(true);
      setTimeout(() => {
        glass!.draw(split(), "cursor");
        if (!--waiting) glass!.waits(false);
      }, late);
    } else if (name === "backspace") glass!.draw(join(), "cursor");
    else if (name === "tab") {
      const b = blocks[at(cursor!.block)]!;
      b.depth++;
      glass!.draw(drawing([changed(at(b.block), 1, [b])]), "cursor");
    } else if (name === "mod+z") {
      const { block, letters, behind } = lately.pop()!;
      const all = [block, ...copiesOf(block)];
      for (const b of all) b.letters = letters;
      cursor = { block: block.block, behind };
      glass!.draw(drawing(drawnAll(all)), "cursor");
    } else return name === "g"; // a shortcut that begins with a letter, as in the app
    return true;
  },
  menuKey: () => false,
  mouse: {
    press: (on) => (note("press", JSON.stringify(on)), false),
    menu: (at) => note("menu", `${at.block}`),
    drag: () => {},
    menuOfPage: () => {},
    menuOfReference: () => {},
    menuOfPicture: () => {},
    resize: () => {},
    menuInText: () => {},
  },
  transfer: {
    copy: (e) => (note("copy", glass!.selectedText?.text ?? "nothing"), e.preventDefault(), true),
    dropped: () => note("ERROR", "no files here"),
    pasting: (e) => {
      const text = e.clipboardData!.getData("text/plain");
      glass!.inTurn({ puts: { text, clip: null }, how: "Usual", hadPlace: true });
    },
  },
  open(section, block) {
    note("open", `${section} ${block}`);
    cursor = { block: (blocks.find((b) => b.block === block) ?? blocks.find((b) => b.holder)!).block, behind: null };
    return none();
  },
  homeless: (text) => note("homeless", text),
  keyWaits: () => {},
  endsBy: () => false, // the trials have no user who gives a wait up
  leftFrom: () => {}, // nobody comes back here by a key
  comesOf: (does) => (does(), true), // this `near` never falls
  draws: (does) => does(),
  fails: (why) => note("ERROR", String(why)),
  leads: (keys) => note("ERROR", `${keys.length} keys led elsewhere, and there is nothing else`),
  clickWaits: () => true,
  stamped: (at) => ({ ...at, spot: { page: 0, block: at.block, behind: null }, letters: null }) as unknown as Stamped, // nothing changes under the trials' keys
  plays: (one) => {
    if ("goes" in one && !("blocks" in one.goes)) glass!.draw({ ...none(), caret: one.goes as unknown as Caret, anchor: null }, "cursorIfMoved");
    else if ("puts" in one) (note("paste", one.puts.text), glass!.write(one.puts.text));
    else note("ERROR", "nothing for this here");
  },
  seen() {},
  drawSlot: (_, box) => drawInto(boxes, box, "PICTURE"), // nobody may take it for typed
};

/** Time spent in the stand-in, which is no part of what is measured. */
let own = 0;
for (const [whose, name] of [[hands, "letters"], [hands, "caret"], [inRow, "marks"], [inRow, "slots"]] as const) {
  const plain = (whose as never)[name] as (...args: unknown[]) => unknown;
  Object.assign(whose, {
    [name]: (...args: unknown[]) => {
      const start = performance.now();
      const answer = plain(...args);
      own += performance.now() - start;
      return answer;
    },
  });
}

// --- what comes from elsewhere

const text = (b: Block, from: number, to: number, put: string): void => {
  b.letters = [...b.letters.slice(0, from), ...letters(put), ...b.letters.slice(from, to).map((l) => ({ ...l, erased: true as const })), ...b.letters.slice(to)];
  b.isCopy = false;
};
/** `like`: it stands in the same section. */
const fresh = (put: string, like?: Block): Block => ({ block: ++names, depth: 1, state: "Block", letters: letters(put), drawn: null, section: like && !like.holder ? like.section : SECTION, holder: null, isCopy: false });
const move = (i: number, by: number): Rows[] => {
  const [b] = blocks.splice(i, 1);
  blocks.splice(i + by, 0, b!);
  return [changed(i, 1, []), changed(i + by, 0, [b!])];
};
/** `i`: the row that is composed in. */
const elsewhere = {
  none: () => [],
  "row above": (i: number) => (blocks.splice(i, 0, fresh("new above", blocks[i])), [changed(i, 0, [blocks[i]!])]),
  "row below": (i: number) => (blocks.splice(i + 1, 0, fresh("new below", blocks[i + 1])), [changed(i + 1, 0, [blocks[i + 1]!])]),
  "row above goes": (i: number) => (blocks.splice(i - 1, 1), [changed(i - 1, 1, [])]),
  "row below goes": (i: number) => (blocks.splice(i + 1, 1), [changed(i + 1, 1, [])]),
  "text above": (i: number) => (text(blocks[i - 1]!, 0, 0, "CHANGED "), [changed(i - 1, 1, [blocks[i - 1]!])]),
  "text below": (i: number) => (text(blocks[i + 1]!, 0, 0, "CHANGED "), [changed(i + 1, 1, [blocks[i + 1]!])]),
  "five rows far above": () => [0, 1, 2, 3, 4].map(() => (blocks.splice(3, 0, fresh("far above")), changed(3, 0, [blocks[3]!]))),
  "200 rows above": () => Array.from({ length: 200 }, () => (blocks.splice(3, 0, fresh("far above")), changed(3, 0, [blocks[3]!]))),
  depth: (i: number) => ((blocks[i]!.depth += 2), [changed(i, 1, [blocks[i]!])]),
  "moved down": (i: number) => move(i, 3),
  "moved up": (i: number) => move(i, -3),
  "moved in one change": (i: number) => (move(i, 2), [changed(i, 3, blocks.slice(i, i + 3))]),
  "removed elsewhere": (i: number) => ((blocks[i]!.state = "Removed"), [changed(i, 1, [blocks[i]!])]),
  "word before": (i: number) => (text(blocks[i]!, 0, 4, "journey"), []),
  "word before touching": (i: number) => (text(blocks[i]!, 5, 8, "into "), []),
  "text behind": (i: number) => (text(blocks[i]!, blocks[i]!.letters.length, blocks[i]!.letters.length, " LATER"), []),
  "picture behind": (i: number) => (text(blocks[i]!, blocks[i]!.letters.length, blocks[i]!.letters.length, " ![b](b.png)"), []),
  "text at start": (i: number) => (text(blocks[i]!, 0, 0, "TODO "), []),
  "words sought": (i: number) => {
    // also in the row itself, which is to stay as it is until the word is over
    glass!.mark([i - 1, i, i + 1].map((at) => ({ section: blocks[at]!.section, block: blocks[at]!.block, at: 0, to: 2, now: at === i })));
    return [];
  },
  "page exchanged": (i: number) => {
    blocks.splice(i, 1);
    cursor = { block: blocks[i]!.block, behind: null };
    return [changed(i, 1, [])];
  },
} satisfies Record<string, (i: number) => Rows[]>;

const lines = (): HTMLElement[] => [...document.querySelectorAll<HTMLElement>(".cm-line")];
/** As the user has written it: a box counts as what it stands for. */
function textOfLine(line: Node): string {
  if (line instanceof HTMLElement && line.dataset["source"] !== undefined) return line.dataset["source"];
  return line.childNodes.length ? [...line.childNodes].map(textOfLine).join("") : (line.textContent ?? "");
}
/** A table, as its text would be with one blank around each word. */
const textOfTable = (box: HTMLElement): string[] => {
  const [head, ...rows] = [...box.querySelectorAll("tr")].map((r) => `|${[...r.children].map((c) => ` ${c.textContent} |`).join("")}`);
  return [head!, "|---|---|", ...rows];
};
/** Where the browser shows the cursor's line. */
function cursorTop(): number | null {
  let node: Node | null = getSelection()?.focusNode ?? null;
  while (node && !(node instanceof HTMLElement && node.matches(".cm-line"))) node = node.parentNode;
  return node instanceof HTMLElement ? node.getBoundingClientRect().top : null;
}
function lineOf(row: number): HTMLElement {
  const reads = (l: HTMLElement | undefined, i: number): boolean => l !== undefined && textOfLine(l) === textOf(drawnOf(blocks[i]!));
  // copies read alike: each stands under the row before it
  const line = lines().find((l, i, all) => (blocks[row]!.isCopy ? reads(all[i - 1], row - 1) : reads(l, row)));
  if (!line) throw new Error(`row ${row} is not among ${lines().map((l) => l.textContent?.slice(0, 5))}`);
  return line;
}
const frame = (): Promise<void> => new Promise((r) => requestAnimationFrame(() => setTimeout(r)));

for (const type of ["keydown", "compositionstart", "compositionupdate", "compositionend", "beforeinput", "input", "focusin", "focusout", "mousedown"]) {
  document.addEventListener(
    type,
    (e) => note(`${type} @${Math.round(e.timeStamp)}`.replace(/^(?!key|mouse)(\w+).*/, "$1"), e instanceof KeyboardEvent ? `${e.key} ${e.keyCode}` : e instanceof InputEvent ? `${e.inputType} ${e.data}` : e instanceof CompositionEvent ? e.data : ""),
    true,
  );
}
function paste(): void {
  const clipboardData = new DataTransfer();
  clipboardData.setData("text/plain", "PASTED");
  document.querySelector(".cm-content")!.dispatchEvent(new ClipboardEvent("paste", { clipboardData, bubbles: true, cancelable: true }));
}
/** F8 pastes, in the task of its key. */
document.addEventListener(
  "keydown",
  (e) => {
    if (e.key !== "F8") return;
    e.preventDefault();
    e.stopPropagation();
    paste();
  },
  true,
);
addEventListener("error", (e) => note("ERROR", e.message));
let mouse: [number, number] | null = null;
document.addEventListener("mousemove", (e) => void (mouse = [e.clientX, e.clientY]), true);

/** A letter in one call, as a browser brings it: what follows is in the same moment. An EditContext, as on Android, is told
 *  of it once it has it, and there `execCommand` writes nothing. */
function write(letter: string): void {
  type Context = EventTarget & { selectionStart: number; selectionEnd: number; updateText(from: number, to: number, text: string): void; updateSelection(from: number, to: number): void };
  const { editContext } = document.querySelector(".cm-content") as HTMLElement & { editContext?: Context | null };
  if (!editContext) return void document.execCommand("insertText", false, letter);
  const [from, to] = [editContext.selectionStart, editContext.selectionEnd];
  const end = from + letter.length;
  editContext.updateText(from, to, letter);
  editContext.updateSelection(end, end);
  const Told = (window as unknown as { TextUpdateEvent: new (type: string, what: object) => Event }).TextUpdateEvent;
  editContext.dispatchEvent(new Told("textupdate", { text: letter, updateRangeStart: from, updateRangeEnd: to, selectionStart: end, selectionEnd: end }));
}

const T = {
  /** A page of a website as wide as a phone: how wide its narrowest line is, and how far anything stands over the edge. */
  async phone(style: string, body: string): Promise<{ narrowest: number; over: number }> {
    const frame = document.createElement("iframe");
    frame.style.cssText = "width: 375px; height: 812px; border: 0";
    frame.srcdoc = `<!DOCTYPE html><meta name="viewport" content="width=device-width, initial-scale=1"><style>${style}</style>${body}`;
    const loaded = new Promise((r) => (frame.onload = r));
    document.body.append(frame);
    await loaded;
    const { documentElement: page, defaultView: view } = frame.contentDocument!;
    const widths = [...page.querySelectorAll<HTMLElement>(".row")].map((row) => {
      const { paddingLeft, paddingRight } = view!.getComputedStyle(row);
      return row.getBoundingClientRect().width - parseFloat(paddingLeft) - parseFloat(paddingRight);
    });
    const over = page.scrollWidth - page.clientWidth;
    frame.remove();
    return { narrowest: Math.round(Math.min(...widths)), over };
  },
  async setup(o: Options = {}): Promise<void> {
    glass?.destroy();
    feet = [[], []];
    drawnAbove.clear();
    late = o.late ?? 0;
    const own = o.row ?? 100;
    blocks = Array.from({ length: o.rows ?? 200 }, (_, i) => ({ ...fresh(i === own ? (o.text ?? "trip to  end") : i === own - 1 && o.above ? o.above : `${i} ${WORDS}`), depth: i % 4 }));
    for (const b of blocks.slice(...(o.embed ?? o.answer ?? [0, 0]))) b.section = EMBED;
    const under = o.answer && blocks[o.answer[0] - 1]!;
    answered = under ? { section: SECTION, block: under.block, instead: o.instead ? "row" : null } : null;
    if (under) for (const [i, b] of blocks.slice(...o.answer!).entries()) b.depth = under.depth + (i ? 2 : 1);
    if (o.copies) for (const i of [own, ...o.copies]) Object.assign(blocks[i]!, { letters: blocks[own]!.letters, depth: blocks[own]!.depth, isCopy: true });
    if (o.tables) for (const i of o.tables) blocks[i]!.letters = letters(TABLE);
    lately = [];
    if (o.embed) blocks[o.embed[0]]!.holder = { section: SECTION, block: HOLDER };
    glass = new Glass(document.getElementById("column")!, hands);
    const { editContext } = document.querySelector(".cm-content") as HTMLElement & { editContext?: EventTarget };
    for (const type of ["compositionstart", "compositionend"]) editContext?.addEventListener(type, () => note(type));
    glass.show(heads());
    cursor = { block: blocks[own]!.block, behind: blocks[own]!.letters[(o.at ?? 8) - 1] ?? null };
    glass.draw(drawing([changed(0, 0, blocks)]), "cursor");
    glass.focus();
    await frame();
    await frame();
    log = [];
  },
  /** What has to be on the screen, if the model is right: from now on. */
  async act(name: keyof typeof elsewhere): Promise<{ jump: number }> {
    note("ACT", name);
    if (name === "page exchanged") await glass!.rest();
    const before = cursorTop();
    const i = at(cursor!.block);
    const [held, rows] = [blocks[i]!.drawn !== null, elsewhere[name](i)];
    // a row that is not held is drawn at once
    const more = !held && !rows.length && name !== "none" ? [changed(i, 1, [blocks[i]!])] : rows;
    glass!.draw(drawing(more), name === "page exchanged" ? "cursor" : "cursorIfMoved");
    glass!.focus();
    await frame();
    await frame();
    return { jump: (cursorTop() ?? NaN) - (before ?? NaN) };
  },
  settle: (): void => glass!.settle(),
  /** The keyboard's letter comes, and in the same moment, before anything is painted, `then`. The rows on the screen afterwards. */
  async letterAnd(letter: string, then: "nothing" | "ArrowDown" | "ArrowUp" | "mod+z" | "click" | "touch" | "foot", row = 0): Promise<string[]> {
    write(letter);
    for (let i = 0; i < 4; i++) await Promise.resolve(); // the editor hears of it
    const content = document.querySelector(".cm-content")!;
    if (then === "click") {
      const [right, clientY] = T.where(row);
      const clientX = right + 40; // behind the end, however long the text is by then
      for (const type of ["mousedown", "mouseup"]) content.dispatchEvent(new MouseEvent(type, { clientX, clientY, button: 0, buttons: 1, detail: 1, bubbles: true, cancelable: true }));
    } else if (then === "touch") {
      getSelection()!.collapse(lineOf(row), lineOf(row).childNodes.length); // the end of the row, as a finger would put it there
    } else if (then === "foot") glass!.show(heads());
    else if (then !== "nothing") T.held(then.startsWith("mod+") ? "mod" : "", then.replace("mod+", "").replace("Arrow", ""));
    return lines().map(textOfLine);
  },
  /** Count the distinct rows glass looks at, including ones whose marks were already known. */
  async letterCost(): Promise<number> {
    const view = EditorView.findFromDOM(document.querySelector<HTMLElement>(".cm-editor")!)!;
    const layout = layoutOf(view.state);
    const { groups } = layout;
    const visited = new Set<number>();
    const counted = new Proxy(groups, {
      get(rows, key, receiver) {
        if (typeof key === "string" && /^\d+$/.test(key)) visited.add(Number(key));
        return Reflect.get(rows, key, receiver);
      },
    });
    Object.defineProperty(layout, "groups", { value: counted });
    try {
      await T.letterAnd("x", "nothing");
      glass!.draw(none(), "cursorIfMoved"); // the answer to the letter
      if (!writtenIn(cursor!.block).includes("x")) throw new Error("the letter did not come");
      return visited.size;
    } finally {
      Object.defineProperty(layout, "groups", { value: groups });
    }
  },
  /** After a letter, the rows on the screen that read so: at once, and in each of the next frames as they are painted. */
  async inFrames(letter: string, text: string, frames: number): Promise<number[]> {
    await T.letterAnd(letter, "nothing");
    const count = (): number => lines().filter((l) => textOfLine(l) === text).length;
    const seen = [count()];
    while (seen.length <= frames) await new Promise<void>((come) => requestAnimationFrame(() => (seen.push(count()), come())));
    return seen;
  },
  /** A key with Shift or Ctrl, which the hands of the trials can't hold. */
  held(by: string, name: string): void {
    const key = name.length > 1 ? `Arrow${name}` : name;
    document.querySelector(".cm-content")!.dispatchEvent(new KeyboardEvent("keydown", { key, shiftKey: by === "shift", ctrlKey: by === "mod", bubbles: true, cancelable: true }));
  },
  /** Everything in boxes is so high from now on. How far that moves the cursor's line. */
  async high(pixels: number): Promise<number> {
    const before = cursorTop();
    areHigh(boxes, pixels);
    await frame();
    await frame();
    return (cursorTop() ?? NaN) - (before ?? NaN);
  },
  /** What stands from the row before the answer to the one behind it, and how far to the right each begins. */
  answer(): [string, number][] {
    const all = [...document.querySelectorAll<HTMLElement>(".cm-content > *")].map((e): [string, number] => [e.matches(".cm-line") ? textOfLine(e) : (e.textContent ?? ""), Math.round(parseFloat(getComputedStyle(e).paddingLeft))]);
    const first = all.findIndex(([words]) => words === "BOX P");
    return all.slice(first - 1, all.findIndex(([words]) => words === "BOX R") + 2);
  },
  /** How high the tables, or the edges of answers, are, and how high the editor takes them to be while they are not drawn. */
  guessed(): [number, number][] {
    const view = EditorView.findFromDOM(document.querySelector<HTMLElement>(".cm-editor")!)!;
    const told: number[] = [];
    for (const some of view.state.facet(EditorView.decorations)) {
      const set = typeof some === "function" ? some(view) : some;
      for (const at = set.iter(); at.value; at.next()) {
        const widget = (at.value.spec as { widget?: WidgetType }).widget;
        if (widget instanceof RowBox) told.push(widget.estimatedHeight);
      }
    }
    return [...document.querySelectorAll<HTMLElement>(".row.table")].map((box, i) => [box.getBoundingClientRect().height, told[i] ?? NaN]);
  },
  whereBox(): [number, number] {
    const { left, top, width } = document.querySelector(".slot")!.getBoundingClientRect();
    return [left + width / 2, top + 8];
  },
  rowInSection(row: number): number {
    const { section, block } = blocks[row]!;
    return glass!.rowInSection(section, block);
  },
  /** From now on this stands under the page before and under this one. How far that moves the cursor's line. */
  async foot(...now: typeof feet): Promise<number> {
    const top = cursorTop();
    const had = feet.flat();
    feet = now;
    glass!.show(heads());
    const come = now.flat().filter((n) => partOf(n) !== null && !had.includes(n));
    glass!.draw(drawing(come.map((n) => ({ section: partOf(n)!, at: 0, gone: 0, rows: partRows(n) }))), "cursorIfMoved");
    await frame();
    await frame();
    return (cursorTop() ?? NaN) - (top ?? NaN);
  },
  /** One is at the very top, and something comes above the first page as a new beginning, first its head, then its rows.
   * The answer: how far the topmost row moved, and whether what came is above what one sees. */
  async begins(name: string): Promise<{ moved: number; above: number }> {
    const scrollDOM = document.querySelector(".cm-scroller")!;
    scrollDOM.scrollTop = 0;
    await frame();
    const first = lines()[0]!;
    const [words, top] = [textOfLine(first), first.getBoundingClientRect().top];
    feet = [[name, ...feet[0]], feet[1]];
    glass!.show(heads(), true);
    await frame();
    glass!.draw(drawing([{ section: partOf(name)!, at: 0, gone: 0, rows: partRows(name) }]), "cursorIfMoved", true);
    await frame();
    await frame();
    const now = lines().find((l) => textOfLine(l) === words);
    return { moved: (now?.getBoundingClientRect().top ?? NaN) - top, above: scrollDOM.scrollTop };
  },
  /** A small thing in each row, by who knows nothing of heights, and then the page scrolls: how high the boxes are, and how often one
   *  that stood already got another height. */
  async smallThings(pixels: number): Promise<{ heights: string[]; seen: number; anew: number }> {
    blocks.forEach((b) => text(b, b.letters.length, b.letters.length, " ![b](b.png)"));
    glass!.draw(drawing([changed(0, blocks.length, blocks)]));
    await frame();
    areHigh(boxes, pixels);
    await frame();
    await frame();
    const heights = new Set<string>();
    const all = new Set<Element>();
    const anew = new Map<Element, string>();
    let times = 0;
    const look = (): void => {
      for (const box of document.querySelectorAll<HTMLElement>(".slot")) {
        const { height } = box.style;
        if (anew.has(box) && anew.get(box) !== height) times++;
        anew.set(box, height);
        all.add(box);
        heights.add(height);
      }
    };
    const eye = new MutationObserver(look);
    eye.observe(document.querySelector(".cm-content")!, { subtree: true, childList: true, attributeFilter: ["style"] });
    const scrollDOM = document.querySelector(".cm-scroller")!;
    newHigh = pixels;
    for (let i = 0; i < 40; i++) {
      scrollDOM.scrollTop += 90;
      await frame();
    }
    newHigh = null;
    eye.disconnect();
    return { heights: [...heights], seen: all.size, anew: times };
  },
  /** Every box above a section is so high from now on; the answer as before. */
  async highAbove(pixels: number): Promise<number> {
    const top = cursorTop();
    areHigh(above, pixels);
    await frame();
    await frame();
    return (cursorTop() ?? NaN) - (top ?? NaN);
  },
  /** The boxes above sections that are drawn, each with the words of the line under it, and how often each was drawn. */
  above: () => ({
    boxes: [...document.querySelectorAll(".above")].map((b) => {
      let next = b.nextElementSibling;
      while (next && !next.matches(".cm-line")) next = next.nextElementSibling;
      return [b.textContent, next && textOfLine(next)];
    }),
    drawn: Object.fromEntries(drawnAbove),
  }),
  /** Takes away what is selected, as what is pasted over it does; the answer: what would be copied. */
  takeSelected(): string | null {
    const selected = glass!.selectedText;
    if (selected) glass!.write("");
    return selected && selected.text;
  },
  /** Selects this part of the row with the cursor, which stands at one end of it. */
  choose: (from: number, to: number): void => glass!.draw({ rows: [], caret: { section: SECTION, block: cursor!.block, at: to }, anchor: from, selected: null }, "stays"),
  paste,
  /** The lines that look different when everything is drawn anew: there should be none. */
  stale(): string[] {
    const looks = (): string[] => lines().map((l) => l.outerHTML);
    const before = looks();
    glass!.show(heads());
    const now = looks();
    return before.flatMap((l, i) => (l === now[i] ? [] : [`${l.slice(0, 300)} would be ${now[i]?.slice(0, 300)}`]));
  },
  /** Enter has come, and nothing waits for an answer any more. */
  answered: (): boolean => !waiting && log.some((e) => e[1] === "key" && e[2] === "enter"),
  state: () => ({
    rows: blocks.map((b) => ({ block: b.block, depth: b.depth, text: textOf(b.letters) })),
    drawn: [...textsOf(feet[0]), ...blocks.map((b) => textOf(drawnOf(b))), ...textsOf(feet[1])],
    screen: [...document.querySelectorAll<HTMLElement>(".cm-line, .row.table")].flatMap((l) => (l.matches(".table") ? textOfTable(l) : [textOfLine(l)])),
    boxes: boxes.size,
    titles: document.querySelectorAll(".titled").length,
    caret: cursor && { row: at(cursor.block), at: before(blocks[at(cursor.block)]!.letters, cursor.behind) },
    target: glass!.target,
    composing: log.map((e) => e[1]).findLast((e) => /^composition(start|end)$/.test(e)) === "compositionstart",
    log,
  }),
  where(row: number, left?: boolean): [number, number] {
    const line = lineOf(row);
    const range = document.createRange();
    range.selectNodeContents(line);
    const box = range.getBoundingClientRect();
    return [left ? box.left + 1 : box.right + (left === undefined ? 1 : -1), box.top + 8];
  },
  /** Right at the end of the first arrow that is drawn. */
  whereArrow(): [number, number] {
    const arrow = [...document.querySelectorAll<HTMLElement>("[data-source='->']")][0];
    if (arrow?.textContent !== "→") throw new Error("no arrow is drawn");
    const { right, top } = arrow.getBoundingClientRect();
    return [right - 1, top + 8];
  },
  /** The page answers nobody for a while. */
  busy(ms: number): void {
    setTimeout(() => {
      for (const end = performance.now() + ms; performance.now() < end; );
    }, 20);
  },
  /** As WebKit does it when a composed word is accepted: it is taken out of the row, and comes back a moment later. */
  taken(): void {
    document.querySelector(".cm-content")!.dispatchEvent(new InputEvent("input", { inputType: "deleteCompositionText", bubbles: true }));
  },
  /** `isBehindTheEnd`: as since WebKitGTK 2.54. */
  broughtBack(data: string, isBehindTheEnd: boolean): void {
    const row = document.querySelector(".cm-content")!;
    if (isBehindTheEnd) row.dispatchEvent(new KeyboardEvent("keydown", { keyCode: 229, bubbles: true, cancelable: true }));
    row.dispatchEvent(new InputEvent("beforeinput", { inputType: isBehindTheEnd ? "insertText" : "insertFromComposition", data, bubbles: true, cancelable: true }));
  },
  sawMouse: () => mouse,
  direction: (row: number) => getComputedStyle(lineOf(row)).direction,
  focused: () => document.hasFocus(),
  /** Own time of each key: from its event to the end of the frame that shows it, without the wait for the frame. */
  timing(): void {
    keyTimes = [];
    if (timed) return;
    timed = true;
    const painted = new MessageChannel();
    let key: { start: number; done: number; frame: number } | null = null;
    painted.port1.onmessage = () => {
      if (key) keyTimes.push([key.done - key.start + performance.now() - key.frame - own, performance.now() - key.start - own]);
      key = null;
    };
    addEventListener("keydown", () => void (own = 0, key = { start: performance.now(), done: performance.now(), frame: 0 }), true);
    addEventListener(
      "input",
      () => {
        let turns = 4;
        const last = (): void => void (--turns ? queueMicrotask(last) : key && (key.done = performance.now()));
        queueMicrotask(last);
        requestAnimationFrame(() => {
          if (key) key.frame = performance.now();
          painted.port2.postMessage(null);
        });
      },
      true,
    );
  },
  times: () => keyTimes,
};
let keyTimes: [number, number][] = [];
let timed = false;
Object.assign(window, { T });

// WebKitGTK is not driven by a protocol: commands come as an event stream, answers go back by POST.
if (location.search.includes("rpc")) {
  const names = T as Record<string, (...args: never[]) => unknown>;
  new EventSource("/commands").onmessage = async (e) => {
    const { n, fn, args } = JSON.parse(e.data);
    let answer;
    try {
      answer = { value: await names[fn]!(...(args as never[])) };
    } catch (x) {
      answer = { error: String(x instanceof Error ? x.stack : x) };
    }
    await fetch("/answer", { method: "POST", body: JSON.stringify({ n, ...answer }) });
  };
}
