// Take a piece along (chapter 15, row 87): preview and adjust before copying or saving.
import { createEffect, createSignal, For, type JSX, on, Show as When } from "solid-js";
import type { Take, TakeFormat, TakeFrom, TakeIndent, TakeLabels, TakeNote, Taken } from "../channel";
import { say, sayCount } from "../speech";
import type { Frame } from "./frame";
import { answerTo } from "./leading";
import { openDialog, submission, TextField } from "./parts";
import { answerLabels, whyNot } from "./queries";
import "./take.css";

const FORMATS: readonly TakeFormat[] = ["Text", "Markdown", "Org", "Opml", "Html"];
const INDENTS: readonly TakeIndent[] = ["Tab", "Two", "Four", "None"];
const EXT: Readonly<Record<TakeFormat, string>> = { Text: "txt", Markdown: "md", Org: "org", Opml: "opml", Html: "html" };
const FLAGS = [
  ["blank_lines", "take.blankLines"],
  ["drop_brackets", "take.dropBrackets"],
  ["drop_emphasis", "take.dropEmphasis"],
  ["drop_tags", "take.dropTags"],
  ["drop_properties", "take.dropProperties"],
  ["comments", "take.comments"],
] as const;

const labels = (): TakeLabels => ({
  comment: say("take.label.comment"),
  cut_short: say("take.label.cutShort"),
  missing: say("take.label.missing"),
  cycle: say("take.label.cycle"),
  large_block: say("take.label.largeBlock"),
  not_read: say("take.label.notRead"),
  resolved: say("take.label.resolved"),
  answer: answerLabels(),
});

const parseDepth = (raw: string): number | null => (/^\d+$/.test(raw.trim()) ? Math.min(65535, Number(raw.trim())) : null);
const noteText = (note: TakeNote): string => {
  if (typeof note === "string") return say(`take.note.${note}`);
  return "Folded" in note ? sayCount("take.note.folded", note.Folded) : whyNot(note.QueryNotRun);
};
/** Nothing is wrong, but one would not see it. */
const isQuiet = (note: TakeNote): boolean => note === "Pictures" || (typeof note === "object" && "Folded" in note);

export function openTake(frame: Frame, from: TakeFrom): void {
  openDialog(say("take.title"), (close) => <TakeDialog frame={frame} from={from} close={close} />);
}

function TakeDialog(props: { readonly frame: Frame; readonly from: TakeFrom; readonly close: () => void }): JSX.Element {
  const [opts, setOpts] = createSignal<Take>({
    from: props.from,
    format: "Markdown",
    indent: "Tab",
    blank_lines: false,
    max_depth: null,
    drop_brackets: false,
    drop_emphasis: false,
    drop_tags: false,
    drop_properties: false,
    comments: false,
    labels: labels(),
  });
  const [depthRaw, setDepthRaw] = createSignal("");
  const answer = answerTo(props.frame.core, () => ({ asks: { Take: opts() }, most: 1 }));
  const { current: isNow, failed, reading: waiting } = answer;
  const [status, setStatus] = createSignal("");
  const [busy, setBusy] = createSignal(false);

  const change = (patch: Partial<Take>): void => {
    const next = { ...opts(), ...patch };
    setOpts(next);
    setStatus("");
  };

  const taken = (): Taken | null => {
    const rows = answer()?.rows;
    return rows && "Taken" in rows ? rows.Taken : null;
  };
  /** The look before, which stays until the next is there. */
  const seen = (): { readonly text: string; readonly plain: string | null; readonly notes: readonly TakeNote[] } | null => {
    const state = taken()?.state;
    return state && typeof state === "object" && "Ready" in state ? state.Ready : null;
  };
  const ready = (): ReturnType<typeof seen> => (isNow() ? seen() : null);
  createEffect(on(() => ready()?.text, (text, before) => { if (text !== before) setStatus(""); }));
  const isText = (): boolean => opts().format === "Text";

  const submit = submission();
  const copy = (): void => submit(async () => {
    const data = ready();
    if (!data) return false;
    setBusy(true);
    const paper = data.plain === null ? { text: data.text } : { text: data.plain, html: data.text };
    const ok = await props.frame.window.clipboard.put({ ...paper, clip: null }).finally(() => setBusy(false));
    if (ready() === data) setStatus(say(ok === false ? "notice.notCopied" : "take.copied"));
    return ok !== false;
  });
  const save = (): void => submit(async () => {
    const data = ready();
    if (!data) return false;
    setBusy(true);
    const name = taken()?.title.trim().replace(/[/\\\0]+/g, "-") || "export";
    const ok = await props.frame.core.saveText(`${name}.${EXT[opts().format]}`, data.text, say("take.save"), say("dialog.cancel")).finally(() => setBusy(false));
    if (ready() === data) setStatus(ok === null ? "" : say(ok ? "take.saved" : "take.saveFailed"));
    return !!ok;
  });

  return (
    <div class="take">
      <div class="take-row take-formats" role="group" aria-label={say("take.format")}>
        <For each={FORMATS}>
          {(fmt) => <button type="button" aria-pressed={opts().format === fmt} onClick={() => change({ format: fmt })}>{say(`take.format.${fmt}`)}</button>}
        </For>
      </div>
      <div class="take-controls">
        <When when={opts().format === "Text" || opts().format === "Markdown"}>
          <div class="take-row" role="group" aria-label={say("take.indent")}>
            <span class="take-label">{say("take.indent")}</span>
            <For each={INDENTS}>
              {(ind) => <button type="button" aria-pressed={opts().indent === ind} onClick={() => change({ indent: ind })}>{say(`take.indent.${ind}`)}</button>}
            </For>
          </div>
        </When>
        <label class="take-depth">
          <span>{say("take.depth")}</span>
          <TextField label={say("take.depth")} type="text" inputmode="numeric" autocomplete="off" placeholder={say("take.depthAll")} value={depthRaw()} onInput={(e) => (setDepthRaw(e.currentTarget.value), change({ max_depth: parseDepth(e.currentTarget.value) }))} />
        </label>
      </div>
      <div class="take-checks">
        <For each={FLAGS}>
          {([flag, key]) => {
            const fixedOn = (): boolean => (isText() && (flag === "drop_brackets" || flag === "drop_emphasis")) || (opts().format === "Opml" && flag === "drop_emphasis");
            const hidden = (): boolean => flag === "blank_lines" && (opts().format === "Opml" || opts().format === "Html");
            return (
              <When when={!hidden()}>
                <label><input type="checkbox" checked={fixedOn() || opts()[flag]} disabled={fixedOn()} onChange={(e) => change({ [flag]: e.currentTarget.checked })} /> {say(key)}</label>
              </When>
            );
          }}
        </For>
      </div>
      <When when={failed()}>
        <p class="problem">{say("take.failed")} <button type="button" class="quiet" onClick={answer.retry}>{say("list.again")}</button></p>
      </When>
      <When when={waiting()}><p class="none">{say("list.looking")}</p></When>
      <When when={!waiting() && !failed() && taken()?.state === "Absent"}><p class="none">{say("take.absent")}</p></When>
      <When when={!waiting() && !failed() && taken()?.state === "Empty"}><p class="none">{say("take.empty")}</p></When>
      <When when={seen()}>
        {(data) => (
          <>
            <For each={data().notes}>{(note) => <p class={isQuiet(note) ? "take-status" : "problem"}>{noteText(note)}</p>}</For>
            <pre tabindex="0" aria-label={say("take.preview")} aria-busy={!isNow()}>{data().text}</pre>
          </>
        )}
      </When>
      <When when={status()}><p role="status" class="take-status">{status()}</p></When>
      <div class="buttons">
        <button type="button" onClick={() => props.close()}>{say("dialog.cancel")}</button>
        <button type="button" disabled={busy() || !ready()} onClick={save}>{say("take.save")}</button>
        <button type="submit" class="yes" data-begins aria-disabled={busy() || !ready()} onClick={copy}>{say("take.copy")}</button>
      </div>
    </div>
  );
}
