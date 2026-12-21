import { render } from "solid-js/web";
import { backend } from "../../src/interface";
import { emptyPage, setRaw, node } from "../../src/document";
import { selectBlock } from "../../src/actions";
import { installKeybindings } from "../../src/actions/keybindings";
import { EditorView } from "@codemirror/view";
import { PageView } from "../../src/render/Page";
import { mainPaneRouter } from "../../src/navigation/router";
import { initParser } from "../../src/text/parse";
import { startEditing, endEdit } from "../../src/document/editorController";
import { setCm6EditorEnabled } from "../../src/editor/cm6Setting";
import { preloadCm6Editor } from "../../src/editor/EditorGate";
import { changeCodeWrapping } from "../../src/codeDisplay";
import "../../src/styles/inter.css";
import "../../src/styles/theme.css";
import "../../src/styles/app.css";
import "../../src/styles/ls-shim.css";

await initParser();
await preloadCm6Editor();
const dto = { ...emptyPage("Code gutter", "page"), id: "pages/Code gutter.md",
  blocks: [{ id: "code", raw: "```js\nconst n = 1;\n```", collapsed: false, children: [] }] };
backend().getPage = async () => dto;
mainPaneRouter.replaceActiveRoute({ kind: "page", name: dto.name, pageKind: "page" });
render(() => <PageView />, document.getElementById("root")!);
installKeybindings();
Object.assign(window, {
  selectCode() { selectBlock("code"); },
  codeState() {
    const ta = document.querySelector<HTMLTextAreaElement>("textarea.block-editor");
    const cm = document.querySelector<HTMLElement>(".cm-content");
    const view = cm && EditorView.findFromDOM(cm);
    return { raw: node("code").raw, value: ta?.value ?? view?.state.doc.toString(),
      caret: ta?.selectionStart ?? view?.state.selection.main.head };
  },
  finishCode() { endEdit("page-navigation"); return node("code").raw; },
  showNumbered(kind: string) {
    endEdit("page-navigation");
    setRaw("code", "First line");
    setCm6EditorEnabled(kind === "cm6");
    startEditing("code", 0);
  },
  // A fixed body with a wrapping-length line 10 and a whitespace-only line 5 (GH #970): one number per source line,
  // whatever the wrap.
  showLong(kind: string, wrap: boolean) {
    endEdit("page-navigation");
    changeCodeWrapping(wrap);
    const body = Array.from({ length: 14 }, (_, i) => i === 9
      ? " AB  - Die Arbeit vergleicht verschiedene Klassifikationsverfahren für Kundenrezensionen und noch viel mehr Text"
      : i === 4 ? "  \t  " : ` KW  - line ${i + 1}`).join("\n");
    setRaw("code", `\`\`\`\n${body}\n\`\`\``);
    setCm6EditorEnabled(kind === "cm6");
    if (kind !== "view") startEditing("code", 4);
  },
  showCode(count: number, kind: string, mixed: boolean, wrap: boolean, lang = "js") {
    endEdit("page-navigation");
    changeCodeWrapping(wrap);
    const body = Array.from({ length: count }, (_, i) => `const n${i} = ${i};`).join("\n");
    const before = mixed ? "Before\n" : "";
    setRaw("code", `${before}\`\`\`${lang}\n${body}\n\`\`\`${mixed ? "\nAfter" : ""}`);
    setCm6EditorEnabled(kind === "cm6");
    if (kind !== "view") startEditing("code", before.length + 4 + lang.length);
  },
});
