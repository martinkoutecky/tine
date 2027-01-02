// What a press begins runs once at a time, tells if it fails, and has no say any more once its place is gone (design/17).
// A press that hands work to the editor or changes the view is over before the next key: only a promise holds anything.
import { onCleanup } from "solid-js";
import { say } from "../../speech";
import { typedBehind } from "./layers";

export type Answer = void | boolean | Promise<boolean | void>;

let tell: (words: string) => void = () => {};
export const tellFailures = (report: typeof tell): void => void (tell = report);
/** Refused, where nobody can see it any more. */
export const tellRefused = (why: string): void => tell(why);

/** As long as this component is there. */
export function lifetime(): AbortSignal {
  const life = new AbortController();
  onCleanup(() => life.abort());
  return life.signal;
}

/** False, when the place is gone. */
export const gone = (place: AbortSignal): Promise<false> =>
  new Promise((come) => (place.aborted ? come(false) : place.addEventListener("abort", () => come(false), { once: true })));

/** `action` and `subject` say which press is the same again: what is made anew for each menu is none of them. What failed answers
 * later, so that a key for it is never taken for a letter. */
type Press<A, S> = (action: A, subject: S, does: () => Answer, place?: AbortSignal) => boolean | Promise<boolean>;

export function presses<A, S = undefined>(): Press<A, S> {
  const pending = new Map<A, Set<S>>();
  const failed = (): false => (tell(say("dialog.failed")), false);
  return (action, subject, does, place) => {
    const running = pending.get(action) ?? new Set<S>();
    if (running.has(subject)) return tell(say("dialog.busy")), Promise.resolve(false);
    let result: Answer;
    try {
      result = does();
    } catch {
      return Promise.resolve(failed());
    }
    if (!(result instanceof Promise)) return result !== false;
    pending.set(action, running.add(subject));
    // the press itself may have taken its place away, as what closes a tab does: then its own answer, which comes in the same task, is the one
    const left = place && gone(place).then((no) => new Promise<false>((come) => setTimeout(() => come(no))));
    return Promise.race(left ? [result, left] : [result])
      .then((done) => done !== false, failed)
      .finally(() => running.delete(subject));
  };
}

/** True for a local choice. Anything submitted answers when it has been accepted. */
export type Submit = (place: AbortSignal) => true | Promise<boolean>;
const press = presses<() => void>();

/** All ways of submitting one form share its one answer; `close` only when it was accepted. */
export function submission(close: () => void = () => {}): (does: (place: AbortSignal) => Answer, accepted?: () => void) => void {
  const place = lifetime();
  return (does, accepted) => {
    const finish = (ok: boolean): void => void (ok && (accepted?.(), close()));
    const goesOn = typedBehind(); // before it begins: a box that it opens has its keys for itself
    const result = press(close, undefined, () => does(place), place);
    if (typeof result === "boolean") return goesOn(false), finish(result);
    void result.then((ok) => (finish(ok), goesOn(ok)));
  };
}
