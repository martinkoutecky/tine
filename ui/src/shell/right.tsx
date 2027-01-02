// The right side bar: pages kept at hand, each in a column of its own, to be read and written in.
import { For, type JSX, Show as When } from "solid-js";
import type { Parked } from "../channel";
import { say } from "../speech";
import type { Do } from "./do";
import type { Frame } from "./frame";
import { howOf } from "./how";
import { iconOfShow, nameOfBlock, nameOfShow, viewOf } from "./names";
import { boxOf, IconButton } from "./parts";
import { said } from "../surface";
import { ViewIn } from "./views/in";
import { OneStep } from "./way";
import "./side.css";
import "./way.css";
import "./right.css";

function One(props: { readonly frame: Frame; readonly do: Do; readonly parked: Parked }): JSX.Element {
  const { frame, parked } = props;
  const name = (): string => nameOfShow(parked.show);
  /** Of a block that is seen its page, as the block itself stands under it. */
  const heading = (): string => (frame.isSeen(parked) && typeof parked.show !== "string" && "Block" in parked.show ? said(parked.show.Block.page) : name());
  return (
    <section ref={(element) => frame.hears(parked, element)} class="parked" classList={{ folded: parked.folded }} aria-label={name()}>
      <header onContextMenu={(e) => frame.menuOf(parked.show, e)}>
        <button class="parked-name folds" aria-expanded={!parked.folded} title={name()} onClick={() => frame.foldParked(parked)}>
          <span data-page={iconOfShow(parked.show)}>{heading()}</span>
        </button>
        <When when={frame.wayIn(parked).length}>
          <nav class="way" aria-label={say("block.way")}>
            <For each={frame.wayIn(parked)}>{({ at, words }) => <OneStep words={nameOfBlock(words)} goes={(by) => frame.up(parked, at, howOf(by))} />}</For>
          </nav>
        </When>
        <IconButton of="more" words={say("right.menu")} does={(e) => frame.menuOf(parked.show, e)} />
        <IconButton of="close" words={say("right.close")} does={() => frame.closeParked(parked)} />
      </header>
      <When when={frame.isSeen(parked)}>{viewOf(parked.show) ? <ViewIn frame={frame} of={parked} /> : frame.element(parked)}</When>
    </section>
  );
}

export function Right(props: { readonly frame: Frame; readonly do: Do }): JSX.Element {
  const { frame } = props;
  return (
    <aside class="side right" classList={{ shut: !frame.isOpen("right") }} aria-label={say("right.name")}>
      <header>
        <strong>{say("right.title")}</strong>
        <When when={frame.now.parked.length}>
          <IconButton of="more" words={say("right.all")} does={(e) => props.do.menu("right", say("right.all"), { right: frame.now.parked }, boxOf(e.currentTarget))} />
        </When>
        <IconButton of="close" words={say("right.shut")} does={() => frame.open("right", false)} />
      </header>
      <For each={frame.now.parked} fallback={<p class="none">{say("right.none")}</p>}>
        {(parked) => <One frame={frame} do={props.do} parked={parked} />}
      </For>
    </aside>
  );
}
