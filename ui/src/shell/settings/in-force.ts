// The settings as they are now, handed out so that whoever reads one hears of that one and of no other; and what follows at once when one
// is otherwise.
import { createEffect, createMemo, createRoot, on, type Accessor } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import type { Core, Device, Settings } from "../../channel";
import { isMirrored, langTag, type Language } from "../../speech";
import type { Habits } from "../../surface";
import { endingsDrawn } from "../endings";
import type { Frame } from "../frame";
import { resizer } from "../larger";
import { wears } from "../wears";

/** `take`: all of them, as the core tells them whenever one was set. */
export function settingsOf<S extends Settings | Device>(first: S): readonly [now: S, take: (all: S) => void] {
  const [now, set] = createStore(structuredClone(first));
  return [now, (all) => set(reconcile(all))];
}

/** `seen`: of these, what the notes on the screen look by: with any of it otherwise, they are drawn anew (`followsSettings`). */
export interface HabitsNow {
  readonly seen: Accessor<Pick<Habits, "arrows" | "wrapsCode" | "pinsParents" | "showsPath" | "endings">>;
  readonly all: () => Habits;
}
export const habitsOf = (core: Core, settings: Settings, device: Device): HabitsNow =>
  createRoot(() => {
    const endings = endingsDrawn(core, () => device.short_names);
    const seen = createMemo(() => ({
      arrows: device.arrows,
      wrapsCode: device.wraps_code,
      pinsParents: device.pins_parents,
      showsPath: device.dress.thread === "Path",
      endings: endings(),
    }));
    const all = (): Habits => ({
      ...seen(),
      closesPairs: device.closes_pairs,
      entersLines: device.document_mode && !settings.splits_in_document_mode,
      undoesHere: device.undoes_here,
      blankBehindLink: device.blank_behind_link,
    });
    return { seen, all };
  });

/** What else is to be otherwise on the screen as soon as a setting is. */
export const followsSettings = (core: Core, frame: Frame, seen: HabitsNow["seen"], language: Accessor<Language>): void => createRoot(() => {
  const { device, window } = frame;
  const { classList, dataset } = document.documentElement;
  // At the start `wears.js` has dressed the page before it was read, so who scrolls at once is held nowhere. But a page that is loaded anew in
  // its window was dressed as at the window's beginning.
  createEffect(on(() => ({ ...device.dress }), (dress, before) => {
    const back = before && window.keepsInSight();
    wears(dress);
    back?.();
  }));
  createEffect(() => {
    document.documentElement.lang = langTag(language());
    document.documentElement.dir = isMirrored() ? "rtl" : "ltr";
    dataset["speech"] = language();
    classList.toggle("outline-right", device.outline_from_right ?? isMirrored());
  });
  createEffect(() => void classList.toggle("document-mode", device.document_mode));
  createEffect(on([language, seen], () => window.anew(), { defer: true }));
  createEffect(on(language, () => frame.sectionsOfToday(), { defer: true })); // their titles are words of the window
  createEffect(on(() => device.size, resizer(core, window), { defer: true })); // last: it keeps in sight what the others have drawn
});
