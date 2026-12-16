import { t } from "../i18n";
import { DialogActions } from "./DialogActions";
// The unsaved-changes recovery panel (GH #540, master dc3f2104b). Opened when the
// user declines to discard at close, or from a failed-save toast. It lists every
// page whose edits are not on disk and offers the ways out that never lose text:
// retry the ordinary save, open the page (its conflict bar resolves it), or copy
// the draft. Copying is read-only and never acknowledges a save.
import { For, Show, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { flushAll, unsavedDrafts } from "../document";
import { fromRow } from "../names";
import { mainRouter, open } from "../navigation";
import { file } from "../routeTypes";
import { writeClipboardText } from "../clipboard";
import { closeUnsavedRecovery, unsavedRecoveryOpen } from "../unsavedRecovery";
import { registerModalLayer } from "../transientLayers";
import { DEFAULT_EXPORT_OPTIONS, exportOutline, type ExportNode } from "../render/export";
import type { PageDto } from "../types";
import "../styles/unsavedRecovery.css";

/** The page as source text: markup and properties kept, nothing expanded. */
export function recoveryDraftText(page: PageDto): string {
  const nodes = (blocks: PageDto["blocks"]): ExportNode[] => blocks.map((block) => ({
    raw: block.raw, format: page.format ?? "md", children: nodes(block.children),
  }));
  const outline = exportOutline(nodes(page.blocks), { ...DEFAULT_EXPORT_OPTIONS, content: "source" });
  return (page.pre_block === null ? "" : `${page.pre_block}\n`) + outline;
}

function RecoveryDraft(props: { page: PageDto }): JSX.Element {
  const [message, setMessage] = createSignal("");
  const copy = async (complete: boolean) => {
    try {
      await writeClipboardText(complete ? JSON.stringify(props.page, null, 2) : recoveryDraftText(props.page));
      setMessage("Copied. Paste it into a separate file to keep a recovery copy.");
    } catch {
      setMessage("Could not copy. Select the draft below and copy it manually. Your draft remains here.");
    }
  };
  return <div class="recovery-draft">
    <pre tabIndex={0}>{recoveryDraftText(props.page)}</pre>
    <button class="settings-btn" type="button" onClick={() => void copy(false)}>{t("unsaved-recovery-copy-draft")}</button>
    <button class="settings-btn" type="button" onClick={() => void copy(true)}>{t("unsaved-recovery-copy-complete-recovery-data")}</button>
    <p role="status">{message()}</p>
  </div>;
}

export function UnsavedRecovery(): JSX.Element {
  return <Show when={unsavedRecoveryOpen()}><RecoveryPanel /></Show>;
}

function RecoveryPanel(): JSX.Element {
  const [pages, setPages] = createSignal(unsavedDrafts());
  const [busy, setBusy] = createSignal(false);
  const [message, setMessage] = createSignal("");
  let root: HTMLDivElement | undefined;
  // The page client's state is not one signal; poll while the panel is open.
  const refresh = () => {
    const next = unsavedDrafts();
    if (JSON.stringify(next) !== JSON.stringify(pages())) setPages(next);
  };
  onMount(() => {
    const timer = window.setInterval(refresh, 500);
    const unregister = registerModalLayer({ id: "unsaved-recovery", root: () => root ?? null,
      dismiss: () => { closeUnsavedRecovery(); return true; } });
    root?.focus();
    onCleanup(() => { clearInterval(timer); unregister(); });
  });
  const retry = async () => {
    if (busy()) return;
    setBusy(true);
    try {
      const saved = await flushAll();
      setMessage(saved ? "All pending changes saved. You can close the window now." : "Some changes still need attention. Review the pages below.");
    } catch {
      setMessage("Saving failed. Your drafts remain available below.");
    } finally {
      setBusy(false);
      refresh();
    }
  };
  return <div class="modal-overlay">
    <div ref={root} tabIndex={-1} class="unsaved-recovery-panel" role="dialog" aria-modal="true" aria-label={t("unsaved-recovery-unsaved-changes")}>
      <h2>{t("unsaved-recovery-unsaved-changes")}</h2>
      <p>{t("unsaved-recovery-summary", { count: pages().length })}</p>
      <DialogActions
        cancel={<button class="settings-btn" type="button" onClick={closeUnsavedRecovery}>{t("unsaved-recovery-keep-working")}</button>}
        primary={<button class="settings-btn" type="button" disabled={busy()} onClick={() => void retry()}>{busy() ? t("unsaved-recovery-saving") : t("unsaved-recovery-retry-saving")}</button>} />
      <p role="status">{message()}</p>
      <Show when={pages().length === 0}><p>{t("unsaved-recovery-no-pending-page-drafts-if-closing-still-fails")}</p></Show>
      <For each={pages()}>{(entry) => <section class="unsaved-recovery-entry">
        <h3>{entry.name} — {entry.state}</h3>
        <button class="settings-btn" type="button" onClick={() => {
          const kind = entry.page?.kind ?? "page";
          closeUnsavedRecovery();
          open(entry.path ? file(entry.path, entry.name, kind) : fromRow({ name: entry.name, pageKind: kind }), "here", { router: mainRouter(), inPlace: true });
        }}>{entry.state === "Conflict" ? t("unsaved-recovery-open-page-to-resolve-the-conflict") : t("unsaved-recovery-open-page")}</button>
        <Show when={entry.page} fallback={<p>{t("unsaved-recovery-no-page-draft-is-available-in-this-window")}</p>}>
          {(page) => <RecoveryDraft page={page()} />}
        </Show>
      </section>}</For>
    </div>
  </div>;
}
