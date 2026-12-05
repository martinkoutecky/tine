import { backend } from "../../backend";
import { clearOnBindingInvalidated } from "../../binding";
import { loadedDayDestination, selectedJournalDay } from "../../dayDestination";
import { graphMeta } from "../../graphSession";
import { appNow, journalTitle } from "../../journal";
import { assetFileName, assetMarkdown } from "../../media";
import type { NativeShareInbox, ShareInboxItem, SharePrepared } from "../../nativeTineLinks";
import type { BlockTarget, open } from "../../navigation";
import { bindingOwner, readOwned, writeOwned, type WriteOwner } from "../../owned";
import { asOutlineBlock, captureTime, shapeShare } from "../../shareShape";
import type { PageRead } from "../../types";
import { admitRead } from "../readAdmission";
import { trackAssetWrite } from "../assetWrites";
import { flushPage } from "../host/wiring";
import { formatForPage, pageByName } from "../model";
import { admitSelectedJournalDay } from "../workingSet";
import { appendToJournalDay, appendToSelectedJournalDay } from "./capture";

type ShareAppend =
  | { kind: "written"; blockIds: readonly string[]; reveal?: () => void }
  | { kind: "pending"; reason: "retry" | "different-graph" }
  | { kind: "refused"; reason: "stale" };

const retry = { kind: "pending", reason: "retry" } as const;
const stale = { kind: "refused", reason: "stale" } as const;

/** Results of the label-only replay path and its save and acknowledgement steps. */
type Outcome = "done" | "kept" | "elsewhere" | "stale";

/** This process's appends per item, for the bound graph only (cleared when
 *  the binding goes): the day, the root block ids, and whether the flush
 *  reached disk. */
const appended = new Map<string, { day: string; path?: string; ids: string[]; durable: boolean }>();
clearOnBindingInvalidated(() => appended.clear());

/** A process restart forgets `appended` (tests that simulate one). */
export function resetShareAppendsForTests(): void {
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

/** Append one inbox operation's text and attachments to its frozen day and
 *  record the result through the existing inbox protocol. One day lookup on a
 *  new append or a replay that needs selection, and none on a written replay.
 *  An unavailable or changed selection keeps the item pending. Transport
 *  failures reject with their original error. */
export async function appendToDay(
  ordinal: number | undefined, item: ShareInboxItem, started: Date, inbox: NativeShareInbox, owner: WriteOwner,
  openBlock?: typeof open,
): Promise<ShareAppend> {
  const graph = graphMeta()?.root;
  if (!graph) return stale;
  const { id, prepared: prior } = item;
  if (ordinal === undefined) {
    return shareAppendOutcome(await ingestLegacyShare(inbox, item, owner));
  }
  let prepared = prior ?? null;
  if (!prepared) {
    prepared = { graph, day: journalTitle(started), markdown: null, assets: [], armed: null, written: false, ordinal };
    await inbox.prepare(id, prepared);
    if (!owner()) return stale;
  }
  if (prepared.written) {
    // Its block reached disk before this record did: flush whatever of that
    // day is still pending here (in its own graph only), then acknowledge.
    // A later edit or removal of the block is the user's (never re-appended).
    const mine = appended.get(id);
    if (prepared.graph === graph && mine && stillInSelectedFile(mine)) {
      const flushed = await saveDay(owner, mine.day);
      if (flushed !== "done") return shareAppendOutcome(flushed);
    }
    await inbox.commit(id);
    return { kind: "written", blockIds: mine?.ids ?? [] };
  }
  if (prepared.graph !== graph) return { kind: "pending", reason: "different-graph" };
  const mine = appended.get(id);
  if (mine?.durable) {
    return shareAppendOutcome(await acknowledge(inbox, id, prepared), mine.ids);
  }
  const nativeOwner = bindingOwner(owner);
  const read = await readOwned(nativeOwner, backend().journalDay(ordinal));
  if (read.kind === "stale") return stale;
  const selected = selectedJournalDay(read.value);
  if (!selected) return retry;
  const { page, target: destination } = selected;
  if (prepared.destination) {
    if (destination.path !== prepared.destination.path
      || destination.proposed !== prepared.destination.proposed) return retry;
  } else {
    prepared = { ...prepared, ordinal, destination: { path: destination.path, proposed: destination.proposed } };
    await inbox.prepare(id, prepared);
    if (!owner()) return stale;
  }
  if (prepared.markdown === null) {
    // 2. Import and shape once; recorded before any append.
    const shaped = await shape(item, prepared.day, owner, page);
    if (shaped === "stale") return stale;
    // Nothing to write (a template that drops every field): keep the item.
    if (shaped.markdown === null) return retry;
    prepared = { ...prepared, markdown: shaped.markdown, assets: shaped.assets };
    await inbox.prepare(id, prepared);
    if (!owner()) return stale;
  }
  const record = prepared;
  const markdown = prepared.markdown;
  if (markdown === null) return retry;
  if (mine && mine.path === destination.path && stillInSelectedFile(mine)) {
    // The earlier flush failed; these blocks are ours: save them, no copy.
    const saved = await saveDay(owner, mine.day);
    if (saved !== "done") return shareAppendOutcome(saved);
    mine.durable = true;
    return shareAppendOutcome(await acknowledge(inbox, id, record), mine.ids);
  }
  appended.delete(id);
  // 3. Arm inside the admitted read, then append into exactly the recorded day.
  const admission = await admitRead(nativeOwner, () => Promise.resolve(selected), ({ page }) => [page.name],
    selected => admitSelectedJournalDay(selected, "Nothing was captured into it."));
  if (admission.kind === "stale") return stale;
  if (!admission.value) return retry;
  let armed = record;
  const entry = { day: admission.value.name, path: destination.path, ids: [] as string[], durable: false };
  const written = await writeOwned(owner, appendToSelectedJournalDay(admission.value, markdown, async (before) => {
    armed = { ...record, armed: { before } };
    await inbox.prepare(id, armed);
    return true;
  }, (ids) => {
    entry.ids = ids;
    appended.set(id, entry);
  }));
  if (written.kind === "stale") return stale;
  if (!written.value) return retry;
  entry.durable = true;
  const saved = pageByName(entry.day);
  const day = openBlock && saved?.id === entry.path ? loadedDayDestination(saved) : undefined;
  const block = entry.ids[0];
  await acknowledge(inbox, id, armed);
  return {
    kind: "written",
    blockIds: entry.ids,
    reveal: openBlock && day && block ? () => openBlock({ ...day, block }, "here", { show: "in-page" }) : undefined,
  };
}

function shareAppendOutcome(outcome: Outcome | BlockTarget, blockIds: readonly string[] = []): ShareAppend {
  if (outcome === "stale") return stale;
  if (outcome === "kept") return retry;
  if (outcome === "elsewhere") return { kind: "pending", reason: "different-graph" };
  return outcome === "done" ? { kind: "written", blockIds } : { kind: "written", blockIds: [outcome.block] };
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
