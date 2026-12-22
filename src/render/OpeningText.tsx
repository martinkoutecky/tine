import { For, Match, Switch, createMemo, type JSX } from "solid-js";
import type { Format } from "../text/ast";
import { AstBody } from "./body";
import { openingSegments } from "../text";
import { QueryLocationContext } from "./queryLocation";

/** One text piece, read as untitled body text (`parseBlock`): a task word
 *  or priority on its first line is text like any other, so nothing is lifted. */
function textPiece(text: string, format: Format, location: string | undefined): JSX.Element {
  return <QueryLocationContext.Provider value={location}><AstBody raw={text} format={format} untitled /></QueryLocationContext.Provider>;
}

/** A page's opening text (D-20261119-PG): each property group after the
 *  header shows exactly as written, one line per source line, and the text
 *  between renders as body text does (queries, macros and all), with no
 *  block header: a task word or priority is ordinary text. One parser answer
 *  per text, then one parse per piece. */
export function OpeningText(props: { raw: string; format: Format; pageKey?: string }): JSX.Element {
  const pieces = createMemo(() => openingSegments(props.raw, props.format));
  return (
    <For each={pieces()}>
      {(p, index) => (
        <Switch>
          <Match when={p.group}><div class="source-text opening-group" style={{ "white-space": "pre-wrap" }}>{p.text.replace(/\r?\n$/, "").replace(/\r\n/g, "\n")}</div></Match>
          <Match when={!p.group && p.text !== ""}><div class="opening-text">{textPiece(p.text, props.format,
            props.pageKey === undefined ? undefined : `${props.pageKey}/opening/${index()}`)}</div></Match>
          <Match when={!p.group && p.text === ""}><div class="opening-blank"><br /></div></Match>
        </Switch>
      )}
    </For>
  );
}
