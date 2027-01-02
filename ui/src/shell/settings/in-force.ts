// The settings as they are now, handed out so that whoever reads one hears of that one and of no other.
import type { Device, MadeTheme, Settings } from "../../channel";
import { batch } from "solid-js";
import { createStore, reconcile } from "solid-js/store";

/** `take`: all of them, as the core tells them whenever one was set. */
export function settingsOf<S extends Settings | Device>(first: S): readonly [now: S, take: (all: S) => void] {
  const [now, set] = createStore(structuredClone(first));
  return [now, (all) => batch(() => {
    const worn = wornIn(now);
    // loaded again, a theme has the same id: who wears it is to hear of it, whatever in it is otherwise
    if (worn && JSON.stringify(worn) !== JSON.stringify(wornIn(all))) set(reconcile({ ...all, dress: { ...(all as Device).dress, made: null } }));
    set(reconcile(all));
  })];
}
const wornIn = (all: Settings | Device): MadeTheme | null => ("dress" in all ? all.dress.made : null);
