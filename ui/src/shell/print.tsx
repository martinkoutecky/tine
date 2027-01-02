// Print and PDF dialog (chapter 15, row 88): choices for folded blocks, text size, margins, and margin comments.
// Returns immediately once started so the main window stays responsive and typing continues uninterrupted.
import { createSignal, For, type JSX, Show as When } from "solid-js";
import type { PageId, PageName, PrintLabels, PrintMargins, PrintRefusal, PrintSize, PrintTarget } from "../channel";
import { isMirrored, say } from "../speech";
import { BOXES } from "../surface";
import type { Frame } from "./frame";
import { nameOfField, OWN } from "./look";
import { openDialog, submission } from "./parts";
import { answerLabels } from "./queries";
import "./take.css";

const SIZES: readonly PrintSize[] = ["Small", "Normal", "Large", "Huge"];
const MARGINS: readonly PrintMargins[] = ["Narrow", "Normal", "Wide"];

const labels = (): PrintLabels => ({
  comment: say("take.label.comment"),
  resolved: say("take.label.resolved"),
  missing: say("reference.isGone"),
  empty_block: say("block.empty"),
  cycle: say("take.label.cycle"),
  query_title: say("query.title"),
  query_empty: say("query.empty"),
  query_no_results: say("print.label.noResults"),
  hours: say("worked.hours", { n: "{n}" }),
  minutes: say("worked.minutes", { n: "{n}" }),
  answer: answerLabels(),
  box_names: Object.fromEntries(Object.values(BOXES).map((key) => [key.slice("box.".length), say(key as "box.note")])),
  fields: Object.fromEntries(OWN.map((field) => [field, nameOfField(field)])),
});

function refusalText(why: PrintRefusal): string {
  if (typeof why === "string") return say(`print.refused.${why}`);
  if ("Unreadable" in why) return say("print.refused.Unreadable", { page: why.Unreadable });
  if ("Unsaved" in why) return say("print.refused.Unsaved", { page: why.Unsaved });
  return say("print.failed", { why: why.Failed });
}

export function openPrint(frame: Frame, name: PageName, page: PageId | null): void {
  openDialog(say("print.title"), (close) => <PrintDialog frame={frame} name={name} page={page} close={close} />);
}

function PrintDialog(props: { readonly frame: Frame; readonly name: PageName; readonly page: PageId | null; readonly close: () => void }): JSX.Element {
  const [expandFolded, setExpandFolded] = createSignal(false);
  const [comments, setComments] = createSignal(false);
  const [size, setSize] = createSignal<PrintSize>("Normal");
  const [margins, setMargins] = createSignal<PrintMargins>("Normal");
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal("");

  const submit = submission(props.close);
  const start = (target: PrintTarget): void => submit(async () => {
    setBusy(true);
    setError("");
    const res = await props.frame.core.printStart({
      name: props.name,
      page: props.page,
      target,
      expand_folded: expandFolded(),
      comments: comments(),
      size: size(),
      margins: margins(),
      labels: labels(),
      sides: { is_mirrored: isMirrored(), outline_from_right: document.documentElement.classList.contains("outline-right") },
      save_label: say("print.savePdf"),
      cancel_label: say("dialog.cancel"),
    }).finally(() => setBusy(false));
    if (res === "Cancelled") return false;
    if ("Started" in res) return true;
    setError(refusalText(res.Refused));
    return false;
  });

  return (
    <div class="print-dialog">
      <div class="take-row" role="group" aria-label={say("print.size")}>
        <span class="take-label">{say("print.size")}</span>
        <For each={SIZES}>
          {(s) => (
            <button type="button" aria-pressed={size() === s} disabled={busy()} onClick={() => setSize(s)}>
              {say(`print.size.${s}`)}
            </button>
          )}
        </For>
      </div>
      <div class="take-row" role="group" aria-label={say("print.margins")}>
        <span class="take-label">{say("print.margins")}</span>
        <For each={MARGINS}>
          {(m) => (
            <button type="button" aria-pressed={margins() === m} disabled={busy()} onClick={() => setMargins(m)}>
              {say(`print.margins.${m}`)}
            </button>
          )}
        </For>
      </div>
      <div class="take-checks">
        <label>
          <input type="checkbox" checked={expandFolded()} disabled={busy()} onChange={(e) => setExpandFolded(e.currentTarget.checked)} /> {say("print.expandFolded")}
        </label>
        <label>
          <input type="checkbox" checked={comments()} disabled={busy()} onChange={(e) => setComments(e.currentTarget.checked)} /> {say("print.comments")}
        </label>
      </div>
      <When when={error()}>
        <p class="problem">{error()}</p>
      </When>
      <div class="buttons">
        <button type="button" onClick={props.close}>
          {say("dialog.cancel")}
        </button>
        <button type="button" disabled={busy()} onClick={() => start("Printer")}>
          {say("print.print")}
        </button>
        <button type="button" class="yes" data-begins disabled={busy()} onClick={() => start("Pdf")}>
          {say("print.savePdf")}
        </button>
      </div>
    </div>
  );
}
