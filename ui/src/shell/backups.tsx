// The backups of the graph, as they are told by the core each time one looks (chapter 12).
import { createSignal, For, type JSX, onCleanup, Show as When } from "solid-js";
import type { BackupId, BackupList, BackupSeen, Shelf, WouldRestore } from "../channel";
import { formatDate, say, sayCount, sayList } from "../speech";
import type { Frame } from "./frame";
import { ask, openDialog } from "./parts";
import "./backups.css";

/** Null: it has not come yet. */
const [all, setAll] = createSignal<BackupList | null>(null);
export const hearBackups = (told: BackupList): void => void setAll(told);

/** Those of other graphs, also of one that lay elsewhere. */
type Others = { Ok: Shelf[] } | { Err: string };
const [others, setOthers] = createSignal<Shelf[]>([]);
const [why, setWhy] = createSignal("");
export function hearShelves(told: Others): void {
  if ("Ok" in told) setOthers(told.Ok);
  setWhy("Ok" in told ? "" : told.Err ? say("backups.failed", { why: told.Err }) : say("backups.isOpen"));
}

/** The one that is to be restored, and what goes on when the core has said what that would do; the list stands meanwhile. */
interface Weighed {
  readonly id: BackupId;
  readonly then: (would: WouldRestore) => void;
  readonly fails: (why: string) => void;
}
const [weighed, setWeighed] = createSignal<Weighed | null>(null);
export function hearWouldRestore(told: { backup: BackupId; would: { Ok: WouldRestore } | { Err: string } }): void {
  const it = weighed();
  if (it?.id.name !== told.backup.name || it.id.of !== told.backup.of) return;
  setWeighed(null);
  if ("Ok" in told.would) it.then(told.would.Ok);
  else it.fails(say("refused.CannotReadBackup", { why: told.would.Err }));
}

export function openBackups(frame: Frame): void {
  setAll(null);
  setOthers([]);
  setWhy("");
  frame.core.tell("Backups");
  frame.core.tell({ Shelves: null });
  openDialog(say("backups.name"), (close) => {
    let mine: Weighed | undefined;
    onCleanup(() => { if (weighed() === mine) setWeighed(null); });
    const restores = (id: BackupId, from: string, graph: string | null): void => {
      if (weighed()) return void setWhy(say("dialog.busy"));
      setWhy("");
      setWeighed(mine = {
        id,
        then: (would) => {
          close();
          void restore(frame, id, from, graph, would);
        },
        fails: setWhy,
      });
      frame.core.tell({ WouldRestore: id });
    };
    const removes = (shelf: Shelf): void => {
      close();
      void remove(frame, shelf);
    };
    return <List close={close} show={() => frame.core.tell("ShowBackups")} restores={restores} removes={removes} />;
  });
}

/** From a notice, where no list stands. */
export async function askToRestore(frame: Frame, id: BackupId): Promise<boolean> {
  if (weighed()) return frame.tell(say("dialog.busy"), "withAPress"), false;
  return new Promise((answer) => {
    const fails = (why: string): void => {
      answer(false);
      openBackups(frame);
      setWhy(why);
    };
    setWeighed({ id, then: (would) => answer(restore(frame, id, whenOf(id.name), null, would)), fails });
    frame.core.tell({ WouldRestore: id });
  });
}

/** `graph`: of which other one it is. */
async function restore(frame: Frame, id: BackupId, from: string, graph: string | null, would: WouldRestore): Promise<boolean> {
  const parts = [
    would.change ? sayCount("backups.change", would.change) : "",
    would.come_back ? sayCount("backups.comeBack", would.come_back) : "",
    would.go ? sayCount("backups.go", would.go) : "",
  ].filter(Boolean);
  const pages = parts.length ? parts.join(" ") : say("backups.doesNothing");
  const text = `${graph === null ? "" : `${say("backups.askOther", { graph })} `}${pages} ${say("backups.askText")}`;
  return ask({ title: say("backups.ask", { from }), text, yes: say("backups.askYes"), harms: true },
    () => frame.window.accept({ OfCore: { Restore: { All: id } } }));
}

async function remove(frame: Frame, shelf: Shelf): Promise<void> {
  const is = await ask({ title: say("backups.removeAsk"), text: say("backups.removeText", { graph: placeOf(shelf) }), yes: say("backups.removeYes"), harms: true });
  openBackups(frame);
  if (is) frame.core.tell({ Shelves: shelf.of });
}

const placeOf = (shelf: Shelf): string => shelf.graph ?? say("backups.nowhere");
const listed = (all: BackupList | null): readonly BackupSeen[] => (all && "Listed" in all ? all.Listed : []);

const AT: Intl.DateTimeFormatOptions = { weekday: "short", year: "numeric", month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" };
const formatWhen = (ms: number): string => formatDate(ms, AT);
/** Its file is called by the time at which it was made. */
export function whenOf(name: string): string {
  const made = Date.parse(name.replace(/T(\d\d)-(\d\d)-(\d\d)Z.*$/, "T$1:$2:$3Z"));
  return Number.isNaN(made) ? name : formatWhen(made);
}

interface ToList {
  readonly close: () => void;
  readonly show: () => void;
  readonly restores: (id: BackupId, from: string, graph: string | null) => void;
  readonly removes: (shelf: Shelf) => void;
}

function List(props: ToList): JSX.Element {
  const list = (): readonly BackupSeen[] => listed(all());
  const said = (): string => {
    if (weighed()) return say("backups.weighing");
    const now = all();
    if (!now) return say("backups.looking");
    return "Failed" in now ? say("backups.failed", { why: now.Failed }) : say(now.Listed.length ? "backups.about" : "backups.none");
  };
  return (
    <>
      <p aria-live="polite">{said()}</p>
      <When when={list().length}>
        <ul class="backups" tabindex="0">
          <For each={list()}>{(one) => <One of={one} restores={(from) => props.restores({ of: null, name: one.name }, from, null)} />}</For>
        </ul>
      </When>
      <When when={why()}>
        <p role="alert">{why()}</p>
      </When>
      <When when={others().length}>
        <h3>{say("backups.others")}</h3>
        <For each={others()}>
          {(shelf) => (
            <details>
              <summary>
                {placeOf(shelf)} <When when={!shelf.is_there}>{say("backups.gone")}</When>
              </summary>
              <When when={"Failed" in shelf.backups && shelf.backups.Failed}>{(failed) => <p>{say("backups.failed", { why: failed() })}</p>}</When>
              <ul class="backups">
                <For each={listed(shelf.backups)}>{(one) => <One of={one} restores={(from) => props.restores({ of: shelf.of, name: one.name }, from, placeOf(shelf))} />}</For>
              </ul>
              <When when={!shelf.is_there}>
                <button type="button" onClick={() => props.removes(shelf)}>
                  {say("backups.remove")}
                </button>
              </When>
            </details>
          )}
        </For>
      </When>
      <div class="buttons">
        <When when={list().length}>
          <button type="button" onClick={() => props.show()}>
            {say("backups.show")}
          </button>
        </When>
        <button type="button" autofocus onClick={() => props.close()}>
          {say("backups.close")}
        </button>
      </div>
    </>
  );
}

function One({ of, restores }: { readonly of: BackupSeen; readonly restores: (from: string) => void }): JSX.Element {
  const from = (): string => (of.made ? formatWhen(of.made) : of.name);
  return (
    <li>
      <span>{from()}</span>
      {of.is === "Whole" ? <span>{sayCount("backups.files", of.files)}</span> : <span class="harm">{say(`backups.${of.is}`)}</span>}
      <When when={of.missing.length}>
        <span class="harm">
          {say("text.labelled", { label: sayCount("backups.missing", of.missing.length), value: sayList(of.missing) })}
        </span>
      </When>
      <When when={of.before_restoring}>
        <span>{say("backups.beforeRestoring")}</span>
      </When>
      <When when={of.is === "Whole"}>
        <button type="button" onClick={() => restores(from())}>
          {say("backups.restore")}
        </button>
      </When>
    </li>
  );
}
