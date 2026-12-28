import { changeTitle } from "../document";
import { doc } from "../document/model";
import { loadSingle } from "../document/workingSet";
import { resetStore } from "../document";
import { graphMeta, setGraphMeta } from "../graphSession";
import { nextMarker } from "../text";
import { setWorkflow, workflow } from "../taskWorkflow";
import type { Format, GraphMeta } from "../types";

/** The text of a block, not the page's first, after `changeTitle`; without the clock. */
export function titled(raw: string, change: Parameters<typeof changeTitle>[1], format: Format = "md"): string {
  resetStore();
  const meta = graphMeta();
  setGraphMeta({ ...meta, enable_timetracking: false } as GraphMeta);
  try {
    const refusal = loadSingle({ name: "T", kind: "page", title: "T", pre_block: null, format, blocks: ["first", raw].map((text, i) => ({ id: `t${i}`, raw: text, collapsed: false, children: [] })) });
    if (refusal) throw new Error("the page was not loaded");
    changeTitle("t1", change);
    return doc.byId.t1.raw;
  } finally {
    setGraphMeta(meta);
  }
}

/** {@link titled} for one press of the state key. */
export function cycled(raw: string, flow: "todo" | "now" = "todo", format: Format = "md"): string {
  const was = workflow();
  setWorkflow(flow);
  try { return titled(raw, ({ marker }) => ({ marker: nextMarker(marker, flow) }), format); } finally { setWorkflow(was); }
}
