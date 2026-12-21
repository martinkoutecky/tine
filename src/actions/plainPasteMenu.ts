import { dispatchFocusedEditorCommand } from "./editorCommandBridge";
import { listenWebviewEvent } from "../interface/ipc.gen";

/** The native menu can consume Cmd+Shift+V before JavaScript gets keydown.
 * Listen only on this webview window, so another graph never receives paste. */
export function installPlainPasteMenu(): () => void {
  let disposed = false;
  let unlisten = () => {};
  if ("__TAURI_INTERNALS__" in window) {
    void listenWebviewEvent("editor-paste-plain", () => {
      dispatchFocusedEditorCommand("editor/paste-plain");
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch(() => console.error("Could not listen for the native plain-text paste action"));
  }
  return () => { disposed = true; unlisten(); };
}
