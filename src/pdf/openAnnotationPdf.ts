import { resolveAnnotationPdf } from "../document";
import { msg } from "../i18n";
import { openPdf } from "../navigation";
import { pushToast } from "../toasts";
import type { PageKind } from "../types";

/** An annotation can be visible in a preview before its source page is loaded.
 * Route only after the document supplies its PDF. */
export function openAnnotationPdf(page: string, hlPage: number, highlightId: string, kind: PageKind = "page"): void {
  void resolveAnnotationPdf(page, kind, file => {
    if (file) openPdf(file, file, hlPage, highlightId);
    else pushToast(msg("render-couldn-t-find-the-pdf-for-this-highlight"), "error");
  }).catch(() => { pushToast(msg("render-couldn-t-open-the-pdf-for-this-highlight"), "error"); });
}
