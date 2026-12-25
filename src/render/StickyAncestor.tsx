/** Native sticky geometry stays inside the existing windowed subtree shell.
 * Only mounted parents register; IO reports boundary crossings, with no scroll
 * listener, page traversal, model-sized cache or per-frame JavaScript. Mount
 * costs O(rendered ancestor depth), label changes O(this block's text). Where
 * the pins are capped, a boundary crossing costs at most the same depth. */
import { createEffect, createMemo, createSignal, onCleanup, onMount, untrack, type JSX } from "solid-js";
import { newIntersectionObserver, windowOf } from "../windowRealm";
import { revealOutlineBlock } from "../navigation/leaf";
import { AncestorCrumb } from "./AncestorCrumb";
import { pinStack, stickyRow } from "../stickyGeometry";

/** GH #643: above outline content (which stays at z-index 8 or below) and below
 * every resizer and header of the pane (its layer). Shallower pins stay on
 * top of deeper ones while one slides out; past ten levels later rows paint last. */
export function stickyZ(depth: number): string {
  return `calc(var(--layer-pane) - ${1 + Math.min(10, depth)})`;
}

/** Where only the nearest parents stay, a pinned row has to know how many
 * pinned levels are under it: each tells the nearest parent above it. */
const pinsBelow = new WeakMap<Element, (child: Element, levels: number) => void>();

export function StickyAncestor(props: { id: string; raw: string }): JSX.Element {
  let host!: HTMLDivElement;
  const [above, setAbove] = createSignal(false);
  const [depth, setDepth] = createSignal(0);
  // Only read where the pins are capped: whether this block still reaches under
  // its slot, and how many pinned levels are below it.
  const [reaches, setReaches] = createSignal(false);
  const [below, setBelow] = createSignal(0);
  const pins = createMemo(pinStack, undefined, { equals: (a, b) => a.max === b.max });
  const capped = () => pins().max !== Infinity;
  onMount(() => {
    const block = host.parentElement!;
    const row = stickyRow(block)!;
    // These are the existing scroll shells of pages/feeds/panes/windows and
    // sidebar cards. Do not re-measure computed styles at every ancestor of
    // every mounted parent (quadratic style reads on a deep chain).
    const root = host.closest<HTMLElement>(".main-content, .right-sidebar");
    if (!root) return;
    let count = 0;
    for (let el = block.parentElement; el && el !== root; el = el.parentElement) {
      if (el.hasAttribute("data-sticky-parent")) count++;
    }
    setDepth(count);
    let observer: IntersectionObserver | null = null;
    const observe = () => {
      observer?.disconnect();
      const reserved = parseFloat(windowOf(root).getComputedStyle(root).getPropertyValue("--seen-header-height")) || 0;
      observer = newIntersectionObserver(host, entries => {
        for (const entry of entries) {
          if (entry.target === block) setReaches(entry.isIntersecting);
          // Out below the viewport is not an offscreen ancestor. Replace the
          // row when its bottom reaches the bottom of its sticky slot. Waiting
          // for the slot's top lets the next child enter that slot first, then
          // suddenly covers it when this pin appears (GH #717/#718).
          else setAbove(!entry.isIntersecting && entry.boundingClientRect.bottom <= (entry.rootBounds?.top ?? 0));
        }
      }, { root, rootMargin: `-${reserved + pins().height(count + 1)}px 0px 0px 0px` });
      observer?.observe(row);
      if (capped()) observer?.observe(block);
    };
    createEffect(() => {
      block.querySelector<HTMLElement>(":scope > .block-main")!.style.scrollMarginTop = `${pins().height(count)}px`;
      untrack(observe);
    });

    const kids = new Map<Element, number>();
    pinsBelow.set(block, (child, levels) => {
      if (levels) kids.set(child, levels); else kids.delete(child);
      setBelow(Math.max(0, ...kids.values()));
    });
    let parent: Element | null = null; // the pinned block above, once told
    const tell = (levels: number) => { if (parent) pinsBelow.get(parent)?.(block, levels); };
    createEffect(() => {
      const levels = capped() && above() && reaches() ? below() + 1 : 0;
      if (levels) for (let el = block.parentElement; !parent && el && el !== root; el = el.parentElement) {
        if (pinsBelow.has(el)) parent = el;
      }
      tell(levels);
    });

    root.addEventListener("seen-notice-resize", observe);
    onCleanup(() => {
      tell(0);
      pinsBelow.delete(block);
      observer?.disconnect();
      root.removeEventListener("seen-notice-resize", observe);
    });
  });
  // Where the pins are capped, a row moves up as deeper ones take the lower slots.
  const slot = () => Math.max(0, Math.min(depth(), pins().max - 1 - below()));
  return <div ref={host} class="sticky-ancestor" data-sticky-block={props.id}
    style={{ top: `calc(var(--seen-header-height, 0px) + ${pins().height(slot())}px)`, "z-index": stickyZ(depth()) }}>
    <button type="button" hidden={!above() || below() >= pins().max} onClick={() => {
      const block = host.parentElement!;
      revealOutlineBlock(props.id, block);
      block.querySelector<HTMLElement>(":scope > .block-main")?.scrollIntoView({ block: "start" });
    }}>
      {/* GH #643: the same toggle and bullet columns as the row, so the pinned
          bullet sits over the real one, and the first line rendered as the zoom
          breadcrumb renders it (marks, links and block refs, not raw syntax). */}
      <span class="sticky-ancestor-toggle" aria-hidden="true" />
      <span class="sticky-ancestor-bullet" aria-hidden="true"><span class="sticky-ancestor-dot" /></span>
      <span class="sticky-ancestor-label"><AncestorCrumb id={props.id} raw={props.raw} recoverInlineFailure /></span>
    </button>
  </div>;
}
