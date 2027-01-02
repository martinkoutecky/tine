// What stands between the blocks of a list that the core has found: references under a page, results of a query.
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import type { Answer, BlockId, Hit, PageName as Name, Section } from "../channel";
import { say, sayCount } from "../speech";
import { type DrawBox, said } from "../surface";
import type { Frame, How } from "./frame";
import { howOf } from "./how";
import { nameOfBlock } from "./names";
import { Retry } from "./parts/retry";
import "./entries.css";
import "./way.css";

/** For a box among the rows of a column. `high`: so many pixels at first, until it is drawn and measured, so that nothing leaps. */
export const boxed =
  (high: number, view: () => JSX.Element): DrawBox =>
  (box, isHigh) => {
    const element = document.createElement("div");
    element.style.display = "flow-root"; // its height with the margins of what is in it
    element.style.contain = "inline-size"; // it takes the width the page has, and never widens it
    const undo = render(() => <Retry>{view()}</Retry>, element);
    const watch = new ResizeObserver(() => element.offsetHeight && isHigh(element.offsetHeight));
    box.append(element);
    isHigh(element.offsetHeight || high);
    watch.observe(element);
    return () => (watch.disconnect(), undo());
  };

/** In the place of a sign in a text, in all its width. A press on a button goes there; one beside them puts the cursor into the text. */
export function inText(box: HTMLElement, isHigh: (pixels: number) => void, element: HTMLElement, view: () => JSX.Element): () => void {
  element.addEventListener("mousedown", (e) => {
    if (!(e.target instanceof Element && e.target.closest("button"))) return;
    e.preventDefault();
    e.stopPropagation();
  });
  const undo = render(view, element);
  const watch = new ResizeObserver(() => element.offsetHeight && isHigh(element.offsetHeight));
  box.classList.add("whole");
  box.append(element);
  watch.observe(element);
  return () => (watch.disconnect(), undo());
}

export const sectionsOf = (answer: Answer | null): readonly Section[] => (answer && "Blocks" in answer.rows ? answer.rows.Blocks : []);

/** A name that leads to its page. */
export function PageName(props: { readonly frame: Frame; readonly name: Name; readonly words?: string; readonly missing?: boolean; readonly how?: ((e: MouseEvent) => How) | undefined }): JSX.Element {
  return (
    <button
      class="page"
      classList={{ missing: props.missing ?? false }}
      data-page={said(props.name)}
      onClick={(e) => props.frame.go({ Page: props.name }, (props.how ?? howOf)(e))}
      onAuxClick={(e) => e.button === 1 && props.frame.go({ Page: props.name }, "tab")}
      onContextMenu={(e) => props.frame.menuOf({ Page: props.name }, e)}
    >
      {props.words ?? said(props.name)}
    </button>
  );
}

/** The words of a hit, those that were sought marked. */
export function Marked(props: { readonly hit: Hit }): JSX.Element {
  return <For each={parts(props.hit)}>{(part) => (part.sought ? <mark>{part.words}</mark> : part.words)}</For>;
}
function parts({ words, marks }: Hit): readonly { readonly words: string; readonly sought: boolean }[] {
  const cuts = marks.flatMap(([from, to], i) => [
    { words: words.slice(marks[i - 1]?.[1] ?? 0, from), sought: false },
    { words: words.slice(from, to), sought: true },
  ]);
  return [...cuts, { words: words.slice(marks.at(-1)?.[1] ?? 0), sought: false }].filter((part) => part.words);
}

/** The page of the entries under it. */
/** `isFirst`: right under the head of its box, which keeps room enough. */
export function GroupHead(props: { readonly isFirst?: boolean; readonly frame: Frame; readonly name: Name; readonly folded: boolean; readonly fold: () => void }): JSX.Element {
  return (
    <div class="group" classList={{ first: props.isFirst === true }}>
      <button class="fold" aria-label={say("references.fold", { page: said(props.name) })} aria-expanded={!props.folded} onClick={() => props.fold()} />
      <PageName frame={props.frame} name={props.name} />
    </div>
  );
}

/** In a box under a page. */
export const underPage =
  (draw: DrawBox, isPlain = false): DrawBox =>
  (box, isHigh) => {
    box.classList.add("under-page", ...(isPlain ? ["lineless"] : []));
    return draw(box, isHigh);
  };

/** What an entry stands under; a click opens that in its place, to see more of what is round it. */
export function Way(props: { readonly hit: Hit | undefined; readonly open: (above: BlockId) => void }): JSX.Element {
  return (
    <div class="way">
      <For each={props.hit?.above}>
        {(above) => (
          <button title={say("references.open")} onClick={() => props.open(above.block)}>
            {nameOfBlock(above.words)}
          </button>
        )}
      </For>
    </div>
  );
}

export function More(props: { readonly left: number; readonly show: () => void }): JSX.Element {
  return (
    <button class="quiet more" onClick={() => props.show()}>
      {sayCount("references.more", props.left)}
    </button>
  );
}

/** What of the pages is missing in an answer, and that it could not be made at all. */
export function Lacks(props: { readonly answer: Answer | null; readonly failed: boolean; readonly again: () => void }): JSX.Element {
  const notRead = (): readonly string[] => props.answer?.not_read.map((n) => said(n.name)) ?? [];
  return (
    <>
      {props.answer?.whole === "StillReading" && <span class="none">{say("references.reading")}</span>}
      {notRead().length > 0 && (
        <span class="none" title={notRead().join("\n")}>
          {sayCount("references.notRead", notRead().length)}
        </span>
      )}
      {props.failed && (
        <>
          <span class="none">{say("references.failed")}</span>
          <button class="quiet" onClick={() => props.again()}>
            {say("references.again")}
          </button>
        </>
      )}
    </>
  );
}
