// Words of the user's that another program took off a page without knowing them (chapter 12): the sign at the page's name, wherever
// that stands, and the pages he doesn't open. The core says which, and when it is over.
import { type Accessor, createMemo, createSignal, For, type JSX, Show } from "solid-js";
import type { PageName, SectionPage } from "../channel";
import { say, sayCount } from "../speech";
import { type Column, type Offer, nameKey, said } from "../surface";
import type { Do } from "./do";
import type { Frame } from "./frame";
import { Action } from "./parts";
import { presses } from "./parts/press";
import { isSamePage } from "./names";

const [went, setWent] = createSignal<readonly PageName[]>([]);
const isOf = (name: PageName): boolean => went().some((page) => isSamePage(page, name));

export function hearWent(pages: readonly PageName[]): void {
  setWent(pages);
}

/** The pages that each column shows. */
const [shown, setShown] = createSignal<ReadonlyMap<Column, readonly PageName[]>>(new Map());
export function hearShown(column: Column, pages: readonly PageName[]): void {
  setShown((all) => new Map([...all, [column, pages]]));
}
export function isClosed(column: Column): void {
  setShown((all) => new Map([...all].filter(([one]) => one !== column)));
}
/** Those with the sign that he doesn't have before him: at the others he sees it. */
export const notSeen: Accessor<readonly PageName[]> = () => {
  const names = [...shown().values()].flat();
  return went().filter((name) => !names.some((page) => isSamePage(page, name)));
};

/** They are in the older versions. */
const sees = (does: Do, name: PageName): void => void does.choose("page/older", { show: { Page: name } });
/** He knows it: the sign goes in every window. */
async function isAllRight(frame: Frame, name: PageName, place: AbortSignal = frame.signal): Promise<boolean> {
  const standing = await frame.window.standing(name, place);
  if (!standing) return false;
  frame.core.tell({ LookedBack: standing.page });
  return true;
}

const press = presses<Frame, string>();

export function signsOf({ page, name }: SectionPage, does: Do): readonly Offer[] {
  if (!isOf(name)) return [];
  return [
    { page, words: say("older.went"), hint: say("older.wentText"), isSign: true, does: () => sees(does, name) },
    { page, words: say("older.allRight"), hint: say("older.allRightText"), does: () => press(does.frame, nameKey(name), () => isAllRight(does.frame, name), does.frame.signal) },
  ];
}

/** Where a block is shown by itself, the page's name stands in the path above it. */
export function SignInPath(props: { readonly page: PageName; readonly do: Do }): JSX.Element {
  return (
    <Show when={isOf(props.page)}>
      <span class="went">
        <button class="sign" title={say("older.wentText")} onClick={() => sees(props.do, props.page)}>
          {say("older.went")}
        </button>
        <Action title={say("older.allRightText")} does={(place) => isAllRight(props.do.frame, props.page, place)}>
          {say("older.allRight")}
        </Action>
      </span>
    </Show>
  );
}

/** However many, one line; on a click by name. */
export function WentList(props: { readonly do: Do }): JSX.Element {
  const [isOpen, open] = createSignal(false);
  const all = createMemo(() => notSeen());
  const allRight = async (place: AbortSignal): Promise<boolean> => (await Promise.all(all().map((name) => isAllRight(props.do.frame, name, place)))).every(Boolean);
  return (
    <Show when={all().length}>
      <button class="all-went" aria-expanded={isOpen()} onClick={() => open(!isOpen())}>
        {sayCount("older.wentFrom", all().length)}
      </button>
      <Show when={isOpen()}>
        <ul class="went">
          <For each={all()}>
            {(name) => (
              <li>
                <b>{said(name)}</b> <button onClick={() => sees(props.do, name)}>{say("older.see")}</button>
                <Action does={(place) => isAllRight(props.do.frame, name, place)}>{say("older.allRight")}</Action>
              </li>
            )}
          </For>
          <Show when={all().length > 1}>
            <li>
              <Action does={allRight}>{say("older.allRightAll")}</Action>
            </li>
          </Show>
        </ul>
      </Show>
    </Show>
  );
}
