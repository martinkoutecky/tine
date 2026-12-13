/** The window's export client: an outline of blocks as text, HTML or OPML, rendered or as source, with
 * references and embeds resolved by the caller. This file is the only door; production code outside
 * src/render/export imports from here (`npm run check:window`). SURFACE.txt lists every export. */
export { DEFAULT_EXPORT_OPTIONS, type ExportContent, type ExportNode, type ExportOptions, type IndentStyle, type MaxDepth, dashedOutlineBlockLines, exportOutline } from "./exportText";
export { exportDepthProjection, projectExportNodes } from "./exportProjection";
export { exportMacroArg, exportMacroKey, exportPreviewTargets } from "./exportMarkup";
export { exportHtml } from "./exportHtml";
export { exportOpml } from "./exportOpml";
