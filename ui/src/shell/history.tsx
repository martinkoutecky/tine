// The history with Git (chapter 14): how it stands, as the core tells it, and the switch. The repository is named before
// anything is committed there, and the same one is named back to the core.
import { createSignal, For, type JSX, Show as When } from "solid-js";
import type { GitAction, GitStatus, GitStop } from "../channel";
import { formatDate, type Plain, say } from "../speech";
import type { Do } from "./do";
import type { Frame } from "./frame";
import { Action, ask, openDialog } from "./parts";
import "./history.css";

/** Undefined: nobody has asked, and it is off. */
const [status, setStatus] = createSignal<GitStatus>();
const isOn = (): boolean => status()?.every != null;

const AT: Intl.DateTimeFormatOptions = { dateStyle: "medium", timeStyle: "short" };
const at = (seconds: number): string => formatDate(seconds * 1000, AT);

function reasonOf(why: GitStop): string {
  if (typeof why === "string") return say(`git.stop.${why}`);
  const [[name, it]] = Object.entries(why) as [[GitStop extends infer S ? (S extends string ? never : keyof S) : never, string]];
  return say(`git.stop.${name}`, { it });
}

/** The notice as it was put up last, in the language of then. */
let said: string | undefined;
let isOpen = false;

/** What goes by itself is said only where one looks. */
const passes = (why: GitStop): boolean => why === "Changed" || why === "Unsaved";

export function hearHistory(all: Do, told: GitStatus): void {
  const was = status()?.problem;
  setStatus(told);
  const why = told.every != null && told.problem && !passes(told.problem) ? told.problem : null;
  const text = why ? reasonOf(why) : undefined;
  if (!text || isOpen) all.notices.away("git"); // the dialog says it itself
  else if (text !== said || !was) all.notices.put("git", text, { button: { says: say("command.git/history"), does: () => void all.choose("git/history") } });
  said = isOpen ? undefined : text;
}

export const commitNow = (frame: Frame): void => (isOn() ? frame.core.tell({ Git: "Now" }) : openHistory(frame));

export function openHistory(frame: Frame): void {
  const tell = (action: GitAction): void => frame.core.tell({ Git: action });
  isOpen = true;
  tell("Show"); // its answer takes the notice away
  openDialog(() => say("command.git/history"), (close) => <History tell={tell} close={close} />, () => (isOpen = false));
}

/** Where the commits go; if they go nowhere now, only where the notes are. */
function place(now: GitStatus): string {
  const { top, branch, problem } = now;
  if (!branch || (problem && typeof problem !== "string" && "Other" in problem)) return say("git.at", { top });
  return say(now.is_part ? "git.part" : "git.own", { top, branch });
}

const EVERY = [10, 60, 300, 1800, 3600, 86400] as const;

function History(props: { readonly tell: (action: GitAction) => void; readonly close: () => void }): JSX.Element {
  const [chosen, choose] = createSignal<number>();
  const every = () => chosen() ?? status()?.every ?? 300;
  const isNew = () => status()?.problem === "NoRepository";
  const on = (seconds: number): void => props.tell(isNew() ? { Create: { seconds } } : { On: { seconds, top: status()!.top } });
  const unlock = (since: number): Promise<boolean> =>
    ask({ title: say("git.unlockAsk"), text: say("git.unlockText"), yes: say("git.unlockYes"), harms: true }, () => {
      props.tell({ Unlock: since });
      return true;
    });
  return (
    <div class="git-history">
      <p>{say("git.about")}</p>
      <When when={!isOn()}>
        <p>{say("git.what")}</p>
      </When>
      <When when={status()}>
        {(now) => (
          <>
            <When when={now().top} fallback={<When when={isNew()}><p>{say("git.none")}</p></When>}>
              <p>{place(now())}</p>
              <p>{now().last ? say("git.last", { subject: now().last![0], when: at(now().last![2]) }) : say(isOn() && !now().problem ? "git.first" : "git.noCommit")}</p>
            </When>
            <When when={now().bytes}>{(bytes) => <p>{say("git.size", { size: Math.max(bytes() / 1e6, 0.1).toLocaleString(undefined, { maximumSignificantDigits: 2 }) })}</p>}</When>
            <When when={now().added.length}>
              <p>{say("git.added", { rules: now().added.join(", ") })}</p>
            </When>
            <For each={now().missing}>{(act) => <p>{say("git.missing", { act })}</p>}</For>
            <When when={isNew() ? null : now().problem}>{(why) => <p role="alert">{reasonOf(why())}</p>}</When>
            <When when={now().lock}>
              {(since) => (
                <p>
                  {say("git.lock", { when: at(since()) })}{" "}
                  <Action type="button" does={() => unlock(since())}>
                    {say("git.unlock")}
                  </Action>
                </p>
              )}
            </When>
          </>
        )}
      </When>
      <label>
        {say("git.every")}{" "}
        <select
          onChange={(e) => {
            choose(Number(e.currentTarget.value));
            if (isOn()) on(every());
          }}
        >
          <For each={EVERY}>{(n) => <option value={n} selected={n === every()}>{say(`git.every.${n}` as Plain)}</option>}</For>
        </select>
      </label>
      <When when={every() < 60}>
        <p>{say("git.many")}</p>
      </When>
      <div class="buttons">
        <When when={isOn()}>
          <button type="button" class="aside" onClick={() => (choose(every()), props.tell("Off"))}>
            {say("git.off")}
          </button>
        </When>
        <button type="button" onClick={props.close}>
          {say("git.close")}
        </button>
        <When when={isOn() && !isNew()} fallback={<button type="button" class="yes" disabled={!status()?.top && !isNew()} onClick={() => on(every())}>{say(isNew() ? "git.create" : "git.on")}</button>}>
          <button type="button" class="yes" onClick={() => props.tell("Now")}>
            {say("command.git/commit")}
          </button>
        </When>
      </div>
    </div>
  );
}
