import { createRoot, createEffect, on } from "solid-js";
import { backend, isTauri } from "./backend";
import { appendToDay } from "./document";
import { graphMeta } from "./graphSession";
import { msg } from "./i18n";
import { appNow, localDayKey } from "./journal";
import { open } from "./navigation";
import { bindingOwner } from "./owned";
import { pushToast } from "./toasts";
import { onAppReturn } from "./windowRealm";

/** The toast the in-app quick capture shows (App.tsx `installQuickCaptureReceiver`). */
export const CAPTURED_TOAST = msg("share-ingest-captured");

/** One pass over the inbox. Resolves when it finished; never rejects. */
export async function ingestShares(): Promise<void> {
  const inbox = backend().tineLinks?.inbox;
  if (!inbox || !graphMeta()) return;
  const owner = bindingOwner();
  let reveal: (() => void) | undefined;
  try {
    const listing = await inbox.list();
    if (listing.rejected > 0 && owner()) pushToast(
      msg("share-ingest-rejected", { count: listing.rejected }), "error");
    for (const item of listing.items) {
      let outcome: Awaited<ReturnType<typeof appendToDay>>;
      try {
        const now = appNow();
        const day = item.prepared ? item.prepared.ordinal : localDayKey(now);
        // Android brings Tine forward for fresh items. Background shares and
        // retries leave the current page open.
        const openBlock = item.source === "android" && !item.prepared ? open : undefined;
        outcome = await appendToDay(day, item, now, inbox, owner, openBlock);
      } catch (error) {
        if (!owner()) return;
        pushToast(msg("share-ingest-a-shared-item-couldn-t-be-added-to", { error: String(error) }), "error");
        continue;
      }
      if (!owner() || outcome.kind === "refused") return;
      if (outcome.kind === "pending") {
        if (outcome.reason === "different-graph") continue;
        pushToast(msg("share-ingest-shared-item-retry"), "error");
        continue;
      }
      if (outcome.reveal) reveal = outcome.reveal;
      pushToast(msg(CAPTURED_TOAST.id), "info");
    }
    if (owner()) reveal?.();
  } catch (error) {
    if (owner()) pushToast(msg("share-ingest-couldn-t-read-tine-s-share-inbox", { error: String(error) }), "error");
  }
}

let running: Promise<void> | null = null;
let again = false;

/** Run a pass now, or once more after the running one. */
export function requestShareIngest(): Promise<void> {
  if (running) { again = true; return running; }
  running = (async () => {
    try {
      do { again = false; await ingestShares(); } while (again);
    } finally { running = null; }
  })();
  return running;
}

/** Ingest when a graph is bound, on foreground return and on native arrival.
 * Returns an idempotent disposer. */
export async function installShareIngest(alive: () => boolean): Promise<() => void> {
  const inbox = backend().tineLinks?.inbox;
  if (!isTauri() || !inbox) return () => {};
  let disposed = false;
  const run = () => { if (!disposed && alive()) void requestShareIngest(); };
  const disposeRoot = createRoot((dispose) => {
    createEffect(on(() => graphMeta()?.root, (root) => { if (root) run(); }));
    return dispose;
  });
  const offReturn = onAppReturn(run);
  let unlisten: () => void = () => {};
  try { unlisten = await inbox.subscribe(run); }
  catch { /* desktop has no producer plugin; launch and resume still ingest */ }
  if (disposed || !alive()) unlisten();
  return () => {
    if (disposed) return;
    disposed = true;
    disposeRoot();
    offReturn();
    unlisten();
  };
}
