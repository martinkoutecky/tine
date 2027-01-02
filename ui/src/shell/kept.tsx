// Texts that found no place on a page: kept until the user says what becomes of them (chapter 12; C12, D8).
import { Action } from "./parts";
import { type Accessor, createSignal, For, type JSX, Show } from "solid-js";
import { copyText, type KeptId, type KeptText, type PageId } from "../channel";
import { say, sayCount } from "../speech";
import { said } from "../surface";
import type { Do } from "./do";
import { notSeen, WentList } from "./went";
import "./kept.css";

/** What the user can do with a kept text. */
export interface KeptActs {
  putBack(texts: readonly KeptText[]): void;
  forget(text: KeptText): void;
}

const key = ({ log, count }: KeptId): string => `${log} ${count}`;

/** The core's list as it was told last. */
export class KeptTexts {
  readonly all: Accessor<readonly KeptText[]>;
  readonly isOpen: Accessor<boolean>;
  readonly take: (texts: readonly KeptText[]) => void;
  readonly open: (is: boolean) => void;

  constructor() {
    const [all, take] = createSignal<readonly KeptText[]>([]);
    const [isOpen, open] = createSignal(false);
    this.all = all;
    this.isOpen = isOpen;
    this.take = (texts) => void take(texts);
    this.open = (is) => void open(is);
  }

  ids(): ReadonlySet<string> {
    return new Set(this.all().map((t) => key(t.id)));
  }

  /** The texts of this page that are not among `before`. */
  since(before: ReadonlySet<string>, page: PageId): KeptText[] {
    return this.all().filter((t) => t.page === page && !before.has(key(t.id)));
  }
}

export function age(seconds: number): string {
  const units = [[86_400, "ago.day"], [3_600, "ago.hour"], [60, "ago.minute"]] as const;
  for (const [length, name] of units) {
    const n = Math.floor(seconds / length);
    if (n) return sayCount(name, n);
  }
  return say("ago.now");
}

function One(props: { text: KeptText; acts: KeptActs }): JSX.Element {
  const [asks, setAsks] = createSignal(false);
  return (
    <li>
      <b>{said(props.text.name)}</b> <small>{age(props.text.seconds)}</small>
      <pre>{props.text.text}</pre>
      <button onClick={() => props.acts.putBack([props.text])}>{say("kept.putBack")}</button>
      <Action does={() => copyText(props.text.text)}>{say("notice.copy")}</Action>
      <Show when={asks()} fallback={<button onClick={() => setAsks(true)}>{say("kept.throwAway")}</button>}>
        {say("kept.onlyCopy")} <button onClick={() => props.acts.forget(props.text)}>{say("kept.reallyThrowAway")}</button>
        <button onClick={() => setAsks(false)}>{say("kept.keep")}</button>
      </Show>
    </li>
  );
}

/** What waits for him: how much there is, and on a click the list. */
export function KeptList(props: { of: KeptTexts; acts: KeptActs; do: Do }): JSX.Element {
  return (
    <Show when={props.of.all().length || notSeen().length}>
      <section class="kept">
        <WentList do={props.do} />
        <Show when={props.of.all().length}>
          <button aria-expanded={props.of.isOpen()} onClick={() => props.of.open(!props.of.isOpen())}>
            {sayCount("kept.count", props.of.all().length)}
          </button>
        </Show>
        <Show when={props.of.isOpen()}>
          <ul>
            <For each={props.of.all()}>{(t) => <One text={t} acts={props.acts} />}</For>
          </ul>
        </Show>
      </section>
    </Show>
  );
}
