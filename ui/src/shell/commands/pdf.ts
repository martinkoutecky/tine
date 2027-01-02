// PDF reader commands (chapter 11, row 70; design/22, O2).
import { pdfInfoFor, sendToPdf } from "../pdf-host";
import type { Command } from "./command";

export const pdf: readonly Command[] = [
  { name: "pdf/zoom-in", keys: [], run: (_, at) => sendToPdf(at.column, "ZoomIn") },
  { name: "pdf/zoom-out", keys: [], run: (_, at) => sendToPdf(at.column, "ZoomOut") },
  { name: "pdf/zoom-reset", keys: [], run: (_, at) => sendToPdf(at.column, "ZoomReset") },
  { name: "pdf/fit-width", keys: [], run: (_, at) => sendToPdf(at.column, "FitWidth") },
  { name: "pdf/fit-page", keys: [], run: (_, at) => sendToPdf(at.column, "FitPage") },
  { name: "pdf/outline", keys: [], run: (_, at) => sendToPdf(at.column, "ToggleOutline") },
  { name: "pdf/rotate", keys: [], run: (_, at) => sendToPdf(at.column, "Rotate") },
  {
    name: "pdf/second-view",
    keys: [],
    run(frame, at) {
      const info = pdfInfoFor(at.column);
      if (!info) return false;
      frame.openSecondPdfView(info.file, info.kept);
      return true;
    },
  },
];
