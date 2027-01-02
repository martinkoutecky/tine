import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { core } from "../../channel";
import { invoke } from "@tauri-apps/api/core"; //~ library
import "../../../../../../../node_modules/@codemirror/view/dist/index.js"; //~ direction

// keys become wishes, and accepted edits are drawn in the same view: that is no reaction
const view = new EditorView({ dispatchTransactions: () => void core.wish("a letter") });
core.listen((accepted) => view.dispatch({ changes: { from: 0, insert: String(accepted.revision) } }));

const forAll = new MessageChannel();
export class Each {
  private readonly own = new MessageChannel(); //~ once
  again(): MessagePort {
    return new MessageChannel().port1 ?? forAll.port1; //~ once
  }
}

export function rows(text: string): number {
  return EditorState.create({ doc: text }).doc.lines;
}
