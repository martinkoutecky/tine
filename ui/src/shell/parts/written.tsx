// A title that is written where it stands: of a page, of a query.
import { type JSX, onMount, untrack } from "solid-js";
import { type Owner, TextField } from "./field";
import { layers } from "./layers";

/** `end`: with what is written there, by Enter or as one goes elsewhere; null by Escape, or if he has written nothing. Who only looks something up in
 *  another window goes on writing when he is back. */
export function WrittenLine(props: { readonly words: string; readonly empty?: string; readonly label: string; readonly gone?: () => Owner | null; readonly end: (words: string | null) => void }): JSX.Element {
  let line!: HTMLInputElement;
  let isOver = false;
  /** What he writes stays, whatever title another window gives it meanwhile. */
  const before = untrack(() => props.words);
  const end = (words: string | null): void => {
    if (isOver) return;
    isOver = true;
    props.end(words === before ? null : words);
  };
  onMount(() => queueMicrotask(() => (line.focus(), line.select())));
  const key = (e: KeyboardEvent): void => {
    if (e.key !== "Enter" && e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    end(e.key === "Enter" ? line.value : null);
  };
  return <TextField ref={line} class="written-line" spellcheck={false} value={before} placeholder={props.empty ?? ""} label={props.label} gone={() => props.gone?.() ?? null} onKeyDown={key} onBlur={() => document.hasFocus() && !layers().length && end(line.value) /* from what lies over it he comes back */} />;
}
