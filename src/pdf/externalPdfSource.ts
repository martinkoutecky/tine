import { bindingCurrent, captureBinding, clearOnBindingInvalidated } from "../binding";
import { onNavigationNotice, type ExternalPdfRead } from "../navigation/leaf";

/** Read an outside PDF for the pending shared document; `signal` aborts when
 * its last view releases it (tine#985: the consent prompt dies with it). */
export type { ExternalPdfRead };
const sources = new Map<string, { filename: string; read: ExternalPdfRead }>();
clearOnBindingInvalidated(() => sources.clear());

/** Called only by the host's explicit link-open route. A saved session never
 * contains this closure. No file I/O until the new reader consumes its source. */
export function authorizeExternalPdf(viewId: string, filename: string, read: ExternalPdfRead): void {
  const binding = captureBinding();
  sources.set(viewId, { filename, read: (signal) => bindingCurrent(binding)
    ? read(signal) : Promise.reject(new Error("stale PDF graph binding")) });
}

/** Consume once: mounting a restored route or revisiting it after its document
 * was released cannot silently read an outside file again. */
export function takeExternalPdfSource(viewId: string, filename: string): ExternalPdfRead | undefined {
  const source = sources.get(viewId);
  sources.delete(viewId);
  return source?.filename === filename ? source.read : undefined;
}
onNavigationNotice((notice) => {
  if (notice.kind === "authorize-external-pdf") authorizeExternalPdf(notice.viewId, notice.filename, notice.read);
});
