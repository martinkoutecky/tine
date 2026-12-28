import type { Accessor } from "solid-js";
import { activeLocale, formatWhen } from "../i18n";
import { backend } from "../interface";
import { utcCalendarMillis } from "../sheet";
import { reportUiFailure } from "../uiFailure";

/** Open one link, reporting the existing fixed UI failure on rejection. Settings
 * buttons use it: a `file:` source outside the graph is refused, never asked
 * (tine#985), and shows that failure. */
export function openExternal(url: string): void {
  void backend().openExternal(url).catch((error) => reportUiFailure("external-link", error));
}

/** Constant-time Euclidean month stepping; m is zero-based, including negative years. */
export function stepMonth(view: { y: number; m: number }, delta: number): { y: number; m: number } {
  const total = view.y * 12 + view.m + delta;
  return { y: Math.floor(total / 12), m: ((total % 12) + 12) % 12 };
}

/** A month grid's title, in the interface language (the grid is Gregorian). */
export const monthTitle = (view: { y: number; m: number }): string =>
  formatWhen(utcCalendarMillis(view.y, view.m, 1), "date", { calendar: "gregory", month: "long", year: "numeric", timeZone: "UTC" });

/** The grid's weekday row from `first` (0 = Sunday): "Su" in English, else the language's narrow name. */
export const weekdayNames = (first: number): string[] => {
  const weekday = activeLocale() === "en" ? "short" : "narrow";
  return Array.from({ length: 7 }, (_, i) => formatWhen(Date.UTC(2023, 0, 1 + first + i), "date", { weekday, timeZone: "UTC" }).slice(0, 2));
};

/** Merge, publish and persist exactly one options object, with no effects or extra copies. */
export function optionsUpdater<T extends object>(read: Accessor<T>, set: (next: T) => unknown, save: (next: T) => void) {
  return (patch: Partial<T>): void => {
    const next = { ...read(), ...patch };
    set(next);
    save(next);
  };
}
