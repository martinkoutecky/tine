import { imeOwnsKey } from "../shortcutKey";
import { t } from "../i18n";
import { DialogActions } from "../components/DialogActions";
import { Show, createEffect, createSignal, onCleanup, type JSX } from "solid-js";
import { backend } from "../backend";
import { graphOwner, readOwned } from "../owned";
import { registerTransientLayer } from "../transientLayers";
import type { JournalFile } from "../ipc.gen";
import { readOr } from "../resourceRead";
import { createGraphResource } from "../graphResource";
import { renameDestination } from "../graph";

// One file in a duplicate-day conflict. Click the name to reveal its full
// contents; the action buttons let you reach and reconcile it (#21): Open
// navigates to THIS specific file (editable, saves back to itself), Merge folds a
// stray into the canonical day, Rename rescues it as a normal page, Trash removes
// the redundant one (recoverable).
/** Exported because the in-page conflict panel renders the same rows (master
 *  9dc54e4a7): one renderer, not two that drift. `parentLayerId` attaches the
 *  transient layers (content preview, rename box) to the hosting surface. */
export function ConflictFileRow(props: {
  file: JournalFile;
  onOpen: () => void;
  onMerge?: () => void;
  onRename: (newName: string) => void;
  onTrash: () => void;
  parentLayerId?: string;
}): JSX.Element {
  const rowLayerId = `journal-conflict-${props.file.path}`;
  let renameRoot: HTMLDivElement | undefined;
  let contentRoot: HTMLPreElement | undefined;
  const [open, setOpen] = createSignal(false);
  const [renaming, setRenaming] = createSignal(false);
  const [newName, setNewName] = createSignal("");
  const [contentResource] = createGraphResource(
    () => (open() ? props.file.name : null),
    // Owned by the graph that listed the file: a switch empties the list, and
    // a read landing after it shows nothing from the other graph.
    async (name) => {
      if (!name) return "";
      try {
        const read = await readOwned(graphOwner(), backend().readJournalFile(name));
        return read.kind === "current" ? read.value : "";
      } catch (e) {
        return `(couldn’t read: ${String(e)})`;
      }
    }
  );
  // The fetcher already turns a read failure into readable text; this covers
  // the read itself, and says the same true thing rather than "(empty file)".
  const content = () => readOr(contentResource, "(couldn’t read this file)", "journal conflict file");
  const submitRename = () => {
    const n = renameDestination(newName());
    if (n) props.onRename(n);
    setRenaming(false);
    setNewName("");
  };
  createEffect(() => {
    if (!open()) return;
    const unregister = registerTransientLayer({
      id: `${rowLayerId}-content`,
      parentId: props.parentLayerId ?? "settings",
      root: () => contentRoot ?? null,
      dismiss: () => { setOpen(false); return true; },
    });
    onCleanup(unregister);
  });
  createEffect(() => {
    if (!renaming()) return;
    const unregister = registerTransientLayer({
      id: `${rowLayerId}-rename`,
      parentId: props.parentLayerId ?? "settings",
      root: () => renameRoot ?? null,
      dismiss: () => { setRenaming(false); setNewName(""); return true; },
    });
    onCleanup(unregister);
  });
  return (
    <>
      <div class="journal-conflict-row" data-journal-conflict={props.file.path}>
        <button class="settings-asset-name mono" title={t("journal-conflict-file-row-show-this-file-s-contents")} onClick={() => setOpen(!open())}>
          {open() ? "▾ " : "▸ "}
          {props.file.name}
          <Show when={props.file.canonical}>
            <span class="journal-conflict-keep">{t("journal-conflict-file-row-canonical")}</span>
          </Show>
        </button>
        <span class="journal-conflict-actions">
          <button class="settings-btn" title={t("journal-conflict-file-row-open-this-exact-file-editable")} onClick={props.onOpen}>{t("journal-conflict-file-row-open")}</button>
          <Show when={props.onMerge}>
            <button class="settings-btn" title={t("journal-conflict-file-row-append-this-file-s-blocks-to-the-canonical")} onClick={props.onMerge}>{t("journal-conflict-file-row-merge")}</button>
          </Show>
          <button class="settings-btn" title={t("journal-conflict-file-row-move-this-file-to-a-uniquely-named-page")} onClick={() => { setRenaming(true); setNewName(""); }}>{t("journal-conflict-file-row-rename")}</button>
          <button class="settings-btn settings-btn-danger" onClick={props.onTrash}>{t("journal-conflict-file-row-trash")}</button>
        </span>
      </div>
      <div class="journal-conflict-preview">
        {props.file.preview_error ? t("journal-conflict-file-row-couldn-t-read-this-file", { error: String(props.file.preview_error) }) : props.file.preview}
      </div>
      <Show when={renaming()}>
        <div ref={renameRoot} class="journal-conflict-rename">
          <input
            class="settings-input"
            placeholder={t("journal-conflict-file-row-new-page-name")}
            value={newName()}
            onInput={(e) => setNewName(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (imeOwnsKey(e)) return;
              if (e.key === "Enter") submitRename();
              else if (e.key === "Escape") setRenaming(false);
            }}
          />
          <DialogActions
            cancel={<button class="settings-btn" onClick={() => setRenaming(false)}>{t("journal-conflict-file-row-cancel")}</button>}
            primary={<button class="settings-btn" onClick={submitRename}>{t("journal-conflict-file-row-save")}</button>} />
        </div>
      </Show>
      <Show when={open()}>
        <pre ref={contentRoot} class="journal-conflict-content">{contentResource.loading ? "…" : content() || t("journal-conflict-file-row-empty-file")}</pre>
      </Show>
    </>
  );
}
