// A picture seen large, the others of its page beside it; copying one; and removing one with its file (chapter 03).
import { createEffect, createSignal, type JSX, onCleanup, onMount, Show } from "solid-js";
import type { DrawingKind } from "../channel";
import { isMirrored, say } from "../speech";
import { type Aim, type Column, nameOf } from "../surface";
import type { Do } from "./do";
import type { Frame } from "./frame";
import { ask, open, submission } from "./parts";
import { nameOfFile } from "./asset";
import "./pictures.css";


export function copyPicture(_: Column, { on }: Aim, frame: Frame): false | Promise<boolean> {
  return on?.picture ? copies(on.picture.file, frame) : false;
}
async function copies(file: string, frame: Frame): Promise<boolean> {
  const ok = await frame.core.copyPicture(file);
  if (ok) frame.core.tell("Copied");
  else frame.window.around.notCopied();
  return ok;
}

export async function removePicture(column: Column, aim: Aim): Promise<boolean> {
  const picture = aim.on?.picture;
  if (!picture) return false;
  const { part, file } = picture;
  const text = say("picture.removeText");
  const yes = await ask({ title: say("picture.removeAsk", { name: nameOfFile(file) }), text, yes: say("picture.removeYes"), harms: true });
  return yes && column.act({ what: () => ({ RemovePicture: { letters: part.letters, file } }) }, aim);
}

export function openLarge(column: Column, { on }: Aim, frame: Frame, commands: Do): boolean {
  if (!on?.picture) return false;
  const { all, at } = column.inRow.picturesAround(on);
  const items = all.map(({ file, drawing }) => ({ file, drawing }));
  const close = open({ kind: "small", label: say("picture.large"), givesWay: true, view: () => <Large commands={commands} items={items} at={at} frame={frame} close={() => close()} /> });
  return true;
}

const [LARGEST, STEP] = [32, 1.25];

/** How it lies there: so many times as large as it fits in, and moved from the middle. */
interface Lies {
  readonly times: number;
  readonly x: number;
  readonly y: number;
}
const FITS: Lies = { times: 1, x: 0, y: 0 };

function Large(props: { readonly commands: Do; readonly items: readonly { readonly file: string; readonly drawing: DrawingKind | null }[]; readonly at: number; readonly frame: Frame; readonly close: () => void }): JSX.Element {
  let stage!: HTMLDivElement;
  let picture: HTMLImageElement | undefined;
  const [at, setAt] = createSignal(props.at);
  const [lies, setLies] = createSignal(FITS);
  const [address, setAddress] = createSignal<string | null>();
  const item = () => props.items[at()]!;
  const file = (): string => item().file;
  createEffect(() => onCleanup(props.frame.core.file(file(), setAddress)));

  const goes = (by: number): void => {
    const next = at() + by;
    if (next < 0 || next >= props.items.length) return;
    setLies(FITS);
    setAddress(undefined);
    setAt(next);
  };
  /** What is at this point, from the middle, stays there. */
  const zooms = (by: number, x = 0, y = 0): void =>
    void setLies((l) => {
      const times = Math.min(LARGEST, Math.max(1, l.times * by));
      const more = times / l.times;
      return times === 1 ? FITS : { times, x: x - (x - l.x) * more, y: y - (y - l.y) * more };
    });
  const fromTheMiddle = (e: MouseEvent): [number, number] => {
    const { left, top, width, height } = stage.getBoundingClientRect();
    return [e.clientX - left - width / 2, e.clientY - top - height / 2];
  };

  const submit = submission();
  const copy = (): void => submit(() => copies(file(), props.frame));
  const edit = (): void => {
    if (item().drawing) props.frame.core.tell({ EditDrawing: file() });
  };
  const keys: Readonly<Record<string, () => void>> = {
    left: () => goes(isMirrored() ? 1 : -1),
    right: () => goes(isMirrored() ? -1 : 1),
    pageup: () => goes(-1),
    pagedown: () => goes(1),
    home: () => goes(-at()),
    end: () => goes(props.items.length - 1 - at()),
    "+": () => zooms(STEP),
    "=": () => zooms(STEP),
    "shift++": () => zooms(STEP),
    "-": () => zooms(1 / STEP),
    "0": () => void setLies(FITS),
    "editor/copy": copy,
    "picture/copy": copy,
    "picture/edit": edit,
  };
  const onKey = (e: KeyboardEvent): void => {
    const key = nameOf(e);
    const does = keys[key] ?? keys[e.key] ?? keys[props.commands.keys().single(key)?.name ?? ""];
    if (!does) return;
    e.preventDefault();
    e.stopPropagation();
    does();
  };

  let moved = false;
  /** Dragged it moves. */
  const press = (e: PointerEvent): void => {
    if (e.button !== 0) return;
    const from = lies();
    moved = false;
    const over = new AbortController();
    const { signal } = over;
    const move = (now: PointerEvent): void => {
      const [x, y] = [now.clientX - e.clientX, now.clientY - e.clientY];
      moved ||= Math.hypot(x, y) > 5;
      if (moved && from.times > 1) setLies({ ...from, x: from.x + x, y: from.y + y });
    };
    window.addEventListener("pointermove", move, { signal });
    window.addEventListener("pointercancel", () => over.abort(), { signal });
    window.addEventListener("pointerup", () => over.abort(), { signal });
  };
  /** Pressed beside the picture and let go there, it closes. */
  const clicked = (e: MouseEvent): void => {
    if (!moved && e.target !== picture) props.close();
  };
  const doubled = (e: MouseEvent): void => {
    if (!picture || e.target !== picture) return;
    const natural = picture.naturalWidth / picture.offsetWidth;
    if (lies().times > 1) setLies(FITS);
    else zooms(natural > 1.05 ? natural : 2, ...fromTheMiddle(e));
  };
  // Solid would add it so that it can't keep the page from scrolling
  onMount(() => stage.addEventListener("wheel", (e) => (e.preventDefault(), zooms(Math.exp(-Math.sign(e.deltaY) * 0.2), ...fromTheMiddle(e))), { passive: false }));

  const button = (words: string, sign: string, does: () => void, not = false): JSX.Element => (
    <button type="button" title={words} aria-label={words} disabled={not} onClick={() => (does(), stage.focus())}>
      {sign}
    </button>
  );
  return (
    <div class="large" onKeyDown={onKey}>
      <div ref={stage} class="stage" tabindex={0} autofocus aria-label={nameOfFile(file())} onPointerDown={press} onClick={clicked} onDblClick={doubled}>
        <Show when={address()} fallback={<Show when={address() === null}><span class="missing">{say("slot.missing", { file: file() })}</span></Show>}>
          {(address) => <img ref={(img) => (picture = img)} src={address()} alt={nameOfFile(file())} draggable={false} style={{ transform: `translate(${lies().x}px, ${lies().y}px) scale(${lies().times})` }} />}
        </Show>
      </div>
      {/* what is no button here takes no key away from the picture */}
      <div class="about" onMouseDown={(e) => e.preventDefault()}>
        <Show when={props.items.length > 1}>
          {button(say("picture.before"), "‹", () => goes(-1), at() === 0)}
          <span class="nth">{say("picture.nth", { n: at() + 1, of: props.items.length })}</span>
          {button(say("picture.next"), "›", () => goes(1), at() === props.items.length - 1)}
        </Show>
        <span class="name">{nameOfFile(file())}</span>
        {button(say("picture.smaller"), "−", () => zooms(1 / STEP), lies().times === 1)}
        {button(say("picture.larger"), "+", () => zooms(STEP))}
        <Show when={item().drawing}>
          <button type="button" onClick={() => (edit(), stage.focus())}>
            {say("picture.edit")}
          </button>
        </Show>
        <button type="button" onClick={() => (copy(), stage.focus())}>
          {say("picture.copy")}
        </button>
        <button type="button" onClick={() => props.close()}>
          {say("picture.close")}
        </button>
      </div>
    </div>
  );
}
