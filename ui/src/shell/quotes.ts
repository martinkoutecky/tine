// What the ids of blocks on the screen lead to, and how many places refer to them: asked in one question for the whole window, and
// told whenever it changes, whoever has changed it (chapter 04).
import { each } from "../channel";
import type { Answer, Asking, Core, GivenId, Quotable } from "../channel";

/** What is known of one id. */
export interface Quoting {
  /** The block it leads to; null: no block has it; undefined: that isn't known yet, or can't be, as a page can't be read (F5). */
  readonly of: Quotable | null | undefined;
  readonly refers: number;
}
const UNKNOWN: Quoting = { of: undefined, refers: 0 };

/** What an answer says of each. */
function* saidIn(answer: Answer | null): Generator<readonly [GivenId, Quoting]> {
  if (!answer || !("Quotes" in answer.rows)) return;
  const isAll = answer.whole === "Yes" && !answer.not_read.length;
  for (const { id, of, refers } of answer.rows.Quotes) yield [id, { of: of ?? (isAll ? null : undefined), refers }];
}

/** Of so many that have left the screen it is known what they led to. */
const KEPT = 2000;

export class Quotes {
  private readonly core: Core;
  private readonly takers = new Map<GivenId, Set<(now: Quoting) => void>>();
  /** What was heard last of each. Who comes back to the screen has his words at once, and is as high as he was: else he would push what one reads when they
   *  come. What changed meanwhile comes with the next answer. */
  private readonly known = new Map<GivenId, Quoting>();
  /** Those of the question that is open. */
  private asked: ReadonlySet<GivenId> = new Set();
  private asking: Asking | null = null;
  private isDue = false;

  constructor(core: Core) {
    this.core = core;
  }

  /** No block has it. False also if that can't be known now. */
  isGone(id: GivenId): Promise<boolean> {
    return new Promise((says) => {
      const asking = this.core.ask({ Quotes: { ids: [id] } }, 1, (answer) => {
        for (const [, { of }] of saidIn(answer)) {
          says(of === null);
          queueMicrotask(() => asking.end());
        }
      });
    });
  }

  /** `take` hears at once what is known, and then each change. Answers with what ends it. */
  watch(id: GivenId, take: (now: Quoting) => void): () => void {
    const takers = this.takers.get(id) ?? new Set();
    this.takers.set(id, takers.add(take));
    take(this.known.get(id) ?? UNKNOWN);
    if (!this.asked.has(id)) this.due();
    return () => {
      takers.delete(take);
      if (!takers.size && this.takers.get(id) === takers) this.takers.delete(id);
    };
  }

  /** All that come to the screen in one task are asked for at once. */
  private due(): void {
    if (this.isDue) return;
    this.isDue = true;
    queueMicrotask(() => {
      this.isDue = false;
      this.ask();
    });
  }

  /** Those that have left the screen stay in the question until others come to it. */
  private ask(): void {
    const ids = [...this.takers.keys()];
    if (ids.every((id) => this.asked.has(id))) return;
    this.asking?.end();
    this.asked = new Set(ids);
    for (const id of this.known.keys()) if (this.known.size > KEPT && !this.asked.has(id)) this.known.delete(id);
    this.asking = this.core.ask({ Quotes: { ids } }, ids.length, (answer) => {
      for (const [id, now] of saidIn(answer)) this.tell(id, now);
    });
  }

  private tell(id: GivenId, now: Quoting): void {
    const before = this.known.get(id);
    if (JSON.stringify(before) === JSON.stringify(now)) return;
    this.known.set(id, now);
    each(this.takers.get(id) ?? [], (take) => take(now));
  }
}
