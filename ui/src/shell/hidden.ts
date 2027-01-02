// How many blocks are under a folded one (chapter 02): behind its first line.
import { createEffect, createRoot } from "solid-js";
import { sayCount, sayNumber } from "../speech";
import "./hidden.css";

/** The number is drawn by the style sheet, as it is none of the row's words. */
export function drawHidden(n: number, box: HTMLElement): () => void {
  const count = box.appendChild(document.createElement("span"));
  count.className = "hidden-count";
  return createRoot((stop) => {
    createEffect(() => {
      count.dataset["number"] = sayNumber(n);
      count.title = sayCount("fold.hidden", n);
    });
    return stop;
  });
}
