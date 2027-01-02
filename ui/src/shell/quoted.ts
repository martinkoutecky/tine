// A reference to a block, as it stands among other words (chapter 04): the words of that block, as they are now, and the box and the
// state of a task, which work there. And behind a block how many places refer to it.
import { createEffect, createRoot, on } from "solid-js";
import type { BlockId, GivenId, PageId, Print, Quotable, What } from "../channel";
import { languageNow, say, sayCount, sayNumber } from "../speech";
import { type DrawSlot, idAsWritten, type InSlot } from "../surface";
import type { Quotes, Quoting } from "./quotes";
import "./quoted.css";

/** One in the words of another, and so on: so many at most. */
const DEEP = 5;

/** A block, and the words it had when he pressed there. */
export interface SeenThere {
  readonly page: PageId;
  readonly block: BlockId;
  readonly print: Print;
}
export interface Quoter {
  readonly quotes: Quotes;
  /** Does this to the block that is shown. */
  readonly act: (what: What, seen: SeenThere) => void;
  /** Draws the other boxes among its words. */
  readonly others: DrawSlot;
}

const put = (box: HTMLElement, words: string): HTMLElement => {
  const span = box.appendChild(document.createElement("span"));
  span.textContent = words;
  return span;
};

/** `around`: the references in whose words this one stands. */
export function drawReference(quoter: Quoter, id: GivenId, box: HTMLElement, by: InSlot, around: readonly GivenId[] = []): () => void {
  let undo = (): void => {};
  let now: Quoting;
  const goesOn = around.length < DEEP && !around.includes(id);
  const nested: DrawSlot = (what, box, isHigh, by) => ("Reference" in what ? drawReference(quoter, what.Reference, box, by, [...around, id]) : quoter.others(what, box, isHigh, by));
  const show = (): void => {
    undo();
    undo = () => {};
    box.replaceChildren();
    const isGone = now.of === null;
    box.classList.toggle("gone", isGone);
    box.title = isGone ? say("reference.gone", { id: idAsWritten(id) }) : "";
    if (isGone) put(box, say("reference.isGone")).className = "hint";
    else if (!now.of || !goesOn) put(box, "…").className = "hint";
    else undo = says(box, now.of, by, nested);
  };
  let isDrawn = false;
  let isOver = false;
  const end = quoter.quotes.watch(id, (is) => {
    now = is;
    if (isDrawn) by.still(() => isOver || show());
  });
  show();
  isDrawn = true;
  const followLanguage = createRoot((stop) => {
    createEffect(on(languageNow, () => void (isOver || show()), { defer: true }));
    return stop;
  });
  const press = (e: MouseEvent): void => {
    const at = e.target instanceof Element ? e.target : null;
    if (e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || !now.of || at?.closest(".slot.reference") !== box) return;
    const { page, block } = now.of;
    const what: What | null = at.closest(".tick") ? { Tick: { page, block } } : at.closest(".mark.State") ? { Switch: { page, block } } : null;
    if (!what) return;
    e.preventDefault(); // the cursor stays where it is, and the reference isn't followed
    e.stopPropagation();
    if (e.detail < 2) quoter.act(what, now.of); // a double click means it once
  };
  box.addEventListener("mousedown", press);
  return () => {
    isOver = true;
    followLanguage();
    end();
    undo();
    box.removeEventListener("mousedown", press);
  };
}

function says(box: HTMLElement, { says }: Quotable, by: InSlot, nested: DrawSlot): () => void {
  const { ticked: isDone } = says;
  if (isDone !== null) {
    const tick = put(box, isDone ? "\u2611" : "\u2610");
    tick.className = isDone ? "tick done" : "tick";
    for (const { kind } of says.marks) if (typeof kind !== "string" && "State" in kind) tick.classList.add(kind.State); // its colour
    tick.setAttribute("role", "checkbox");
    tick.ariaChecked = String(isDone);
    tick.ariaLabel = say("reference.tick");
  }
  if (!says.text) put(box, say("block.empty")).className = "hint";
  const undo = by.write(box, says, nested);
  if (says.more) put(box, " …").className = "hint";
  return undo;
}

/** How many places refer to the block with this id; nothing, if none does. */
export function drawReferred(quotes: Quotes, id: GivenId, box: HTMLElement, by: InSlot): () => void {
  box.classList.add("referred");
  let isDrawn = false;
  let isOver = false;
  let last = 0;
  const show = (refers: number): void => {
    last = refers;
    box.replaceChildren();
    if (!refers) return;
    const count = put(box, sayNumber(refers));
    count.className = "count";
    count.title = sayCount("reference.places", refers);
  };
  const end = quotes.watch(id, ({ refers }) => (isDrawn ? by.still(() => isOver || show(refers)) : show(refers)));
  isDrawn = true;
  const followLanguage = createRoot((stop) => {
    createEffect(on(languageNow, () => void (isOver || show(last)), { defer: true }));
    return stop;
  });
  return () => {
    isOver = true;
    followLanguage();
    end();
  };
}
