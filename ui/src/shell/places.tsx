// From where a block is referred to (chapter 04): every place with what it stands under, in a small window beside the block. A click
// leads there, in the four ways of every name.
import { type Accessor, createEffect, createMemo, For, type JSX, Show as When } from "solid-js";
import type { GivenId, Hit, Holding, PageName as Name } from "../channel";
import type { Column } from "../surface";
import { say, sayCount } from "../speech";
import { Lacks, More, PageName, sectionsOf } from "./entries";
import type { Frame, How } from "./frame";
import { howOf } from "./how";
import { answerTo } from "./leading";
import { nameOfBlock } from "./names";
import { type Box, open } from "./parts";
import "./place.css";
import "./places.css";

/** So many are shown at first, and twice as many each time one asks for more. */
const FIRST = 50;

/** `of`: the block, where it stands. */
export function openPlaces(frame: Frame, column: Column, of: Holding, id: GivenId, at: Box | null): void {
  const close = open({
    kind: "small",
    label: say("reference.list"),
    givesWay: true,
    ...(at ? { at } : {}),
    view: () => (
      <Places
        frame={frame}
        id={id}
        opens={(how) => {
          if (how === "here" || how === "split") close();
          frame.zoom(column, of, how);
        }}
        goes={(page, hit, how) => {
          if (how === "here" || how === "split") close();
          frame.goToBlock(page, hit.block, how);
        }}
      />
    ),
  });
}

function Places(props: { readonly frame: Frame; readonly id: GivenId; readonly opens: (how: How) => void; readonly goes: (page: Name, hit: Hit, how: How) => void }): JSX.Element {
  let most = FIRST;
  let list!: HTMLDivElement;
  const answer = answerTo(props.frame.core, () => ({ asks: { RefersTo: { id: props.id } }, most }));
  createEffect(() => {
    // The keys begin at the first place unless they are somewhere in the list already.
    if (answer() && document.activeElement?.contains(list)) list.querySelector<HTMLElement>(".place")?.focus({ preventScroll: true });
  });
  const pages = createMemo(() => sectionsOf(answer()));
  const count: Accessor<number> = () => pages().reduce((n, page) => n + page.blocks.length, answer()?.more ?? 0);
  const walk = (e: KeyboardEvent & { readonly currentTarget: HTMLElement }): void => {
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>(".place")];
    const at = all.indexOf(document.activeElement as HTMLElement);
    const to = { ArrowDown: all[at + 1], ArrowUp: all[at - 1], Home: all[0], End: all.at(-1) }[e.key];
    if (!to) return;
    e.preventDefault();
    to.focus();
  };
  return (
    <div class="places" ref={list} onKeyDown={walk}>
      <h2>
        {answer() && sayCount("reference.places", count())}
        <button class="quiet" title={say("reference.write.how")} onClick={(e) => props.opens(howOf(e))} onAuxClick={(e) => e.button === 1 && props.opens("tab")}>
          {say("reference.write")}
        </button>
      </h2>
      <For each={pages()}>
        {(page) => (
          <section>
            <PageName frame={props.frame} name={page.name} />
            <For each={page.blocks}>
              {(hit) => (
                <button class="place" onClick={(e) => props.goes(page.name, hit, howOf(e))} onAuxClick={(e) => e.button === 1 && props.goes(page.name, hit, "tab")}>
                  <When when={hit.above.length}>
                    <span class="above-it">{hit.above.map((a) => nameOfBlock(a.words)).join(" › ")}</span>
                  </When>
                  <span>{nameOfBlock(hit.words)}</span>
                </button>
              )}
            </For>
          </section>
        )}
      </For>
      <When when={answer()?.more}>{(left) => <More left={left()} show={() => answer.most((most *= 2))} />}</When>
      <Lacks answer={answer()} failed={answer.failed()} again={answer.retry} />
    </div>
  );
}
