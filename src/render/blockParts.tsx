import { graphConfig } from "../graphSession";
import { t } from "../i18n";
/** Small stateless pieces of the block view, split out of BlockView.tsx:
 * task-marker/checkbox toggles on one block (each one `setRaw` of that block),
 * the clock badge and calendar glyph, and in-block list line detection. None of
 * them reads or writes anything beyond its arguments and, for the two toggles,
 * the block they name. */
import { For, onCleanup, type JSX } from "solid-js";
import { listen, windowOf } from "../windowRealm";
import { fitTooltip } from "./popoverFit";
import { formatForBlock, node as docNode, setRaw } from "../document";
import { toggleMarkerLabel, toggleTaskDone } from "../text";
import type { LogbookInfo } from "../logbook";
import { workflow } from "../ui";
// Marker-label clicks follow OG's separate two-state toggle (TODO <-> DOING,
// LATER <-> NOW). Keyboard marker cycling remains cycleMarkerSmart and may
// still reach DONE / no marker; a label click never removes completion.
export function toggleBlockMarkerLabel(id: string) {
  const raw = toggleMarkerLabel(docNode(id).raw, {
    format: formatForBlock(id),
    enabled: graphConfig().enable_timetracking,
    withSeconds: graphConfig().logbook_with_second_support,
  });
  if (raw === null) return;
  setRaw(id, raw, { timetracking: false });
}

// Toggle the task checkbox (OG check/uncheck): open → DONE (rolling a repeater
// forward instead), DONE → the workflow's open marker. Used by the block checkbox.
export function toggleBlockCheckbox(id: string) {
  const raw = toggleTaskDone(docNode(id).raw, workflow(), formatForBlock(id), {
    format: formatForBlock(id),
    enabled: graphConfig().enable_timetracking,
    withSeconds: graphConfig().logbook_with_second_support,
  });
  if (raw !== null) setRaw(id, raw, { timetracking: false });
}

export function ClockBadge(props: { info: LogbookInfo }): JSX.Element {
  const rows = () => props.info.rows.slice().reverse().slice(0, 10);
  // Keyboard focus keeps the table open through a scroll, so it follows one.
  let stopFollowing: (() => void) | undefined;
  const leave = () => { stopFollowing?.(); stopFollowing = undefined; };
  const show = (e: Event) => {
    const tip = (e.currentTarget as HTMLElement).lastElementChild as HTMLElement;
    leave();
    fitTooltip(tip);
    stopFollowing = listen(windowOf(tip), "scroll", () => fitTooltip(tip), true);
  };
  onCleanup(leave);
  return (
    <span class="clock-badge" tabIndex={0} onPointerEnter={show} onFocusIn={show} onFocusOut={leave}
      onPointerLeave={e => { if (!e.currentTarget.matches(":focus-within")) leave(); }}>
      <span class="clock-badge-label">{props.info.summary}</span>
      <span class="clock-tooltip" role="tooltip">
        <table>
          <thead>
            <tr>
              <th>{t("block-parts-type")}</th>
              <th>{t("block-parts-start")}</th>
              <th>{t("block-parts-end")}</th>
              <th>{t("block-parts-span")}</th>
            </tr>
          </thead>
          <tbody>
            <For each={rows()}>
              {(r) => (
                <tr>
                  <td>{r.type}</td>
                  <td>{r.start}</td>
                  <td>{r.end ?? ""}</td>
                  <td>{r.span ?? ""}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </span>
    </span>
  );
}

// Small calendar glyph for date chips (SVG, not emoji — emoji tofu on WebKitGTK).
export function CalGlyph(): JSX.Element {
  return (
    <svg class="chip-cal" viewBox="0 0 24 24" aria-hidden="true">
      <rect x="4" y="5" width="16" height="16" rx="2" fill="none" stroke="currentColor" stroke-width="2" />
      <line x1="4" y1="9.5" x2="20" y2="9.5" stroke="currentColor" stroke-width="2" />
    </svg>
  );
}

/** A host whose whole body is `{{embed ((uuid))}}`: the block-embed shape whose
 *  macro host is suppressed and whose folded root ends at the host (GH #642). */
export function isBlockEmbedMacro(m: { kind: string; inner: string } | null | undefined): boolean {
  return m?.kind === "embed" && /^embed\s*\(\([^)]+\)\)\s*$/i.test(m.inner);
}
