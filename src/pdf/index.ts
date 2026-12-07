import { lazy } from "solid-js";

export { openAnnotationPdf } from "./openAnnotationPdf";
export { HL_COLOR_BG, HL_COLOR_SOLID, hlsPageName } from "./pdf";
export { type PdfAssetInfo, type PdfAssetSource } from "./pdfAssetSource";
export { currentPdfOwnership, drainPdfWork } from "./pdfOwnership";
export { PdfAreaImage } from "./view/PdfAreaImage";
export { PdfExportDialog } from "./view/PdfExportDialog";

// Load pdf.js only when a PDF is opened.
export const KeyedPdfViewer = lazy(() =>
  import("./view/PdfViewer").then((m) => ({ default: m.KeyedPdfViewer }))
);

