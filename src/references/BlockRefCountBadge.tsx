// OG's per-block reference-count badge: shown only when the block is referenced.
// Plain click toggles the referrers panel below the block; a modified click opens the
// block where the bullet's would (Shift: the sidebar, as in OG).

import { Show, type JSX } from "solid-js";
import { open, whereOf } from "../navigation";
import { blockRefCount } from "./blockRefCounts";
import { t } from "../i18n";
import { parserReady } from "../text/parse";

export function BlockRefCountBadge(props: { id: string; hidden?: boolean; open: boolean; toggle: () => void }): JSX.Element {
  return (
    <Show when={parserReady() && blockRefCount(props.id) > 0 && !props.hidden}>
      <a
        class="block-refs-count"
        classList={{ open: props.open }}
        title={t("editor-block-open-block-references-shift-click-sidebar")}
        onClick={(e) => {
          e.stopPropagation();
          const where = whereOf(e);
          if (where === "here") props.toggle();
          else open(props.id, where);
        }}
      >
        {blockRefCount(props.id)}
      </a>
    </Show>
  );
}
