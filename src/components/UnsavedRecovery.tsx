import { t } from "../i18n";
import { DialogActions } from "./DialogActions";
// The unsaved-changes recovery panel (GH #540, master dc3f2104b). Opened when the
// user declines to discard at close, or from a failed-save toast. It lists every
// page whose edits are not on disk and offers the ways out that never lose text:
// retry the ordinary save, open the page (its conflict bar resolves it), or copy
// the draft. Copying is read-only and never acknowledges a save.
import { For, Show, createMemo, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { decideWithoutFile, flushAll, loadedPage, readUnsavedReport, type UnsavedReport } from "../document";
import { backend } from "../interface";
import { bindingOwner, readOwned } from "../owned";
import { fromFile as file, fromRow } from "../names";
import { current, open, paneRouter } from "../navigation";
import { registerCommands, writeClipboardText } from "../actions";
import { FloatingBox } from "../actions/FloatingBox";
import { MAIN_WINDOW_ID, useWindowId } from "../windowRealm";
import { closeUnsavedRecovery, openUnsavedRecovery, unsavedRecoveryOpen } from "../unsavedRecovery";
import { DEFAULT_EXPORT_OPTIONS, exportOutline, type ExportNode } from "../render/export";
import type { PageDto, PageKind } from "../types";
import { dropText, loadKeptTexts, unreadableTexts, waitingTexts, type Waiting } from "../keptText";
import { keptPage, keptPlaceName } from "../keptPlace";
import "../styles/unsavedRecovery.css";

registerCommands("recovery", { "ui/unsaved-work": () => openUnsavedRecovery() });

/** The page as source text: markup and properties kept, nothing expanded. */
export function recoveryDraftText(page: PageDto): string {
  const nodes = (blocks: PageDto["blocks"]): ExportNode[] => blocks.map((block) => ({
    raw: block.raw, format: page.format ?? "md", children: nodes(block.children),
  }));
  const outline = exportOutline(nodes(page.blocks), { ...DEFAULT_EXPORT_OPTIONS, content: "source" });
  return (page.pre_block === null ? "" : `${page.pre_block}\n`) + outline;
}

function RecoveryDraft(props: { page: PageDto | null; refused?: string[] }): JSX.Element {
  const draft = () => [...props.refused ?? [], ...props.page ? [recoveryDraftText(props.page)] : []].join("\n\n");
  const [message, setMessage] = createSignal("");
  const copy = async (complete: boolean) => {
    try {
      await writeClipboardText(complete ? JSON.stringify({ ...props.page, refused: props.refused }, null, 2) : draft());
      setMessage("Copied. Paste it into a separate file to keep a recovery copy.");
    } catch {
      setMessage("Could not copy. Select the draft below and copy it manually. Your draft remains here.");
    }
  };
  return <div class="recovery-draft">
    <pre tabIndex={0}>{draft()}</pre>
    <button class="settings-btn" type="button" onClick={() => void copy(false)}>{t("unsaved-recovery-copy-draft")}</button>
    <button class="settings-btn" type="button" onClick={() => void copy(true)}>{t("unsaved-recovery-copy-complete-recovery-data")}</button>
    <p role="status">{message()}</p>
  </div>;
}

export function UnsavedRecovery(): JSX.Element {
  const windowId = useWindowId();
  return <Show when={unsavedRecoveryOpen(windowId)}><RecoveryPanel windowId={windowId} /></Show>;
}

/** A typed text that is in no page yet (`keptText.ts`). It is put on a page only from its own box, or copied. */
function KeptEntry(props: { text: Waiting; open: (page: string, kind: PageKind) => void }): JSX.Element {
  const [page, setPage] = createSignal<Awaited<ReturnType<typeof keptPage>>>();
  const [message, setMessage] = createSignal("");
  const name = () => keptPlaceName(props.text.place);
  onMount(() => void keptPage(props.text).then(setPage, () => setPage(null)));
  const throwAway = async () => {
    // The answer is about the text that was shown with the question.
    const { id, rev } = props.text;
    const sure = await readOwned(bindingOwner(), backend().confirm(t("kept-text-throw-away-confirmation", { name: name() }),
      { title: t("command-ui-unsaved-work"), okLabel: t("unsaved-recovery-throw-away"), cancelLabel: t("confirm-cancel") }));
    if (sure.kind === "current" && sure.value) await dropText(id, rev);
  };
  const copy = () => void writeClipboardText(props.text.text).then(() => setMessage(t("kept-text-copied")), () => setMessage(t("kept-text-not-copied")));
  return <section class="unsaved-recovery-entry kept-text-entry">
    <h4>{name()}</h4>
    <Show when={page() === null}><p>{t("kept-text-place-gone")}</p></Show>
    <pre tabIndex={0}>{props.text.text}</pre>
    <button class="settings-btn" type="button" onClick={copy}>{t("unsaved-recovery-copy-draft")}</button>
    <Show when={page()}>{(place) =>
      <button class="settings-btn" type="button" onClick={() => props.open(place().page, place().kind)}>{t("unsaved-recovery-open-page")}</button>}</Show>
    <button class="settings-btn" type="button" onClick={() => void throwAway()}>{t("unsaved-recovery-throw-away")}</button>
    <p role="status">{message()}</p>
  </section>;
}

function RecoveryPanel(props: { windowId: string }): JSX.Element {
  const [report, setReport] = createSignal<UnsavedReport>({ complete: true, entries: [], loadedPages: [] });
  const [looking, setLooking] = createSignal(true);
  const [busy, setBusy] = createSignal(false);
  const [message, setMessage] = createSignal("");
  let alive = true, polling: Promise<void> | null = null, timer: ReturnType<typeof setTimeout> | undefined;
  const refresh = (): Promise<void> => polling ??= Promise.all([readUnsavedReport(), loadKeptTexts()]).then(([next]) => {
    if (alive && JSON.stringify(next) !== JSON.stringify(report())) setReport(next);
    if (alive) setLooking(false);
  }).finally(() => { polling = null; if (alive) timer = setTimeout(() => void refresh(), 500); });
  onMount(() => {
    void refresh();
    onCleanup(() => { alive = false; clearTimeout(timer); });
  });
  const retry = async () => {
    if (busy()) return;
    setBusy(true);
    try {
      setMessage((await flushAll()) ? "All pending changes saved. You can close the window now." : "Some changes still need attention. Review the pages below.");
    } catch {
      setMessage("Saving failed. Your drafts remain available below.");
    } finally {
      setBusy(false);
      await refresh();
    }
  };
  const ids = createMemo(() => waitingTexts().map((text) => text.id), [], { equals: (a, b) => a.length === b.length && a.every((id, i) => id === b[i]) });
  const pages = () => report().entries;
  /** Only texts that wait for their button: no page failed to save, and there is nothing to retry. */
  const calm = () => report().complete && pages().length === 0 && ids().length > 0;
  const openHere = (target: ReturnType<typeof file> | ReturnType<typeof fromRow>) => {
    closeUnsavedRecovery();
    open(target, "here", { router: props.windowId === MAIN_WINDOW_ID ? paneRouter("main") : current(props.windowId), inPlace: true });
  };
  /** The answer for a text whose page has no file. */
  const decide = async (entry: UnsavedReport["entries"][number], keep: boolean) => {
    if (busy()) return;
    setBusy(true);
    try {
      if (!keep) {
        const sure = await readOwned(bindingOwner(() => alive), backend().confirm(t("unsaved-recovery-throw-away-confirmation", { name: entry.name }),
          { title: t("command-ui-unsaved-work"), okLabel: t("unsaved-recovery-throw-away"), cancelLabel: t("confirm-cancel") }));
        if (sure.kind === "stale" || !sure.value) return;
      }
      await decideWithoutFile(entry, keep);
    } finally { setBusy(false); await refresh(); }
  };
  return <FloatingBox id="unsaved-recovery" at="centre" class="unsaved-recovery-panel" veilClass="modal-overlay" role="dialog"
    label={t("command-ui-unsaved-work")} dismiss={(reason) => { if (reason !== "explicit") closeUnsavedRecovery(); }}>
      <h2>{t("command-ui-unsaved-work")}</h2>
      <Show when={report().complete} fallback={<p role="alert">{t("unsaved-recovery-host-unreachable")}</p>}>
        <Show when={looking() || !calm()}><p>{looking() ? t("references-loading") : t("unsaved-recovery-summary", { count: pages().length })}</p></Show>
      </Show>
      <DialogActions
        cancel={<button class="settings-btn" type="button" onClick={closeUnsavedRecovery}>{t("unsaved-recovery-keep-working")}</button>}
        primary={<Show when={!calm()}><button class="settings-btn" type="button" disabled={busy()} onClick={() => void retry()}>{busy() ? t("unsaved-recovery-saving") : t("unsaved-recovery-retry-saving")}</button></Show>} />
      <p role="status">{message()}</p>
      <Show when={!looking() && report().complete && pages().length === 0 && ids().length === 0}><p>{t("unsaved-recovery-no-pending-page-drafts-if-closing-still-fails")}</p></Show>
      <For each={pages()}>{(entry) => <section class="unsaved-recovery-entry">
        <h3>{entry.name} — {t("unsaved-recovery-state", { state: entry.state })}</h3>
        <Show when={entry.state !== "NoFile"} fallback={<>
          <button class="settings-btn" type="button" disabled={busy()} onClick={() => void decide(entry, true)}>{t("conflict-overview-keep-as-page")}</button>
          <button class="settings-btn" type="button" disabled={busy()} onClick={() => void decide(entry, false)}>{t("unsaved-recovery-throw-away")}</button>
        </>}><button class="settings-btn" type="button" onClick={() => {
          const kind = loadedPage(entry.name)?.kind ?? "page";
          openHere(entry.path ? file(entry.path, entry.name, kind) : fromRow({ name: entry.name, pageKind: kind }));
        }}>{entry.state === "Conflict" ? t("unsaved-recovery-open-page-to-resolve-the-conflict") : t("unsaved-recovery-open-page")}</button></Show>
        <Show when={entry.page || entry.refused} fallback={<p>{t("unsaved-recovery-no-page-draft-is-available-in-this-window")}</p>}>
          <RecoveryDraft page={entry.page} refused={entry.refused} />
        </Show>
      </section>}</For>
      <Show when={ids().length > 0}>
        <h3>{t("kept-text-list", { count: ids().length })}</h3>
        <For each={ids()}>{(id) => <Show when={waitingTexts().find((text) => text.id === id)}>{(text) =>
          <KeptEntry text={text()} open={(name, pageKind) => openHere(fromRow({ name, pageKind }))} />}</Show>}</For>
      </Show>
      <For each={unreadableTexts()}>{(name) => <p role="alert">{t("kept-text-unreadable", { count: 1, files: name })}</p>}</For>
      <Show when={!report().complete && report().loadedPages.length > 0}>
        <h3>{t("unsaved-recovery-loaded-fallback")}</h3>
        <For each={report().loadedPages}>{(loaded) => <section class="unsaved-recovery-entry">
          <h4>{loaded.name}</h4>
          <RecoveryDraft page={loaded.page} />
        </section>}</For>
      </Show>
  </FloatingBox>;
}
