// The notices that stand, one for each matter; coming again, it is brought up to date (H4). None takes the focus. What each says, and what
// makes it go, stands in `matters.ts`.
import { Action, goesBack, keepsKeys } from "./parts";
import { type Accessor, createSignal, For, type JSX, Show, untrack } from "solid-js";
import { createStore } from "solid-js/store";
import { type Activity, type Asking, copyText, type Core, type Dress, installedFonts, type PageId, type PageName, type Reason, type Step, type Told, type Unsaved, type Waiting } from "../channel";
import type { OnItsWay, Waiter } from "../surface";
import { say } from "../speech";
import { presses } from "./parts/press";
import type { Do } from "./do";
import type { KeptActs, KeptTexts } from "./kept";
import { type About, type Button, describe, type Matter, type Name, hearings, type Hearings, NAMED, type Passes, type Put, type Row } from "./matters";
import "./notices.css";

interface Recent {
  readonly text: string;
  readonly count: number;
}

interface Notice extends Matter {
  readonly name: Name;
  /** One notice for each. */
  readonly id: string;
  readonly count: number;
  /** Texts of this page are kept since `before` was the list; the core tells it before the list has them. */
  readonly keptSince?: { readonly page: PageId; readonly before: ReadonlySet<string> };
  /** Since when it stands, by `performance.now()`. */
  readonly since: number;
}
const idOf = (name: Name, about?: string | number): string => (about === undefined ? name : `${name} ${about}`);

/** So long, in ms, a notice that passes can be read. */
const MOMENT = 5_000;
/** After so long, in ms, whoever wanted the way back it offers has taken it. */
const OLD = 10_000;
/** In ms. */
const READABLE = 1_000;
const isOld = (n: Notice): boolean => performance.now() - n.since > OLD;
const goesWithAPress = (n: Notice): boolean => n.passes === "soon" || n.passes === "withAPress" || (n.passes === "whenOld" && isOld(n));

export class Notices {
  // For this window alone. Neither a message nor its identity is a diagnostic.
  private readonly history = createSignal<readonly Recent[]>([]);
  readonly recent: Accessor<readonly Recent[]> = this.history[0];

  readonly list: readonly Notice[];
  private readonly setList: (change: (list: readonly Notice[]) => Notice[]) => void;
  private readonly core: Core;
  private readonly kept: KeptTexts;
  private readonly run = presses<string, Step | null | undefined>();
  private passing = 0;
  private readonly waited = new WeakMap<Waiter, number>();
  private waitedLast = 0;
  private newest: Put | null = null;
  private heardOfWaiting = 0;
  /** Whoever asks whether what a notice says is still true. */
  private readonly watched = new Map<string, Asking>();
  /** The steps whose Undo was pressed in a notice, and is not answered yet. */
  private readonly asked = new Set<Step>();
  private late: ReturnType<typeof setTimeout> | undefined;

  constructor(core: Core, kept: KeptTexts) {
    this.core = core;
    this.kept = kept;
    const [list, set] = createStore<Notice[]>([]);
    this.list = list;
    this.setList = (change) => keepsKeys(() => set((l) => change(l)));
    window.addEventListener("keydown", () => this.pass("soon", "atNext"), true);
    // a press on a notice is one on its button, which must still be there for it, and in its place: the others go after it
    let after: Notice[] = [];
    window.addEventListener("click", () => {
      const gone = after.splice(0);
      if (gone.length) this.setList((list) => list.filter((n) => !gone.includes(n)));
    });
    // the second press of a double click belongs to the first, and leaves what that has said
    window.addEventListener("mousedown", (e) => {
      if (e.detail >= 2) return;
      if ((e.target as Element).closest(".notices")) after = this.list.filter((n) => goesWithAPress(n));
      else this.pass("soon", "withAPress", "whenOld", "atNext");
    }, true);
  }

  /** He is told of this, by its row in `matters.ts`; or that it is over, if the row says so. */
  put<K extends Row>(row: K, ...of: About<K>): void {
    const all = describe.said(row, of);
    if (all) for (const put of all) this.stand(put);
    else this.away(row);
  }

  private stand({ name, matter }: Put): void {
    const { about, kept, words, text, passes } = matter;
    if (this.list.some((n) => n.stays)) return;
    const id = idOf(name, about);
    const before = this.list.find((n) => n.id === id);
    // he types on, and what he types is in it: it is the same one still
    const isSame = words !== undefined && before?.text === text && before.words !== words;
    const count = passes || matter.isPassing ? 0 : isSame ? before.count : this.remember(matter.recent ?? text, matter.kind);
    // For several pages, choose what to put back in the list where each text has its page name.
    const isOfSeveral = kept !== undefined && before !== undefined && before.keptSince?.page !== kept;
    const more = kept === undefined ? {} : isOfSeveral ? { button: { says: say("kept.look"), does: () => this.kept.open(true) } } : { keptSince: { page: kept, before: before?.keptSince?.before ?? this.kept.ids() } };
    this.ends(id);
    this.setList((list) => [...(matter.stays ? [] : list.filter((n) => n.id !== id)), { ...matter, ...more, name, id, count, since: performance.now() }]);
    if (matter.watch) this.watched.set(id, matter.watch(this.core, { goes: () => this.goes(id), otherwise: (now) => this.setList((list) => list.map((n) => (n.id === id ? { ...n, ...now } : n))) }));
    if (passes !== "soon") return;
    clearTimeout(this.passing);
    this.passing = window.setTimeout(() => this.pass("soon"), MOMENT);
  }

  /** It is over. */
  away(name: Name, about?: string | number): void {
    this.goes(idOf(name, about));
  }
  private goes(id: string): void {
    this.ends(id);
    if (this.list.some((n) => n.id === id)) this.setList((list) => list.filter((n) => n.id !== id));
  }
  private ends(id: string): void {
    this.watched.get(id)?.end();
    this.watched.delete(id);
  }

  private pass(...which: readonly Passes[]): void {
    const goes = (n: Notice): boolean => n.passes !== undefined && which.includes(n.passes) && (n.passes !== "whenOld" || isOld(n));
    if (this.list.some(goes)) this.setList((list) => list.filter((n) => !goes(n)));
  }

  /** Brought up to date meanwhile, it is the same notice. Afterwards he is where he was, wherever the press doesn't lead. */
  press({ id, of }: Notice, button: Button, all: Do): void {
    const done = this.run(id, of, () => button.does(all));
    const goes = (isDone: boolean): void => void (isDone && button.goes && this.goes(id));
    if (typeof done === "boolean") goes(done);
    else void done.then(goes);
    if (document.activeElement?.closest(".notices")) goesBack();
  }
  /** He puts it away. */
  close(one: Notice, all: Do): void {
    this.goes(one.id);
    one.closed?.(all);
  }
  /** The second press of an impatient hand would be one too many. */
  takeBack(step: Step, all: Do): void {
    if (this.asked.has(step)) return;
    this.asked.add(step);
    all.here().column.wish({ OfCore: { Undo: { page: null, step } } });
    if (document.activeElement?.closest(".notices")) goesBack();
  }

  private remember(text: string, kind: Activity | null = "Notice"): number {
    const earlier = untrack(this.recent);
    if (text.length > 2048) text = text.slice(0, 2048) + "…";
    const count = (earlier.find((n) => n.text === text)?.count ?? 0) + 1;
    this.history[1]([{ text, count }, ...earlier.filter((n) => n.text !== text)].slice(0, 20));
    if (kind) this.core.measure(kind);
    return count;
  }
  clearRecent(): void {
    this.history[1]([]);
  }

  /** What there is to tell before he has done anything. `dress`: in which letters the window is drawn. */
  atTheStart({ text_font, title_font, code_font }: Dress): void {
    const { interrupted, log_redirected, device_unread, are_workspaces_unread } = this.core.opening;
    if (interrupted) this.put("interrupted");
    if (log_redirected) this.put("logRedirected");
    if (device_unread !== null) this.put("deviceUnread", device_unread);
    if (are_workspaces_unread) this.put("workspacesUnread");
    const chosen = [text_font, title_font, code_font].filter((font) => font !== null);
    if (chosen.length) void installedFonts().then((there) => {
      const missing = there.length ? [...new Set(chosen)].filter((font) => !there.some(([name]) => name === font)) : [];
      if (missing.length) this.put("fontMissing", missing);
    });
  }

  // --- what the core tells

  told(told: readonly Told[], refused: readonly Reason[], step: Step | null): void {
    for (const it of told) {
      const put = describe.told(it, step);
      if (put) this.stand(put);
    }
    if (refused.length) this.asked.clear(); // it may have been that Undo, which can be pressed again then
    for (const why of refused) this.stand(describe.refused(why));
  }
  /** Taken back here or in another window, dropped or forgotten: their notices would offer what can't be done. */
  stepsGone(steps: readonly Step[]): void {
    for (const step of steps) this.asked.delete(step);
    for (const { id } of this.list.filter((n) => n.of != null && steps.includes(n.of))) this.goes(id);
  }
  /** `isRepaired`: it was drawn again at once (16, W17). Else it says so itself, in its place. */
  drawingFailed(isRepaired: boolean): void {
    this.remember(say(isRepaired ? "trouble.drawnAgain" : "trouble.draw"), "DrawingFailed");
    if (isRepaired) this.put("drawnAgain");
  }
  unsaved(all: readonly Unsaved[]): void {
    const deleted = all.filter((p) => p.may_come_back);
    for (const n of this.list) if (n.name === "stillThere" && !deleted.some((p) => p.page === n.about)) this.goes(n.id);
    for (const one of deleted) this.put("stillThere", one);
    this.put("unsaved", all.filter((p) => !p.may_come_back));
  }

  /** Acts that wait, and change nothing until then (T17); one can call the newest off. Most files are there before
   *  anybody could read that they are on their way. */
  async waiting(acts: readonly Waiting[], nameOf: (page: PageId) => Promise<PageName>): Promise<void> {
    const mine = ++this.heardOfWaiting;
    const newest = acts.at(-1);
    // the file that is waited for may be of a page that this window doesn't know, as the core has found it
    const page = newest ? newest.stopped_by ?? (typeof newest.on === "string" ? null : await nameOf(newest.on.Page)) : null;
    if (mine !== this.heardOfWaiting) return;
    this.newest = (newest && describe.said("waits", [newest, page])?.[0]) ?? null;
    if (!newest) this.asked.clear(); // also what was called off
    if (newest?.on === "File" && !this.list.some((n) => n.waits)) this.late ??= setTimeout(() => this.waitsNow(), READABLE);
    else this.waitsNow();
  }
  private waitsNow(): void {
    clearTimeout(this.late);
    this.late = undefined;
    if (this.newest) this.stand(this.newest);
    else this.away("waits");
  }
  /** Something of this window's own that is on its way, each by whom it is waited for. */
  waitsFor(by: Waiter, on: OnItsWay | null, end: () => void): void {
    const known = this.waited.get(by) ?? ++this.waitedLast;
    this.waited.set(by, known);
    if (on) this.put("comes", known, on, end);
    else this.away("comes", known);
  }
  /** An act of this window changed these pages, and it doesn't show them. */
  async elsewhere(pages: readonly PageId[], nameOf: (page: PageId) => Promise<PageName>): Promise<void> {
    if (pages.length) this.put("elsewhere", await Promise.all(pages.slice(0, NAMED).map(nameOf)), Math.max(0, pages.length - NAMED));
  }

  /** What comes from the core, or from the surface, and is a notice and nothing else. */
  readonly hearings: Hearings = hearings((row, ...of) => this.put(row, ...of));
}

/** Longer words are copied whole, but shown only in part. */
const LONG = 200;

function Words(props: { text: string }): JSX.Element {
  return (
    <>
      <q>{props.text.length > LONG ? `${props.text.slice(0, LONG)}…` : props.text}</q> <Action does={() => copyText(props.text)}>{say("notice.copy")}</Action>
    </>
  );
}

export function NoticeList(props: { of: Notices; do: Do; acts: KeptActs }): JSX.Element {
  return (
    <aside class="notices" role="status">
      <For each={props.of.list}>
        {(n) => (
          <p data-goes-on={n.goesOn ? "" : undefined}>
            <span>{n.text}</span> <Show when={n.count && n.count > 1}>×{n.count} </Show><Show when={n.words}>{(words) => <Words text={words()} />}</Show>
            <Show when={n.keptSince}>
              {(kept) => {
                const texts = () => props.do.kept.since(kept().before, kept().page);
                const putBack = (): void => {
                  props.acts.putBack(texts());
                  props.of.close(n, props.do);
                };
                return (
                  <>
                    <Show when={texts().length}>
                      <button onClick={putBack}>{say("kept.putBack")}</button>
                    </Show>
                    <button onClick={() => props.do.kept.open(true)}>{say("kept.look")}</button>
                  </>
                );
              }}
            </Show>{" "}
            <Show when={n.button}>{(button) => <button onClick={() => props.of.press(n, button(), props.do)}>{button().says}</button>}</Show>
            <Show when={n.offersUndo && !n.button ? n.of : undefined}>{(step) => <button onClick={() => props.of.takeBack(step(), props.do)}>{say("command.editor/undo")}</button>}</Show>
            <Show when={n.other}>{(button) => <button onClick={() => props.of.press(n, button(), props.do)}>{button().says}</button>}</Show>
            <Show when={!n.stays && !n.waits && n.passes !== "soon"}>
              <button onClick={() => props.of.close(n, props.do)}>{say("notice.close")}</button>
            </Show>
          </p>
        )}
      </For>
    </aside>
  );
}
