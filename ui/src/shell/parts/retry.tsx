import { children, ErrorBoundary, type JSX } from "solid-js";
import { say } from "../../speech";

/** The owner of a drawing is also the unit that is disposed and made anew. Never keep
 *  or display what was thrown. It can contain the very words we were drawing. */
/** `style`: where the words stand if what fails has its place by numbers. `keepsTyped`: what was typed in its fields is in them again. */
export function Retry(props: { readonly children: JSX.Element; readonly style?: JSX.CSSProperties; readonly keepsTyped?: true }): JSX.Element {
  let drawn: readonly Element[] = [];
  const Drawn = (): JSX.Element => {
    const all = children(() => props.children);
    const typed = fieldsIn(drawn);
    drawn = all.toArray().filter((one) => one instanceof Element);
    if (typed.length) queueMicrotask(() => typeAgain(typed, fieldsIn(drawn)));
    return <>{all()}</>;
  };
  return <ErrorBoundary fallback={(_: Error, reset: () => void) => {
    document.dispatchEvent(new Event("drawing-failed"));
    return <p class="drawing-failed" style={props.style ?? {}} role="alert">
      {say("trouble.draw")} <button type="button" onClick={reset}>{say("trouble.again")}</button>
    </p>;
  }}>{props.keepsTyped ? <Drawn /> : props.children}</ErrorBoundary>;
}

type Field = HTMLInputElement | HTMLTextAreaElement;
const fieldsIn = (drawn: readonly Element[]): readonly Field[] =>
  drawn
    .flatMap((one) => [one, ...one.querySelectorAll("*")])
    .filter((one): one is Field => one instanceof HTMLTextAreaElement || (one instanceof HTMLInputElement && /^(text|search|url|number)$/.test(one.type)));
/** The dialog hears of it as if it were typed. */
function typeAgain(was: readonly Field[], now: readonly Field[]): void {
  was.forEach(({ value, type, ariaLabel }, i) => {
    const field = now[i];
    if (!field || field.value === value || field.type !== type || field.ariaLabel !== ariaLabel) return;
    field.value = value;
    field.dispatchEvent(new InputEvent("input", { bubbles: true }));
  });
}
