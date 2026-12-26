import { msg, t } from "../i18n";
import { ReferenceDisclosure } from "../components/ReferenceDisclosure";
// The left sidebar's Favorites list (family 22): one flat run of rows in
// pre-order, indented by depth. The visible index IS `data-row-index`, so a
// drop found by elementFromPoint needs no translation, and a label row and a
// favorite row drag on exactly the same terms.
import { For, Show, createEffect, createMemo, createResource, createSignal, on, onCleanup, type JSX } from "solid-js";
import { resolveBlockBatched, blockRefTarget } from "../resolveBatch";
import { changed } from "../changeKeys";
import { readOr } from "../interface";
import { authoredBlockExcerpt } from "../render/block";
import { formatForPage } from "../document";
import { openBlockRefContextMenu } from "../ui";
import { linkAuxClick, linkMouseDown, open as openAt, whereOf, type Where } from "../navigation";
import { fromRow } from "../names";
import {
  addFavoriteGroup, deleteFavoriteGroup, favoritesLayout, moveFavoriteRow,
  renameFavoriteGroup, setFavoriteRowCollapsed,
} from "../favorites";
import { type FavRow, dropPlace, groupName, isLabel, itemKind, placeOf, visibleRows } from "../favoritesLayout";
import { SidebarTitle } from "../render/SidebarTitle";
import { pushToast } from "../toasts";
import { pageIcon } from "../pageIconBatch";
import type { PageKind } from "../types";
import { beginRowReorderDrag, rowReorderClickSuppressed } from "../actions";
import { sidebarControlAt } from "../actions";
import "../styles/favorites.css";

/** Nesting step in px; also one pointer "step" right when choosing a depth. */
const INDENT_PX = 16;
/** Where a drag would drop now: beside the row `over`. */
const [dropTarget, setDropTarget] = createSignal<{ over: number; before: boolean } | null>(null);
const [dropDepth, setDropDepth] = createSignal(0);

/** Drag a row, over the drawn `rows`. Both it and the row under the pointer are
 *  held as rows, not places, so the list may change under the drag. Its depth is
 *  the one it was grabbed at plus one level per indent step the pointer moved. */
function startDrag(rows: () => FavRow[], { node: { row = NaN }, depth }: FavRow, event: PointerEvent) {
  if (sidebarControlAt(event.target)) return;
  let over = NaN;
  const place = (before: boolean, dx: number) => dropPlace(favoritesLayout(), rows(), row, over, before, depth + Math.round(dx / INDENT_PX));
  beginRowReorderDrag(event, "#sidebar-favorites-list .nav-page",
    (target) => {
      if (target) {
        over = rows()[target.index].node.row!;
        setDropDepth(place(target.before, target.dx)?.depth ?? 0);
      }
      setDropTarget(target && { over, before: target.before });
    },
    (target) => {
      const to = place(target.before, target.dx);
      if (to) moveFavoriteRow(row, to.parent, to.index);
    },
    // Touch and pen: hold still to pick a row up, move first and the list scrolls
    // (D-20261019-FT1, the Tabs list's gesture, GH #704). Mouse is unchanged.
    { touchHold: true });
}

/** A group's name. The field follows the group's name until the user types in
 *  it; what they type is saved when they leave it. If the group goes first,
 *  they are told. `held`: the list is moving the field, which is no leaving. */
function GroupName(props: { row: number; name: string; held: () => boolean; onTyping: (typing: boolean) => void }): JSX.Element {
  let field!: HTMLInputElement;
  let shown = "";
  createEffect(() => {
    if (field.value === shown) field.value = props.name;
    shown = props.name;
  });
  const save = () => {
    if (props.held()) return;
    if (field.value !== shown) renameFavoriteGroup(props.row, field.value);
    field.value = shown = props.name;
  };
  onCleanup(() => {
    props.onTyping(false);
    if (field.value !== shown && !placeOf(favoritesLayout(), props.row)) pushToast(msg("favorites-group-is-no-longer-there", { group: shown, name: field.value }), "error");
  });
  return <input data-typed="leave" ref={field} class="nav-fav-group-name" size={Math.max(props.name.length, 4)}
    aria-label={t("sidebar-favorites-rename-group", { groupName: props.name })}
    onFocus={() => props.onTyping(true)} onChange={save}
    onBlur={() => { save(); if (!props.held()) props.onTyping(false); }} />;
}

/** The favorites tree. `isActive` and `open` receive the favorite's stored name. Click opens, shift-click opens
 *  in the right sidebar, middle-click opens a new tab. */
export function SidebarFavorites(props: {
  isActive: (name: string) => boolean;
  open: (name: string, kind: PageKind, where: Exclude<Where, "tab"> | "context", point?: { x: number; y: number }) => void;
  onActiveNavigationComplete?: () => void;
}): JSX.Element {
  let list!: HTMLDivElement;
  /** The group whose name has the focus: it stays drawn when its group closes. */
  const [typing, setTyping] = createSignal<number>();
  const rows = createMemo(() => visibleRows(favoritesLayout(), typing()));
  const byRow = createMemo(() => new Map(rows().map((at) => [at.node.row, at])));
  // Moving an element takes its focus, so the field being typed in is noted
  // before the rows move (this memo) and focused again after (the effect).
  let held: { field: HTMLInputElement; caret: Parameters<HTMLInputElement["setSelectionRange"]> } | undefined;
  const order = createMemo(() => {
    const field = list?.ownerDocument.activeElement as HTMLInputElement | null;
    if (field?.matches(".nav-fav-group-name") && list.contains(field)) held = { field, caret: [field.selectionStart, field.selectionEnd, field.selectionDirection ?? undefined] };
    return rows().map((at) => at.node.row);
  });
  createEffect(on(order, () => {
    if (held?.field.isConnected && held.field.ownerDocument.activeElement !== held.field) {
      held.field.focus({ preventScroll: true });
      held.field.setSelectionRange(...held.caret);
    }
    held = undefined;
  }));
  return (
    <div id="sidebar-favorites-list" ref={list}>
      <For each={order()}>
        {(id, i) => {
          // A row keeps its page, block or group for life (`keepRows`); the rest of it changes.
          const row = createMemo<FavRow>((last) => byRow().get(id) ?? last!);
          const { target: name, blockId } = row().node;
          const [block] = createResource(
            () => blockId ? `${blockId}\0${changed(`block:${blockId}`)}` : null,
            () => resolveBlockBatched(blockId!),
          );
          const source = () => readOr(block, undefined, "favorite block");
          const dropping = () => !!dropTarget() && dropTarget()!.over === id;
          const rowClass = () => ({ "row-drop-before": dropping() && dropTarget()!.before, "row-drop-after": dropping() && !dropTarget()!.before });
          const style = () => ({
            "padding-inline-start": `${6 + row().depth * INDENT_PX}px`,
            ...(dropping() ? { "--fav-drop-indent": `${6 + dropDepth() * INDENT_PX}px` } : {}),
          });
          const toggle = (
            <Show when={row().node.children.length > 0} fallback={<span class="nav-fav-spacer" />}>
              <button type="button" class="nav-fav-group-toggle" aria-expanded={!row().node.collapsed}
                aria-label={row().node.collapsed ? t("sidebar-favorites-expand") : t("sidebar-favorites-collapse")}
                onClick={() => setFavoriteRowCollapsed(id!, !row().node.collapsed)}>
                <ReferenceDisclosure class="nav-toggle-caret" collapsed={!!row().node.collapsed} />
              </button>
            </Show>
          );
          if (isLabel(row().node)) return (
            <div class="nav-page nav-fav-group" data-row-index={i()} classList={rowClass()} style={style()}
              onPointerDown={(e) => startDrag(rows, row(), e)}>
              {toggle}
              <GroupName row={id!} name={groupName(row().node)} held={() => !!held} onTyping={(on) => setTyping((now) => on ? id : now === id ? undefined : now)} />
              {/* Deleting a group keeps its favorites (they move up), so no confirm. */}
              <button type="button" class="nav-fav-group-delete" title={t("sidebar-favorites-delete-this-group-what-it-holds-moves-up")}
                aria-label={t("sidebar-favorites-delete-group", { groupName: groupName(row().node) })} onClick={() => deleteFavoriteGroup(id!)}>×</button>
            </div>
          );
          const kind = itemKind(name ?? "");
          const title = () => blockId ? (source()?.blocks[0] ? authoredBlockExcerpt(source()!.blocks[0].raw, formatForPage(source()!.page)) : blockId) : name!;
          const open = (where: Exclude<Where, "tab"> | "context", point?: { x: number; y: number }) => {
            if (!blockId) { props.open(name!, kind, where, point); return; }
            const group = source();
            if (!group) return;
            const target = blockRefTarget(blockId, group);
            const route = { kind: "page" as const, ...fromRow({ name: target.page, pageKind: target.pageKind, path: target.path, block: target.uuid }) };
            if (where === "context" && point) openBlockRefContextMenu(point.x, point.y, target.uuid, target.page, target.pageKind, target.path);
            else if (where === "here" || where === "context") { openAt(route, "here"); props.onActiveNavigationComplete?.(); }
            else openAt(route, where);
          };
          return (
            <div class="nav-page" data-row-index={i()} classList={{ active: name !== null && props.isActive(name), ...rowClass() }}
              style={style()}
              onPointerDown={(e) => startDrag(rows, row(), e)}
              onMouseDown={linkMouseDown}
              onClick={(e) => {
                if (rowReorderClickSuppressed()) return;
                open(whereOf(e));
              }}
              onAuxClick={(e) => linkAuxClick(e, () => open("background"))}
              onContextMenu={(e) => {
                e.preventDefault();
                open("context", { x: e.clientX, y: e.clientY });
              }}
            >
              {toggle}
              {/* ⭐ via EmojiText: WebKitGTK's Skia COLRv1 path crashes painting a
                  raw color-emoji glyph on hardened libstdc++ (#29). */}
              <SidebarTitle icon={name ? pageIcon(name) || "⭐" : "⭐"} pageName={name ?? undefined} text={title()} fullTitle={title()} />
            </div>
          );
        }}
      </For>
      <button type="button" class="nav-fav-add-group" onClick={() => addFavoriteGroup()}>{t("sidebar-favorites-new-group")}</button>
    </div>
  );
}
