// One of several, from a list that opens.
import { For, type JSX, Show } from "solid-js";

/** A list to choose from. What is chosen is shown once the query says so, also if somebody else was faster. */
export function Choose(props: { label: string; words: readonly string[]; now: number; none?: string | undefined; take: (i: number) => void }): JSX.Element {
  const before = (): number => (props.none === undefined ? 0 : 1);
  return (
    <select
      aria-label={props.label}
      onChange={(e) => {
        const i = e.currentTarget.selectedIndex - before();
        e.currentTarget.selectedIndex = props.now + before();
        props.take(i);
      }}
    >
      <Show when={props.none !== undefined}><option disabled selected={props.now < 0}>{props.none}</option></Show>
      <For each={props.words}>{(words, i) => <option selected={i() === props.now}>{words}</option>}</For>
    </select>
  );
}
