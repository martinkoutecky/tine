import { PAGE_ICON_PROPERTIES } from "../graphConfigDefaults.gen";
import { markPageSeenNow, seenAvailable, seenIdentityOf } from "../seen/seenState";
import { pageIconPropertyInUse, readPageIconProperty } from "../pageIconBatch";
import { Rich } from "../i18n/Rich";
import { openRouteInNewWindow, workspaceWindowsSupported } from "../workspaceWindows";
import { reportUiFailure } from "../uiFailure";
import { For, Show, Switch, Match, createEffect, createMemo, createSignal, on, onCleanup, type JSX } from "solid-js";
import { contextMenu, closeContextMenu, isFavorite, toggleFavorite, openPageProps, openBlockProps, openExportModal, openPdfExport, type ContextMenuAction, type SheetCellRemoveCtx, pageActions } from "../ui";
import { isMobilePlatform } from "../nativeChrome";
import { touchPrimary } from "../inputCapability";
import { pushToast } from "../toasts";
import { bindingOwner, graphOwner, ownedWhen, readOwned, writeOwned } from "../owned";
import { graphMeta, setJournalTemplate } from "../graphSession";
import { fromFile, fromRow, isGuide, matches } from "../names";
import { current as currentRouter, open, removePageTargetAcrossPanes } from "../navigation";
import { type PageTarget } from "../navigation/leaf";
import { backend } from "../interface";
import { carryDay } from "./carry";
import { sharesPageName } from "../conflictQueue";
import { journalClock } from "../journal";
import { BLOCK_COLOR_NAMES, BLOCK_COLOR_SWATCH } from "../blockColors";
import { blockSubtreeMarkdown, deleteBlock, withUndoUnit, setBlockProperty, setPageProperty, toggleOwnNumberedList, isOwnNumberedList, blockProperty, blockWritable, setCollapsedTrees, flushPage, deletePage, restoreTodayJournalInFeed, reportPageLoadRefusal, blockPageReadOnly, loadedDayDestination, loadedPage, buildClipboardPayload, insertOutlineBefore, liveWriteTarget, blockExternalId, isConflicted, pageEditable, pageInstanceGeneration, pageReadOnly, threadRootOf, node as docNode, startEditing } from "../document";
import { deleteSelection, commandTargetIds, hasSelection, selectedIds, selectionClaim, selectionGesture, selectionMarkdown, setSelectionHeading, menuTargetIds } from "./selection";
import { markCommandConsumer, menuSection, menuSectionItems, runCommand, type MenuActionItem, type MenuSectionRenderer } from "./commandRegistry";
markCommandConsumer();
import { imeOwnsKey } from "../base/shortcutKey";
import { focusOnMount } from "./focusOnMount";
import { copyBlockOutline, writeClipboardText } from "./clipboard";
import { registerTransientLayer } from "./transientLayers";
import { renameDestination } from "../renameRefusal";
import { createNamedResolution } from "../nameIndex";
import { favoriteBlock, favoritesPageShown, isFavoriteBlock, isFavoritesPage, unfavoriteBlock, writeFavoritesToConfig } from "../favorites";
import { t, msg, render as renderUiText, type UiText, type Msg } from "../i18n";
import { commentMarginHidden, copyStripCollapsed, cssInterfaceZoom } from "../prefs/state";
import { cutBlocks } from "./cut";
import { copyBlockLink, copyTineLink } from "./blockLinkCopy";
import type { PageKind } from "../types";
import { isHTMLElementNode, newResizeObserver, requestFrame, viewportOf, windowOf } from "../windowRealm";
import { isRtlContext } from "../base/dom";
import { holdFloating } from "./floating";

function reportCopy(write: Promise<void>, okMsg: Msg): void {
  void write.then(() => pushToast(okMsg, "success"))
    .catch(() => pushToast(msg("context-menu-ui-couldn-t-copy-clipboard-write-failed"), "error"));
}

// Right-click context menu. Universal over its target: a block (full editing
// menu — colors, headings, open/copy/cut, collapse, numbered list) or a page
// reference (open / open in sidebar / new tab / copy ref). The target is
// whatever you right-clicked, so right-clicking a [[page]] acts on the page,
// not the block that contains it.
/** Viewport-clamped placement for a menu opened at (x, y). Opens DOWN from the
 *  cursor by default; opens UP (bottom anchored at the cursor) when opening down
 *  would overflow the bottom edge; clamps to the window when the menu is larger
 *  than the viewport in either axis. Pure so the flip logic is unit-testable
 *  (the DOM can't lay out in jsdom). `margin` keeps a small gap from the edge. */
export function placeContextMenu(
  x: number,
  y: number,
  w: number,
  h: number,
  vw: number,
  vh: number,
  margin = 6,
): { left: number; top: number } {
  const left = Math.max(margin, Math.min(x, vw - w - margin));
  let top = y + h > vh - margin ? y - h : y;
  if (top < margin) top = margin;
  return { left, top };
}

/** Which side a submenu opens on, once the parent menu itself has been placed.
 *  Right by default; left when the right side would leave the window; `over`
 *  (overlaying its own menu) when the viewport is too narrow for the pair, the
 *  phone case (GH #471). Pure, because jsdom cannot lay out. */
export function placeSubmenu(
  menuLeft: number,
  menuWidth: number,
  submenuWidth: number,
  vw: number,
  margin = 6,
  rtl = false,
): "right" | "left" | "over" {
  if (rtl && menuLeft - submenuWidth >= margin) return "left";
  if (menuLeft + menuWidth + submenuWidth <= vw - margin) return "right";
  if (menuLeft - submenuWidth >= margin) return "left";
  return "over";
}

export function ContextMenu(): JSX.Element {
  const close = (restoreFocus = true) => {
    const current = contextMenu();
    const owner = current?.kind === "page" ? current.focusOwner : undefined;
    closeContextMenu();
    if (restoreFocus && owner) {
      queueMicrotask(() => {
        if (!contextMenu() && owner.isConnected) owner.focus();
      });
    }
  };
  let menuEl: HTMLDivElement | undefined;
  const [place, setPlace] = createSignal<{ left: number; top: number } | null>(null);

  // Viewport-aware placement. The menu opens at the click point, but a tall menu
  // opened low (e.g. "Delete namespace" near the sidebar bottom, GH nit) would
  // spill past the bottom edge and clip its own items out of reach. After it
  // renders, measure it and open UPWARD when there isn't room below (anchoring its
  // bottom at the cursor), and clamp horizontally, so every item stays on-screen.
  // A menu taller than the window scrolls instead (`data-tall`, fitWindow.css).
  // Submenus are `position:fixed` flyouts, so they move no row and no scroller
  // clips them. Applies to every menu kind, and again when the window or the menu
  // changes size. Hidden for the one frame before measurement to avoid a visible
  // jump.
  createEffect(() => {
    const cm = contextMenu();
    setPlace(null);
    if (!cm) return;
    const { x, y } = cm;
    let observer: ResizeObserver | null = null;
    let stopResize: (() => void) | undefined;
    let submenuHolds: (() => void)[] = [];
    const releaseSubmenus = () => submenuHolds.splice(0).forEach((stop) => stop());
    const apply = () => {
      const el = menuEl;
      if (!el || contextMenu() !== cm) return;
      const viewport = viewportOf(el);
      // Rects are viewport pixels; CSS positions are pre-zoom pixels (Android, iOS).
      const zoom = cssInterfaceZoom();
      const bottom = viewport.visual ? viewport.visual.offsetTop + viewport.visual.height : viewport.height;
      const submenus = [...el.querySelectorAll<HTMLElement>(".ctx-submenu-menu")];
      const scrolled = el.scrollTop;
      el.removeAttribute("data-tall");
      el.toggleAttribute("data-tall", el.getBoundingClientRect().height > bottom - 12);
      el.scrollTop = scrolled;
      const r = el.getBoundingClientRect();
      const placed = placeContextMenu(x, y, r.width, r.height, viewport.width, bottom);
      setPlace({ left: placed.left / zoom, top: placed.top / zoom });
      // Submenus are laid out but hidden by `visibility`, so they are measurable
      // here (GH #471). One side for the whole menu: sibling submenus opening
      // opposite ways would be worse than either.
      const widest = Math.max(0, ...submenus.map((sub) => sub.getBoundingClientRect().width));
      const side = placeSubmenu(placed.left, r.width, widest, viewport.width, 6, isRtlContext(el));
      el.dataset.submenuSide = side;
      releaseSubmenus();
      submenuHolds = submenus.map((sub) =>
        holdFloating(sub, { anchor: sub.parentElement!, beside: side === "over" ? "below" : side }));
    };
    // A submenu is never open away from its row: when a row is added, removed, rewritten or changes
    // height under an open menu, every submenu shuts until a row is used again (`data-shut`).
    let stopRows: (() => void) | undefined;
    const watchRows = (el: HTMLElement) => {
      const heights = () => [...el.children].map((row) => (row as HTMLElement).offsetHeight).join();
      let measured = "";
      const sizes = newResizeObserver(el, () => { if (heights() !== measured) shut(); });
      const observeRows = () => {
        measured = heights();
        for (const row of el.children) sizes?.observe(row);
      };
      const shut = () => {
        for (const row of el.querySelectorAll(".ctx-submenu")) row.setAttribute("data-shut", "");
        apply();
        observeRows();
      };
      const content = new (windowOf(el) as Window & typeof globalThis).MutationObserver((records) => {
        const inSubmenu = ({ target }: MutationRecord) =>
          (target.nodeType === 1 ? target as Element : target.parentElement)?.closest(".ctx-submenu-menu");
        if (!records.every(inSubmenu)) shut();
      });
      content.observe(el, { childList: true, characterData: true, subtree: true });
      const used = (event: Event) =>
        (event.target as Element).closest(".ctx-submenu")?.removeAttribute("data-shut");
      const uses = ["pointermove", "pointerdown", "focusin", "keydown"];
      uses.forEach((type) => el.addEventListener(type, used));
      observeRows();
      stopRows = () => {
        content.disconnect();
        sizes?.disconnect();
        uses.forEach((type) => el.removeEventListener(type, used));
      };
    };
    requestFrame(menuEl, () => {
      const el = menuEl;
      if (!el || contextMenu() !== cm) return;
      apply();
      watchRows(el);
      observer = newResizeObserver(el, apply);
      observer?.observe(el);
      const win = windowOf(el);
      win.addEventListener("resize", apply);
      stopResize = () => win.removeEventListener("resize", apply);
      if (cm.kind === "page") {
        el.querySelector<HTMLButtonElement>('[role="menuitem"]:not(:disabled)')?.focus();
      }
    });
    onCleanup(() => {
      observer?.disconnect();
      stopResize?.();
      stopRows?.();
      releaseSubmenus();
    });
  });
  createEffect(() => {
    const cm = contextMenu();
    if (!cm) return;
    const unregister = registerTransientLayer({
      id: "context-menu",
      root: () => menuEl ?? null,
      trigger: cm.kind === "page" && cm.focusOwner ? () => cm.focusOwner ?? null : undefined,
      dismiss: () => {
        const inline = menuEl?.querySelector<HTMLInputElement>(".ctx-template-name, .ctx-rename-name");
        if (inline) { inline.dispatchEvent(new Event("tine-dismiss-inline")); return true; }
        close();
        return true;
      },
    });
    onCleanup(unregister);
  });

  return (
    <Show when={contextMenu()}>
      {(m) => (
        <div class="ctx-overlay" onClick={() => close()} onContextMenu={(e) => { e.preventDefault(); close(); }}>
          <div
            ref={menuEl}
            class="ctx-menu"
            role={m().kind === "page" ? "menu" : undefined}
            aria-label={m().kind === "page" ? t("context-menu-ui-page-actions") : undefined}
            style={{
              left: `${place()?.left ?? m().x}px`,
              top: `${place()?.top ?? m().y}px`,
              visibility: place() ? "visible" : "hidden",
            }}
            onClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => {
              // Read the live signal, not `m()`: an inline field's Enter can
              // close the menu before this bubbled keydown arrives, and the
              // disposed <Show> accessor then throws a stale read.
              if (contextMenu()?.kind !== "page" || !menuEl) return;
              handlePageMenuKeyDown(e, menuEl, () => close());
            }}
          >
            <Switch>
              <Match when={m().kind === "block"}>
                <BlockMenu id={(m() as { blockId: string }).blockId} x={m().x} y={m().y} close={close} />
              </Match>
              <Match when={m().kind === "blockref"}>
                <BlockRefMenu
                  uuid={(m() as { uuid: string }).uuid}
                  page={(m() as { page: string }).page}
                  pageKind={(m() as { pageKind: "journal" | "page" }).pageKind}
                  path={(m() as { path?: string }).path}
                  occurrence={(m() as { occurrence?: unknown }).occurrence}
                  close={close}
                />
              </Match>
              <Match when={m().kind === "sheet-cell"}>
                <SheetCellMenu
                  id={(m() as { blockId: string }).blockId}
                  surfaceId={(m() as { surfaceId?: string }).surfaceId}
                  remove={(m() as { remove?: SheetCellRemoveCtx }).remove}
                  close={close}
                />
              </Match>
              <Match when={m().kind === "page"}>
                <Show when={m()} keyed>
                  {(page) => <PageMenu
                    name={(page as { name: string }).name}
                    pageKind={(page as { pageKind: "journal" | "page" }).pageKind}
                    path={(page as { path?: string }).path}
                    written={page.kind === "page" && page.written ? page.name : undefined}
                    fileActions={(page as { fileActions?: boolean }).fileActions ?? false}
                    x={page.x}
                    y={page.y}
                    close={close}
                  />}
                </Show>
              </Match>
              <Match when={m().kind === "sheet"}>
                {(() => {
                  const SheetSection = menuSection("sheet") as MenuSectionRenderer | undefined;
                  return SheetSection ? <SheetSection {...m()} close={close} /> : null;
                })()}
              </Match>
              <Match when={m().kind === "action-menu"}>
                <ActionMenu items={(m() as { items: readonly ContextMenuAction[] }).items} close={close} />
              </Match>
            </Switch>
          </div>
        </div>
      )}
    </Show>
  );
}

function pageMenuItems(menu: HTMLElement): HTMLButtonElement[] {
  return [...menu.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')]
    .filter((item) => !item.disabled && item.getAttribute("aria-disabled") !== "true");
}

function handlePageMenuKeyDown(
  event: KeyboardEvent,
  menu: HTMLElement,
  close: () => void,
) {
  const target = isHTMLElementNode(event.target) ? event.target : null;
  // The inline rename field owns ordinary text-editing keys. Its first Escape
  // is a separate transient rung and remounts/focuses the rename menu item.
  if (target?.closest(".ctx-rename-form")) return;
  if (event.key === "Escape") {
    event.preventDefault();
    close();
    return;
  }
  const items = pageMenuItems(menu);
  if (!items.length) return;
  const current = items.indexOf(menu.ownerDocument.activeElement as HTMLButtonElement);
  let next: number | null = null;
  if (event.key === "ArrowDown") next = current < 0 ? 0 : (current + 1) % items.length;
  else if (event.key === "ArrowUp") next = current < 0 ? items.length - 1 : (current - 1 + items.length) % items.length;
  else if (event.key === "Home") next = 0;
  else if (event.key === "End") next = items.length - 1;
  if (next == null) return;
  event.preventDefault();
  items[next].focus();
}

function ActionMenu(props: { items: readonly ContextMenuAction[]; close: () => void }): JSX.Element {
  const run = (item: ContextMenuAction) => {
    if (item.disabled) return;
    item.run?.();
    props.close();
  };

  return (
    <For each={props.items}>
      {(item) => (
        <Show
          when={item.children?.length}
          fallback={
            <div
              class="ctx-item"
              classList={{ "ctx-disabled": !!item.disabled, danger: !!item.danger }}
              onClick={() => run(item)}
            >
              {item.label}
            </div>
          }
        >
          <div class="ctx-item ctx-submenu" classList={{ "ctx-disabled": !!item.disabled }}>
            <span>{item.label}</span>
            <div class="ctx-submenu-menu">
              <For each={item.children ?? []}>
                {(child) => (
                  <div
                    class="ctx-item"
                    classList={{ "ctx-disabled": !!child.disabled, danger: !!child.danger }}
                    onClick={() => run(child)}
                  >
                    {child.label}
                  </div>
                )}
              </For>
            </div>
          </div>
        </Show>
      )}
    </For>
  );
}

/** "Show children as → Outline / Grid / Table" — flips the block's `tine.view` so its
 *  child bullets render as a sheet (or back to an outline). Shared by the plain-bullet
 *  BlockMenu and the in-sheet SheetCellMenu so both entry points behave identically. */
function ShowChildrenAsSubmenu(props: { id: string; act: MenuAct }): JSX.Element {
  const view = () => blockProperty(props.id, "tine.view") ?? "outline";
  const setView = (next: "outline" | "grid" | "table") =>
    props.act(() => { setBlockProperty(props.id, "tine.view", next === "outline" ? null : next); });
  const label = (view: "outline" | "grid" | "table", active: boolean) => t("context-menu-child-view", { view, active: active ? "yes" : "no" });
  return (
    <div class="ctx-item ctx-submenu">
      <span>{t("context-menu-ui-show-children-as")}</span>
      <div class="ctx-submenu-menu">
        <div class="ctx-item" onClick={() => setView("outline")}>{label("outline", view() === "outline")}</div>
        <div class="ctx-item" onClick={() => setView("grid")}>{label("grid", view() === "grid")}</div>
        <div class="ctx-item" onClick={() => setView("table")}>{label("table", view() === "table")}</div>
      </div>
    </div>
  );
}

/** Runs one menu entry and closes the menu. */
type MenuAct = (run: () => void) => void;
/** An entry's action on what its menu opened on: it runs there, or says why not. */
type MenuGuard = (run: () => void) => () => void;

interface MenuAction {
  id?: string;
  label: Msg;
  run?: () => void;
  danger?: boolean;
  children?: MenuAction[];
}

/** Reuses the existing hover/touch submenu and viewport placement. */
function CopyAsSubmenu(props: { items: MenuAction[]; page?: boolean; close: () => void }): JSX.Element {
  return <div class="ctx-item ctx-submenu" role="menuitem" tabIndex={-1} aria-haspopup="menu"
    data-page-action-id={props.page ? "copy-as" : undefined}>
    <span>{t("context-menu-ui-copy-as")} ▸</span>
    <div class="ctx-submenu-menu" role="menu">
      <For each={props.items}>{item => <button type="button" class="ctx-item ctx-page-item" role="menuitem" tabIndex={-1}
        data-page-action-id={props.page ? item.id : undefined}
        onClick={() => { item.run?.(); props.close(); }}>{renderUiText(item.label)}</button>}</For>
    </div>
  </div>;
}

function BlockMenu(props: { id: string; x: number; y: number; close: () => void }): JSX.Element {
  // The block, the selection and whether the block stood for all of it are fixed as the menu opens, and asked again
  // at each click: an outside change can have put another block under the same key. A new selection closes the menu.
  const opened = createMemo(on(() => props.id, id => {
    const target = liveWriteTarget(id), gesture = selectionGesture(), selected = hasSelection(), multi = menuTargetIds(id).length > 1;
    const one: MenuGuard = run => () => { if (target()) run(); };
    const chosen: MenuGuard = run => () => {
      if (selectionGesture() === gesture && hasSelection()) run();
      else pushToast(msg("document-block-changed"), "error");
    };
    // A heading command applies to the active selection when there is one (GH #240).
    return { target, multi, one, all: multi ? chosen : one, heading: selected ? chosen : one };
  }));
  createEffect(on(selectionGesture, () => { if (hasSelection()) props.close(); }, { defer: true }));
  const act: MenuAct = run => { opened().one(run)(); props.close(); };
  const setHeading = (state: Parameters<typeof setSelectionHeading>[1]) => {
    opened().heading(() => { setSelectionHeading(props.id, state); })();
    props.close();
  };
  // Margin dialogue: words selected in this block's rendered text when the menu
  // opened (the menu's own focus change can clear the DOM selection later).
  const commentSelection = runCommand("comment/capture-rendered-selection", props.id) ?? null;
  const hasChildren = () => (docNode(props.id)?.children.length ?? 0) > 0;
  const readOnly = () => blockPageReadOnly(props.id);
  const headingsWritable = () => commandTargetIds(false, props.id).every(blockWritable);
  return (
    <>
      <Show when={!readOnly()}>
        {/* Color row */}
        <ColorPalette id={props.id} act={act} />
      </Show>

      <Show when={headingsWritable()}>
        {/* Heading row */}
        <div class="ctx-row ctx-headings">
          <button class="ctx-h" title={t("context-menu-ui-automatic-heading")} onClick={() => setHeading(true)}>{t("context-menu-ui-auto")}</button>
          <For each={[1, 2, 3, 4, 5, 6]}>
            {(h) => (
              <button class="ctx-h" title={t("context-menu-ui-heading", { h: h })} onClick={() => setHeading(h)}>
                H{h}
              </button>
            )}
          </For>
          <button class="ctx-h" title={t("context-menu-ui-remove-heading")} onClick={() => setHeading(null)}>
            ⌫
          </button>
        </div>
      </Show>

      <Show when={!readOnly() || headingsWritable()}><div class="ctx-sep" /></Show>

      <For each={blockActions(props.id, props.x, props.y, opened(), commentSelection)}>
        {(it) => (
          <div
            class="ctx-item"
            classList={{ danger: !!it.danger }}
            onClick={() => { it.run?.(); props.close(); }}
          >
            {renderUiText(it.label)}
          </div>
        )}
      </For>

      {/* Turn a plain outline into a grid/table in place. Only meaningful when the
          block actually has children to lay out. */}
      <Show when={hasChildren() && !readOnly()}>
        <div class="ctx-sep" />
        <ShowChildrenAsSubmenu id={props.id} act={act} />
      </Show>

      <div class="ctx-sep" />
      <MakeTemplate id={props.id} target={opened().target} close={props.close} />
    </>
  );
}

function ColorPalette(props: { id: string; act: MenuAct }): JSX.Element {
  return (
    <div class="ctx-row ctx-colors">
      <button
        class="ctx-color ctx-color-none"
        title={t("context-menu-ui-no-background")}
        onClick={() => props.act(() => { setBlockProperty(props.id, "background-color", null); })}
      >
        ✕
      </button>
      <For each={BLOCK_COLOR_NAMES}>
        {(c) => (
          <button
            class="ctx-color"
            title={c}
            style={{ background: BLOCK_COLOR_SWATCH[c] }}
            onClick={() => props.act(() => { setBlockProperty(props.id, "background-color", blockProperty(props.id, "background-color") === c ? null : c); })}
          />
        )}
      </For>
    </div>
  );
}

function SheetCellMenu(props: { id: string; surfaceId?: string; remove?: SheetCellRemoveCtx; close: () => void }): JSX.Element {
  const canDeleteRow = () => !!props.remove?.rowId && !!docNode(props.remove.rowId);
  const canDeleteColumn = () =>
    props.remove?.gridId != null && props.remove?.col != null && !!docNode(props.remove.gridId);
  const deleteRow = () => {
    const rowId = props.remove?.rowId;
    if (rowId && docNode(rowId)) deleteBlock(rowId);
    props.close();
  };
  const deleteColumnHere = () => {
    const { gridId, col } = props.remove ?? {};
    if (gridId != null && col != null) runCommand("sheet/delete-column", gridId, col);
    props.close();
  };
  const addChild = () => {
    runCommand("sheet/add-cell-child", props.id, props.surfaceId);
    props.close();
  };

  const act: MenuAct = run => { run(); props.close(); };

  return (
    <>
      <ColorPalette id={props.id} act={act} />
      <div class="ctx-sep" />
      <ShowChildrenAsSubmenu id={props.id} act={act} />
      <div
        class="ctx-item"
        onClick={addChild}
      >{t("context-menu-ui-add-child-bullet")}</div>
      <div
        class="ctx-item"
        onClick={() => {
          open(props.id);
          props.close();
        }}
      >{t("context-menu-ui-zoom-into-cell")}</div>
      <Show when={canDeleteRow() || canDeleteColumn()}>
        <div class="ctx-sep" />
        <Show when={canDeleteRow()}>
          <div class="ctx-item danger" onClick={deleteRow}>{t("context-menu-ui-delete-row")}</div>
        </Show>
        <Show when={canDeleteColumn()}>
          <div class="ctx-item danger" onClick={deleteColumnHere}>{t("context-menu-ui-delete-column")}</div>
        </Show>
      </Show>
    </>
  );
}

// Right-click (touch: long-press) menu for an INLINE block ref `((uuid))`. Most
// items act on the referenced (target) block: open it in the sidebar, jump to it,
// or copy a ref/embed. Edit link and Remove reference act on this one occurrence
// in the containing block (GH #417; OG `delete-current-ref!`), as do Replace with
// text / Replace with embed (OG `replace-ref-with-text!` / `-embed!`).
function BlockRefMenu(props: {
  uuid: string;
  page: string;
  pageKind: "journal" | "page";
  path?: string;
  occurrence?: unknown;
  close: () => void;
}): JSX.Element {
  const o = props.occurrence;
  const block = () => fromRow({ name: props.page, pageKind: props.pageKind, path: props.path, block: props.uuid });
  const items = [
    { label: msg("context-menu-ui-open-in-sidebar"), run: () => open(block(), "sidebar") },
    { label: msg("context-menu-ui-go-to-block"), run: () => open(block(), "here", { show: "in-page" }) },
    { label: msg("context-menu-ui-copy-link"), run: () => void copyTineLink({ blockUuid: props.uuid }) },
    {
      label: msg("context-menu-ui-copy-block-ref"),
      run: () => reportCopy(writeClipboardText(`((${props.uuid}))`), msg("context-menu-ui-copied-block-ref")),
    },
    {
      label: msg("context-menu-ui-copy-block-embed"),
      run: () => reportCopy(writeClipboardText(`{{embed ((${props.uuid}))}}`), msg("context-menu-ui-copied-block-embed")),
    },
    ...menuSectionItems("block-ref-occurrence", { occurrence: o, uuid: props.uuid }),
  ];
  return (
    <For each={items}>
      {(it) => (
        <div class="ctx-item" onClick={() => { it.run(); props.close(); }}>
          {renderUiText(it.label)}
        </div>
      )}
    </For>
  );
}

// "Make a template" — mirrors OG Logseq: a context-menu action that expands into
// an inline name field (+ an "Include parent block" toggle when the block has
// children), and on submit marks the block with `template:: <name>`. The block
// stays where it is; that property is the template. Insert it later via `/<name>`.
function MakeTemplate(props: { id: string; target: () => string | null; close: () => void }): JSX.Element {
  const [editing, setEditing] = createSignal(false);
  const [name, setName] = createSignal("");
  // OG default: the toggle starts ON when the block has children — the named
  // block is inserted together with its children. Off → `template-including-parent::
  // false` (only the children are inserted; the block is just the template's label).
  const [includeParent, setIncludeParent] = createSignal(true);
  const hasChildren = () => (docNode(props.id)?.children.length ?? 0) > 0;

  const submit = async () => {
    const title = name().trim();
    if (!title) return;
    // The menu can close or be replaced while the name inventory is read, and
    // `props` then reads through a retired `Match` accessor (it throws, or names
    // another block). Everything the submission needs is captured here (I-20).
    const { id, target, close } = props;
    const asksToOmitParent = hasChildren() && !includeParent();
    const owner = bindingOwner();
    let existing;
    try {
      existing = await readOwned(owner, backend().listTemplateNames());
    } catch (error) {
      if (owner()) reportUiFailure("template-read", error);
      return;
    }
    if (existing.kind === "stale") return;
    if (existing.value.some((name) => name.toLowerCase() === title.toLowerCase())) {
      pushToast(msg("context-menu-ui-a-template-named-already-exists", { title: title }), "error");
      return;
    }
    if (!target()) return close();
    // A permission/read-only change can land while the name read is pending.
    if (!blockWritable(id)) {
      reportUiFailure("template-write", "read-only");
      return;
    }
    setBlockProperty(id, "template", title);
    if (asksToOmitParent) {
      setBlockProperty(id, "template-including-parent", "false");
    }
    pushToast(msg("context-menu-ui-template-created", { title: title }), "success");
    close();
  };

  return (
    <Show
      when={editing()}
      fallback={
        <div class="ctx-item" onClick={(e) => { e.stopPropagation(); setEditing(true); }}>{t("context-menu-ui-make-a-template")}</div>
      }
    >
      <div class="ctx-template-form">
        <input
          class="ctx-template-name"
          ref={(el) => { el.addEventListener("tine-dismiss-inline", () => setEditing(false), { once: true }); focusOnMount(el); }}
          placeholder={t("context-menu-ui-template-name")}
          value={name()}
          onInput={(e) => setName(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (imeOwnsKey(e)) return;
            if (e.key === "Enter") { e.preventDefault(); void submit(); }
            else if (e.key === "Escape") { e.preventDefault(); setEditing(false); }
          }}
        />
        <Show when={hasChildren()}>
          <label class="ctx-template-toggle">
            <input
              type="checkbox"
              checked={includeParent()}
              onChange={(e) => setIncludeParent(e.currentTarget.checked)}
            />
            {t("context-menu-include-parent-block")}
          </label>
        </Show>
        <button class="ctx-template-submit" onClick={() => void submit()}>{t("context-menu-ui-create-template")}</button>
        <div class="ctx-template-hint"><Rich message={msg("context-menu-ui-tip-in-the-template-expand-when-it-s-inserted")} /></div>
      </div>
    </Show>
  );
}

function PageMenu(props: {
  name: string;
  pageKind: PageKind;
  path?: string;
  written?: string;
  fileActions: boolean;
  x: number;
  y: number;
  close: (restoreFocus?: boolean) => void;
}): JSX.Element {
  const openedPage = loadedPage(props.name);
  const carrySource = openedPage && loadedDayDestination(openedPage);
  const openedInstance = pageInstanceGeneration(props.name);
  const openedPath = openedPage?.id;
  const path = props.path;
  const target = (): PageTarget => path ? fromFile(path, props.name, props.pageKind) : fromRow({ name: props.name, pageKind: props.pageKind });
  const named = createNamedResolution(() => path ? undefined : target());
  const namedPath = () => {
    const answer = named();
    return answer.kind === "existing" ? answer.id : undefined;
  };
  // A loaded claimant can reach the native ambiguity check even if opening
  // the name would show a different file.
  const namedTargetMatches = (heldPath: string | undefined) => {
    const answer = named();
    return answer.kind !== "existing" || answer.id === heldPath
      || (heldPath !== undefined && answer.others.includes(heldPath));
  };
  const fav = () => isFavorite(props.name);
  // GH #978: a file sharing its name with others is deleted as that file.
  const twinFile = () => sharesPageName(path) ? path : undefined;
  const readOnly = () => !matches(loadedPage(props.name), target()) || !pageEditable(props.name);
  const canMutate = () => {
    if (path) return !readOnly();
    const page = loadedPage(props.name);
    return page?.kind === props.pageKind && pageEditable(props.name) && namedTargetMatches(page.id);
  };
  // A link can name an alias without loading a page of that name. Renaming
  // is a name operation; Rust's planner decides the source and its offers.
  // Keep loaded read-only pages and stale pinned file targets guarded.
  const canRenameName = () => canMutate()
    || (!path && !loadedPage(props.name) && !isGuide(props.name));
  const runFileAction = async (reveal: boolean) => {
    const owner = graphOwner();
    const name = props.name;
    const kind = props.pageKind;
    const captured = target();
    const page = loadedPage(name);
    if (!matches(page, captured) || page!.guide) {
      pushToast(msg("context-menu-ui-this-page-target-changed-reopen-the-page-actions-menu"), "error");
      return;
    }
    // A conflicted page is not flushed (its unsavable draft is what the
    // conflict is) but its file is opened as it stands: opening or revealing
    // changes nothing on disk and is the recovery path a stuck conflict needs
    // (og I1d, master 6f8531344, GH #490).
    let conflicted = isConflicted(name);
    if (!conflicted && !pageReadOnly(page) && !(await flushPage(name))) {
      if (owner()) pushToast(msg("context-menu-ui-couldn-t-save-its-on-disk-file-was-not", { name: name }), "error");
      return;
    }
    if (!owner()) return;
    conflicted = conflicted || isConflicted(name);
    try {
      if (!matches(loadedPage(name), captured)) {
        pushToast(msg("context-menu-ui-this-page-target-changed-reopen-the-page-actions-menu"), "error");
        return;
      }
      const opened = await readOwned(owner, backend().openPageFile(name, kind, captured.path ?? page!.id, reveal));
      if (opened.kind !== "stale" && conflicted) {
        pushToast(msg("context-menu-ui-has-an-unresolved-save-conflict-this-is-the-file", { name: name }), "info");
      }
    } catch (error) {
      const message = page!.id
        ? msg("context-menu-file-open-failed", { action: reveal ? "show" : "open", error: String(error) })
        : msg("context-menu-file-not-saved");
      pushToast(message, "error");
    }
  };
  const remove = async () => {
    const owner = bindingOwner();
    // Snapshot props BEFORE any await/close: the menu's <Show> disposes this
    // component the instant props.close() runs, after which reading props.* warns
    // "stale read from <Show>".
    const name = props.name;
    const kind = props.pageKind;
    const captured = target();
    const expectedPath = captured.path ?? openedPath ?? null;
    const matchesName = namedTargetMatches(openedPath);
    const file = twinFile(); // Only an explicitly selected physical twin uses exact-file delete.
    // Native GTK confirm — window.confirm silently returns true here, which would
    // delete the page with no prompt.
    // A conflicted page is deleted through its conflict (master parity): the
    // prompt says the unsaved changes go too.
    const confirmed = await readOwned(owner, backend().confirm(t("context-menu-ui-delete-the-file-moves-to-the-graph-s-tine", { name: file ?? name, unsaved: isConflicted(name) ? "discard" : "none" }), { okLabel: t("confirm-delete"), cancelLabel: t("confirm-cancel") }));
    if (confirmed.kind === "stale" || !confirmed.value) return;
    if (!captured.path && (loadedPage(name) !== openedPage || pageInstanceGeneration(name) !== openedInstance
      || loadedPage(name)?.id !== openedPath || !matchesName)) {
      pushToast(msg("context-menu-ui-this-page-target-changed-reopen-the-page-actions-menu"), "error");
      return;
    }
    // Route through the store (not backend directly) so it tombstones the page and
    // cancels any pending save — otherwise a just-typed, never-saved page could be
    // recreated by a queued save right after we delete it.
    // Pane routes are retired inside the durable delete, before the page leaves
    // the working set, so no pane renders a route to a purged page (GH #376).
    let failure: UiText = msg("delete-reason-refused");
    void writeOwned(owner, deletePage(
      name, kind, captured.path,
      deletedPath => removePageTargetAcrossPanes(captured, captured.path ? undefined : deletedPath),
      reason => { failure = reason; },
      { file: !!file, confirmedPath: expectedPath },
    ))
      .then(async (result) => {
        if (result.kind === "stale") return;
        const ok = result.value;
        if (!ok) {
          pushToast(msg("delete-failed", { reason: renderUiText(failure) }), "error");
          return;
        }
        if (kind === "journal") {
          const refused = await restoreTodayJournalInFeed(owner);
          if (!owner()) return;
          if (refused) reportPageLoadRefusal(refused);
        }
        pushToast(msg("context-menu-ui-deleted", { name: file ?? name }), "success");
      })
      .catch(error => { if (owner()) pushToast(msg("delete-failed", { reason: String(error) }), "error"); });
  };
  const items: MenuAction[] = [
    { id: "open", label: msg("context-menu-ui-open"), run: () => open(target(), "here", { written: props.written }) },
    { id: "open-sidebar", label: msg("context-menu-ui-open-in-sidebar"), run: () => open(target(), "sidebar", { written: props.written }) },
    { id: "open-new-tab", label: msg("context-menu-ui-open-in-new-tab"), run: () => { open(target(), "background", { written: props.written }); pushToast(msg("links-opened-in-new-tab")); } },
    ...(workspaceWindowsSupported() ? [{ id: "open-new-window", label: msg("context-menu-ui-open-in-new-window"), run: () => void openRouteInNewWindow(props.written !== undefined ? { kind: "written", text: props.written } : { ...target(), kind: "page" }) }] : []),
    ...(fav() !== undefined ? [{ id: "favorite-toggle", label: fav() ? msg("context-menu-ui-remove-from-favorites") : msg("context-menu-ui-add-to-favorites"), run: () => { if (fav() !== undefined) toggleFavorite(props.name); } }] : []),
    ...(isFavoritesPage(props.name) && favoritesPageShown() ? [{ id: "favorites-write-config", label: msg("command-favorites-write-to-config"), run: () => void writeFavoritesToConfig() }] : []),
    ...(props.fileActions ? [{ id: "comment-visibility", label: msg(commentMarginHidden() ? "comment-show" : "comment-hide"), run: () => { runCommand("ui/toggle-comment-margin"); } }] : []),
    { id: "copy-as", label: msg("context-menu-ui-copy-as"), children: [
      { id: "copy-page-ref", label: msg("context-menu-ui-copy-page-ref"), run: () => reportCopy(writeClipboardText(`[[${props.name}]]`), msg("context-menu-ui-copied-page-ref")) },
      // GH #418: the page-level counterpart of "Copy block embed"; Logseq spells a page embed {{embed [[PAGE]]}}.
      { id: "copy-page-embed", label: msg("context-menu-ui-copy-page-embed"), run: () => reportCopy(writeClipboardText(`{{embed [[${props.name}]]}}`), msg("context-menu-ui-copied-page-embed")) },
      { id: "copy-link", label: msg("context-menu-ui-copy-link"), run: () => void copyTineLink({ page: props.name }) },
    ] },
    {
      id: "copy-export",
      label: msg("context-menu-ui-copy-export-as"),
      run: () => {
        const page = loadedPage(props.name);
        if (!matches(page, target())) {
          pushToast(msg("context-menu-ui-this-page-target-changed-reopen-the-page-actions-menu"), "error");
          return;
        }
        // OG 1.0.0 routes the page name through the same export modal used by
        // blocks (src/main/frontend/components/page_menu.cljs:139-143). Tine's
        // modal consumes a forest root-id list, so pass this page's exact roots.
        openExportModal([...page!.roots]);
      },
    },
    ...(!loadedPage(props.name)?.guide ? [{ id: "share", label: msg("context-menu-ui-share"), run: () => pageActions.share(props.name) }] : []),
    ...(!isMobilePlatform ? [{ id: "export-pdf", label: msg("context-menu-ui-export-to-pdf"), run: () => openPdfExport(props.name) }] : []),
    ...(props.fileActions && !loadedPage(props.name)?.guide
      ? [
          { id: "show-in-folder", label: msg("context-menu-ui-show-in-folder"), run: () => void runFileAction(true) },
          { id: "open-default-app", label: msg("context-menu-ui-open-with-default-app"), run: () => void runFileAction(false) },
        ]
      : []),
    // "Changed since you last looked" (ADR 0079): only where a git read answered for this graph.
    ...(seenAvailable() === true && seenIdentityOf(props.name) ? [{ id: "seen-mark", label: msg("seen-mark-page"), run: () => void markPageSeenNow(props.name) }] : []),
    // GH #338: a touch-first device has no Mod+F. The page header's menu opens
    // Find, whose bar holds the replace row (GH #208).
    ...(props.fileActions && touchPrimary() ? [{ id: "find-in-page", label: msg("context-menu-ui-find-in-page"), run: () => { runCommand("go/find-in-page"); } }] : []),
    ...(!readOnly() ? [{ id: "page-properties", label: msg("context-menu-ui-page-properties"), run: () => openPageProps(props.name, props.x, props.y) }] : []),
    // Carry a past day's unfinished tasks to today (journal days only, not today).
    ...(!readOnly() && props.pageKind === "journal" && carrySource && !journalClock.isToday(carrySource.day)
      ? [{ id: "carry-unfinished", label: msg("context-menu-ui-carry-unfinished-tasks-today"), run: () => void carryDay(carrySource) }]
      : []),
  ];
  return (
    <>
      <For each={items}>
        {(it) => (
          <>
          <Show when={it.children} fallback={
          <button
            type="button"
            class="ctx-item ctx-page-item"
            classList={{ danger: !!it.danger }}
            role="menuitem"
            tabIndex={-1}
            data-page-action-id={it.id}
            onClick={() => { it.run?.(); props.close(false); }}
          >
            {renderUiText(it.label)}
          </button>
          }>{children => <CopyAsSubmenu items={children()} page close={() => props.close(false)} />}</Show>
          <Show when={it.id === "page-properties"}>
            <PageIconMenu name={props.name} close={props.close} />
          </Show>
          </>
        )}
      </For>
      {/* Rename is page-only. It expands into an inline input (like MakeTemplate)
          because window.prompt is a silent no-op in WebKitGTK. */}
      <Show when={canRenameName() && pageMenuAvailability(props.pageKind).rename}>
        <RenamePage name={props.name} pageKind={props.pageKind} path={path} expectedPath={namedPath()} close={props.close} />
      </Show>
      <Show when={canMutate() && pageMenuAvailability(props.pageKind).delete}>
        <button
          type="button"
          class="ctx-item ctx-page-item danger"
          role="menuitem"
          tabIndex={-1}
          data-page-action-id={twinFile() ? "delete-file" : props.pageKind === "journal" ? "delete-journal" : "delete-page"}
          onClick={() => { void remove(); props.close(false); }}
        >
          {twinFile() ? t("context-menu-delete-file-label", { path: twinFile()! }) : deletePageMenuLabel(props.pageKind)}
        </button>
      </Show>
    </>
  );
}

export function pageMenuAvailability(pageKind: PageKind): { rename: boolean; delete: boolean } {
  return { rename: pageKind === "page", delete: true };
}

function PageIconMenu(props: { name: string; close: (restoreFocus?: boolean) => void }): JSX.Element {
  const subject = loadedPage(props.name);
  const instance = pageInstanceGeneration(props.name);
  const owner = graphOwner(() => !!subject && loadedPage(props.name) === subject && pageInstanceGeneration(props.name) === instance);
  const [editing, setEditing] = createSignal(false);
  const [value, setValue] = createSignal(readPageIconProperty(props.name));
  let input: HTMLInputElement | undefined;
  let trigger: HTMLButtonElement | undefined;
  const write = (value: string | null) => {
    if (!owner()) pushToast(msg("page-icon-stale"), "error");
    else if (value === null) {
      for (const property of PAGE_ICON_PROPERTIES) setPageProperty(props.name, property, null);
    } else setPageProperty(props.name, pageIconPropertyInUse(props.name) || PAGE_ICON_PROPERTIES[0], value);
    props.close();
  };
  createEffect(() => { if (editing()) queueMicrotask(() => input?.focus()); });
  return <>
    <Show when={editing()} fallback={
      <button ref={trigger} class="ctx-item ctx-page-item" role="menuitem" tabIndex={-1} data-page-action-id="set-page-icon"
        onClick={() => setEditing(true)}>{t("page-icon-set")}</button>
    }>
      <div class="ctx-rename-form" onClick={e => e.stopPropagation()}>
        <input ref={input} class="ctx-rename-name" data-page-icon-input aria-label={t("page-icon-label")}
          value={value()} onInput={e => setValue(e.currentTarget.value)}
          onKeyDown={e => {
            e.stopPropagation();
            if (imeOwnsKey(e)) return;
            if (e.key === "Enter") { e.preventDefault(); write(value().trim() || null); }
            else if (e.key === "Escape") { e.preventDefault(); setEditing(false); queueMicrotask(() => trigger?.focus()); }
          }} />
        <div class="pp-hint">{t("page-icon-hint")}</div>
        <button type="button" class="ctx-template-submit" onClick={() => write(value().trim() || null)}>{t("page-icon-save")}</button>
      </div>
    </Show>
    <Show when={readPageIconProperty(props.name)}>
      <button class="ctx-item ctx-page-item" role="menuitem" tabIndex={-1} data-page-action-id="remove-page-icon"
        onClick={() => write(null)}>{t("page-icon-remove")}</button>
    </Show>
  </>;
}

export function deletePageMenuLabel(pageKind: PageKind): string {
  return t("context-menu-delete-page-label", { kind: pageKind });
}

// Inline page rename: a context-menu item that expands into a name field (mirrors
// MakeTemplate), then runs the two-phase rename transaction. window.prompt is a
// silent no-op in this WebKitGTK build, so we never use it.
function RenamePage(props: {
  name: string;
  pageKind: PageKind;
  path?: string;
  expectedPath?: string;
  close: (restoreFocus?: boolean) => void;
}): JSX.Element {
  const [editing, setEditing] = createSignal(false);
  const [value, setValue] = createSignal(props.name);
  let expectedPath: string | undefined;
  let renameItem: HTMLButtonElement | undefined;
  let renameInput: HTMLInputElement | undefined;
  const cancel = () => {
    setEditing(false);
    queueMicrotask(() => renameItem?.focus());
  };

  createEffect(() => {
    if (!editing()) return;
    const unregister = registerTransientLayer({
      id: "context-menu-page-rename",
      parentId: "context-menu",
      root: () => renameInput ?? null,
      trigger: () => renameItem ?? null,
      dismiss: () => { cancel(); return true; },
    });
    onCleanup(unregister);
  });

  const submit = async () => {
    // Snapshot everything we need BEFORE close() disposes this component — reading
    // props.* afterward warns "stale read from <Show>".
    const from = props.name;
    const kind = props.pageKind;
    const path = props.path;
    const next = renameDestination(value(), from);
    const root = graphMeta()?.root;
    const router = currentRouter();
    const tabId = router.activeId();
    const intentRevision = router.routeIntentRevision();
    const live = () => graphMeta()?.root === root && router.activeId() === tabId
      && router.routeIntentRevision() === intentRevision;
    // The rename's refresh retires this owner; it hands back its successor.
    let current = graphOwner(live);
    props.close(false);
    if (!next) return;
    const finished = (merged: boolean) => {
      if (!current()) return;
      open(fromRow({ name: next, pageKind: kind }));
      pushToast(msg("context-menu-rename-success", { outcome: merged ? "merged" : "renamed", next }), "success");
    };
    try {
      const target = { name: from, pageKind: kind, ...(path ? { path } : {}), ...(expectedPath ? { expectedPath } : {}) };
      const renamed = await pageActions.renameOrMergePage(from, next, target, (refreshed) => { current = ownedWhen(refreshed, live); }, (done) => finished(done === "merged"));
      if (renamed === "cancelled") return;
      if (typeof renamed === "object" && "moved" in renamed) {
        if (current()) open(fromFile(renamed.path, renamed.moved, renamed.kind), "here", { router });
        return;
      }
      const message = pageActions.renameOutcomeMessage(renamed, from, next);
      if (message) {
        // `uncertain` follows a reset that retired `current`; on the same graph
        // the user must still learn the rename may have happened.
        const show = renamed === "uncertain" ? graphMeta()?.root === root : current();
        if (show) pushToast(message, renamed === "unchanged" ? "info" : "error");
        return;
      }
      finished(renamed === "merged");
    } catch (e) {
      pushToast(msg("context-menu-ui-rename-failed", { value1: String(e) }), "error");
    }
  };

  return (
    <Show
      when={editing()}
      fallback={
        <button
          ref={renameItem}
          type="button"
          class="ctx-item ctx-page-item"
          role="menuitem"
          tabIndex={-1}
          data-page-action-id="rename-page"
          onClick={(e) => {
            e.stopPropagation();
            expectedPath = props.expectedPath;
            setValue(props.name);
            setEditing(true);
          }}
        >{t("context-menu-ui-rename-page")}</button>
      }
    >
      <div class="ctx-rename-form" onClick={(e) => e.stopPropagation()}>
        <input
          class="ctx-rename-name"
          ref={(el) => {
            renameInput = el;
            queueMicrotask(() => (el.focus(), el.select()));
            el.addEventListener("tine-dismiss-inline", cancel, { once: true });
          }}
          value={value()}
          onInput={(e) => setValue(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (imeOwnsKey(e)) return;
            if (e.key === "Enter") { e.preventDefault(); void submit(); }
            else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); cancel(); }
          }}
        />
      </div>
    </Show>
  );
}

/** Add the block to Favorites, or remove it when it already is one (GH #725).
 *  Membership is the durable id's: a block without an `id::` yet is not a favorite. */
function favoriteAction(id: string): MenuActionItem {
  const durable = blockExternalId(id);
  return durable && isFavoriteBlock(durable)
    ? { label: msg("favorites-block-remove-action"), run: () => unfavoriteBlock(durable) }
    : { label: msg("favorites-block-action"), run: () => void favoriteBlock(id) };
}

function blockActions(id: string, x: number, y: number, { multi, one, all }: { multi: boolean; one: MenuGuard; all: MenuGuard }, commentSelection: unknown): MenuAction[] {
  // An install carries the selection, so a multi menu reads it again; the pointer's block is only `target`'s to name.
  const ids = multi ? selectedIds() : [id];
  const commentRoot = threadRootOf(id);
  const commentParent = commentRoot ? docNode(commentRoot)!.parent! : id;
  const section = (guard: MenuGuard, items: readonly MenuActionItem[]) => items.map(item => ({ ...item, run: guard(item.run) }));
  const authorActions = section(all, menuSectionItems("block-author", { ids }));
  const text = () => multi ? selectionMarkdown() : blockSubtreeMarkdown(id, 0, true, copyStripCollapsed());
  const copy = () => reportCopy(copyBlockOutline("copy", text(), buildClipboardPayload(ids)), msg("context-menu-ui-copied", { count: ids.length }));
  const writable = ids.every(blockWritable);
  const mutate = (tag: string, action: (target: string) => void) => {
    if (ids.some((target) => !blockWritable(target))) return;
    withUndoUnit(tag, [...new Set(ids.map((target) => docNode(target)!.page))], () => ids.forEach(action));
  };
  const numbered = ids.every(isOwnNumberedList);
  // If this block is itself a template (`template:: name`), offer to set it as the
  // new-journal default (or clear it if it already is) — right where templates live.
  const tmplName = blockProperty(id, "template");
  const isJournalTmpl = !!tmplName && graphMeta()?.default_journal_template === tmplName;
  if (!writable) {
    return [
      ...authorActions,
      { label: msg("context-menu-ui-open-in-sidebar"), run: one(() => open(id, "sidebar")) },
      { label: msg("context-menu-ui-zoom-into-block"), run: one(() => open(id)) },
      { label: msg("context-menu-ui-open-in-new-tab"), run: one(() => { open(id, "background"); pushToast(msg("links-opened-in-new-tab")); }) },
      { label: msg("context-menu-ui-copy", { count: ids.length }), run: all(copy) },
      {
        label: msg("context-menu-ui-copy-export-as"),
        run: all(() => {
          openExportModal(ids);
        }),
      },
    ];
  }
  return [
    { label: msg("context-menu-ui-open-in-sidebar"), run: one(() => open(id, "sidebar")) },
    { label: msg("context-menu-ui-zoom-into-block"), run: one(() => open(id)) },
    { label: msg("context-menu-ui-open-in-new-tab"), run: one(() => { open(id, "background"); pushToast(msg("links-opened-in-new-tab")); }) },
    // Margin dialogue (vision §3.7): comment on the words selected in this block.
    ...section(one, menuSectionItems("block-comments", { multi, commentParent, commentSelection })),
    // GH #164: in the WRITABLE arm only; the read-only arm returned above.
    { label: msg("context-menu-ui-properties"), run: one(() => openBlockProps(id, x, y)) },
    ...authorActions,
    // The keyboard route to "a block above this one" is Enter at offset 0, which
    // splits; a code block owns its Enter key, so a code block first on a page
    // (or first in any subtree) left the top unreachable (GH #480).
    {
      label: msg("context-menu-ui-insert-block-above"),
      run: one(() => {
        const inserted = insertOutlineBefore(id, [{ raw: "", children: [] }]);
        if (inserted) startEditing(inserted, 0);
      }),
    },
    // OG lists these as top-level rows (content.cljs block-context-menu-content:
    // Copy block ref, Copy block embed, Copy block URL), not behind a submenu (GH #725).
    { label: multi ? msg("context-menu-ui-copy-block-refs") : msg("context-menu-ui-copy-block-ref"), run: all(() => void copyBlockLink(ids, "ref")) },
    { label: multi ? msg("context-menu-ui-copy-block-embeds") : msg("context-menu-ui-copy-block-embed"), run: all(() => void copyBlockLink(ids, "embed")) },
    { label: msg("context-menu-ui-copy-link"), run: all(() => void copyTineLink({ blocks: ids })) },
    ...(!multi ? section(one, [favoriteAction(id)]) : []),
    { label: msg("context-menu-ui-copy", { count: ids.length }), run: all(copy) },
    // Open the export modal for the whole selection (if this block is part of a
    // multi-selection) or just this block's subtree — preview + indent/remove opts.
    {
      label: msg("context-menu-ui-copy-export-as"),
      run: all(() => {
        openExportModal(ids);
      }),
    },
    ...section(one, menuSectionItems("block-sheet", { id })),
    {
      label: msg("context-menu-ui-cut", { count: ids.length }),
      run: all(() => {
        const owns = selectionClaim();
        void cutBlocks(ids, text(), () => !multi || owns() ? text() : "", () => multi ? deleteSelection() : deleteBlock(id))
          .catch(() => pushToast(msg("context-menu-ui-couldn-t-cut-clipboard-write-failed", { count: ids.length }), "error"));
      }),
    },
    {
      label: numbered ? msg("context-menu-ui-remove-numbered-list") : msg("context-menu-ui-numbered-list"),
      run: all(() => mutate("number-selection", toggleOwnNumberedList)),
    },
    { label: msg("context-menu-ui-collapse-all"), run: all(() => setCollapsedTrees(ids, true)) },
    { label: msg("context-menu-ui-expand-all"), run: all(() => setCollapsedTrees(ids, false)) },
    ...(tmplName
      ? [
          {
            label: isJournalTmpl ? msg("context-menu-ui-used-for-new-journals") : msg("context-menu-ui-use-for-new-journals"),
            run: one(() => setJournalTemplate(isJournalTmpl ? null : tmplName)),
          },
        ]
      : []),
    { label: msg("context-menu-ui-delete", { count: ids.length }), run: all(() => { if (multi) deleteSelection(); else deleteBlock(id); }), danger: true },
  ];
}
