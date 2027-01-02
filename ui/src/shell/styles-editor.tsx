// The user writes his styles here (chapter 17): those of this graph, and those of this device for all graphs. He saves nothing himself:
// what he writes is kept with each pause, and holds as soon as its file has it. If another program has changed the file, he chooses.
import { createSignal, For, Show } from "solid-js";
import { type Core, type OwnStyles, type StylesHeld, type StylesOf, type StylesWent } from "../channel";
import examples from "./styles-examples.txt?raw";
import { say } from "../speech";
import { openDialog, TextField } from "./parts";
import "./choices.css";
import "./styles-editor.css";

const PAUSE = 500;
const OF: readonly StylesOf[] = ["Graph", "Device"];

/** To copy, to try, and to change: how they are called, in the order of the file. */
const EXAMPLES = ["styles.example.colours", "styles.example.letters", "styles.example.tag", "styles.example.dark"] as const;
const texts = examples.trim().split("\n\n");
const HOOKS = ['[data-theme="dark"]', ".ls-block", ".tag", ".page-ref", ".external-link", '[data-ref="page"]', "h1", "blockquote", "pre", "code", "mark", ".block-marker", ".block-task-checkbox", ".just-toggled", ".authored", '[data-author="name"]'];
/** The names that Tine's own styles listen to (`ui/public-names.ts`), as they say it themselves. */
function namesInForce(): readonly string[] {
  const said = [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules]).map((rule) => rule.cssText).join();
  return [...new Set(said.match(/--(ls|tine)-[a-z0-9-]+|--guide-(color|hue-\d|level-\d)/g))].sort();
}

interface Hears {
  held(held: StylesHeld): void;
  went(of: StylesOf, went: StylesWent): void;
  /** They are otherwise, by whomever. */
  isOther(): void;
}
let open: Hears | null = null;
export const stylesHeld = (held: StylesHeld): void => open?.held(held);
export const stylesWent = (of: StylesOf, went: StylesWent): void => open?.went(of, went);
export const stylesAreOther = (_: OwnStyles): void => open?.isOther();

export function writesStyles(core: Core, first: StylesOf = "Graph"): void {
  if (open) return;
  const [of, setOf] = createSignal(first);
  const [status, tells] = createSignal("");
  /** What another program wrote, while he has something else. */
  const [theirs, setTheirs] = createSignal<{ readonly text: string | null } | null>(null);
  const [seesTheirs, seeTheirs] = createSignal(false);
  const [canWrite, setCanWrite] = createSignal(false);
  let field!: HTMLTextAreaElement;
  /** What the file holds, as far as one knows here. */
  let known: string | null = null;
  let pause = 0;
  const is = (): string => field.value;
  const isKept = (): boolean => is() === (known ?? "");

  const sends = (): void => {
    clearTimeout(pause);
    pause = 0;
    if (!canWrite() || isKept()) return;
    core.tell({ TypedStyles: [of(), { from: known, to: is() }] });
  };
  const typed = (): void => {
    clearTimeout(pause);
    tells("");
    pause = window.setTimeout(sends, PAUSE);
  };
  const shows = (which: StylesOf): void => {
    setCanWrite(false);
    setTheirs(null);
    seeTheirs(false);
    tells("");
    setOf(which);
    core.tell({ OpenStyles: which });
  };
  const goesTo = (which: StylesOf): void => {
    if (which === of()) return;
    sends();
    shows(which);
  };
  const writes = (text: string): void => {
    field.focus();
    const at = field.value.length;
    field.setSelectionRange(at, at);
    // so it can be undone like what he types
    document.execCommand("insertText", false, `${at && !field.value.endsWith("\n") ? "\n" : ""}${at ? "\n" : ""}${text}`);
    field.scrollTop = field.scrollHeight;
  };
  const keepsHis = (): void => {
    known = theirs()!.text;
    setTheirs(null);
    seeTheirs(false);
    core.tell({ TypedStyles: [of(), { from: known, to: is() }] });
    field.focus();
  };
  const takesTheirs = (): void => {
    clearTimeout(pause);
    known = theirs()!.text;
    field.value = known ?? "";
    setTheirs(null);
    seeTheirs(false);
    tells("");
    if (of() === "Graph") core.tell("LeavesTypedStyles");
    field.focus();
  };

  open = {
    held: (held) => {
      if (held.of !== of() || (canWrite() && !isKept())) return;
      const isFirst = !canWrite();
      if (held.unread !== null) return void tells(say("styles.write.unread", { why: held.unread }));
      known = held.typed ? held.typed.from : held.text;
      const text = held.typed?.to ?? held.text ?? "";
      if (is() !== text) field.value = text;
      setCanWrite(true);
      if (isFirst) field.focus();
      if (held.typed) sends(); // from an earlier time
    },
    went: (which, went) => {
      if (which !== of()) return;
      if (went === "Open") return void tells(say("styles.write.open"));
      if ("Saved" in went) {
        known = went.Saved;
        setTheirs(null);
        seeTheirs(false);
        // another program may have written since, and then that is shown
        if (isKept()) core.tell({ OpenStyles: of() });
        return void tells(isKept() ? say("styles.write.saved") : "");
      }
      if ("Waits" in went) return void tells(say("styles.write.waits", { why: went.Waits }));
      if (went.Changed === is()) return void (known = went.Changed);
      tells("");
      setTheirs({ text: went.Changed });
    },
    isOther: () => {
      if (canWrite() && isKept()) core.tell({ OpenStyles: of() });
    },
  };
  openDialog(
    () => say("command.ui/own-styles"),
    (close) => (
      <div class="styles-editor">
        <div class="choices" role="radiogroup" aria-label={say("styles.write.where")}>
          <For each={OF}>{(one) => <button type="button" role="radio" aria-checked={of() === one} onClick={() => goesTo(one)}>{say(`styles.write.${one}`)}</button>}</For>
        </div>
        <p>{say(of() === "Graph" ? "styles.write.graphAbout" : "styles.write.deviceAbout")}</p>
        <Show when={theirs()}>
          {(other) => (
            <div class="other" role="alert">
              <p>{say(other().text === null ? "styles.write.gone" : "styles.write.changed")}</p>
              <div class="choices">
                <button type="button" onClick={keepsHis}>{say("styles.write.keep")}</button>
                <button type="button" onClick={takesTheirs}>{say("styles.write.take")}</button>
                <button type="button" aria-pressed={seesTheirs()} onClick={() => seeTheirs(!seesTheirs())}>{say("styles.write.see")}</button>
              </div>
            </div>
          )}
        </Show>
        <Show when={seesTheirs()}><pre class="theirs" dir="ltr" tabindex="0">{theirs()?.text ?? ""}</pre></Show>
        <TextField
          lines
          ref={(element: HTMLTextAreaElement) => { field = element; }}
          label={say("command.ui/own-styles")}
          dir="ltr"
          spellcheck={false}
          autocomplete="off"
          hidden={seesTheirs()}
          readonly={!canWrite()}
          onInput={typed}
          onChange={sends}
        />
        <p class="status" role="status">{status()}</p>
        <div class="examples choices">
          <span>{say("styles.write.examples")}</span>
          <For each={EXAMPLES}>{(name, n) => <button type="button" disabled={!canWrite()} onClick={() => writes(`${texts[n()]!}\n`)}>{say(name)}</button>}</For>
        </div>
        <details>
          <summary>{say("styles.write.names")}</summary>
          <p dir="ltr"><For each={[...HOOKS, ...namesInForce()]}>{(name) => <><code>{name}</code>{" "}</>}</For></p>
        </details>
        <div class="buttons">
          <button type="button" onClick={() => { sends(); core.tell({ StylesInOwnProgram: of() }); }}>{say("styles.write.elsewhere")}</button>
          <button type="button" onClick={close}>{say("styles.write.done")}</button>
        </div>
      </div>
    ),
    () => {
      sends();
      open = null;
    },
  );
  shows(first);
}
