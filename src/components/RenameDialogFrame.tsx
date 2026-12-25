import { onCleanup, onMount, type JSX } from "solid-js";
import { FloatingBox } from "../actions/FloatingBox";
import "./RenameAliasDialog.css";

/** The rename dialogs' frame (alias dialog, day move, contested name): a modal
 *  that Escape, dismissal and unmounting answer with `dismiss`, and that focuses
 *  its first `[data-choice]` button. A press outside is no answer. */
export function RenameDialogFrame(props: { id: string; label: string; dismiss: () => void; children: JSX.Element }) {
  let root!: HTMLElement;
  onCleanup(() => props.dismiss());
  onMount(() => root.querySelector<HTMLButtonElement>("button[data-choice]")?.focus());
  return (
    <FloatingBox id={props.id} at="centre" veilClass="modal-overlay" class="tine-rename-alias-dialog" role="dialog" label={props.label}
      box={(el) => { root = el; }} dismiss={(reason) => { if (reason !== "explicit") props.dismiss(); }}>
      {props.children}
    </FloatingBox>
  );
}
