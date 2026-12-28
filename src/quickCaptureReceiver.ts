import { backend, isTauri } from "./interface";
import { dbg } from "./debug";
import { appendToTodayJournal, captureToPage, flushPage, node, loadedPage, watchCapture } from "./document";
import { bindingOwner, ownedWhen, readOwned, readOwnedResource, writeOwned, type WriteOwner } from "./owned";
import { pushToast } from "./toasts";
import { msg } from "./i18n";
import { graphConfig } from "./graphSession";
import { journalClock, journalTitle, type Selected } from "./journal";
import { current as currentRouter, open, pageTargetFromFeedPage } from "./navigation";
import type { PageTarget } from "./navigation/leaf";
import { captureTime } from "./shareShape";
import {
  captureDestination, shouldRedirect, templateOutline,
} from "./quickCaptureConfig";
import type { WindowEvents } from "./interface/ipc.gen";

/** The titles of the captures that the Quick Capture window has and could not keep, also when it is hidden. It
 *  writes what it can first. A window that does not answer in three seconds counts as one that could not. */
export async function unsavedCaptures(): Promise<readonly string[]> {
  if (!isTauri()) return [];
  try {
    if (!await backend().captureAnswers()) return [];
    const { emitTo, listen }: WindowEvents = await import("@tauri-apps/api/event");
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    let answer!: (titles: string[]) => void;
    const answered = new Promise<string[]>((done) => { answer = done; });
    const stop = await listen("capture-unsaved", (e) => answer(e.payload.titles));
    const late = setTimeout(() => answer([""]), 3000);
    try {
      await emitTo("capture", "capture-request-unsaved", { target: getCurrentWindow().label });
      return await answered;
    } finally { clearTimeout(late); stop(); }
  } catch (error) {
    dbg(`the capture window was not asked: ${String(error)}`);
    return [""];
  }
}

/** Install the graph window's capture receiver. Each request is deduplicated
 * by id (100 completed ids retained); writes use the document capture door.
 * Work is O(captured blocks + destination page). Transport setup failures reject;
 * Requests must carry the native capture-show binding generation; stale or
 * missing generations acknowledge false. The surface owner covers registration
 * and callbacks; writes capture bindingOwner before starting. Save failure
 * acknowledges false and preserves the sender's scratch. A retry of an
 * inserted capture never inserts again: it acknowledges true only when the
 * page is settled AND a save of Tine's own wrote a version that held the
 * captured blocks (`watchCapture`); settled without that proof acknowledges
 * false with `unproved`. Dispose
 * the returned listener when the app surface retires. */
export async function installQuickCaptureReceiver(live: WriteOwner = ownedWhen(() => true)): Promise<() => void> {
  const owner = ownedWhen(live);
  // Forget changes only process-memory custody. Its result remains meaningful
  // after the graph or listener that acquired the claim has retired.
  const receiptOwner = ownedWhen(() => true);
  const inFlight = new Map<string, Promise<boolean>>();
  const selectedDays = new Map<string, Selected>();
  // Pending insertions are retained independently of the completed-id cap.
  const landed = new Map<string, { name: string; id: string | undefined; file: PageTarget | undefined; owner: WriteOwner; watch: ReturnType<typeof watchCapture> }>();
  // Retries whose page settled without the proof above.
  const unproved = new Set<string>();
  const uncertain = new Set<string>();
  // A failed receipt lookup proves neither insertion nor non-insertion. Keep
  // the retry identity, but offer only a plain retry until custody is known.
  const unconfirmed = new Set<string>();
  const receiptStatus = async (id: string) => {
    try {
      // The listener surface owns this read, deliberately across graph bindings.
      const result = await readOwned(owner, backend().captureReceipt(id, "status", backend().graphBindingGeneration()));
      if (result.kind === "stale") { unconfirmed.add(id); return "unknown"; }
      const status = result.value;
      unconfirmed.delete(id);
      if (status === "pending") uncertain.add(id);
      return status;
    } catch {
      unconfirmed.add(id);
      return "unknown";
    }
  };
  const completed = new Map<string, boolean>();
  const completedOrder: string[] = [];
  const rememberCompleted = (id: string, ok: boolean) => {
    completed.set(id, ok);
    completedOrder.push(id);
    while (completedOrder.length > 100) {
      const old = completedOrder.shift();
      if (old) completed.delete(old);
    }
  };
  const { emitTo, listen }: WindowEvents = await import("@tauri-apps/api/event");
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const windowLabel = getCurrentWindow().label;
  const ack = (id: string | undefined, ok: boolean) => {
    if (id) void emitTo("capture", "quick-capture-ack", { id, ok,
      ...(!ok && (landed.has(id) || uncertain.has(id) || unconfirmed.has(id)) ? { landed: true } : {}),
      ...(!ok && uncertain.has(id) ? { closedGraph: true } : {}),
      ...(!ok && unproved.has(id) ? { unproved: true } : {}),
    });
  };
  if (!owner()) return () => {};
  // A capture stops needing proof when it is acknowledged saved, or when its
  // sender gives it up: then its watch and every record of its id go.
  const abandonment = await readOwnedResource(owner, listen("quick-capture-abandon", async (e) => {
    const id = e.payload?.id;
    if (!id || e.payload.target !== windowLabel) return;
    await inFlight.get(id);
    landed.get(id)?.watch?.release();
    for (const kept of [selectedDays, landed, unproved, uncertain, unconfirmed]) kept.delete(id);
  }), (unlisten) => unlisten());
  if (abandonment.kind !== "current") return () => {};
  const registration = await readOwnedResource(owner, listen("quick-capture", async (e) => {
    // WebKitGTK currently exposes targeted Tauri events to every graph
    // listener in this process. Treat the payload label as the authority so
    // only the selected graph can ever perform the write.
    if (!owner() || e.payload?.target !== windowLabel) return;
    const id = e.payload?.id;
    if (id && completed.has(id)) {
      ack(id, completed.get(id) ?? false);
      return;
    }
    const existing = id ? inFlight.get(id) : undefined;
    if (existing) {
      ack(id, await existing);
      return;
    }
    if (!Number.isSafeInteger(e.payload.bindingGeneration) || e.payload.bindingGeneration <= 0
        || e.payload.bindingGeneration !== backend().graphBindingGeneration()) {
      const status = id ? await receiptStatus(id) : "missing";
      ack(id, status === "saved");
      return;
    }
    const saveOwner = bindingOwner(owner);
    const text = e.payload?.text ?? "";
    if (!text.trim()) {
      ack(id, false);
      return;
    }
    // A title routes the capture to a NEW (or existing) page; empty → today.
    // GH #832/#833: OG's `:quick-capture-options` / `:quick-capture-templates`
    // (quickCaptureConfig.ts). A typed title still wins; unset keys change nothing.
    const config = graphConfig();
    const selected = id ? selectedDays.get(id) : undefined;
    const destination = selected ? { kind: "journal" as const } : captureDestination(e.payload?.title, config);
    const choice = selected ?? journalClock.select();
    if (id && destination.kind === "journal" && !selected) selectedDays.set(id, choice);
    const title = destination.kind === "page" ? destination.name : "";
    const shape = (nodes: Parameters<typeof templateOutline>[0]) => templateOutline(nodes, config, {
      time: captureTime(choice.at), date: journalTitle(choice.at), format: config.preferred_format,
    });
    const save = async () => {
      let ok = false;
      let written: PageTarget | undefined;
      let newClaim = false;
      const forgetUninserted = async (): Promise<boolean | undefined> => {
        if (id && newClaim && !landed.has(id)) {
          const forgotten = await writeOwned(receiptOwner, backend().captureReceipt(id, "forget", e.payload.bindingGeneration));
          newClaim = false;
          return forgotten.kind === "current" ? forgotten.value === "saved" : undefined;
        }
      };
      try {
        const prior = id ? landed.get(id) : undefined;
        let insertion: Pick<NonNullable<typeof prior>, "name" | "id" | "file"> | undefined = prior;
        // Native process memory outlives this listener/WebView. A claim precedes
        // insertion, so a reload at any await cannot authorize a second insert.
        // Legacy idless deliveries are one-shot inserts, as before; they have
        // no acknowledgement/retry protocol to claim.
        if (id) {
          const claimed = await writeOwned(saveOwner, backend().captureReceipt(id, "claim", e.payload.bindingGeneration)
            .then(receipt => { newClaim = receipt === "new"; return receipt; }));
          if (claimed.kind === "stale") {
            // No insertion was called. Only this newly claimed attempt may
            // forget its pending receipt, even after its binding retired.
            const forgotten = await forgetUninserted();
            return forgotten ?? (await receiptStatus(id) === "saved");
          }
          const receipt = claimed.value;
          if (receipt === "saved") return true;
          if ((receipt === "pending" && !prior) || (prior && !prior.owner())) {
            if (receipt === "new" || receipt === "pending") uncertain.add(id);
            return false;
          }
        }
        const inserted = (name: string, ids: string[]) => {
          const page = loadedPage(name);
          const path = page?.id ?? page?.proposalPath;
          insertion = { name, id: ids[0], file: page && path ? pageTargetFromFeedPage({ ...page, id: path }) : undefined };
          if (id) landed.set(id, { ...insertion, owner: saveOwner, watch: watchCapture(name, ids) });
        };
        // The barrier says the page is settled now; only the watch says a save
        // held this capture (Use disk settles the page without it).
        const retried = async (inserted: NonNullable<typeof prior>) => {
          unproved.delete(id!);
          if (!inserted.owner() || !await flushPage(inserted.name)) return false;
          if (inserted.watch?.proved) return true;
          unproved.add(id!);
          return false;
        };
        const result = await writeOwned(saveOwner, prior
          ? retried(prior)
          : destination.kind === "page" ? captureToPage(destination.name, text, inserted, shape) : appendToTodayJournal(text, inserted, shape, choice.day));
        ok = result.kind === "current" && result.value;
        if (ok && insertion) {
          // A named creation learns its file path at publication. Existing
          // files and journal proposals already supplied it at insertion.
          const page = insertion.id ? loadedPage(node(insertion.id)?.page ?? "") : undefined;
          written = insertion.file ?? (page?.id ? pageTargetFromFeedPage(page) : undefined);
        }
        if (ok && id) {
          const remembered = await writeOwned(saveOwner, backend().captureReceipt(id, "saved", e.payload.bindingGeneration));
          if (remembered.kind === "stale") ok = await receiptStatus(id) === "saved";
        } else {
          ok = (await forgetUninserted()) ?? false;
        }
      } catch {
        ok = false;
        // A known-new claim with no insertion callback remains safe to drop.
        // If transport fails, retain it and ask status conservatively below.
        let forgotten: boolean | undefined;
        try { forgotten = await forgetUninserted(); } catch { /* status decides custody */ }
        if (id) ok = forgotten ?? (await receiptStatus(id) === "saved");
      }
      if (saveOwner()) {
        if (!ok) pushToast(msg("app-capture-couldn-t-be-saved-its-text"), "error");
        else if (title) pushToast(msg("app-captured-to", { title }), "info");
        else pushToast(msg("app-captured-to-today-s-journal"), "info");
        if (ok) {
          const shown = currentRouter().route();
          const shownPath = shown.kind === "page" ? shown.path ?? loadedPage(shown.name)?.id : undefined;
          if (written?.path && shouldRedirect(config, written.path, shownPath)) {
            open(written);
          }
        }
      }
      return ok;
    };
    const promise = save();
    if (id) inFlight.set(id, promise);
    const ok = await promise;
    if (id) {
      inFlight.delete(id);
      if (ok) {
        selectedDays.delete(id);
        landed.get(id)?.watch?.release();
        landed.delete(id);
        rememberCompleted(id, ok);
      }
    }
    ack(id, ok);
  }), (unlisten) => unlisten());
  if (registration.kind !== "current") { abandonment.value(); return () => {}; }
  return () => {
    for (const { watch } of landed.values()) watch?.release();
    abandonment.value();
    registration.value();
  };
}

