// What plays goes on when its row is out of sight: one scrolls on, writes in its text, folds it away, opens another page. It stands
// meanwhile at the foot of the window, where it can be stopped, and goes back as soon as a box that shows the same is in sight (03).
// The element itself moves: a web view goes on playing one that is put in elsewhere in the same task.
import { createEffect, createRoot } from "solid-js";
import { say } from "../speech";
import "./media.css";

export interface Player {
  readonly panel: HTMLElement;
  /** What it is called at the foot of the window. */
  readonly name: string;
  plays(): boolean;
  /** It plays no more, and stands as it did before. */
  stop(): void;
  /** It is thrown away. */
  end(): void;
}

interface Place {
  readonly what: string;
  readonly player: Player;
  box: HTMLElement;
  /** The box is in a page, in sight or not. */
  stands: boolean;
  /** At the foot of the window. */
  line?: { readonly element: HTMLElement; readonly end: () => void } | undefined;
}
const places: Place[] = [];

/** Says how high it is, now and whenever that changes. */
export function follow(panel: HTMLElement, isHigh: (pixels: number) => void): () => void {
  const watch = new ResizeObserver(() => {
    if (panel.offsetHeight) isHigh(panel.offsetHeight);
  });
  watch.observe(panel);
  return () => watch.disconnect();
}

/** Beside the text: a press on it takes no cursor out of the note and puts none in, and what one types next goes into the note: a
 *  recording that had the keyboard would stop at the first blank. Prevented, the press would not move its slider either. */
export function panel(): HTMLElement {
  const panel = document.createElement("span");
  panel.className = "player";
  for (const type of ["mousedown", "click", "dblclick"]) panel.addEventListener(type, (e) => e.stopPropagation());
  panel.addEventListener("focusin", (e) => {
    const [before, now] = [e.relatedTarget, e.target as HTMLElement];
    if (!(before instanceof HTMLElement) || panel.contains(before)) return;
    // when the press is over: within it WebKit would bring the cursor into sight, away from the player
    const back = (): void => {
      if (panel.contains(document.activeElement)) before.focus({ preventScroll: true });
    };
    if (now instanceof HTMLSelectElement) now.addEventListener("change", back, { once: true });
    else window.addEventListener("pointerup", back, { once: true });
  });
  return panel;
}

/** The player for this box: the one that stood there, or else one of the same that plays on, or else a new one. `what`: two of one name
 *  show the same. */
export function stands<P extends Player>(what: string, box: HTMLElement, isHigh: (pixels: number) => void, makes: () => P): readonly [P, () => void] {
  const same = places.filter((p) => !p.stands && p.what === what);
  let place = same.find((p) => p.box === box) ?? same[0];
  if (!place) places.push((place = { what, player: makes(), box, stands: true }));
  const here = place;
  const { player } = here;
  for (const other of [...box.childNodes]) if (other !== player.panel) other.remove();
  [here.box, here.stands] = [box, true];
  if (!here.line) goesHome(here);
  const unfollow = follow(player.panel, (pixels) => player.panel.parentElement === box && isHigh(pixels));
  const sight = new IntersectionObserver((seen) => {
    if (seen.at(-1)!.isIntersecting) goesHome(here);
    else if (player.plays()) goesToTheFoot(here);
  });
  sight.observe(box);
  return [player as P, () => {
    unfollow();
    sight.disconnect();
    here.stands = false;
    // the same box may be drawn anew at once
    queueMicrotask(() => {
      if (here.stands || here.line) return;
      if (player.plays()) goesToTheFoot(here);
      else ends(here);
    });
  }];
}

function goesHome(place: Place): void {
  const { box, player, line } = place;
  if (player.panel.parentElement !== box) box.prepend(player.panel);
  box.style.minWidth = "";
  line?.end();
  line?.element.remove();
  place.line = undefined;
  if (foot && !foot.childElementCount) foot.remove();
}

function ends(place: Place): void {
  goesHome(place);
  places.splice(places.indexOf(place), 1);
  place.player.end();
}

/** By the user, or it is over. */
function stops(place: Place): void {
  place.player.stop();
  if (place.stands) goesHome(place);
  else ends(place);
}

let foot: HTMLElement | undefined;
function goesToTheFoot(place: Place): void {
  if (place.line) return;
  if (!foot) {
    foot = document.createElement("aside");
    foot.className = "playing";
    // `ended` doesn't rise; one that is over has nothing left to be stopped
    foot.addEventListener("ended", (e) => {
      const over = places.find((p) => p.line?.element.contains(e.target as Node));
      if (over) stops(over);
    }, true);
  }
  const { box, player } = place;
  if (place.stands) box.style.minWidth = `${box.offsetWidth}px`; // the words beside it stay where they are
  const element = document.createElement("div");
  const name = document.createElement("span");
  name.className = "name";
  name.textContent = name.title = player.name;
  const stop = document.createElement("button");
  stop.textContent = "✕";
  stop.tabIndex = -1;
  stop.onmousedown = (e) => e.preventDefault();
  stop.onclick = () => stops(place);
  const end = createRoot((end) => {
    createEffect(() => void (stop.title = stop.ariaLabel = say("media.stop")));
    return end;
  });
  element.append(name, player.panel, stop);
  place.line = { element, end };
  foot.append(element);
  if (!foot.isConnected) document.body.append(foot);
}
