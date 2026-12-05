import { msg } from "./i18n";
/** S1 of the native-integrations batch (ADR 0073): shared items wait in the
 * app-owned share inbox (src-tauri/src/share_inbox.rs) and reach the graph
 * only here, through the quick-capture writer inside `writeOwned`, as a new
 * block at the bottom of a journal (OG's behaviour, approved by Martin). An
 * item is removed from the inbox only after its write reached disk; a failed
 * write keeps it and says so.
 *
 * Loss-free first, then no duplicates (manager decision, review rounds 1-2).
 * Every step that touches the graph is preceded by a durable `prepared.json`,
 * and acknowledgement never rests on content equality:
 * 1. bound: the graph and ordinal are saved before the first journal read;
 *    the file or proposal is saved once selected. `{date}` uses the frozen label;
 * 2. shaped: the item's files are imported into that graph only, once, and
 *    the shaped Markdown and asset names are recorded before any append;
 * 3. armed: inside the admitted read the append uses, the day file's
 *    revision is recorded, then the block is inserted and flushed with no
 *    further await;
 * 4. written: set as soon as the append reached disk, before the commit.
 * Recovery acts only in the recorded graph (another graph keeps the item
 * silently). Replay appends only when the day owner confirms the recorded
 * file or vacant proposal. A `written` item is only committed. A crash after
 * the journal flush and before `written` reached disk can duplicate an
 * append to an existing file.
 * Within one process, `appended` remembers the blocks an item's append put
 * in the store, by block id (never by content): a failed flush is retried on
 * those same blocks instead of appending a second copy, and a flush that
 * succeeded is marked `written` even if writing that marker failed before.
 *
 * Runs one pass at a time, at launch (after the graph loaded), when the app
 * returns to the foreground, and when a native producer signals an arrival.
 * Cost per pass: one inbox listing plus, per new item, one journal page read,
 * five `prepared.json` writes and one append. A bound item resumes at its
 * first unfinished stage. */
import { createRoot, createEffect, on } from "solid-js";
import { backend, isTauri } from "./backend";
import { bindingOwner, readOwned, writeOwned } from "./owned";
import { clearOnBindingInvalidated } from "./binding";
import { graphMeta } from "./graphSession";
import { onAppReturn } from "./windowRealm";
import { pushToast } from "./toasts";
import { journalTitle, appNow, localDayKey } from "./journal";
import { admitRead, admitSelectedJournalDay, appendToJournalDay, appendToSelectedJournalDay, flushPage, formatForPage, pageByName, trackAssetWrite } from "./document";
import { loadedDayDestination, selectedJournalDay } from "./dayDestination";
import { assetFileName, assetMarkdown } from "./media";
import { asOutlineBlock, captureTime, shapeShare } from "./shareShape";
import { type BlockTarget, open } from "./navigation";
import type { NativeShareInbox, ShareInboxItem, SharePrepared } from "./nativeTineLinks";
import type { PageRead } from "./types";

/** The toast the in-app quick capture shows (App.tsx `installQuickCaptureReceiver`). */
export const CAPTURED_TOAST = msg("share-ingest-captured");

/** done: written and removed; kept: retried later, the user is told;
 * elsewhere: bound to another graph, kept silently; stale: the binding moved. */
type Outcome = "done" | "kept" | "elsewhere" | "stale";

/** This process's appends per item, for the bound graph only (cleared when
 *  the binding goes): the day, the root block ids, and whether the flush
 *  reached disk. */
const appended = new Map<string, { day: string; path?: string; ids: string[]; durable: boolean }>();
clearOnBindingInvalidated(() => appended.clear());

/** A process restart forgets `appended` (tests that simulate one). */
export function resetShareIngestForTests(): void {
  appended.clear();
}

/** The item's blocks from this process's append, still in the loaded slot. */
function stillInStore(entry: { day: string; ids: string[] }): boolean {
  const roots = pageByName(entry.day)?.roots ?? [];
  return entry.ids.length > 0 && entry.ids.every((id) => roots.includes(id));
}

function stillInSelectedFile(entry: { day: string; path?: string; ids: string[] }): boolean {
  const page = pageByName(entry.day);
  return entry.path !== undefined && (page?.id ?? page?.proposalPath) === entry.path && stillInStore(entry);
}

function basename(path: string): string {
  return path.split(/[\\/]/).pop() ?? "";
}

/** Import the item's files into the bound graph and shape its block (OG
 * transcription in shareShape.ts). */
async function shape(item: ShareInboxItem, day: string, live: () => boolean, page?: PageRead): Promise<{ markdown: string | null; assets: string[] } | "stale"> {
  const owner = bindingOwner(live);
  const format = page ? page.format ?? "md" : formatForPage(day);
  const pagePath = page ? page.id : pageByName(day)?.id;
  const names: string[] = [];
  const links: string[] = [];
  for (const resource of item.resources) {
    const label = resource.name || basename(resource.path) || undefined;
    const imported = await writeOwned(owner, trackAssetWrite(
      backend().importAsset(resource.path, assetFileName(label), backend().graphBindingGeneration())));
    if (imported.kind === "stale") return "stale";
    names.push(imported.value);
    links.push(assetMarkdown(imported.value, { label, pagePath, format }));
  }
  const meta = graphMeta();
  const content = shapeShare({ source: item.source, text: item.text, title: item.title, url: item.url, assets: links }, {
    time: captureTime(item.created ? new Date(item.created) : appNow()),
    date: day,
    format,
    textTemplate: meta?.quick_capture_template_text,
    mediaTemplate: meta?.quick_capture_template_media,
  });
  return { markdown: content === null ? null : asOutlineBlock(content), assets: names };
}

async function ingestOne(inbox: NativeShareInbox, item: ShareInboxItem, owner: () => boolean): Promise<Outcome | BlockTarget> {
  const meta = graphMeta();
  if (!meta?.root) return "stale";
  const graph = meta.root;
  // Android's share Activity brings Tine forward. iOS shares/App Intents
  // save without opening it. Recovery is deliberately silent navigation-wise.
  const reveal = item.source === "android" && !item.prepared;
  let prepared: SharePrepared | null = item.prepared ?? null;
  let ordinal = prepared?.ordinal;
  if (!prepared) {
    const now = appNow();
    ordinal = localDayKey(now);
    prepared = { graph, day: journalTitle(now), markdown: null, assets: [], armed: null, written: false, ordinal };
    await inbox.prepare(item.id, prepared);
    if (!owner()) return "stale";
  } else if (ordinal === undefined) {
    return ingestLegacyShare(inbox, item, owner);
  }
  if (prepared.written) {
    // Its block reached disk before this record did: flush whatever of that
    // day is still pending here (in its own graph only), then acknowledge.
    // A later edit or removal of the block is the user's (never re-appended).
    const mine = appended.get(item.id);
    if (prepared.graph === graph && mine && stillInSelectedFile(mine)) {
      const flushed = await saveDay(owner, mine.day);
      if (flushed !== "done") return flushed;
    }
    await inbox.commit(item.id);
    return "done";
  }
  if (prepared.graph !== graph) return "elsewhere";
  const mine = appended.get(item.id);
  if (mine?.durable) return acknowledge(inbox, item.id, prepared);
  const nativeOwner = bindingOwner(owner);
  const read = await readOwned(nativeOwner, backend().journalDay(ordinal));
  if (read.kind === "stale") return "stale";
  const selected = selectedJournalDay(read.value);
  if (!selected) return "kept";
  const { page, target: destination } = selected;
  if (prepared.destination) {
    if (destination.path !== prepared.destination.path
      || destination.proposed !== prepared.destination.proposed) return "kept";
  } else {
    prepared = { ...prepared, ordinal, destination: { path: destination.path, proposed: destination.proposed } };
    await inbox.prepare(item.id, prepared);
    if (!owner()) return "stale";
  }
  if (prepared.markdown === null) {
    // 2. Import and shape once; recorded before any append.
    const shaped = await shape(item, prepared.day, owner, page);
    if (shaped === "stale") return "stale";
    // Nothing to write (a template that drops every field): keep the item.
    if (shaped.markdown === null) return "kept";
    prepared = { ...prepared, markdown: shaped.markdown, assets: shaped.assets };
    await inbox.prepare(item.id, prepared);
    if (!owner()) return "stale";
  }
  const record = prepared;
  const markdown = prepared.markdown;
  if (markdown === null) return "kept";
  if (mine && mine.path === destination.path && stillInSelectedFile(mine)) {
    // The earlier flush failed; these blocks are ours: save them, no copy.
    const saved = await saveDay(owner, mine.day);
    if (saved !== "done") return saved;
    mine.durable = true;
    return acknowledge(inbox, item.id, record);
  }
  appended.delete(item.id);
  // 3. Arm inside the admitted read, then append into exactly the recorded day.
  const admission = await admitRead(nativeOwner, () => Promise.resolve(selected), ({ page }) => [page.name],
    selected => admitSelectedJournalDay(selected, "Nothing was captured into it."));
  if (admission.kind === "stale") return "stale";
  if (!admission.value) return "kept";
  let armed = record;
  const entry = { day: admission.value.name, path: destination.path, ids: [] as string[], durable: false };
  const written = await writeOwned(owner, appendToSelectedJournalDay(admission.value, markdown, async (before) => {
    armed = { ...record, armed: { before } };
    await inbox.prepare(item.id, armed);
    return true;
  }, (ids) => {
    entry.ids = ids;
    appended.set(item.id, entry);
  }));
  if (written.kind === "stale") return "stale";
  if (!written.value) return "kept";
  entry.durable = true;
  const saved = pageByName(entry.day);
  const receipt = saved?.id === entry.path ? loadedDayDestination(saved) : undefined;
  await acknowledge(inbox, item.id, armed);
  return reveal && receipt && entry.ids.length
    ? { ...receipt, block: entry.ids[0] }
    : "done";
}

async function ingestLegacyShare(inbox: NativeShareInbox, item: ShareInboxItem, owner: () => boolean): Promise<Outcome | BlockTarget> {
  const graph = graphMeta()?.root;
  if (!graph) return "stale";
  // Android's share Activity brings Tine forward. iOS shares/App Intents
  // save without opening it. Recovery is deliberately silent navigation-wise.
  const reveal = item.source === "android" && !item.prepared;
  let prepared: SharePrepared | null = item.prepared ?? null;
  if (prepared?.written) {
    // Its block reached disk before this record did: flush whatever of that
    // day is still pending here (in its own graph only), then acknowledge.
    // A later edit or removal of the block is the user's (never re-appended).
    if (prepared.graph === graph) {
      const flushed = await saveDay(owner, prepared.day);
      if (flushed !== "done") return flushed;
    }
    await inbox.commit(item.id);
    return "done";
  }
  if (prepared && prepared.graph !== graph) return "elsewhere";
  if (!prepared) {
    // 1. Bind the item to this graph and freeze its day before any graph write.
    prepared = { graph, day: journalTitle(appNow()), markdown: null, assets: [], armed: null, written: false };
    await inbox.prepare(item.id, prepared);
    if (!owner()) return "stale";
  }
  if (prepared.markdown === null) {
    // 2. Import and shape once; recorded before any append.
    const shaped = await shape(item, prepared.day, owner);
    if (shaped === "stale") return "stale";
    // Nothing to write (a template that drops every field): keep the item.
    if (shaped.markdown === null) return "kept";
    prepared = { ...prepared, markdown: shaped.markdown, assets: shaped.assets };
    await inbox.prepare(item.id, prepared);
    if (!owner()) return "stale";
  }
  const record = prepared;
  const markdown = prepared.markdown;
  if (markdown === null) return "kept";
  const mine = appended.get(item.id);
  if (mine && mine.day === record.day) {
    if (mine.durable) return acknowledge(inbox, item.id, record);
    if (stillInStore(mine)) {
      // The earlier flush failed; these blocks are ours: save them, no copy.
      const saved = await saveDay(owner, record.day);
      if (saved !== "done") return saved;
      mine.durable = true;
      return acknowledge(inbox, item.id, record);
    }
  }
  appended.delete(item.id);
  // 3. Arm inside the admitted read, then append into exactly the recorded day.
  let armed = record;
  const entry = { day: record.day, ids: [] as string[], durable: false };
  const written = await writeOwned(owner, appendToJournalDay(record.day, markdown, async (before) => {
    armed = { ...record, armed: { before } };
    await inbox.prepare(item.id, armed);
    return true;
  }, (ids) => {
    entry.ids = ids;
    appended.set(item.id, entry);
  }));
  if (written.kind === "stale") return "stale";
  if (!written.value) return "kept";
  entry.durable = true;
  await acknowledge(inbox, item.id, armed);
  return reveal && entry.ids.length
    ? { name: entry.day, pageKind: "journal", block: entry.ids[0], path: pageByName(entry.day)?.id }
    : "done";
}

/** Save journal `day` of the bound graph through the audited path: "done"
 *  once it is on disk (a no-op when nothing is pending). */
async function saveDay(owner: () => boolean, day: string): Promise<Outcome> {
  const saved = await writeOwned(owner, flushPage(day));
  if (saved.kind === "stale") return "stale";
  return saved.value ? "done" : "kept";
}

/** 4. The block is on disk: record `written`, then remove the item. */
async function acknowledge(inbox: NativeShareInbox, id: string, record: SharePrepared): Promise<Outcome> {
  await inbox.prepare(id, { ...record, written: true });
  await inbox.commit(id);
  appended.delete(id);
  return "done";
}

/** One pass over the inbox. Resolves when it finished; never rejects. */
export async function ingestShares(): Promise<void> {
  const inbox = backend().tineLinks?.inbox;
  if (!inbox || !graphMeta()) return;
  const owner = bindingOwner();
  let landing: BlockTarget | undefined;
  try {
    const listing = await inbox.list();
    if (listing.rejected > 0 && owner()) pushToast(
      msg("share-ingest-rejected", { count: listing.rejected }), "error");
    for (const item of listing.items) {
      let outcome: Outcome | BlockTarget;
      try {
        outcome = await ingestOne(inbox, item, owner);
      } catch (error) {
        if (!owner()) return;
        pushToast(msg("share-ingest-a-shared-item-couldn-t-be-added-to", { error: String(error) }), "error");
        continue;
      }
      if (!owner() || outcome === "stale") return;
      if (outcome === "elsewhere") continue;
      if (outcome === "kept") {
        pushToast(msg("share-ingest-shared-item-retry"), "error");
        continue;
      }
      if (typeof outcome !== "string") landing = outcome;
      pushToast(msg(CAPTURED_TOAST.id), "info");
    }
    if (landing && owner()) open(landing, "here", { show: "in-page" });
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
