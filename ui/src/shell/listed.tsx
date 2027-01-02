// The blocks of a list that the core has found (chapter 04: what links to a page, who refers to a block): each open to write in,
// under the name of its page, with what it stands under.
import type { Accessor, JSX } from "solid-js";
import type { Answer, BlockId, Hit, PageId, PageName } from "../channel";
import type { Part } from "../surface";
import { boxed, GroupHead, More, sectionsOf, underPage, Way } from "./entries";
import type { Frame } from "./frame";

export interface ListedOf {
  readonly frame: Frame;
  readonly answer: Accessor<Answer | null>;
  readonly isFolded: (page: PageName) => boolean;
  readonly fold: (page: PageName) => void;
  /** More of them are asked for. */
  readonly more: () => void;
  /** Stands over each block, under its way. `isAlone`: the block is not under it. */
  readonly beside?: (page: PageName, hit: () => Hit | undefined, isAlone: boolean) => JSX.Element;
  /** That alone, without the block. */
  readonly isShort?: () => boolean;
  /** Its parts are others now. */
  readonly changed: () => void;
}

export class Listed {
  private readonly of: ListedOf;
  /** Entries of which a parent was opened in place: which. */
  private readonly opened = new Map<string, BlockId>();

  constructor(of: ListedOf) {
    this.of = of;
  }

  parts(): Part[] {
    const answer = this.of.answer();
    const sections = sectionsOf(answer);
    const parts: Part[] = [];
    for (const page of sections) {
      parts.push({ key: `page ${page.page}`, box: boxed(parts.length ? 36 : 25, () => this.group(page.page, page.name)), shows: null, levels: null });
      if (this.of.isFolded(page.name)) continue;
      const hits = new Set(page.blocks.map((hit) => hit.block));
      for (const hit of page.blocks) {
        // what stands under another one is seen there; only what is told beside it is its own
        const isSeen = !this.of.isShort?.() && hit.above.some((a) => hits.has(a.block));
        if (!isSeen || this.of.beside) parts.push(this.entry(page.page, page.name, hit, isSeen));
      }
    }
    if (answer?.more && sections.length) parts.push({ key: "more", box: boxed(26, () => <More left={this.of.answer()?.more ?? 0} show={() => this.of.more()} />), shows: null, levels: null });
    return parts.map((part) => ({ ...part, box: part.box && underPage(part.box, true), boxed: "links", isPlain: true }));
  }

  private entry(page: PageId, name: PageName, hit: Hit, isSeen: boolean): Part {
    const { beside, isShort, frame } = this.of;
    const key = `${page} ${hit.block}`;
    const opened = this.opened.get(key);
    // once he has opened what is over it he sees it all
    const shows = isSeen || (isShort?.() && !opened) ? null : { page, block: opened ?? hit.block };
    const over = (): JSX.Element => (
      <>
        {hit.above.length > 0 && !isSeen && this.way(page, hit.block)}
        {beside?.(name, () => this.hit(page, hit.block), !shows)}
      </>
    );
    return { key: shows ? key : isSeen ? `${key} seen` : `${key} short`, head: `page ${page}`, box: hit.above.length || beside ? boxed(beside ? 48 : 24, over) : null, shows, levels: shows && frame.settings.references_levels };
  }

  private nameOf(id: PageId): PageName | undefined {
    return sectionsOf(this.of.answer()).find((s) => s.page === id)?.name;
  }
  private hit(page: PageId, block: BlockId): Hit | undefined {
    return sectionsOf(this.of.answer()).find((s) => s.page === page)?.blocks.find((h) => h.block === block);
  }

  /** `before`: it may stay when none of its blocks is in the answer any more (`Part.head`). */
  private group(id: PageId, before: PageName): JSX.Element {
    const name = (): PageName => this.nameOf(id) ?? before;
    return <GroupHead isFirst={sectionsOf(this.of.answer())[0]?.page === id} frame={this.of.frame} name={name()} folded={this.of.isFolded(name())} fold={() => this.of.fold(name())} />;
  }

  private way(page: PageId, block: BlockId): JSX.Element {
    const open = (above: BlockId): void => {
      this.opened.set(`${page} ${block}`, above);
      this.of.changed();
    };
    return <Way hit={this.hit(page, block)} open={open} />;
  }
}
