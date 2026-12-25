import { For, Show, children, createContext, createEffect, createSignal, createUniqueId, onCleanup, onMount, type JSX } from "solid-js";
import { fromRow } from "../names";
import { open } from "../navigation";
import { t } from "../i18n";
import { openPageContextMenu } from "../ui";
import { PagePropertyValue } from "./PagePropertyValue";
import { PropertyKey, visiblePageProperties } from "./PropertyKey";
import { FloatingBox, type FloatingBoxProps } from "../actions/FloatingBox";
import { RefBlocks } from "./RefBlocks";
import { slots } from "./slots";
import { editingId, endEdit } from "../document";
import type { BlockDto } from "../types";
import { isHTMLElementNode, isNodeValue, requestFrame, useOwnerWindow, viewportOf } from "../windowRealm";

export const PeekContext = createContext(false);

const POPUP_MARGIN = 8;
const POPUP_OFFSET = 6;
/** OG 0.10.9 caps every hover preview at `:max-height 600` (components/block.cljs
 * page-preview-trigger and the block-ref tippy) and scrolls inside it. GH #735,
 * D-20261021-FA3 (deliberate OG difference): the cap is the larger of that and
 * half the window, so a tall (4K) window gets a bigger preview, and never more
 * than the window. */
export const PEEK_MAX_HEIGHT = 600;
export function peekMaxHeight(viewportHeight: number): number {
  return Math.max(0, Math.min(Math.max(PEEK_MAX_HEIGHT, viewportHeight / 2), viewportHeight - POPUP_MARGIN * 2));
}
const MAX_PEEK_BLOCK_DEPTH = 64;
const MAX_PEEK_BLOCKS = 100;
const MAX_PEEK_COUNT = 2_000;

function countBlocks(blocks: readonly BlockDto[]): number {
  let count = 0;
  const stack = [{ source: blocks, index: 0 }];
  while (stack.length) {
    const frame = stack[stack.length - 1];
    if (frame.index >= frame.source.length) { stack.pop(); continue; }
    const block = frame.source[frame.index++];
    if (++count > MAX_PEEK_COUNT) return MAX_PEEK_COUNT + 1;
    if (block.children.length) stack.push({ source: block.children, index: 0 });
  }
  return count;
}

/** Return at most 100 blocks across 64 levels. `truncated` is exact through 2000;
 * 2001 means at least 2001 more, so callers display "2000+". Visits at most
 * 2101 blocks and never recurses; emitted nodes are cloned, not mutated. */
export function capBlockTree(blocks: BlockDto[], maxBlocks: number): { blocks: BlockDto[]; truncated: number } {
  if (maxBlocks <= 0) return { blocks: [], truncated: countBlocks(blocks) };
  const limit = Math.min(maxBlocks, MAX_PEEK_BLOCKS);

  let emitted = 0;
  let truncated = 0;
  const out: BlockDto[] = [];
  const stack: Array<{ source: readonly BlockDto[]; index: number; target: BlockDto[]; depth: number }> =
    [{ source: blocks, index: 0, target: out, depth: 1 }];
  while (stack.length) {
    const frame = stack[stack.length - 1];
    if (frame.index >= frame.source.length) {
      stack.pop();
      continue;
    }
    const block = frame.source[frame.index++];
    if (emitted >= limit || frame.depth > MAX_PEEK_BLOCK_DEPTH) {
      truncated += countBlocks([block]);
      if (truncated > MAX_PEEK_COUNT) return { blocks: out, truncated: MAX_PEEK_COUNT + 1 };
      continue;
    }
    emitted++;
    const children: BlockDto[] = [];
    frame.target.push({ ...block, children });
    if (block.children.length) stack.push({ source: block.children, index: 0, target: children, depth: frame.depth + 1 });
  }
  return { blocks: out, truncated };
}

/** Render supplied preview blocks in an anchored portal. Caller caps the tree
 * and provides omitted count. Registers a transient dismissal layer and scroll
 * and resize listeners, removed on unmount. O(supplied rendered blocks). */
export function PeekPopup(props: {
  anchor: () => HTMLElement | undefined;
  title?: JSX.Element;
  page?: string;
  pageKind?: "journal" | "page";
  path?: string;
  blockId?: string;
  properties?: [string, string][];
  format?: "md" | "org";
  truncatedCount?: () => number;
  /** Extra title-row buttons, after Open source (GH #417: a reference's Edit link / Remove). */
  actions?: JSX.Element;
  /** Live content supplied by another preview entry point (margin comments). */
  content?: JSX.Element;
  class?: string;
  label?: string;
  bottomSheet?: boolean;
  onPointerEnter: () => void;
  onPointerLeave: () => void;
  onDismiss: () => void;
  /** The popup's editor holds the caret: the opener must not close it on a timer. */
  onHold?: (held: boolean) => void;
  /** The preview blocks, and the page clock when they were read; none beside `content`. */
} & ({ blocks: () => BlockDto[]; readAt: number } | { blocks?: undefined })): JSX.Element {
  let popupEl: HTMLDivElement | undefined;
  const customContent = children(() => props.content);
  const ownerWindow = useOwnerWindow();
  const layerId = `peek-popup-${createUniqueId()}`;
  // D-20261023-VQ: the preview shows the live source blocks, editable in place.
  // While its editor holds the caret the popup stays put: pointer exit, page
  // scroll and viewport resize (a soft keyboard) do not close it, and the first
  // Escape ends the edit instead of closing the popup.
  // A secondary "ref:" surface, like references and embeds: unscoped edits and
  // arrow navigation do not mount a second editor here, and margin comments
  // render inline.
  const surfaceKey = `ref:peek-${layerId}`;
  const [editorFocused, setEditorFocused] = createSignal(false);
  const editingInside = () => editorFocused() && (editingId() !== null || !!popupEl?.ownerDocument.activeElement?.matches(".comment-reply-draft"));
  createEffect(() => props.onHold?.(editingInside()));
  // A menu opened from inside the preview keeps the preview open under it.
  const [ownsMenu, setOwnsMenu] = createSignal(false);
  let menuWasOpen = false;
  let pointerInside = false;
  let leftWhileEditing = false;
  createEffect(() => {
    if (editingInside() || !leftWhileEditing) return;
    leftWhileEditing = false;
    if (!pointerInside && !ownsMenu()) props.onPointerLeave(); // the ordinary grace period, now
  });
  createEffect(() => {
    const open = ownsMenu();
    if (open) props.onPointerEnter(); // cancel any pending hover-close timer
    else if (menuWasOpen && !pointerInside) props.onPointerLeave(); // resume the ordinary grace period
    menuWasOpen = open;
  });
  const openSource = (block?: string) => {
    if (!props.page) return;
    open(fromRow({ name: props.page, pageKind: props.pageKind ?? "page", block }), "tab");
    props.onDismiss();
  };

  const dismiss: FloatingBoxProps["dismiss"] = (reason) => {
    if (!editingInside()) { if (reason !== "explicit" || !ownsMenu()) props.onDismiss(); return; }
    // While editing, an outside press only blurs (commits) the editor, and the
    // popup closes after the usual grace period.
    if (reason === "explicit") return;
    const active = popupEl?.ownerDocument.activeElement;
    if (isHTMLElementNode(active) && popupEl?.contains(active)) active.blur(); // commits
    endEdit("blur");
    popupEl?.focus();
  };

  onMount(() => {
    const anchor = props.anchor();
    // An opener may have scrolled the source on screen just now; that event is still to come.
    let arriving = true;
    onCleanup(requestFrame(ownerWindow, () => { arriving = false; }));
    if (props.bottomSheet && anchor) {
      const bottom = anchor.getBoundingClientRect().bottom;
      const viewport = viewportOf(anchor);
      const sourceEdge = (viewport.visual?.offsetTop ?? 0) + (viewport.visual?.height || viewport.height) * 0.4;
      if (bottom > sourceEdge) {
        for (let scroller = anchor.parentElement; scroller; scroller = scroller.parentElement) {
          if (scroller.scrollHeight <= scroller.clientHeight || !/auto|scroll/.test(ownerWindow.getComputedStyle(scroller).overflowY)) continue;
          scroller.scrollTop += bottom - sourceEdge;
          break;
        }
      }
    }
    const close = () => { if (!editingInside()) props.onDismiss(); };
    // A bottom sheet belongs to the window: it moves with it, and a page scrolled behind it (by the window's own
    // change, or a wheel) leaves it; a finger's press outside closes it. A popup beside its words has lost them.
    const resize = () => { if (!props.bottomSheet) close(); };
    const visibleViewport = ownerWindow.visualViewport;
    // Dismiss when the PAGE BEHIND scrolls, but NOT when the user scrolls the
    // popup's own overflow body (or drags its scrollbar) — capture-phase scroll
    // fires for every scroller, so filter out events originating inside the popup.
    const onScroll = (e: Event) => {
      if (arriving || props.bottomSheet) return;
      if (ownsMenu()) return;
      const t = e.target as Node | null;
      if (popupEl && t && (popupEl === t || popupEl.contains(t))) return;
      close();
    };
    ownerWindow.addEventListener("scroll", onScroll, true);
    ownerWindow.addEventListener("resize", resize);
    visibleViewport?.addEventListener("resize", resize);
    onCleanup(() => {
      ownerWindow.removeEventListener("scroll", onScroll, true);
      ownerWindow.removeEventListener("resize", resize);
      visibleViewport?.removeEventListener("resize", resize);
    });
  });

  return (
    <Show when={props.anchor()}>{(anchor) =>
      <FloatingBox id={layerId} keys={false} at={props.bottomSheet ? "bottom" : anchor()} gap={POPUP_OFFSET} class={`peek-popup ${props.class ?? ""}`} role="dialog" label={props.label}
        box={(el) => { popupEl = el; el.tabIndex = -1; }} dismiss={dismiss}
        held={(held) => setOwnsMenu(held)}
        attrs={{ "data-lenis-prevent": "",
        onMouseEnter: () => { pointerInside = true; props.onPointerEnter(); },
        onMouseLeave: () => {
          pointerInside = false;
          if (editingInside()) leftWhileEditing = true;
          else if (!ownsMenu()) props.onPointerLeave();
        },
        onFocusIn: (e) => { if (isHTMLElementNode(e.target) && (e.target.tagName === "TEXTAREA" || e.target.closest('[data-block-editor="cm6"]'))) { setEditorFocused(true); props.onPointerEnter(); } },
        onFocusOut: (e) => {
          const next = e.relatedTarget;
          if (!(isNodeValue(next) && popupEl?.contains(next))) setEditorFocused(false);
        } }}>
        <Show when={props.title}>
          <div class="peek-popup-title">
            <button type="button" class="peek-source-title" onClick={() => openSource()}>{props.title}</button>
            <Show when={props.page}>
              <button type="button" class="peek-open-source" aria-label={t("preview-open-source")} onClick={() => openSource(props.blockId)}>{t("preview-open-source")}</button>
              {props.actions}
              <button type="button" class="peek-page-actions" aria-label={t("preview-page-actions")} aria-haspopup="menu"
                onClick={(event) => {
                  const rect = event.currentTarget.getBoundingClientRect();
                  const page = props.page!;
                  const kind = props.pageKind ?? "page";
                  openPageContextMenu(rect.left, rect.bottom, page, kind, false, event.currentTarget);
                }}>…</button>
            </Show>
          </div>
        </Show>
        <PeekContext.Provider value={true}>
          <Show when={customContent()} fallback={<>
          <Show when={visiblePageProperties(props.properties ?? []).length}>
            <div class="peek-page-properties">
              <For each={visiblePageProperties(props.properties ?? [])}>{([key, value]) => <div><span class="prop-key"><PropertyKey name={key} /></span>{": "}<PagePropertyValue propertyKey={key} value={value} format={props.format ?? "md"} /></div>}</For>
            </div>
          </Show>
          <Show when={props.blocks && props}>{(rows) => <Show when={props.page} fallback={
            <RefBlocks blocks={rows().blocks()} page={props.page} pageKind={props.pageKind} path={props.path} sourceFormat={props.format} readAt={rows().readAt} readOnly pageBody onOpenBlock={openSource} />
          }>
            {(page) => { const { LiveRefGroup } = slots(); return <LiveRefGroup page={page()} kind={props.pageKind ?? "page"} path={props.path} format={props.format} readAt={rows().readAt} blocks={rows().blocks()}
              surface="preview" surfaceKey={surfaceKey} eager onOpenBlock={openSource} />; }}
          </Show>}</Show>
          </>}>{customContent()}</Show>
        </PeekContext.Provider>
        <Show when={(props.truncatedCount?.() ?? 0) > 0}>
          <div class="peek-popup-more">{props.truncatedCount!() > MAX_PEEK_COUNT ? t("render-more-blocks", { count: MAX_PEEK_COUNT }) : t("render-more-blocks-exact", { count: props.truncatedCount!() })}</div>
        </Show>
      </FloatingBox>}</Show>
  );
}
