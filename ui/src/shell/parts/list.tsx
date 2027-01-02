// A list one chooses from while the focus stays where one types: under a box to type in (`Picker`), or under the cursor in
// the text. The one who types keeps which line is marked.
import { createEffect, createMemo, For, type JSX, Show } from "solid-js";
import { sayNumber } from "../../speech";
import "./list.css";

/** To which part of a list a line belongs. */
export interface Part {
  /** The name over those of it that follow each other; none stands over what has no name. */
  readonly head?: string;
  /** What stands small before the line, and its colour. */
  readonly sign?: string;
  readonly kind?: "new" | "command";
  /** For so many it stands; without it, for one. */
  readonly number?: number;
}

export function List<T>(props: {
  readonly id: string;
  readonly label: string;
  readonly entries: readonly T[];
  readonly marked: number;
  readonly mark: (at: number) => void;
  readonly pick: (entry: T, by: MouseEvent) => void;
  readonly menu?: (entry: T, by: MouseEvent) => void;
  readonly part?: (entry: T) => Part;
  readonly children: (entry: T) => JSX.Element;
}): JSX.Element {
  let list!: HTMLDivElement;
  createEffect(() => {
    void props.entries;
    const line = list.querySelectorAll(":scope > [role=option]")[props.marked];
    // with the name over the first of them
    if (props.marked === 0) list.scrollTop = 0;
    else line?.scrollIntoView({ block: "nearest" });
  });
  /** Where the pointer was last. WebKit tells of a move also when the lines move under a pointer that lies still: that marks none. */
  let lies: string | undefined;
  const hasMoved = ({ screenX, screenY }: MouseEvent): boolean => {
    const before = lies;
    lies = `${screenX} ${screenY}`;
    return before !== undefined && before !== lies;
  };
  const parts = createMemo((): readonly Part[] => (props.part ? props.entries.map(props.part) : []));
  /** What stands over the line at `at`: the name of its part, and for how many. */
  const over = (at: number): { readonly name: string; readonly number: number } | null => {
    const all = parts();
    const name = all[at]?.head;
    if (name === undefined || all[at - 1]?.head === name) return null;
    let number = 0;
    for (let i = at; all[i]?.head === name; i++) number += all[i]!.number ?? 1;
    return { name, number };
  };
  return (
    <div ref={list} class="list" role="listbox" id={props.id} aria-label={props.label}>
      <For each={props.entries}>
        {(entry, at) => (
          <>
          <Show when={over(at())}>
            {(part) => (
              <p class="part" role="presentation">
                {part().name} <span>{sayNumber(part().number)}</span>
              </p>
            )}
          </Show>
          <div
            role="option"
            id={lineOf(props.id, at())}
            aria-selected={props.marked === at()}
            data-sign={parts()[at()]?.sign}
            data-kind={parts()[at()]?.kind}
            onMouseDown={(e) => e.preventDefault()}
            onMouseMove={(e) => hasMoved(e) && props.marked !== at() && props.mark(at())}
            onContextMenu={(e) => (e.preventDefault(), props.menu?.(entry, e))}
            onMouseUp={(e) => e.button < 2 && props.pick(entry, e)}
          >
            {props.children(entry)}
          </div>
          </>
        )}
      </For>
    </div>
  );
}

/** The name of a line, for `aria-activedescendant` of whatever has the focus. */
export const lineOf = (list: string, at: number): string => `${list}-${at}`;
