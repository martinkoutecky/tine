import type { Backend } from "../../interface";
import { msg } from "../../i18n";
import { graphOwner, readOwned, type Owner } from "../../owned";
import { pushToast } from "../../toasts";

/** Current annotation failures toast while the document remains readable.
 * Outside PDFs bypass the graph annotation reader entirely. */
export async function loadPdfAnnotations(api: Backend, filename: string, label: string,
  generation: number, owner: Owner, readOnly: boolean) {
  const unavailable = { kind: "unavailable" } as const;
  if (readOnly) return unavailable;
  const current = graphOwner(owner);
  try {
    const result = await readOwned(current, api.openPdf(filename, label, generation));
    return result.kind === "stale" ? unavailable : { kind: "ok", state: result.value } as const;
  } catch (error) {
    if (owner()) pushToast(msg("pdf-couldn-t-load-pdf-annotations", { detail: String(error) }), "error");
    return unavailable;
  }
}
