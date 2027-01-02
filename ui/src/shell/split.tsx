// One split: its row of tabs with back and forward, and the column under it.
import { type JSX, Show as When } from "solid-js";
import { isPublished, type Split } from "../channel";
import { isMirrored, say } from "../speech";
import type { Do, Target } from "./do";
import { type Box, WHOLE } from "./areas";
import { isDark } from "./dark";
import { styleOf } from "./choose-split";
import { takesAtEdges, takesTabs } from "./drag";
import { type Frame, placeIn } from "./frame";
import { nameOfShow, viewOf } from "./names";
import { boxOf, IconButton } from "./parts";
import { TabRow } from "./tabs";
import { ViewIn } from "./views/in";
import "./split.css";

/** Shares are added up: so little is nothing. */
const NONE = 1e-6;

export function SplitView(props: { readonly frame: Frame; readonly do: Do; readonly split: Split; readonly box: Box }): JSX.Element {
  const { frame, split } = props;
  const isHere = (): boolean => frame.opensIn(split);
  const front = (): Target => ({ tab: { split, tab: split.tabs[split.front]! } });
  const both = (): boolean => frame.now.splits.length > 1;
  /** Another has the window for itself: this one keeps its size and its place in the text, and isn't seen. */
  const isAway = (): boolean => frame.isAlone && !isHere();
  const box = (): Box => (frame.isAlone ? WHOLE : props.box);
  const isLeft = (): boolean => !isAway() && box().left < NONE && box().top < NONE;
  const isRight = (): boolean => !isAway() && box().left + box().width > 1 - NONE && box().top < NONE;
  const More = (): JSX.Element => <IconButton of="more" words={say("bar.more")} does={(e) => props.do.menu("bar", say("bar.more"), front(), boxOf(e.currentTarget))} />;
  return (
    <section
      class="split"
      classList={{ here: isHere() && both(), away: isAway() }}
      style={styleOf(box())}
      aria-label={say("split.name", { page: nameOfShow(placeIn(split).show) })}
      ref={(element) => {
        frame.hears(split, element);
        takesAtEdges(element, split);
      }}
    >
      <header class="head" ref={(element) => takesTabs(element, split, () => split.tabs.length)}>
        <When when={isMirrored() ? isRight() : isLeft()}>
          <IconButton of="left" {...props.do.button("ui/toggle-left-sidebar")} />
          <div class="if-long">
            <IconButton of="search" {...props.do.button("go/search")} />
          </div>
        </When>
        <div class="if-long">
          <IconButton of="back" {...props.do.button("go/backward", front())} not={!frame.canStep(split, -1)} />
          <IconButton of="forward" {...props.do.button("go/forward", front())} not={!frame.canStep(split, 1)} />
        </div>
        <TabRow frame={frame} do={props.do} split={split} />
        <IconButton of="plus" {...props.do.button("tab/new", front())} />
        <span class="room" />
        <When when={frame.now.filled && !frame.narrow()}>
          <IconButton of="fill" {...props.do.button("split/fill", front())} pressed={true} />
        </When>
        <When when={isMirrored() ? isLeft() : isRight()}>
          <div class="ends">
            <When when={frame.narrow() && both()}>
              <IconButton of="split" {...props.do.button("split/other")} />
            </When>
            <div class="spare">
              <IconButton of="day" {...props.do.button("go/day")} />
              <IconButton of="journal" {...props.do.button("go/journals")} />
              <IconButton of={isDark(frame.device.dress.look) ? "moon" : "sun"} {...props.do.button("ui/toggle-theme")} />
            </div>
            <IconButton of="right" {...props.do.button("ui/toggle-right-sidebar")} pressed={frame.isOpen("right")} />
            <span class="divides" />
            <More />
            <When when={!isPublished}>
              <div class="spare">
                <IconButton of="cog" {...props.do.button("ui/toggle-settings")} />
              </div>
            </When>
          </div>
        </When>
        <When when={!(isMirrored() ? isLeft() : isRight())}>
          <div class="if-short">
            <More />
          </div>
        </When>
      </header>
      <ViewIn frame={frame} of={split} />
      <div class="held" classList={{ away: viewOf(placeIn(split).show) !== null }}>
        {frame.element(split)}
      </div>
    </section>
  );
}
