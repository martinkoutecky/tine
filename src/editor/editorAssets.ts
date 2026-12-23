import { onCleanup } from "solid-js";
import { backend, clipboardSizeAllowed } from "../interface";
import { blockWritable, loadedPage, node as docNode, formatForBlock, recordingTarget, setRaw, trackAssetWrite, withUndoUnit } from "../document";
import { assetEditorIsCurrent, captureAssetEditor, importCaptureToOrigin, reportStaleAsset, type AssetEditorToken } from "../assetLanding";
import { bindingCurrent } from "../binding";
import { bindingOwner, ownedWhen, readOwned, writeOwned } from "../owned";
import { holdExternalActivity } from "../externalActivity";
import { assetMarkdown, assetFileName, captureAssetFileName, recordingExt } from "../media";
import { MEDIA_EDITORS } from "../mediaEditors";
import { resolveMediaEditorCommand } from "../prefs/state";
import { refreshAssetOnReturn } from "../assetRefresh";
import { seedAssetBlob } from "../assetCache";
import { ASSET_INGRESS_MAX_BYTES } from "../interface/wasm/lsdoc_wasm_bytes";
import { msg } from "../i18n";
import { pushToast, dismissToast } from "../toasts";
import { recordingStarted, stopVoiceMemo, cancelDesktopVoiceRecording, startDesktopVoiceRecording, stopDesktopVoiceRecording } from "../mediaCapture";
import { BUILTIN_HIDE, isPropertiesOnly, joinProps, splitProps } from "../text";

const MAX_CLIPBOARD_FILES = 32;

/** The mounted editors, so that a recording that ends without its own goes in
 * through one now open on its block and never behind it (GH #1127). */
interface OpenEditor {
  id: string;
  mounted(): boolean;
  composing(): boolean;
  insert(stored: string): void;
  /** Run when this editor's composition ends or it closes. */
  waiting: (() => void)[];
}
const openEditors = new Set<OpenEditor>();
function openEditorOn(id: string): OpenEditor | undefined {
  const open = [...openEditors].filter((editor) => editor.id === id && editor.mounted());
  return open.find((editor) => editor.composing()) ?? open.at(-1);
}

/** The page's header is property lines only: a link line would leave the page unsavable. */
function isPageHeader(id: string): boolean {
  const block = docNode(id);
  return loadedPage(block.page)?.roots[0] === id && formatForBlock(id) === "md"
    && (!!block.originatedFromPageHeader || isPropertiesOnly(block.raw));
}

/** Shared native acquisition, durable import and owned reference landing.
 * Editor adapters supply only identity and insertion into the live selection. */
export function editorAssets(ctx: {
  id: string;
  element(): HTMLElement;
  mounted(): boolean;
  /** An input method's composition is open; call `composed` when it ends. */
  composing(): boolean;
  insert(markup: string, current: () => boolean): void;
  /** Quick Capture has no graph slot of its own, so its pasted and uploaded files go to the
   *  narrow capture asset commands, never the graph-window ones (GH #835). */
  capture?: boolean;
}) {
  const saveAsset = (name: string, bytes: Uint8Array, generation: number) =>
    ctx.capture ? backend().captureSaveAsset(name, bytes, generation) : backend().saveAsset(name, bytes, generation);
  const importAsset = (path: string, name: string | undefined, generation: number) =>
    ctx.capture ? backend().captureImportAsset(path, name, generation) : backend().importAsset(path, name, generation);
  const captureAssetEditorToken = () => captureAssetEditor(ctx.element());
  const assetEditorCurrent = (token: AssetEditorToken) => ctx.mounted() && assetEditorIsCurrent(token, ctx.element(), true);
  const open: OpenEditor = {
    id: ctx.id, mounted: () => ctx.mounted(), composing: () => ctx.composing(), waiting: [],
    insert: (stored) => ctx.insert(assetLinks(ctx.id, [{ stored }]), () => ctx.mounted()),
  };
  const composed = () => { for (const run of open.waiting.splice(0)) queueMicrotask(run); };
  openEditors.add(open);
  onCleanup(() => { openEditors.delete(open); composed(); });

  // Seed the preview cache, persist the bytes to assets/ (awaited: data before reference), then
  // insert a link to the STORED name at the caret (the backend may de-dup the candidate name).
  // Shared by clipboard-image paste and mobile capture (camera / voice memo).
  const insertAssetBytes = async (token: AssetEditorToken, bytes: Uint8Array, origName?: string, captureExt?: string,
    land = (stored: string) => { insertStoredAssets(token, [{ stored, label: origName }]); }) => {
    // The write is owed to the graph, not to the editor; `land` decides where the link goes.
    const owner = bindingOwner(() => bindingCurrent(token.binding));
    const candidate = captureExt !== undefined ? captureAssetFileName(captureExt) : assetFileName(origName);
    // Seed the same assets-relative name localTarget returns before the disk write lands.
    seedAssetBlob(candidate, bytes);
    let stored: string;
    try {
      // Data before reference: a crash may leave an orphan asset, but can never
      // persist a note that points at bytes which existed only in WebView memory.
      const result = await writeOwned(owner, trackAssetWrite(saveAsset(candidate, bytes, token.binding.backendGeneration)));
      if (result.kind === "stale") { reportStaleAsset(); return; }
      stored = result.value;
    } catch (error) { pushToast(msg("editor-block-couldn-t-save-to-assets", { detail: String(error) }), "error"); return; }
    if (stored !== candidate) seedAssetBlob(stored, bytes);
    land(stored);
  };

  const insertStoredAssets = (token: AssetEditorToken, assets: { stored: string; label?: string }[]): boolean => {
    if (!assets.length) return false;
    if (!assetEditorCurrent(token)) {
      reportStaleAsset();
      return false;
    }
    ctx.insert(assetLinks(ctx.id, assets), () => assetEditorCurrent(token));
    return true;
  };

  const assetLinks = (id: string, assets: { stored: string; label?: string }[]) => {
    const page = loadedPage(docNode(id)?.page ?? "");
    return assets.map(({ stored, label }) => assetMarkdown(stored, {
      label,
      pagePath: page?.id,
      format: formatForBlock(id),
    })).join("\n");
  };

  /** Where a recording belongs, taken before the first await. `land` is the one
   * place that decides where its link goes:
   * - the editor that began it is open: at the caret;
   * - another editor is open on the block: through that editor, after the
   *   word it is composing, if any;
   * - no editor: a new last line, before the property lines (one undo step).
   * A lost block, a page header and a closed Quick Capture editor (its draft is
   * reused) get nothing: the file is kept and named. */
  const captureRecordingLanding = () => {
    const token = captureAssetEditorToken();
    const target = recordingTarget(ctx.id);
    const land = (stored: string) => {
      if (assetEditorCurrent(token)) { target.release(); insertStoredAssets(token, [{ stored }]); return; }
      const id = ctx.capture ? null : target.resolve();
      if (!id || !blockWritable(id) || isPageHeader(id)) {
        target.release();
        pushToast(msg("asset-landing-recording-saved-without-its-block", { stored }), "warn", { sticky: true });
        return;
      }
      const editor = openEditorOn(id);
      if (editor?.composing()) { editor.waiting.push(() => land(stored)); return; }
      target.release();
      if (editor) { editor.insert(stored); return; }
      const raw = docNode(id).raw, format = formatForBlock(id);
      const { visible, hidden } = splitProps(raw, BUILTIN_HIDE, format);
      const link = assetLinks(id, [{ stored }]);
      const next = joinProps(visible ? `${visible}\n${link}` : link, hidden, format, raw);
      withUndoUnit("voice-memo", [docNode(id).page], () => setRaw(id, next, { timetracking: false }));
    };
    return { token, release: target.release, land };
  };

  /** Import file-manager paths without materializing their bytes in the WebView.
   * If a platform exposes only browser File objects, save those sequentially so
   * at most one bounded byte buffer/base64 IPC payload is live at a time. */
  const pasteClipboardFiles = async (eventFiles: File[], recoverText?: () => void) => {
    const editorToken = captureAssetEditorToken();
    const owner = bindingOwner();
    const toastId = pushToast(msg("editor-block-pasting-files"), "info");
    let skipped = 0;
    let nativeUnavailable = false;
    const stored: { stored: string; label?: string }[] = [];
    let inserted = false;
    try {
      const nativeResult = await readOwned(ownedWhen(() => ctx.mounted()), backend().clipboardFiles().catch(() => {
        nativeUnavailable = true;
        return { files: [], skipped: 0, truncated: false };
      }));
      if (nativeResult.kind === "stale") return; const native = nativeResult.value;
      if (!native.files.length && !eventFiles.length && !native.skipped && !native.truncated && recoverText) {
        nativeUnavailable = false;
        if (assetEditorCurrent(editorToken)) recoverText();
        return;
      }
      if (native.files.length) {
        skipped += native.skipped;
        for (const file of native.files) {
          try {
            const result = await writeOwned(owner, trackAssetWrite(importAsset(file.path, assetFileName(file.name), editorToken.binding.backendGeneration)));
            if (result.kind === "stale") return; stored.push({ stored: result.value, label: file.name });
          } catch (error) {
            pushToast(msg("editor-block-couldn-t-import-pasted-file", { detail: String(error) }), "error");
            skipped += 1;
          }
        }
      } else {
        const files = eventFiles.slice(0, MAX_CLIPBOARD_FILES);
        skipped += Math.max(0, eventFiles.length - files.length);
        // A content-URI File can omit MIME as well as size/bytes. Let the
        // native image reader identify it; non-image files keep generic ingress.
        if (files.length === 1 && !files[0].type && clipboardSizeAllowed(files[0].size)) {
          const result = await readOwned(bindingOwner(() => assetEditorCurrent(editorToken)), backend().readClipboardImage());
          if (result.kind === "stale") return;
          const bytes = result.value;
          if (bytes?.length && bytes.length <= ASSET_INGRESS_MAX_BYTES) {
            await insertAssetBytes(editorToken, bytes);
            return;
          }
        }
        // Keep the screenshot/image behavior: image-only clipboard payloads use
        // timestamp names and optimistic rendering rather than synthetic names
        // such as Chromium's generic "image.png".
        if (files.length === 1 && files[0].type.startsWith("image/")) {
          const image = files[0];
          if (!clipboardSizeAllowed(image.size)) skipped += Math.max(1, native.skipped);
          else {
            try {
              let bytes: Uint8Array | null;
              try { bytes = new Uint8Array(await image.arrayBuffer()); }
              catch { bytes = null; }
              // Android content-URI clips can expose an empty/unreadable File
              // in the WebView. Read through ContentResolver instead of treating
              // that failure as evidence that the image exceeds the budget.
              if (!bytes?.length) {
                const result = await readOwned(bindingOwner(() => assetEditorCurrent(editorToken)), backend().readClipboardImage());
                if (result.kind === "stale") return;
                bytes = result.value;
              }
              if (bytes?.length && bytes.length <= ASSET_INGRESS_MAX_BYTES) {
                // A Windows bitmap clipboard can appear as one invalid native
                // path plus one valid WebView2 image File. Once the bytes win,
                // suppress that native pseudo-entry's skipped count (GH #78).
                await insertAssetBytes(editorToken, bytes);
              } else skipped += Math.max(1, native.skipped);
            } catch {
              skipped += Math.max(1, native.skipped);
            }
          }
          return;
        }
        skipped += native.skipped;
        for (const file of files) {
          if (!clipboardSizeAllowed(file.size)) {
            skipped += 1;
            continue;
          }
          try {
            const bytes = new Uint8Array(await file.arrayBuffer());
            if (!bytes.length || bytes.length > ASSET_INGRESS_MAX_BYTES) {
              skipped += 1;
              continue;
            }
            const candidate = assetFileName(file.name || undefined);
            const result = await writeOwned(owner, trackAssetWrite(saveAsset(candidate, bytes, editorToken.binding.backendGeneration)));
            if (result.kind === "stale") return; const saved = result.value;
            stored.push({ stored: saved, label: file.name || undefined });
            try {
              seedAssetBlob(saved, bytes);
            } catch {
              // The durable asset + link are authoritative; cache warming is optional.
            }
          } catch (error) {
            pushToast(msg("editor-block-couldn-t-save-pasted-file", { detail: String(error) }), "error");
            skipped += 1;
          }
        }
      }
      inserted = insertStoredAssets(editorToken, stored);
    } finally {
      dismissToast(toastId);
      if (!bindingCurrent(editorToken.binding)) return;
      if (inserted) {
        pushToast(msg("editor-block-inserted-file", { count: stored.length }), "success");
      }
      if (skipped) {
        pushToast(
          msg("editor-block-skipped-item-folders-and-oversized-byte-only-files-aren-t-pasted", { count: skipped, mib: ASSET_INGRESS_MAX_BYTES / 2 ** 20 }),
          "error"
        );
      } else if (nativeUnavailable && !eventFiles.length) {
        pushToast(msg("editor-block-couldn-t-read-copied-files-use-upload-or-drag-and-drop-instead"), "error");
      }
    }
  };
  // I-21 / GH #622: the native operation owns blur through durable import and
  // reference landing, not just while the chooser promise is pending. Count
  // overlapping operations so one completion cannot retire another's ownership.
  let nativeAssetPickers = 0;
  const withNativeAssetPicker = async (work: (token: AssetEditorToken) => Promise<void>) => {
    const token = captureAssetEditorToken();
    nativeAssetPickers++;
    const release = holdExternalActivity();
    try { await work(token); } finally { nativeAssetPickers--; release(); }
  };
  // Mobile: take/pick a photo (Android camera plugin) → insert at the caret.
  const capturePhotoCmd = () => withNativeAssetPicker(async (editorToken) => {
    let res;
    try {
      res = await backend().capturePhoto();
    } catch (err) {
      if (bindingCurrent(editorToken.binding)) pushToast(msg("editor-block-couldn-t-capture-a-photo", { detail: String(err) }), "error");
      return;
    }
    if (res.status === "ok" && res.path) {
      const candidate = captureAssetFileName(res.ext || "jpg");
      try {
        const stored = await trackAssetWrite(importCaptureToOrigin(editorToken, res.path, candidate));
        if (stored) insertStoredAssets(editorToken, [{ stored }]);
      } catch (err) {
        pushToast(msg("editor-block-couldn-t-import-the-photo", { detail: String(err) }), "error");
      }
    }
  });

  // Mobile: toggle voice-memo recording. First tap starts (prompts for mic
  // permission); the next tap, or the notice's Stop, stops and lands the audio.
  const finishVoiceMemo = async (landing: ReturnType<typeof captureRecordingLanding>) => {
    let res;
    try {
      res = await backend().stopRecording();
    } catch (err) {
      pushToast(msg("editor-block-couldn-t-save-the-recording", { detail: String(err) }), "error");
      return;
    }
    if (res.status !== "ok" || !res.path) return;
    const candidate = captureAssetFileName(res.ext || "m4a");
    try {
      const stored = await trackAssetWrite(importCaptureToOrigin(landing.token, res.path, candidate));
      if (stored) landing.land(stored);
    } catch (err) {
      pushToast(msg("editor-block-couldn-t-import-the-recording", { detail: String(err) }), "error");
    }
  };
  const voiceMemoToggle = async () => {
    if (stopVoiceMemo()) return;
    const landing = captureRecordingLanding();
    let res;
    try {
      res = await backend().startRecording();
    } catch (err) {
      landing.release();
      if (bindingCurrent(landing.token.binding)) pushToast(msg("editor-block-couldn-t-start-recording", { detail: String(err) }), "error");
      return;
    }
    if (!bindingCurrent(landing.token.binding)) { landing.release(); if (res.status === "recording") void backend().cancelRecording(); return; }
    if (res.status !== "recording") { landing.release(); return; }
    recordingStarted(msg("editor-block-recording-tap-the-mic-again-to-stop"), () => void finishVoiceMemo(landing));
  };

  // Desktop voice memo (/record): one process-wide owner reserves the physical
  // recorder before permission and bounds time/bytes. It outlives its editor
  // (the notice stops it); the Quick Capture window's recording ends with its
  // editor, so a dismissed capture does not leave a hidden window listening.
  const desktopRecordingOwner = Symbol(`voice-recording:${ctx.id}`);
  if (ctx.capture) onCleanup(() => {
    if (!stopDesktopVoiceRecording(desktopRecordingOwner)) cancelDesktopVoiceRecording(desktopRecordingOwner);
  });
  const desktopVoiceMemoToggle = async () => {
    if (stopVoiceMemo()) return;
    const landing = captureRecordingLanding();
    try {
      const status = await startDesktopVoiceRecording(desktopRecordingOwner, {
        complete: async (bytes, mime, limited) => {
          if (limited) pushToast(msg("editor-block-recording-limit-reached-saving-the-captured-audio"), "info");
          await insertAssetBytes(landing.token, bytes, undefined, recordingExt(mime), landing.land);
        },
        error: (message) => pushToast(msg("editor-block-desktop-recording-save-error", { error: String(message) }), "error"),
      });
      if (status === "busy") {
        landing.release();
        pushToast(msg("editor-block-another-voice-recording-is-already-active"), "error");
      }
    } catch (err) {
      landing.release();
      pushToast(msg("editor-block-couldn-t-access-the-microphone", { detail: String(err) }), "error");
    }
  };
  const uploadAsset = () => withNativeAssetPicker(async (editorToken) => {
    const owner = bindingOwner();
    const picked = await readOwned(ownedWhen(() => ctx.mounted()), backend().pickFile());
    if (picked.kind === "stale" || !picked.value) return; const path = picked.value;
    try {
      // Store with a timestamped name (keeps the original + a sortable insert time).
      const orig = path.split(/[\\/]/).pop() || undefined;
      const saved = await writeOwned(owner, trackAssetWrite(importAsset(path, assetFileName(orig), editorToken.binding.backendGeneration)));
      if (saved.kind === "current") insertStoredAssets(editorToken, [{ stored: saved.value, label: orig }]);
    } catch (error) {
      pushToast(msg("editor-block-couldn-t-import-asset", { detail: String(error) }), "error");
    }
  });

  // `/drawio` creates an editable asset, inserts its reference, then opens the
  // editor. assetRefresh updates the image when Tine regains focus.
  const createDrawioDiagram = async () => {
    const editorToken = captureAssetEditorToken();
    const owner = bindingOwner(() => assetEditorCurrent(editorToken));
    const ed = MEDIA_EDITORS.find((e) => e.id === "drawio");
    if (!ed?.blank) return;
    try {
      const bytes = new TextEncoder().encode(ed.blank.contents());
      // Use the unique-stem asset convention (like a camera/mic capture), NOT a
      // fixed `diagram.drawio.svg`: the backend de-dup splits on the LAST dot, so a
      // colliding `diagram.drawio.svg` would become `diagram.drawio_1.svg` — which
      // no longer ends in `.drawio.svg`, dropping the "Edit in draw.io" affordance
      // (GH #38). A unique stem never collides, so the double extension survives.
      const savedResult = await writeOwned(owner, trackAssetWrite(
        backend().saveAsset(captureAssetFileName(ed.blank.ext), bytes, editorToken.binding.backendGeneration)
      ));
      if (savedResult.kind === "stale") return; const saved = savedResult.value;
      insertStoredAssets(editorToken, [{ stored: saved }]);
      const cmd = await resolveMediaEditorCommand(ed);
      if (!owner()) return;
      void writeOwned(owner, backend().editAssetExternal(saved, cmd, editorToken.binding.backendGeneration))
        .catch(() => pushToast(msg("editor-block-couldn-t-open-draw-io"), "error"));
      refreshAssetOnReturn(saved);
    } catch (error) {
      pushToast(msg("editor-block-couldn-t-create-the-diagram", { detail: String(error) }), "error");
    }
  };

  const pasteImage = (e: ClipboardEvent) => {
    const looksImage = (e.clipboardData?.types ?? []).some(
      (t) => t.startsWith("image/") || t === "Files"
    );
    const toastId = looksImage ? pushToast(msg("editor-block-pasting-image"), "info") : 0;
    const editorToken = captureAssetEditorToken();
    const owner = bindingOwner(() => assetEditorCurrent(editorToken));
    void (async () => {
      let bytes: Uint8Array | null = null;
      try {
        const result = await readOwned(owner, backend().readClipboardImage());
        if (result.kind === "stale") return; bytes = result.value;
      } finally {
        if (toastId) dismissToast(toastId);
      }
      if (!bytes) return;
      await insertAssetBytes(editorToken, bytes);
    })();
  };
  return { uploadAsset, capturePhotoCmd, voiceMemoToggle, desktopVoiceMemoToggle, createDrawioDiagram,
    pasteClipboardFiles, pasteImage, composed, holdsBlur: () => nativeAssetPickers > 0 };
}
