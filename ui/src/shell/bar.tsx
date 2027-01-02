// The small bar at a selection (chapter 02, Typing): the commands of commands/format.ts, where the hand is.
import { type Accessor, createEffect, createSignal, For, type JSX, onCleanup, onMount, Show } from "solid-js";
import type { Caret } from "../channel";
import { say } from "../speech";
import type { Column } from "../surface";
import type { CommandName } from "./commands";
import type { Do } from "./do";
import { boxOf, IconButton, layers, over, type Picture, placeAt, type Spot } from "./parts";
import "./bar.css";

const buttons: readonly (readonly [Picture, CommandName])[] = [
  ["bold", "editor/bold"],
  ["italic", "editor/italics"],
  ["strike", "editor/strike-through"],
  ["highlight", "editor/highlight"],
  ["code", "editor/code"],
  ["link", "editor/insert-link"],
];

/** So long, in ms, a selection rests until the bar comes: it is not to flicker along with the hand. */
const REST = 250;

interface Selected {
  readonly column: Column;
  readonly from: Caret;
  readonly to: number;
}

export class Selection {
  readonly now: Accessor<Selected | null>;
  private readonly set: (now: Selected | null) => void;
  private rests = 0;
  private pressed = false;

  constructor() {
    [this.now, this.set] = createSignal<Selected | null>(null);
    document.addEventListener("mousedown", (e) => void (this.pressed = e.button === 0 && !(e.target instanceof Element && e.target.closest(".bar"))), true);
    document.addEventListener("mouseup", () => void (this.pressed = false), true);
  }

  selected(column: Column, part: { readonly from: Caret; readonly to: number } | null): void {
    clearTimeout(this.rests);
    if (!part) return void this.set(null);
    const next = { column, ...part };
    if (this.now()) this.set(next);
    else this.rests = window.setTimeout(() => this.comes(next), REST);
  }

  private comes(next: Selected): void {
    if (this.pressed) this.rests = window.setTimeout(() => this.comes(next), REST);
    else this.set(next);
  }
}

export function Bar(props: { readonly of: Selection; readonly do: Do }): JSX.Element {
  return (
    <Show when={layers().length ? null : props.of.now()}>{(now) => <Buttons now={now()} do={props.do} />}</Show>
  );
}

function Buttons(props: { readonly now: Selected; readonly do: Do }): JSX.Element {
  let box!: HTMLDivElement;
  const [spot, setSpot] = createSignal<Spot | null>(null);
  const place = (): void => {
    const at = props.now.column.boxOf(props.now.from, props.now.to);
    const size = { width: box.offsetWidth, height: box.offsetHeight + 6 };
    setSpot(at && placeAt(at, size, at.top > size.height + 8));
  };
  createEffect(() => {
    void props.now;
    place();
  });
  onMount(() => {
    window.addEventListener("resize", place);
    document.addEventListener("scroll", place, true);
  });
  onCleanup(() => {
    window.removeEventListener("resize", place);
    document.removeEventListener("scroll", place, true);
  });
  const colours = (button: HTMLElement): void => {
    const { column } = props.now;
    const on = { column, aim: column.aims.now() };
    props.do.menu("textColour", say("bar.colour"), on, boxOf(button));
  };
  const style = (): JSX.CSSProperties => {
    const s = spot();
    return s ? { left: `${s.left}px`, top: `${s.top + (s.up ? 0 : 6)}px` } : { visibility: "hidden" };
  };
  return (
    <div ref={(element) => over("bar", null)((box = element))} class="bar" role="toolbar" aria-label={say("bar.name")} style={style()} onMouseDown={(e) => e.preventDefault()}>
      <For each={buttons}>{([picture, name]) => <IconButton of={picture} {...props.do.button(name, { column: props.now.column })} />}</For>
      <IconButton of="colour" words={say("bar.colour")} does={(e) => colours(e.currentTarget)} />
    </div>
  );
}
