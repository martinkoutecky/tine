// Under a block that is looked at by itself: who refers to it (chapter 04), each to write in as under a page.
import { type Accessor, createSignal, type JSX, type Setter } from "solid-js";
import type { Core, GivenId } from "../channel";
import { sayCount } from "../speech";
import { nameKey, type Part } from "../surface";
import { boxed, Lacks, sectionsOf } from "./entries";
import type { Frame } from "./frame";
import { answerTo, type Live } from "./leading";
import { Listed } from "./listed";
import "./references.css";

/** So many are shown at first, and so many more each time one asks for more. */
const FIRST = 20;
const MORE = 50;

export class Referrers {
  private most = FIRST;
  private readonly answer: Live;
  private readonly isFolded: Accessor<boolean>;
  private readonly setFolded: Setter<boolean>;
  private readonly changed: () => void;
  private readonly list: Listed;

  constructor(frame: Frame, core: Core, id: GivenId, changed: () => void) {
    this.changed = changed;
    this.answer = answerTo(core, { changed });
    [this.isFolded, this.setFolded] = createSignal(false);
    const [folded, setFoldedPages] = createSignal<ReadonlySet<string>>(new Set());
    const fold = (page: string): void => {
      const now = new Set(folded());
      if (!now.delete(page)) now.add(page);
      setFoldedPages(now);
      changed();
    };
    const more = (): void => this.answer.most((this.most += MORE));
    this.list = new Listed({ frame, answer: this.answer, isFolded: (page) => folded().has(nameKey(page)), fold: (page) => fold(nameKey(page)), more, changed });
    this.answer.replace({ RefersTo: { id } }, this.most);
  }

  end(): void {
    this.answer.end();
  }

  parts(): readonly Part[] {
    const answer = this.answer();
    const isEmpty = !answer || (answer.whole === "Yes" && !answer.not_read.length && !this.count());
    if (isEmpty && !this.answer.failed()) return [];
    const head: Part = { key: "referrers", box: boxed(112, () => this.head()), shows: null, levels: null };
    return this.isFolded() ? [head] : [head, ...this.list.parts()];
  }

  private count(): number {
    const answer = this.answer();
    return sectionsOf(answer).reduce((n, page) => n + page.blocks.length, answer?.more ?? 0);
  }

  private head(): JSX.Element {
    const fold = (): void => {
      this.setFolded(!this.isFolded());
      this.changed();
    };
    return (
      <header class="references">
        <button class="list-name folds" aria-expanded={!this.isFolded()} onClick={fold}>
          {sayCount("reference.places", this.count())}
        </button>
        <Lacks answer={this.answer()} failed={this.answer.failed()} again={this.answer.retry} />
      </header>
    );
  }
}
