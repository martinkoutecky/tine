// The settings as they are now, handed out so that whoever reads one hears of that one and of no other.
import type { Device, Settings } from "../../channel";
import { createStore, reconcile } from "solid-js/store";

/** `take`: all of them, as the core tells them whenever one was set. */
export function settingsOf<S extends Settings | Device>(first: S): readonly [now: S, take: (all: S) => void] {
  const [now, set] = createStore(structuredClone(first));
  return [now, (all) => set(reconcile(all))];
}
