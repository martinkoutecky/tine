import { msg, render } from "../i18n/index";

// Deferred catalog messages; property getters resolve in the consuming computation.
const UI_MESSAGES = {
  "editor-today": msg("editor-today"),
  "editor-last-7-days": msg("editor-last-7-days"),
  "editor-last-30-days": msg("editor-last-30-days"),
  "editor-next-7-days": msg("editor-next-7-days"),
  "editor-this-week": msg("editor-this-week"),
};

/** Relative-range presets for the builder: each yields [startToken, endToken]
 *  using the same DSL tokens the engine resolves. */
export interface DatePreset {
  label: string;
  start: string;
  end: string;
}
export const DATE_PRESETS: DatePreset[] = [
  { get label() { return render(UI_MESSAGES["editor-today"]); }, start: "today", end: "today" },
  { get label() { return render(UI_MESSAGES["editor-last-7-days"]); }, start: "-7d", end: "today" },
  { get label() { return render(UI_MESSAGES["editor-last-30-days"]); }, start: "-30d", end: "today" },
  { get label() { return render(UI_MESSAGES["editor-next-7-days"]); }, start: "today", end: "+7d" },
  { get label() { return render(UI_MESSAGES["editor-this-week"]); }, start: "-1w", end: "+1w" },
];
