import { beginPageHeaderEdit, node, pageByName, prevVisible, type OutlineScope } from "../document";
import { startEditing } from "../editorController";
import { surfacePane } from "../actions";
import { isMac } from "../nativeChrome";
import { gridEntry, openGridTarget } from "../sheet";
import { moveCaretRow } from "./caretRows";
import { navigateJournalDown } from "./journalNavigation";

export interface VerticalNavigationCtx {
  id: string;
  surface: string;
  navigationSurface: string | null;
  scope: OutlineScope | null;
  embedExit: { hostBlockId: string; firstRoot(): string | undefined } | null;
  viewPrev(): string | null;
  viewNext(): string | null;
  text(): string;
  commit(raw: string): void;
  editor(): HTMLElement;
  current(editor: HTMLElement): boolean;
}

/** Cross-block vertical arrow transition shared by both editors: enters a grid
 * from above/below, exits an embed root to its host's predecessor, materializes
 * a page header on Up from the first root, or extends the journal feed on Down. */
export function navigateBlockVertical(
  forward: boolean,
  col: number,
  gridCol: number,
  ctx: VerticalNavigationCtx,
): boolean {
  const entry = forward ? gridEntry(ctx.id, "above", gridCol, ctx.surface) : null;
  if (entry) { ctx.commit(ctx.text()); openGridTarget(entry, ctx.navigationSurface ?? undefined); return true; }
  let target = forward ? ctx.viewNext() : ctx.viewPrev();
  const exiting = !forward && ctx.embedExit !== null && (!target || ctx.embedExit.firstRoot() === ctx.id);
  if (exiting) target = prevVisible(ctx.embedExit!.hostBlockId, null, "body");
  if (!forward && !target && !ctx.scope && surfacePane(ctx.surface) !== null
    && pageByName(node(ctx.id).page)?.roots[0] === ctx.id) target = beginPageHeaderEdit(node(ctx.id).page);
  const fromBelow = !forward && !exiting && target ? gridEntry(target, "below", gridCol, ctx.surface) : null;
  if (fromBelow) { ctx.commit(ctx.text()); openGridTarget(fromBelow, ctx.navigationSurface ?? undefined); return true; }
  if (target) {
    startEditing(target, { col, edge: forward ? "first" : "last" }, null, exiting ? null : ctx.navigationSurface);
    return true;
  }
  if (forward && !ctx.scope) {
    ctx.commit(ctx.text());
    void navigateJournalDown({ id: ctx.id, col, surface: ctx.navigationSurface, editor: ctx.editor(), current: ctx.current });
    return true;
  }
  return false;
}

/** Cross-block horizontal arrow transition shared by both editors. */
export function navigateBlockHorizontal(
  leave: "backward" | "forward",
  viewPrev: () => string | null,
  viewNext: () => string | null,
  navigationSurface: string | null,
): boolean {
  const forward = leave === "forward", target = forward ? viewNext() : viewPrev();
  if (!target) return false;
  startEditing(target, forward ? 0 : Number.MAX_SAFE_INTEGER, null, navigationSurface);
  return true;
}

/** The textarea editor's half of Ctrl+P / Ctrl+N: when the handler left the key alone (the caret is
 * not at the block's edge), macOS text fields move the caret themselves; elsewhere move one visual
 * row as Up/Down would and consume the key. */
export function ctrlArrowCaret(ta: HTMLTextAreaElement, { original: e, navigation: alias }: { original: KeyboardEvent; navigation: KeyboardEvent }): void {
  if (Object.is(alias, e) || isMac || e.defaultPrevented) return;
  moveCaretRow(ta, alias.key === "ArrowUp" ? -1 : 1);
  e.preventDefault();
}
