import { type JSX, splitProps } from "solid-js";
import { type Submit, submission } from "./press";

type ActionProps = Omit<JSX.ButtonHTMLAttributes<HTMLButtonElement>, "onClick"> & { readonly does: Submit; readonly accepted?: () => void };

/** A button of its own, outside those that finish a dialog. */
export function Action(props: ActionProps): JSX.Element {
  const [act, button] = splitProps(props, ["does", "accepted"]);
  const submit = submission();
  return <button {...button} onClick={() => submit(act.does, act.accepted)} />;
}
