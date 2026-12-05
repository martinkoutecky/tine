import type { GraphChange } from "./backend";
import { clearOnBindingInvalidated } from "./binding";

type AppendFile = { name: string; path: string };
type MountedView = {
  published(changes: readonly GraphChange[], days: ReadonlySet<number>): void;
  keepAcrossAppend(): ((written: AppendFile) => boolean) | undefined;
};
const mounted = new Set<MountedView>();
clearOnBindingInvalidated(() => mounted.clear());

/** Subscribe for the lifetime of a mounted journal view. */
export function observeJournalViewChanges(view: MountedView): () => void {
  mounted.add(view);
  return () => { mounted.delete(view); };
}

/** Notify mounted views once after applying an outside publication. */
export function publishJournalViewChanges(changes: readonly GraphChange[], journalDays: readonly number[] = []): void {
  const days = new Set(journalDays);
  for (const view of [...mounted]) view.published(changes, days);
}

/** A background append can borrow a title's slot. Reopen any view displaced
 * by that write if the append did not reveal its file there. */
export function retainJournalViewsAcrossAppend(): (written: AppendFile) => boolean {
  const kept = [...mounted].map(view => view.keepAcrossAppend());
  return written => {
    let restored = false;
    for (const restore of kept) restored = restore?.(written) || restored;
    return restored;
  };
}
