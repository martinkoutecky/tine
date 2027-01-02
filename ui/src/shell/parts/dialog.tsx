// The one dialog. `ask({ title, text, yes })` for a question; `openDialog(title, (close) => ..)` for anything else, with
// `Buttons` at its end.
import { type Accessor, createComputed, createSignal, type JSX, on, onCleanup } from "solid-js";
import { say } from "../../speech";
import { gone, lifetime, type Submit, submission, tellRefused } from "./press";
import { isTypedBehind, open } from "./layers";

/** A title given as a function follows a change of language while the dialog stands. */
export function openDialog(title: string | (() => string), view: (close: () => void) => JSX.Element, closed?: () => void): () => void {
  const says = (): string => (typeof title === "function" ? title() : title);
  return open({
    kind: "dialog",
    label: says,
    view: (close) => (
      <form
        onSubmit={(e) => e.preventDefault()}
      >
        <h2>{says()}</h2>
        {view(close)}
      </form>
    ),
    ...(closed ? { closed } : {}),
  });
}

/** The same for a command that answers what became of it: true once `accepted` is called, false if it is closed without. */
export const asked = (title: string | (() => string), view: (close: () => void, accepted: () => void) => JSX.Element): Promise<boolean> =>
  new Promise((answer) => openDialog(title, (close) => view(close, () => answer(true)), () => answer(false)));

interface Checked<V, P> {
  readonly busy: Accessor<boolean>;
  readonly problem: Accessor<P | null>;
  /** `check` only asks and may be let go of; null: there is nothing to ask. What changes anything, or opens it, stands in `act`, which answers with why not. */
  run<T>(check: ((value: V, signal: AbortSignal) => Promise<T>) | null, act: (result: T | null, value: V) => P | null | Promise<P | null>): Promise<boolean>;
}

/** Something is asked before the dialog acts. `fields`: all that can be changed in it, together; null: it isn't complete. A change or closing
 * lets go of the check that is out, and only the one that still stands acts; what he types on behind his press is no change (`typedBehind`). An act that has begun goes on: no second one begins beside it,
 * and why it was refused is said whatever he typed meanwhile. */
export function checkedAction<V, P = string>(fields: Accessor<V | null>): Checked<V, P> {
  const place = lifetime();
  const [pending, setPending] = createSignal<AbortController | null>(null);
  const [problem, setProblem] = createSignal<P | null>(null);
  let acting = false;
  const letsGo = (): void => {
    if (!acting) pending()?.abort(), setPending(null);
    setProblem(null);
  };
  createComputed(on(fields, () => isTypedBehind() || letsGo(), { defer: true }));
  onCleanup(letsGo);
  return {
    busy: () => pending() !== null,
    problem,
    async run(check, act) {
      const value = fields();
      if (pending() || value === null) return false;
      const mine = setPending(new AbortController());
      setProblem(null);
      try {
        const result = check && (await Promise.race([check(value, mine.signal), gone(mine.signal)]));
        if (result === false || mine.signal.aborted) return false;
        acting = true;
        const why = await act(result, value);
        setProblem(() => why);
        if (place.aborted && typeof why === "string") tellRefused(why);
        return why === null;
      } finally {
        if (pending() === mine) {
          acting = false;
          setPending(null);
        }
      }
    },
  };
}

/** In the same order everywhere: the way out, then what will be done, in the words of what it does. */
export function Buttons(props: { readonly yes: string; readonly does: Submit; readonly accepted?: () => void; readonly cancel?: () => void; readonly close: () => void; readonly harms?: boolean; readonly not?: boolean }): JSX.Element {
  const submit = submission(props.close);
  return (
    <div class="buttons">
      <button type="button" data-answer={props.harms ?? false} onClick={() => (props.cancel ?? props.close)()}>
        {say("dialog.cancel")}
      </button>
      <button type="submit" class="yes" data-answer={!props.harms} classList={{ harms: props.harms ?? false }} disabled={props.not ?? false} onClick={() => submit(props.does, props.accepted)}>
        {props.yes}
      </button>
    </div>
  );
}

export interface Question {
  readonly title: string;
  readonly text: string;
  /** What the confirming button does: "Delete the page". */
  readonly yes: string;
  /** Something is lost by it: Enter alone does not do it. */
  readonly harms?: boolean;
}

/** False also if it is closed without an answer. A question given as a function follows a change of language. */
export function ask(question: Question | (() => Question), does: Submit = () => true): Promise<boolean> {
  const now = typeof question === "function" ? question : (): Question => question;
  return asked(
    () => now().title,
    (close, accepted) => (
      <>
        <p>{now().text}</p>
        <Buttons yes={now().yes} does={does} accepted={accepted} close={close} harms={now().harms ?? false} />
      </>
    ),
  );
}
