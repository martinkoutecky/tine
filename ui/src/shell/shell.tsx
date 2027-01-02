// What stands where in the window.
import { createEffect, createMemo, For, Index, type JSX, Show as When } from "solid-js";
import { isMirrored, say } from "../speech";
import { type Box, drawn, WHOLE } from "./areas";
import { Bar, type Selection } from "./bar";
import { Border } from "./border";
import { chosenLine, lineStyle, Shade, styleOf } from "./choose-split";
import { type Completing, CompletingMenu } from "./completing";
import type { CommandName } from "./commands";
import type { Do } from "./do";
import { FindBar } from "./finding";
import type { Frame } from "./frame";
import { type KeptActs, KeptList, type KeptTexts } from "./kept";
import { Left } from "./left";
import { nameOfShow } from "./names";
import { NoticeList, type Notices } from "./notices";
import { Above, over, Room } from "./parts";
import { Retry } from "./parts/retry";
import { Right } from "./right";
import { SplitView } from "./split";
import "./shell.css";

export function Shell(props: { readonly frame: Frame; readonly do: Do; readonly kept: KeptTexts; readonly keptActs: KeptActs; readonly notices: Notices; readonly selection: Selection; readonly completing: Completing; readonly graph: string }): JSX.Element {
  const { frame } = props;
  let main!: HTMLElement;
  createEffect(() => void (document.title = `${nameOfShow(frame.main)} – Tine Next`));
  /** A press on the frame does not take the cursor out of the text. */
  const keepFocus = (e: MouseEvent): void => {
    if (e.target instanceof Element && e.target.closest("button, .tab") && !e.target.closest(".column, .box")) e.preventDefault();
  };
  const sideButtons = (e: MouseEvent): void => {
    if (e.button === 3 || e.button === 4) props.do.choose(e.button === 3 ? "go/backward" : "go/forward");
  };
  const splits = createMemo(() => drawn(frame.now.areas));
  const named = (name: CommandName): { readonly "aria-label": string; readonly title: string } => {
    const { words, keys } = props.do.button(name);
    return { "aria-label": words, title: keys ? `${words} (${keys})` : words };
  };
  const width = (side: "left" | "right"): string => `${frame.now[side].width}px`;
  return (
    <div class="shell" classList={{ narrow: frame.narrow(), helped: frame.device.help_button }} style={{ "--left": width("left"), "--right": width("right") }} onMouseDown={keepFocus} onMouseUp={sideButtons}>
      <When when={frame.isOpen("left")}>
        <Retry><Left frame={frame} do={props.do} graph={props.graph} /></Retry>
        <Border words={say("left.width")} at={frame.now.left.width} move={(to) => frame.width("left", to)} back={isMirrored()} />
      </When>
      <When when={frame.over()}>
        {(side) => {
          const closes = (): void => frame.open(side(), false);
          return <div ref={over("beside", closes, (column) => column !== undefined && frame.isParked(column))} class="beside" onMouseDown={closes} />;
        }}
      </When>
      <main ref={main}>
        <For each={frame.now.splits}>
          {(split, at) => {
            const box = (): Box => splits().splits[at()] ?? WHOLE;
            const seen = (): Box | null => (!frame.isAlone ? box() : frame.opensIn(split) ? WHOLE : null);
            return (
              <Retry style={styleOf(seen())}>
                <SplitView frame={frame} do={props.do} split={split} box={box()} />
              </Retry>
            );
          }}
        </For>
        <When when={!frame.isAlone}>
          <Index each={splits().lines}>
            {(line, at) => {
              const all = (): number => (line().flat ? main.clientHeight : main.clientWidth);
              return <Border words={say("split.width")} flat={line().flat} isChosen={chosenLine() === at} style={lineStyle(line())} at={(line().flat ? line().box.top : line().box.left) * all()} share={line().share} move={(to) => frame.moveLine(line(), to / all())} />;
            }}
          </Index>
        </When>
        <Shade frame={frame} />
        <FindBar frame={frame} do={props.do} />
        <When when={frame.device.help_button}>
          <button class="help-button" {...named("help/open")} onClick={() => props.do.choose("help/open")}>
            ?
          </button>
        </When>
      </main>
      <When when={frame.isOpen("right")}>
        <Border words={say("right.width")} at={frame.now.right.width} move={(to) => frame.width("right", to)} back={!isMirrored()} />
      </When>
      <Retry><Right frame={frame} do={props.do} /></Retry>
      <Room>
        <KeptList of={props.kept} acts={props.keptActs} do={props.do} />
        <NoticeList of={props.notices} kept={props.kept} acts={props.keptActs} />
      </Room>
      <Bar of={props.selection} do={props.do} />
      <CompletingMenu of={props.completing} />
      <Above {...props.do.behind} />
    </div>
  );
}
