import { untrack, type JSX } from "solid-js";
import { cm6EditorEnabled } from "./cm6Setting";
import type { Cm6BlockEditor } from "./Cm6BlockEditor";
import type { propertyEditorSession } from "../document";
import type { OutlineScope } from "../document";
import { reportUiFailure } from "../uiFailure";

let loadedEditor: typeof Cm6BlockEditor | undefined;
let loading: Promise<void> | undefined;

/** Load the optional engine once per window. No graph reads, writes or IPC;
 * one asset import on first use, O(1) thereafter. Reports asset failures; the
 * promise settles after the attempt, leaving the classic engine available. */
export function preloadCm6Editor(): Promise<void> {
  return loading ??= import("./Cm6BlockEditor").then(
    module => { loadedEditor = module.Cm6BlockEditor; }, error => { reportUiFailure("editor-load", error); });
}

/** Choose once per activation, at once: CM6 when the setting names it and its
 * code is loaded, else the native classic editor for this activation. While the
 * stored choice is being read the code is not yet fetched (windowEngine). */
export function EditorGate(props: {
  id: string; surface: string; scope: OutlineScope | null;
  propertySession?: ReturnType<typeof propertyEditorSession>;
  classic: () => JSX.Element;
}): JSX.Element {
  const Engine = untrack(cm6EditorEnabled) ? loadedEditor : undefined;
  return Engine ? <Engine id={props.id} surface={props.surface} scope={props.scope} propertySession={props.propertySession} />
    : props.classic();
}
