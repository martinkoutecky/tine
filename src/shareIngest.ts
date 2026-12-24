import { createRoot, createEffect, on } from "solid-js";
import { backend, isTauri } from "./interface";
import { ShareReceipt } from "./nativeTineLinks";
import { graphMeta, graphTransitioning } from "./graphSession";
import { msg, type Msg } from "./i18n";
import { bindingOwner } from "./owned";
import { pushToast } from "./toasts";
import { onAppReturn } from "./windowRealm";

const say = (message: Msg, written: boolean) => pushToast(message, written ? "info" : "error");

/** One pass over the inbox. Resolves when it finished; never rejects. */
export async function ingestShares(): Promise<void> {
  const inbox = backend().tineLinks?.inbox;
  if (!inbox || !graphMeta() || graphTransitioning()) return;
  const owner = bindingOwner();
  let reveal: ShareReceipt | undefined;
  try {
    const listing = await inbox.list(owner);
    if (listing.rejected > 0 && owner()) pushToast(
      msg("share-ingest-rejected", { count: listing.rejected }), "error");
    for (const item of listing.items) {
      let outcome: Awaited<ReturnType<typeof listing.appendToDay>>;
      try {
        outcome = await listing.appendToDay(item.ordinal, item.id, item.content);
      } catch (error) {
        if (!owner()) return;
        pushToast(msg("share-ingest-a-shared-item-couldn-t-be-added-to", { error: String(error) }), "error");
        continue;
      }
      if (!owner() || outcome.kind === "refused") return;
      if (outcome.kind === "written" && outcome.reveal) reveal = outcome.receipt;
      if (outcome.message) say(outcome.message, outcome.kind === "written");
    }
    if (reveal) await ShareReceipt.open(reveal);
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

/** Ingest when a graph is bound and its opening (or a refused move) is over, on
 * foreground return and on native arrival.
 * Returns an idempotent disposer. */
export async function installShareIngest(alive: () => boolean): Promise<() => void> {
  const inbox = backend().tineLinks?.inbox;
  if (!isTauri() || !inbox) return () => {};
  let disposed = false;
  const run = () => { if (!disposed && alive()) void requestShareIngest(); };
  const disposeRoot = createRoot((dispose) => {
    createEffect(on(() => graphTransitioning() ? undefined : graphMeta()?.root, (root) => { if (root) run(); }));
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
