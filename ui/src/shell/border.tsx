// The line between two parts of the window, to be dragged, or moved with the arrows.
import type { JSX } from "solid-js";
import "./border.css";

/** `flat`: it lies between an upper and a lower part. `share`: of a line between two that share the room, how much the first has, for who hears it and doesn't see it. */
export function Border(props: { readonly words: string; readonly at: number; readonly share?: number; readonly move: (to: number) => void; readonly back?: boolean; readonly flat?: boolean; readonly isChosen?: boolean; readonly style?: JSX.CSSProperties }): JSX.Element {
  const sign = (): number => (props.back ? -1 : 1);
  const drag = (e: PointerEvent & { currentTarget: HTMLElement }): void => {
    if (e.button !== 0) return;
    e.preventDefault();
    const place = (m: PointerEvent): number => (props.flat ? m.clientY : m.clientX);
    const [from, at, line] = [place(e), props.at, e.currentTarget];
    line.setPointerCapture(e.pointerId);
    // a release that something else has taken: the line must not go on following the mouse
    const move = (m: PointerEvent): void => (m.buttons & 1 ? props.move(at + sign() * (place(m) - from)) : line.releasePointerCapture(m.pointerId));
    line.addEventListener("pointermove", move);
    line.addEventListener("lostpointercapture", () => line.removeEventListener("pointermove", move), { once: true });
  };
  const key = (e: KeyboardEvent): void => {
    const [less, more] = props.flat ? ["ArrowUp", "ArrowDown"] : ["ArrowLeft", "ArrowRight"];
    const by = e.key === less ? -20 : e.key === more ? 20 : 0;
    if (!by) return;
    e.preventDefault();
    props.move(props.at + sign() * by);
  };
  return <div class="border" classList={{ flat: props.flat ?? false, chosen: props.isChosen ?? false }} style={props.style ?? {}} role="separator" aria-orientation={props.flat ? "horizontal" : "vertical"} aria-label={props.words} aria-valuenow={Math.round(props.share === undefined ? props.at : props.share * 100)} tabindex={0} onPointerDown={drag} onKeyDown={key} onContextMenu={(e) => e.preventDefault()} />;
}
