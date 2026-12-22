import { lazy } from "solid-js";
// Takes the read permission a click gives; the lazy viewer below loads too late to hear it.
import "./externalPdfSource";

export { openAnnotationPdf } from "./openAnnotationPdf";
export { HL_COLOR_BG, HL_COLOR_SOLID, assetKey } from "./pdf";
export { currentPdfOwnership, drainPdfWork } from "./pdfOwnership";
export { PdfAreaImage } from "./view/PdfAreaImage";
export { PdfExportDialog } from "./view/PdfExportDialog";

// Load pdf.js only when a PDF is opened.
export const KeyedPdfViewer = lazy(() =>
  import("./view/PdfViewer").then((m) => ({ default: m.KeyedPdfViewer }))
);

