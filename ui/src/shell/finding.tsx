// The small bar that finds text in all that is open, and puts other words in its place (chapter 07, row 46). What is found
// and marked is the surface's; here is what one types, and what one is told.
import { createEffect, createSignal, type JSX, onCleanup, onMount, Show } from "solid-js";
import { isMirrored, say, sayCount, sayList } from "../speech";
import { type Find, type Finding, nameOf, whyReadOnly } from "../surface";
import type { Do } from "./do";
import { type Frame, type Here, shownIn } from "./frame";
import { IconButton, over, room, TextField } from "./parts";
import { openSearch } from "./search";
import "./finding.css";

/** So long, in ms, after the last letter the page moves to a match; it is not to jump about with each. */
const REST = 120;
/** By then, in ms, the match has been brought to where it stays. */
const BROUGHT = 150;
/** Free round the bar, in px. */
const EDGE = 12;

const [isOpen, setOpen] = createSignal(false);
const [replaces, setReplaces] = createSignal(false);
const [typed, setTyped] = createSignal("");
const [other, setOther] = createSignal("");
const [exactly, setExactly] = createSignal(true);
const [now, setNow] = createSignal<Finding | null>(null);
let find: Find | null = null;
/** Where the user was when it was opened. */
let from: Here | null = null;
let input: HTMLInputElement | undefined;
let timer = 0;

const seek = (): void => {
  clearTimeout(timer);
  timer = 0;
  find?.seek({ text: typed(), exactly: replaces() && exactly() });
};
/** What was typed a moment ago counts before anything is done with it. */
const settle = (): void => void (timer && seek());

/** Others are the matches when case counts, and when it no longer does. */
const replacing = (does: boolean, exact: boolean): void => {
  const before = replaces() && exactly();
  setReplaces(does);
  setExactly(exact);
  if (before !== (does && exact)) seek();
};

/** With a few words selected it starts with them. */
export function openFind(frame: Frame, at: Here, toReplace = false): void {
  from = at;
  const words = at.column.selectedWords ?? "";
  if (words && !words.includes("\n")) setTyped(words);
  if (toReplace) setReplaces(true);
  if (!find) {
    setOpen(true);
    find = frame.window.find(at.column, setNow);
  }
  seek();
  input?.focus();
  input?.select();
}

export function closeFind(): void {
  clearTimeout(timer);
  timer = 0;
  setOpen(false);
  setReplaces(false);
  setNow(null);
  const over = find;
  find = null;
  over?.end();
}

/** False: nothing is sought. */
export function stepFind(by: 1 | -1): boolean {
  if (!find) return false;
  settle();
  find.step(by);
  return true;
}

export function FindBar(props: { readonly frame: Frame; readonly do: Do }): JSX.Element {
  return (
    <Show when={isOpen()}>
      <Bar frame={props.frame} do={props.do} />
    </Show>
  );
}

function Bar(props: { readonly frame: Frame; readonly do: Do }): JSX.Element {
  let field!: HTMLInputElement;
  let bar!: HTMLDivElement;
  // in the first rows of a page a match can't be brought out from under the bar: then the bar stands at the bottom
  const [isLow, setLow] = createSignal(false);
  const makesRoom = (): void => {
    const { width, height } = bar.getBoundingClientRect();
    const { offsetLeft: left } = bar;
    const top = isLow() ? high : bar.offsetTop;
    high = top;
    const isUnder = (r: DOMRect): boolean => r.right > left && r.left < left + width && r.bottom > top && r.top < top + height;
    const places = [...document.querySelectorAll(replaces() ? ".found" : ".found.now")];
    if (places.length) setLow(places.some((e) => isUnder(e.getBoundingClientRect()))); // what was just replaced is no place any more, but he looks at it
  };
  let high = 0;
  // beside a PDF, which would have to go from under it
  createEffect(() => {
    const free = room();
    const main = bar.parentElement!.getBoundingClientRect();
    const [left, right] = [Math.max(free.left, main.left), Math.min(free.right, main.right)];
    const end = isMirrored() ? left - main.left : main.right - right;
    Object.assign(bar.style, end > EDGE ? { insetInlineEnd: `${end + EDGE}px`, maxWidth: `${right - left - 2 * EDGE}px` } : { insetInlineEnd: "", maxWidth: "" });
  });
  createEffect(() => {
    if (!now()) return;
    const later = window.setTimeout(makesRoom, BROUGHT);
    onCleanup(() => clearTimeout(later));
  });
  onMount(() => {
    input = field;
    field.focus();
    field.select();
  });
  const count = (): string => {
    const n = now();
    if (!n || !typed()) return "";
    return n.at === null ? say("find.none") : say("find.count", { at: n.at + 1, n: n.count });
  };
  const left = (): string[] => {
    const n = now();
    if (!n || !typed()) return [];
    const journal = props.frame.now.splits.some((s) => shownIn(s.tabs[s.front]!) === "Journal");
    return [
      ...(n.embeds ? [sayCount("find.left.embeds", n.embeds)] : []),
      ...(n.answers ? [sayCount("find.left.answers", n.answers)] : []),
      ...(n.lists ? [say("find.left.lists")] : []),
      ...(journal ? [say("find.left.days")] : []),
    ];
  };
  const type = (words: string): void => {
    setTyped(words);
    clearTimeout(timer);
    timer = window.setTimeout(seek, REST);
  };
  const replaceOne = (): void => {
    settle();
    const { canReplace, readOnly, isElsewhere, count } = now() ?? {};
    if (canReplace) find?.replace(other());
    else if (readOnly) props.do.tell(whyReadOnly(readOnly), "withAPress");
    else if (isElsewhere) props.do.tell(say("find.elsewhere"), "withAPress");
    else if (count) props.do.tell(say("find.cannot"), "withAPress");
  };
  const replaceAll = (): void => {
    settle();
    const left = find?.replaceAll(other()) ?? 0;
    if (left) props.do.tell(sayCount("find.leftOut", left), "withAPress");
  };
  const toAll = (): void => {
    const words = typed();
    closeFind();
    if (from) openSearch(props.do, from, "all", words);
  };
  const onKey = (e: KeyboardEvent): void => {
    const inOther = e.target !== field && e.target instanceof HTMLInputElement && e.target.type === "text";
    const does: Readonly<Record<string, () => void>> = {
      escape: closeFind,
      enter: inOther ? replaceOne : () => stepFind(1),
      "shift+enter": () => stepFind(-1),
      "go/electron-jump-to-the-next": () => stepFind(1),
      "go/electron-jump-to-the-previous": () => stepFind(-1),
      "go/electron-find-in-page": () => (field.focus(), field.select()),
      "go/replace-in-page": () => replacing(true, exactly()),
    };
    const name = nameOf(e);
    if (e.target instanceof HTMLButtonElement && name === "enter") return;
    const act = does[name] ?? does[props.do.fromField(e, name)?.name ?? ""];
    if (!act) return;
    e.preventDefault();
    e.stopPropagation();
    act();
  };
  return (
    <div ref={(element) => over("find")((bar = element))} class="find-bar" classList={{ low: isLow() }} role="search" aria-label={say("find.name")} onKeyDown={onKey}>
      <TextField ref={field} type="text" label={say("find.words")} placeholder={say("find.words")} value={typed()} spellcheck={false} onInput={(e) => type(e.currentTarget.value)} />
      <Show when={replaces()}>
        <TextField type="text" label={say("find.with")} placeholder={say("find.with")} value={other()} spellcheck={false} onInput={(e) => setOther(e.currentTarget.value)} />
      </Show>
      <div class="line">
        <output aria-live="polite">{count()}</output>
        <IconButton of="up" words={say("find.previous")} keys="Shift+Enter" not={!now()?.count} does={() => stepFind(-1)} />
        <IconButton of="down" words={say("find.next")} keys="Enter" not={!now()?.count} does={() => stepFind(1)} />
        <IconButton of="replace" words={say("find.showReplace")} pressed={replaces()} does={() => replacing(!replaces(), exactly())} />
        <IconButton of="close" words={say("find.close")} keys="Esc" does={closeFind} />
      </div>
      <Show when={replaces()}>
        <div class="line">
          <button aria-disabled={!now()?.canReplace} onClick={replaceOne}>
            {say("find.replace")}
          </button>
          <button aria-disabled={!now()?.here} onClick={replaceAll}>
            {say(other() ? "find.all" : "find.removeAll", { n: now()?.here ?? 0 })}
          </button>
        </div>
        <label>
          <input type="checkbox" checked={exactly()} onChange={(e) => replacing(true, e.currentTarget.checked)} />
          {say("find.exactly")}
        </label>
      </Show>
      <Show when={left().length}>
        <p>
          {say("find.left", { parts: sayList(left()) })}{" "}
          <Show when={(now()?.embeds ?? 0) + (now()?.answers ?? 0)}>
            <button onClick={() => find?.openAll()}>{say("find.open")}</button>{" "}
          </Show>
          <button onClick={toAll}>{say("find.everywhere")}</button>
        </p>
      </Show>
    </div>
  );
}
