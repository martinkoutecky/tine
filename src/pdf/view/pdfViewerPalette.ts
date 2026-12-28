import { prefChoices, type PrefValue } from "../../prefs";
import { HL_COLOR_RGB } from "../pdf";

export const COLORS = Object.keys(HL_COLOR_RGB);
export const PDF_THEMES = prefChoices("pdfTheme");
export type PdfTheme = PrefValue<"pdfTheme">;
