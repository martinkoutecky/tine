import { msg } from "../i18n";
import { backend } from "../interface";
import { admitRead, ensurePageLoaded, loadedPage, reportPageLoadRefusal } from "../document";
import { graphOwner } from "../owned";
import { openPageProps } from "../ui";
import { pushToast } from "../toasts";
import type { PageKind } from "../types";

/** GH #619 item 8: edit a page result's properties from its row. The row only carries what the
 *  query answered, so the page is first LOADED into the working set (`ensurePageLoaded`, a read;
 *  an already-loaded page keeps its unsaved edits), and the existing properties panel then writes
 *  through `setPageProperty`, the one guarded page-property write path (base-revision guard,
 *  undo, normal save). This module adds no write of its own. One page read; stale after a graph
 *  switch. */
export async function openPagePropertiesFromRow(row: { name: string; kind: PageKind }, x: number, y: number): Promise<void> {
  const owner = graphOwner();
  if (!loadedPage(row.name)) {
    const result = await admitRead(owner, () => backend().getPage(row.name, row.kind), dto => [row.name, ...(dto ? [dto.name] : [])], dto => dto ? ensurePageLoaded(dto) : "missing");
    if (result.kind === "stale") return;
    if (result.value === "missing") {
      pushToast(msg("query-page-props-is-no-longer-there-so-its-properties-cannot", { name: String(row.name) }), "error");
      return;
    }
    const refusal = result.value;
    if (refusal) {
      reportPageLoadRefusal(refusal, "Its properties were not opened.");
      return;
    }
  }
  if (!loadedPage(row.name)) return;
  openPageProps(row.name, x, y);
}
