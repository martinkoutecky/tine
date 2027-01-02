// One name in a list one chooses from: the menu at `[[` and "Go to a page" show it alike.
import { type JSX, Show } from "solid-js";
import { isPublished, type Name } from "../channel";
import { say } from "../speech";
import { said } from "../surface";
import { Icon } from "./parts";

/** What a list knows of a name. `is_missing`: no page is called so and nothing links to it, so there is none yet (chapter 04). */
export interface Named extends Pick<Name, "name" | "alias_of" | "is_day"> {
  readonly is_missing: boolean;
  /** It has not the letters that were typed, only their sound. */
  readonly by_sound?: Name["by_sound"];
}

export const named = (name: Name): Named => ({ ...name, is_missing: name.page === null && (isPublished || name.links === 0) });

export function NameLine(props: { readonly of: Named }): JSX.Element {
  return (
    <>
      <span data-page={said(props.of.name)} classList={{ missing: props.of.is_missing }}>{said(props.of.name)}</span>
      <Show when={props.of.alias_of}>{(page) => <span class="note">{say("name.alias", { page: said(page()) })}</span>}</Show>
      <Show when={props.of.is_missing}>
        <span class="note">{say("name.missing")}</span>
      </Show>
      <Show when={props.of.is_day}>
        <Icon of="day" />
      </Show>
    </>
  );
}
