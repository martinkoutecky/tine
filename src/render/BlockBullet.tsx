import { Show } from "solid-js";
import { FloatingBox } from "../actions/FloatingBox";
import { t } from "../i18n";
import { blockPageReadOnly } from "../document";
import { linkAuxClick, linkMouseDown, open, whereOf } from "../navigation";
import { createBulletHistory } from "../seen/bulletHistory";
import { beginDrag, bulletDragMoved, takeBulletPress } from "../actions";

/** The outline's bullet and shared clock tooltip. Git dates load only when the
 * pointer rests on the bullet, using the source block's page even inside embeds/references.
 * Work: one page snapshot/IPC per opened box, no history work on backend cache hits. */
export function BlockBullet(props: { id: string; owner: string; closed: boolean; order: string | number | null; open: () => void }) {
  const history = createBulletHistory(() => props.id,
    () => t("editor-block-click-to-zoom-shift-click-sidebar-ctrl-cmd-click-or-middle-click-new-tab-alt-click-other-pane-drag-to-move"));
  let bullet!: HTMLSpanElement;
  return <span ref={bullet} class="bullet-container" classList={{ "bullet-closed": props.closed, ordered: !!props.order }}
    title={history.nativeTitle()} onMouseEnter={history.enter} onMouseLeave={history.leave}
    onMouseDown={e => {
      linkMouseDown(e);
      if (takeBulletPress(e, "outline") && !blockPageReadOnly(props.owner)) beginDrag(props.owner, e);
    }}
    onClick={e => {
      e.stopPropagation();
      if (bulletDragMoved()) return;
      const where = whereOf(e);
      if (where === "here") props.open();
      else open(props.id, where);
    }}
    onAuxClick={e => { if (linkAuxClick(e, () => open(props.id, "background"))) e.stopPropagation(); }}>
    <Show when={props.order} fallback={<span class="bullet" />}><span class="bullet-order">{props.order}.</span></Show>
    <Show when={history.visible()}><BulletTooltip at={bullet} text={history.text()} /></Show>
  </span>;
}

/** The bullet's open hover box; placed again when the history answer changes its size. */
export function BulletTooltip(props: { at: Element; text: string }) {
  return <Show when={props.text} keyed>{(text) => <FloatingBox id="bullet-tooltip" keys={false} at={props.at} gap={6}
    class="clock-tooltip bullet-tooltip" role="tooltip">{text}</FloatingBox>}</Show>;
}
