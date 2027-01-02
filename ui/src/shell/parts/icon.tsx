// The few pictures of the frame, drawn with the colour of the text, and the button that shows only a picture. Those of the bar are the
// drawings of today's Tine (design/26-look.md).
import { type JSX, Show } from "solid-js";
import { type Answer, submission } from "./press";
import "./icon.css";

const paths = {
  back: "M15 5l-7 7 7 7",
  block: "M8 6h12M8 12h12M8 18h8M4 6h.01M4 12h.01M4 18h.01",
  bold: "M7 5h6a3.5 3.5 0 0 1 0 7H7zM7 12h7a3.5 3.5 0 0 1 0 7H7z",
  close: "M6 6l12 12M18 6L6 18",
  colour: "M6 16L12 4l6 12M8.5 11h7M4 21h16",
  code: "M8 7l-5 5 5 5M16 7l5 5-5 5",
  command: "M5 7l5 5-5 5M12 18h7",
  cog: "M19.14 12.94c.04-.3.06-.61.06-.94 0-.32-.02-.64-.07-.94l2.03-1.58a.49.49 0 00.12-.61l-1.92-3.32a.488.488 0 00-.59-.22l-2.39.96c-.5-.38-1.03-.7-1.62-.94l-.36-2.54a.484.484 0 00-.48-.41h-3.84c-.24 0-.43.17-.47.41l-.36 2.54c-.59.24-1.13.57-1.62.94l-2.39-.96a.49.49 0 00-.59.22L2.74 8.87c-.12.21-.08.47.12.61l2.03 1.58c-.05.3-.07.62-.07.94s.02.64.07.94l-2.03 1.58a.49.49 0 00-.12.61l1.92 3.32c.12.22.37.29.59.22l2.39-.96c.5.38 1.03.7 1.62.94l.36 2.54c.05.24.24.41.48.41h3.84c.24 0 .44-.17.47-.41l.36-2.54c.59-.24 1.13-.56 1.62-.94l2.39.96c.22.08.47 0 .59-.22l1.92-3.32a.49.49 0 00-.12-.61l-2.01-1.58zM12 15.6c-1.98 0-3.6-1.62-3.6-3.6s1.62-3.6 3.6-3.6 3.6 1.62 3.6 3.6-1.62 3.6-3.6 3.6z",
  day: "M6 5h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM4 9.5h16M8.5 3v4M15.5 3v4",
  down: "M6 9l6 6 6-6",
  fill: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
  forward: "M9 5l7 7-7 7",
  help: "M9.5 9a2.5 2.5 0 0 1 5 0c0 2-2.5 2-2.5 4M12 17h.01M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18",
  highlight: "M14 4l6 6-8 8H8l-2-2v-4zM4 21h16",
  italic: "M10 5h8M6 19h8M14 5l-4 14",
  graph: "M5 6c0-1.7 3.1-3 7-3s7 1.3 7 3-3.1 3-7 3-7-1.3-7-3zM5 6v12c0 1.7 3.1 3 7 3s7-1.3 7-3V6M5 12c0 1.7 3.1 3 7 3s7-1.3 7-3",
  journal: "M4 5h11a2 2 0 0 1 2 2v12H6a2 2 0 0 1-2-2V5zM8 9h6M8 12.5h6M17 5h3v14a2 2 0 0 1-2 2 1 1 0 0 1-1-1V5z",
  left: "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM9 4v16",
  link: "M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1",
  moon: "M21 12.8A9 9 0 1111.2 3 7 7 0 0021 12.8z",
  open: "M14 5h5v5M19 5l-9 9M17 14v5H5V7h5",
  page: "M6 3h8l4 4v14H6zM14 3v4h4",
  maximize: "M5 5h14v14H5z",
  restore: "M5 9h10v10H5zM9 9V5h10v10h-4",
  plus: "M12 5v14M5 12h14",
  replace: "M4 8h13l-4-4M20 16H7l4 4",
  right: "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM15 4v16",
  search: "M11 4a7 7 0 1 0 0 14a7 7 0 1 0 0-14M16.5 16.5L21 21",
  settings: "M4 7h9M19 7h1M13 7a3 3 0 1 0 6 0a3 3 0 1 0-6 0M4 17h1M11 17h9M5 17a3 3 0 1 0 6 0a3 3 0 1 0-6 0",
  split: "M3 5h18v14H3zM12 5v14",
  strike: "M4 12h16M17 7a4 3 0 0 0-5-2c-3 0-5 1-5 3s2 3 5 4 5 2 5 4-2 3-5 3a5 4 0 0 1-5-3",
  sun: "M12 7a5 5 0 1 0 0 10a5 5 0 1 0 0-10M12 2v3M12 19v3M2 12h3M19 12h3",
  undo: "M4 5v5h5M4.5 10a8 8 0 1 1-.4 4",
  up: "M6 15l6-6 6 6",
} as const;
/** Drawn beside a title too, where nothing but a style can draw: their one drawing is in look.css. */
type Inked = "star" | "more";
export type Picture = keyof typeof paths | Inked;

export function Icon(props: { readonly of: Picture }): JSX.Element {
  const path = (): string | undefined => (props.of in paths ? paths[props.of as keyof typeof paths] : undefined);
  return (
    <Show when={path()} fallback={<span class="icon inked" data-of={props.of} aria-hidden="true" />}>
      {(d) => (
        <svg class="icon" data-of={props.of} viewBox="0 0 24 24" aria-hidden="true">
          <path d={d()} />
        </svg>
      )}
    </Show>
  );
}

export function IconButton(props: {
  readonly of: Picture;
  /** What it does, for the ear and on hovering. */
  readonly words: string;
  readonly keys?: string | undefined;
  readonly not?: boolean;
  readonly pressed?: boolean;
  readonly does: (e: MouseEvent & { currentTarget: HTMLButtonElement }) => Answer;
}): JSX.Element {
  const submit = submission();
  return (
    <button
      class="picture"
      aria-label={props.words}
      title={props.keys ? `${props.words} (${props.keys})` : props.words}
      aria-disabled={props.not ?? false}
      aria-pressed={props.pressed}
      onClick={(e) => props.not || submit(() => props.does(e))}
    >
      <Icon of={props.of} />
    </button>
  );
}
