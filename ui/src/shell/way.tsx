// The path above a block that is shown by itself: its page, and what it stands under there (chapter 02).
import { For, type JSX, Show as When } from "solid-js";
import type { Holding, PageName, Waypoint } from "../channel";
import { say } from "../speech";
import { type Column, type DrawBox, said } from "../surface";
import type { Do } from "./do";
import type { Frame } from "./frame";
import { howOf } from "./how";
import { nameOfBlock } from "./names";
import { boxed } from "./entries";
import { SignInPath } from "./went";
import "./way.css";

/** Every step leads there in the four ways. */
export function OneStep(props: { readonly words: string; readonly goes: (by: MouseEvent) => void; readonly menu?: (e: MouseEvent) => void }): JSX.Element {
  return (
    <button title={props.words} onClick={(e) => props.goes(e)} onAuxClick={(e) => e.button === 1 && props.goes(e)} onContextMenu={(e) => props.menu?.(e)}>
      {props.words}
    </button>
  );
}

export const wayTo = (frame: Frame, does: Do, column: Column, section: number, page: PageName, way: readonly Waypoint[] | null): DrawBox =>
  boxed(28, () => {
    const at = (step: Waypoint): Holding => ({ section, block: step.block });
    return (
      <nav class="way to-block" aria-label={say("block.way")}>
        <OneStep words={said(page)} goes={(by) => frame.outOf(column, page, howOf(by))} menu={(e) => frame.menuOf({ Page: page }, e)} />
        <For each={way}>{(step) => <OneStep words={nameOfBlock(step.words)} goes={(by) => frame.zoom(column, at(step), howOf(by))} />}</For>
        <SignInPath page={page} do={does} />
        <When when={way === null}>
          <p class="none">{say("block.gone")}</p>
        </When>
      </nav>
    );
  });
