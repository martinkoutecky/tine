// What stands round a page (chapter 04): above its text the pages its name lies under and its other names, under it the pages
// that lie under its name, and those that are tagged with it.
import { type Accessor, createSignal, For, type JSX, type Setter, Show as When } from "solid-js";
import type { Around as Answered, Asking, Name, PageName as Page } from "../channel";
import { sayCount, say } from "../speech";
import { nameKey, type Part, said } from "../surface";
import { boxed, More, PageName } from "./entries";
import type { Frame } from "./frame";
import { Action } from "./parts";
import { mergeFiles } from "./renaming";
import type { Giver, Under } from "./under";
import { Tree } from "./tree";
import "./references.css";
import "./around.css";
import "./tree.css";

/** So many of each are shown at first, and so many more each time one asks for more. */
const FIRST = 50;
const MORE = 200;

type Kind = "below" | "tagged";
/** What was folded in this window, by its kind and page. */
const folded = new Set<string>();

export class Around implements Giver {
  private readonly under: Under;
  private readonly frame: Frame;
  private readonly asking: Asking;
  private readonly found: Accessor<Answered | null>;
  private readonly setFound: Setter<Answered | null>;
  private readonly left: Accessor<number>;
  private most = FIRST;

  constructor(under: Under) {
    [this.under, this.frame] = [under, under.frame];
    [this.found, this.setFound] = createSignal<Answered | null>(null);
    const [left, setLeft] = createSignal(0);
    this.left = left;
    this.asking = under.core.ask({ Around: { page: under.page } }, this.most, (answer) => {
      if (!answer || !("Around" in answer.rows)) return;
      this.setFound(answer.rows.Around);
      setLeft(answer.more);
      this.tellHead();
      under.changed();
    });
  }

  end(): void {
    this.asking.end();
    this.under.column.overText(this.under.section, null);
  }

  parts(): readonly Part[] {
    const found = this.found();
    if (!found) return [];
    const part = (kind: Kind, view: () => JSX.Element): Part[] => (found[kind].length ? [{ key: kind, box: boxed(59, view), shows: null, levels: null }] : []);
    const more: Part = { key: "more", box: boxed(26, () => <More left={this.left()} show={() => this.asking.most((this.most += MORE))} />), shows: null, levels: null };
    const lists = [
      ...part("below", () => this.list("below", () => <Tree frame={this.frame} under={this.under.page} names={this.found()?.below ?? []} />)),
      ...part("tagged", () => this.list("tagged", () => <Names frame={this.frame} names={this.found()?.tagged ?? []} />)),
    ];
    return this.left() && lists.length ? [...lists, more] : lists;
  }

  private list(kind: Kind, names: () => JSX.Element): JSX.Element {
    const key = `${kind} ${nameKey(this.under.page)}`;
    const [isFolded, setFolded] = createSignal(folded.has(key));
    const fold = (): void => {
      if (!folded.delete(key)) folded.add(key);
      setFolded(folded.has(key));
    };
    return (
      <section class="around-list">
        <header class="list-head">
          <button class="list-name folds" aria-expanded={!isFolded()} onClick={fold}>
            {sayCount(`around.${kind}`, this.found()?.[kind].length ?? 0, { page: said(this.under.page) })}
          </button>
        </header>
        <When when={!isFolded()}>{names()}</When>
      </section>
    );
  }

  /** Nothing stands over the text of a page that has nothing of the kind. */
  private tellHead(): void {
    const { above = [], aliases = [], others = [], same_name = [] } = this.found() ?? {};
    const isThere = above.length + aliases.length + others.length + same_name.length > 0;
    this.under.column.overText(this.under.section, isThere ? boxed(26, () => this.head()) : null);
  }

  private head(): JSX.Element {
    const frame = this.frame;
    const names = (all: readonly Page[]): JSX.Element => <For each={all}>{(name) => <PageName frame={frame} name={name} />}</For>;
    return (
      <div class="around">
        <When when={this.found()?.above.length}>
          <nav aria-label={say("around.above")}>
            <For each={this.found()?.above}>{(name) => <PageName frame={frame} name={name.name} words={lastOf(name.name)} missing={name.page === null} />}</For>
          </nav>
        </When>
        <For each={this.found()?.same_name}>
          {(other) => (
            <p class="same-name" title={say("around.sameNameWhy")}>
              {say("around.sameName")} {names([other])}{" "}
              <Action type="button" does={(signal) => mergeFiles(frame, this.under.page, other, signal)}>
                {say("around.merge")}
              </Action>
            </p>
          )}
        </For>
        <When when={this.found()?.aliases.length}>
          <p>
            {say("around.aliases")} {names(this.found()?.aliases ?? [])}
          </p>
        </When>
        <When when={this.found()?.others.length}>
          <p title={say("around.othersWhy")}>
            {say("around.others")} {names(this.found()?.others.map((n) => n.name) ?? [])}
          </p>
        </When>
      </div>
    );
  }
}

const lastOf = (name: Page): string => said(name).split("/").pop()!.trim();

function Names(props: { readonly frame: Frame; readonly names: readonly Name[] }): JSX.Element {
  return (
    <ul class="tree">
      <For each={props.names}>
        {(name) => (
          <li>
            <PageName frame={props.frame} name={name.name} />
          </li>
        )}
      </For>
    </ul>
  );
}
