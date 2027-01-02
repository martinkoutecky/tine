// A formula in its box (16, W9). A note may come from anybody, so KaTeX is not trusted with links, pictures or HTML that a
// formula asks for, and nothing in one grows without bound: nothing runs and nothing is fetched.
import { createEffect, createRoot } from "solid-js";
import { say } from "../speech";
import "./formula.css";

type Katex = (typeof import("./katex"))["default"];
/** `tex`: without its signs; `display`: in the large form. */
interface Formula {
  readonly tex: string;
  readonly display: boolean;
}
let katex: Katex | null = null;
let loading: Promise<Katex> | null = null;

function library(): Promise<Katex> {
  loading ??= import("./katex").then(
    (m) => (katex = m.default),
    (e: Error) => {
      loading = null; // the next formula tries again
      throw e;
    },
  );
  return loading;
}

/** `box.dataset.source`: the formula as it is written, with its signs; shown until the library is there, and if it can't be typeset. */
export function formula({ tex, display }: Formula, box: HTMLElement, isHigh: (pixels: number) => void): () => void {
  const written = box.dataset["source"] ?? tex;
  const frame = document.createElement("span");
  const body = document.createElement("span");
  frame.className = "frame";
  body.className = "formula waiting";
  body.textContent = written;
  box.classList.add("math");
  if (display) box.classList.add("display");
  frame.append(body);
  box.append(frame);
  // a part that mathematics can't break, wider than the column, scrolls in its place
  const watch = new ResizeObserver(() => {
    // KaTeX's own struts stick out by a pixel or two
    const isWide = body.scrollWidth > body.clientWidth + 3;
    body.classList.toggle("wide", isWide);
    body.classList.toggle("sideways", isWide);
    if (frame.offsetHeight) isHigh(frame.offsetHeight);
  });
  let isGone = false;
  let stopTitle = (): void => {};
  const asWritten = ({ message }: Error): void => {
    stopTitle();
    body.textContent = written;
    body.classList.add("bad");
    stopTitle = createRoot((end) => {
      createEffect(() => void (body.title = say("slot.formula", { why: message })));
      return end;
    });
  };
  const typeset = (library: Katex): void => {
    if (isGone) return;
    body.classList.remove("waiting");
    try {
      body.textContent = "";
      library.render(tex, body, { displayMode: display, throwOnError: true, strict: false, trust: false, maxSize: 100, maxExpand: 1000 });
    } catch (e) {
      asWritten(e as Error);
    }
  };
  // once the library is there a formula is typeset at once, so that a row that comes back to the screen has it at once
  if (katex) typeset(katex);
  else
    library().then(typeset, (e: Error) => {
      if (!isGone) asWritten(e);
    });
  watch.observe(frame);
  watch.observe(body);
  return () => {
    isGone = true;
    stopTitle();
    watch.disconnect();
  };
}
