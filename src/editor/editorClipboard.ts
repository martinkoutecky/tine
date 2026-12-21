import { clipboardEventFlavors } from "./clipboardFlavors";
import { clearClipboardPayload, depthOf, insertEditorOutline, node, pasteClipboardPayload, peekClipboardPayload, lookupOutlinePasteIds, type PasteIdLookup, type PendingEdit, pasteAsLinkEdit } from "../document";
import { startEditing } from "../editorController";
import { copyBlockLink } from "../actions/blockLinkCopy";
import { graphOwner, readOwned } from "../owned";
import { reportUiFailure } from "../uiFailure";
import { msg } from "../i18n";
import { pushToast } from "../toasts";
import { cellHost } from "./hosts";
import { normalizeClipboardText, readClipboardText, type EditorOriginalKey, type SheetCellCtx } from "../actions";
import { shortcutKey } from "../base/shortcutKey";
import { caretInDisplayMath, caretInFence, caretOnOpeningFence, fitsUnderDepthCap, OUTLINE_MAX_SOURCE_CHARS, pastedPlainBlocks, type Edit, type HidePolicy, type OutlineNode, isPasteableUrl, wrapLink, calcSource } from "../text";
import { videoInsertion } from "../videoUrl";
import { codeFenceOnly } from "./codeFence";
import { structuredHtmlPaste } from "./htmlPaste";
import type { editorAssets } from "./editorAssets";
import { plainTextPaste } from "./plainTextPaste";
import { autoEmbedVideoLinks } from "../prefs/state";

export interface ClipboardSnapshot {
  text: string;
  from: number;
  to: number;
  hasFocus: boolean;
}

export interface EditorClipboardAdapter {
  id: string;
  format(): "md" | "org";
  cell?: SheetCellCtx | null;
  sheet: boolean;
  hide(): HidePolicy;
  assets: ReturnType<typeof editorAssets>;
  current(): boolean;
  /** Ready for paste/command execution (current, connected, and not composing). */
  available(): boolean;
  literal(): boolean;
  commit(text: string): void;
  stage(text: string): PendingEdit;
  snapshot(): ClipboardSnapshot;
  unchanged(snap: ClipboardSnapshot): boolean;
  apply(edit: Edit): void;
  insertLiteral(text: string): void;
}

/** One clipboard, paste, paste-as-link, paste-plain and empty-selection copy-ref
 * policy for both editors. Text updates delegate through the engine adapter;
 * outline and identity changes go through the document commands. */
export function editorClipboard(ctx: EditorClipboardAdapter) {
  const plainPaste = plainTextPaste();
  const clearRaw = plainPaste.clearRaw;
  const capturePlainPaste = () => {
    const before = ctx.snapshot();
    return {
      current: () => ctx.available() && before.hasFocus && ctx.unchanged(before) && ctx.snapshot().hasFocus,
      insert: (text: string) => ctx.insertLiteral(text),
    };
  };
  const insertOutline = (nodes: OutlineNode[], tag: string, asChildren = false) => {
    const host = node(ctx.id);
    if (!host || !ctx.available()) return;
    if (!fitsUnderDepthCap(depthOf(ctx.id) + (asChildren ? 1 : 0), nodes)) {
      pushToast(msg("editor-block-pasted-outline-is-too-deep"), "error"); return;
    }
    const rawAtPaste = ctx.snapshot().text, pageAtPaste = host.page;
    const owner = graphOwner(() => ctx.available() && ctx.snapshot().text === rawAtPaste
      && node(ctx.id)?.page === pageAtPaste);
    const insert = (lookup: PasteIdLookup | null) => {
      if (!lookup || !owner()) return;
      // One gesture (og-enter-family-1109): the text as typed and the pasted outline are written together,
      // once the kernel has answered; a refusal or a parser failure writes neither.
      const lastId = insertEditorOutline(ctx.id, nodes, ctx.stage(rawAtPaste), tag, { children: asChildren, hide: ctx.hide(), lookup,
        tooDeep: msg("editor-block-pasted-outline-is-too-deep"), refused: msg("editor-block-pasted-outline-was-refused") });
      if (!asChildren && lastId && node(lastId)) cellHost().runGridOutline(ctx.cell, () => startEditing(lastId, node(lastId).raw.length));
    };
    const prepared = lookupOutlinePasteIds(ctx.id, nodes);
    if (prepared instanceof Promise) void prepared.then(insert).catch(error => reportUiFailure("clipboard-association", error));
    else insert(prepared);
  };
  const pasteAsLink = async () => {
    const before = ctx.snapshot();
    const owner = graphOwner(() => ctx.available() && ctx.snapshot().text === before.text);
    let clipboard: string;
    try {
      const result = await readOwned(owner, readClipboardText());
      if (result.kind === "stale") return;
      clipboard = result.value;
    } catch {
      if (owner()) pushToast(msg("editor-block-couldn-t-read-the-clipboard"), "error");
      return;
    }
    const edit = pasteAsLinkEdit(before.text, before.from, before.to, clipboard, ctx.format());
    if (!edit) { pushToast(msg("editor-block-the-clipboard-doesn-t-hold-a-link-or-a-block-ref"), "warn"); return; }
    ctx.apply(edit);
  };
  const commands: Record<string, () => boolean> = {
    "editor/paste-as-link": () => { if (!ctx.available()) return false; void pasteAsLink(); return true; },
    "editor/paste-plain": () => { if (!ctx.available()) return false; plainPaste.request(capturePlainPaste); return true; },
  };
  const keydown = (e: EditorOriginalKey): boolean => {
    if (plainPaste.keydown(e, capturePlainPaste)) return e.defaultPrevented;
    const s = ctx.snapshot();
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && shortcutKey(e) === "c" && s.from === s.to) {
      ctx.commit(s.text); void copyBlockLink(ctx.id, "ref"); return true;
    }
    return false;
  };
  const paste = (e: ClipboardEvent): boolean => {
    const raw = plainPaste.consume();
    if (!ctx.available()) return true;
    const text = e.clipboardData?.getData("text/plain") ?? "";
    if (raw) { if (text) ctx.insertLiteral(text); return true; }
    // Claim companion path text synchronously; accept paths only from native ingress.
    const html = e.clipboardData?.getData("text/html") ?? "";
    const { eventFiles, ...flavors } = clipboardEventFlavors(e.clipboardData, text);
    if (flavors.hasFiles) {
      const before = ctx.snapshot();
      void ctx.assets.pasteClipboardFiles(eventFiles, flavors.canFallbackToText ? () => {
        if (ctx.unchanged(before)) pasteText(e, flavors.text, html, true);
      } : undefined);
      return true;
    }
    return pasteText(e, flavors.text, html, flavors.text !== text);
  };
  const pasteText = (e: ClipboardEvent, text: string, html: string, insertPlain: boolean): boolean => {
    const fmt = ctx.format(), s = ctx.snapshot(), source = s.text;
    const code = codeFenceOnly(source, fmt) !== null;
    const syntaxSensitive = ctx.literal() || ctx.sheet || calcSource(source) !== null || code
      || caretInFence(source, s.from, fmt) || caretOnOpeningFence(source, s.from, fmt)
      || caretInDisplayMath(source, s.from, fmt);
    const slot = peekClipboardPayload();
    if (!syntaxSensitive && slot && text !== "" && normalizeClipboardText(text) === normalizeClipboardText(slot.text)) {
      void readOwned(graphOwner(() => ctx.current()), pasteClipboardPayload(ctx.id, slot)).then(result => {
        if (result.kind === "stale") return;
        const lastId = result.value;
        if (lastId && node(lastId)) cellHost().runGridOutline(ctx.cell, () => startEditing(lastId, node(lastId).raw.length));
      }).catch(error => reportUiFailure("clipboard-association", error));
      return true;
    }
    if (slot && text !== "" && normalizeClipboardText(text) !== normalizeClipboardText(slot.text)) clearClipboardPayload();
    const grid = cellHost().structuralSheetPasteNode(text);
    if (grid) { insertOutline([grid], "sheet-outline-paste", true); return true; }
    const structured = syntaxSensitive ? null : structuredHtmlPaste(html, text, fmt);
    if (structured) {
      if (structured.inlineText !== null) ctx.insertLiteral(structured.inlineText);
      else insertOutline(structured.outline, "structured-paste");
      return true;
    }
    if (text.includes("\n")) {
      if (text.length > OUTLINE_MAX_SOURCE_CHARS) { pushToast(msg("editor-block-pasted-text-is-too-large"), "error"); return true; }
      const nodes = syntaxSensitive ? null : pastedPlainBlocks(text, fmt);
      if (nodes === null) ctx.insertLiteral(text);
      else if (nodes.length) insertOutline(nodes, "outline-paste");
      return true;
    }
    const url = text.trim();
    if (s.from !== s.to && isPasteableUrl(url) && !isPasteableUrl(source.slice(s.from, s.to))
      && !ctx.literal() && calcSource(source) === null && !code && !caretInFence(source, s.from, fmt) && !caretOnOpeningFence(source, s.from, fmt)) {
      ctx.apply(wrapLink(source, s.from, s.to, url, fmt)); return true;
    }
    const video = autoEmbedVideoLinks() ? videoInsertion(text) : null;
    if (video && s.from === s.to) { ctx.insertLiteral(video); return true; }
    // URI-only payloads and asynchronous recovery have no browser text default.
    if (insertPlain && text) { ctx.insertLiteral(text); return true; }
    ctx.assets.pasteImage(e);
    return false;
  };
  return { paste, keydown, commands, clearRaw, dispose: plainPaste.dispose };
}
