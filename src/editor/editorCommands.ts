import { blockHasFoldableBody, insertSiblingAfterSubtree, moveBlockFeed, moveItem, node, setCollapsed, withBlockMoving } from "../document";
import { cellOwner, selectBlock, selectBlockSubtree } from "../actions";
import { captureEditIntent, startEditing, type EditorSelection } from "../editorController";
import { commentFromEditor } from "../comments";
import { copyBlockLink } from "../components/blockLinkCopy";
import { noticeMoveOutOfView } from "../moveNotice";
import type { CollapseSurfaceApi } from "../render";
import type { RowHost } from "../render/block/embedRowHost";
import { editsLikeOutline } from "../sheet";
import { cycleMarkerSmart, insertLink, toggleInlineFormat, type Edit, type InlineFormat } from "../text";
import { workflow } from "../ui";
import { indentKeyIntent } from "./keyIntent";

const inlineFormats: Readonly<Record<string, InlineFormat>> = {
  "editor/bold": "bold", "editor/italics": "italic", "editor/strike-through": "strikethrough", "editor/highlight": "highlight",
};

/** One editing instance as the command table sees it, built once per editor. Engine
 * mechanics (IME, the DOM or CodeMirror selection, transactions) stay behind it. */
export type EditorCommandTarget = Omit<Parameters<typeof indentKeyIntent>[3], "surface"> & {
  surface: string;
  embedExit: { hostBlockId: string; hostSurface: string } | null;
  collapse: CollapseSurfaceApi | null;
  capture: boolean;
  /** This edit's editor, and no input-method composition is open. */
  ready(): boolean;
  /** This edit's editor. */
  current(): boolean;
  element(): HTMLElement;
  text(): string;
  selection(): EditorSelection;
  /** A whole-text replacement through the engine's formatting path. */
  edit(edit: Edit): void;
  softNewline(): void;
  closeCompletion(): void;
  /** The selection's active end is on the text's first (-1) or last (1) visual row. */
  atEdge(dir: -1 | 1): boolean;
  /** Puts `selection` back after a move: at once, then again once the frame after it has run. */
  restoreMoved(selection: EditorSelection): (settled: boolean) => void;
};

/** What each configured editor command does, defined once for both editors. A
 * command returns false to leave the key to the engine's native handling. */
export function editorCommandTable(t: EditorCommandTarget): Record<string, () => boolean> {
  const editSurface = () => t.surface.startsWith("embed:") ? t.surface : null;
  // Where this row sits: a whole-block embed's root row stands for its host.
  const position = (): RowHost => t.rowHost?.(t.id) ?? { id: t.id, scope: t.scope, surface: t.surface };
  const publish = () => t.commit(t.text());
  const format = (edit: (text: string, s: EditorSelection) => Edit) => { t.edit(edit(t.text(), t.selection())); return true; };
  const select = (pick: typeof selectBlock) => { publish(); const row = position(); pick(row.id, row.scope, row.surface); return true; };
  const move = (dir: -1 | 1) => {
    const s = t.selection(), { id, scope } = position(), restore = t.restoreMoved(s), win = t.element().ownerDocument.defaultView!;
    publish();
    void withBlockMoving(node(id)?.page ?? "", async () => {
      startEditing(t.id, s, null, editSurface());
      const intentIsCurrent = captureEditIntent();
      // A sibling reorder happens synchronously and keeps this editor: restore it in
      // the same gesture, since waiting a frame lets Android dismiss the IME.
      const moving = scope && !scope.navOnly ? moveItem(id, dir) : moveBlockFeed(id, dir);
      if (intentIsCurrent()) restore(false);
      const moved = await moving;
      // GH #641: a move this surface cannot show says where the block went.
      if (t.current() && moved !== false && moved !== "none") noticeMoveOutOfView(id, scope);
      await new Promise<void>(resolve => win.requestAnimationFrame(() => resolve()));
      if (intentIsCurrent()) restore(true);
    }).catch(() => console.error("Block move failed"));
    return true;
  };
  const collapse = (value: boolean) => {
    if (!t.collapse) setCollapsed(t.id, value);
    else if (blockHasFoldableBody(t.id)) {
      const current = t.collapse.collapsed(t.id, node(t.id).collapsed);
      if (current !== value) t.collapse.toggle(t.id, current);
    }
    return true;
  };
  const commands: Record<string, () => boolean> = {
    ...Object.fromEntries(Object.entries(inlineFormats).map(([id, kind]) => [id, () =>
      format((text, s) => toggleInlineFormat(text, s.start, s.end, t.format(), kind, s.direction))])),
    "editor/insert-link": () => format((text, s) => insertLink(text, s.start, s.end, t.format())),
    "editor/cycle-todo": () => format((text, s) => {
      const { raw, delta } = cycleMarkerSmart(text, workflow(), t.format()), caret = Math.max(0, Math.min(raw.length, s.start + delta));
      return { text: raw, start: caret, end: caret };
    }),
    // Margin dialogue. The capture window shows one block, so there it does nothing.
    "editor/comment": () => {
      if (t.capture) return true;
      const s = t.selection();
      t.closeCompletion();
      commentFromEditor(t.id, { value: t.text(), selectionStart: s.start, selectionEnd: s.end }, t.commit, t.surface,
        t.cell && editsLikeOutline(t.cell) ? cellOwner(t.cell) : null);
      return true;
    },
    // GH #279: the embed twin of Mod+C; with a text selection the platform's copy runs.
    "editor/copy-embed": () => {
      const s = t.selection();
      if (s.start !== s.end) return false;
      publish(); void copyBlockLink(t.id, "embed"); return true;
    },
    // GH #262: the first press selects the text natively; with all of it selected, the subtree.
    "editor/select-all": () => { const s = t.selection(); return s.start === 0 && s.end === t.text().length && select(selectBlockSubtree); },
    "editor/select-block-up": () => t.atEdge(-1) && select(selectBlock),
    "editor/select-block-down": () => t.atEdge(1) && select(selectBlock),
    "editor/select-embedding-block": () => {
      if (!t.embedExit) return false;
      publish();
      // Selection belongs to the embed's containing outline (a nested embed's host included).
      const host = t.element().closest(".embed-block, .embed-page")?.closest<HTMLElement>(".ls-block");
      selectBlock(t.embedExit.hostBlockId, null, t.embedExit.hostSurface);
      host?.querySelector<HTMLElement>(":scope > .block-main")?.scrollIntoView?.({ block: "nearest" });
      return true;
    },
    "editor/move-block-up": () => move(-1),
    "editor/move-block-down": () => move(1),
    "editor/collapse": () => collapse(true),
    "editor/expand": () => collapse(false),
    "editor/indent": () => indentKeyIntent(false, t.text(), t.selection(), { ...t, surface: editSurface() }),
    "editor/outdent": () => indentKeyIntent(true, t.text(), t.selection(), { ...t, surface: editSurface() }),
    "editor/new-sibling-after-subtree": () => {
      const id = insertSiblingAfterSubtree(t.id, publish, t.scope?.forceExpandedRoot === t.id);
      if (id) startEditing(id, 0, null, editSurface());
      return true;
    },
    "editor/soft-newline": () => { t.softNewline(); return true; },
  };
  return Object.fromEntries(Object.entries(commands).map(([id, run]) => [id, () => t.ready() && run()]));
}
