import { backend } from "../../backend";
import { clearOnBindingInvalidated } from "../../binding";
import { loadedDayDestination, selectedJournalDay, type DayDestination } from "../../routeTypes";
import { graphMeta } from "../../graphSession";
import type { ByHandCommand } from "../../ipc.gen";
import { appNow, journalTitle, localDayKey } from "../../journal";
import { assetFileName, assetMarkdown } from "../../media";
import { bindingOwner, readOwned, writeOwned, type WriteOwner } from "../../owned";
import { asOutlineBlock, captureTime, shapeShare } from "../../shareShape";
import type { PageRead } from "../../types";
import { admitRead } from "../readAdmission";
import { trackAssetWrite } from "../assetWrites";
import { flushPage } from "../host/wiring";
import { formatForPage, pageByName } from "../model";
import { admitSelectedJournalDay } from "../workingSet";
import { appendToJournalDay, appendToSelectedJournalDay } from "./capture";

interface ShareContent {
  source: "android" | "ios";
  created: number | null;
  text: string | null;
  title: string | null;
  url: string | null;
  resources: { path: string; name?: string | null; type?: string | null }[];
}

interface ShareIntakeItem {
  id: string;
  ordinal: number | null;
  state: "fresh" | "pending" | "written";
  content: ShareContent;
}

/** The existing prepared.json record, private to the document owner. */
interface ShareRecovery {
  graph: string;
  day: string;
  ordinal?: number;
  destination?: { path: string; proposed: boolean };
  markdown: string | null;
  assets: string[];
  armed: { before: string | null } | null;
  written: boolean;
}

interface ShareRecoveryStore {
  prepare(id: string, recovery: ShareRecovery): Promise<void>;
  commit(id: string): Promise<void>;
}

type ShareAppend =
  | { kind: "written"; message: "share-ingest-captured"; receipt: ShareReceipt; reveal: boolean }
  | { kind: "pending"; message: "share-ingest-shared-item-retry" | null }
  | { kind: "refused"; message: null };

class ShareReceipt {
  #ids: readonly string[];
  #reveal?: { day: DayDestination; owner: WriteOwner };

  constructor(ids: readonly string[], reveal?: { day: DayDestination; owner: WriteOwner }) {
    this.#ids = ids;
    this.#reveal = reveal;
  }

  static async open(receipt: ShareReceipt): Promise<void> {
    const block = receipt.#ids[0];
    const reveal = receipt.#reveal;
    if (!block || !reveal) return;
    const { open } = await import("../../navigation");
    if (reveal.owner()) open({ ...reveal.day, block }, "here", { show: "in-page" });
  }
}

/** Reveal the inserted block by identity while the receipt's graph is bound. */
export function openShareReceipt(receipt: ShareReceipt): Promise<void> {
  return ShareReceipt.open(receipt);
}

function shareWritten(ids: readonly string[] = [], reveal?: { day: DayDestination; owner: WriteOwner }): ShareAppend {
  return { kind: "written", message: "share-ingest-captured", receipt: new ShareReceipt(ids, reveal), reveal: !!reveal };
}

export interface ShareInboxListing {
  items: ShareIntakeItem[];
  rejected: number;
  appendToDay(ordinal: number | null, id: string, content: ShareContent): Promise<ShareAppend>;
}

/** Project one native listing to intake. Recovery lives for that pass, keyed
 * by operation id. Each id can be taken once per pass. The next listing reads
 * its durable state again, through the same bounded inbox scan. */
export async function listShareIntake(
  call: <T>(command: ByHandCommand, args?: Record<string, unknown>) => Promise<T>,
  owner: WriteOwner,
): Promise<ShareInboxListing> {
  const { items, rejected } = await call<{
    items: { intake: ShareIntakeItem; recovery: ShareRecovery | null }[];
    rejected: number;
  }>("share_inbox_list");
  const operations = new Map(items.map(({ intake, recovery }) =>
    [intake.id, { ordinal: intake.ordinal, recovery }]));
  const inbox: ShareRecoveryStore = {
    prepare: (id, prepared) => call("share_inbox_prepare", { id, prepared }),
    commit: (id) => call("share_inbox_commit", { id }),
  };
  return {
    items: items.map(({ intake }) => intake),
    rejected,
    async appendToDay(ordinal, id, content) {
      const operation = operations.get(id);
      if (!operation || operation.ordinal !== ordinal) return stale;
      operations.delete(id);
      return appendToDay(id, content, operation.recovery, inbox, owner);
    },
  };
}

const retry = { kind: "pending", message: "share-ingest-shared-item-retry" } as const;
const elsewhere = { kind: "pending", message: null } as const;
const stale = { kind: "refused", message: null } as const;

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
async function shape(item: ShareContent, day: string, live: () => boolean, page?: PageRead): Promise<{ markdown: string | null; assets: string[] } | "stale"> {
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
async function appendToDay(
  id: string, content: ShareContent, prior: ShareRecovery | null, inbox: ShareRecoveryStore, owner: WriteOwner,
): Promise<ShareAppend> {
  const graph = graphMeta()?.root;
  if (!graph) return stale;
  const reveal = !prior && content.source === "android";
  let ordinal = prior?.ordinal;
  let prepared = prior;
  if (!prepared) {
    const started = appNow();
    ordinal = localDayKey(started);
    prepared = { graph, day: journalTitle(started), markdown: null, assets: [], armed: null, written: false, ordinal };
    await inbox.prepare(id, prepared);
    if (!owner()) return stale;
  } else if (ordinal === undefined) {
    return shareAppendOutcome(await ingestLegacyShare(inbox, id, content, prepared, owner));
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
    return shareWritten(mine?.ids);
  }
  if (prepared.graph !== graph) return elsewhere;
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
    prepared = { ...prepared, destination: { path: destination.path, proposed: destination.proposed } };
    await inbox.prepare(id, prepared);
    if (!owner()) return stale;
  }
  if (prepared.markdown === null) {
    // 2. Import and shape once; recorded before any append.
    const shaped = await shape(content, prepared.day, owner, page);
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
  const day = reveal && saved?.id === entry.path ? loadedDayDestination(saved) : undefined;
  await acknowledge(inbox, id, armed);
  return shareWritten(entry.ids, day && entry.ids.length ? { day, owner } : undefined);
}

function shareAppendOutcome(outcome: Outcome, blockIds: readonly string[] = []): ShareAppend {
  if (outcome === "stale") return stale;
  if (outcome === "kept") return retry;
  if (outcome === "elsewhere") return elsewhere;
  return shareWritten(blockIds);
}

async function ingestLegacyShare(
  inbox: ShareRecoveryStore, id: string, content: ShareContent, prepared: ShareRecovery, owner: WriteOwner,
): Promise<Outcome> {
  const graph = graphMeta()?.root;
  if (!graph) return "stale";
  if (prepared.written) {
    // Its block reached disk before this record did: flush whatever of that
    // day is still pending here (in its own graph only), then acknowledge.
    // A later edit or removal of the block is the user's (never re-appended).
    if (prepared.graph === graph) {
      const flushed = await saveDay(owner, prepared.day);
      if (flushed !== "done") return flushed;
    }
    await inbox.commit(id);
    return "done";
  }
  if (prepared.graph !== graph) return "elsewhere";
  if (prepared.markdown === null) {
    // 2. Import and shape once; recorded before any append.
    const shaped = await shape(content, prepared.day, owner);
    if (shaped === "stale") return "stale";
    // Nothing to write (a template that drops every field): keep the item.
    if (shaped.markdown === null) return "kept";
    prepared = { ...prepared, markdown: shaped.markdown, assets: shaped.assets };
    await inbox.prepare(id, prepared);
    if (!owner()) return "stale";
  }
  const record = prepared;
  const markdown = prepared.markdown;
  if (markdown === null) return "kept";
  const mine = appended.get(id);
  if (mine && mine.day === record.day) {
    if (mine.durable) return acknowledge(inbox, id, record);
    if (stillInStore(mine)) {
      // The earlier flush failed; these blocks are ours: save them, no copy.
      const saved = await saveDay(owner, record.day);
      if (saved !== "done") return saved;
      mine.durable = true;
      return acknowledge(inbox, id, record);
    }
  }
  appended.delete(id);
  // 3. Arm inside the admitted read, then append into exactly the recorded day.
  let armed = record;
  const entry = { day: record.day, ids: [] as string[], durable: false };
  const written = await writeOwned(owner, appendToJournalDay(record.day, markdown, async (before) => {
    armed = { ...record, armed: { before } };
    await inbox.prepare(id, armed);
    return true;
  }, (ids) => {
    entry.ids = ids;
    appended.set(id, entry);
  }));
  if (written.kind === "stale") return "stale";
  if (!written.value) return "kept";
  entry.durable = true;
  return acknowledge(inbox, id, armed);
}

/** Save journal `day` of the bound graph through the audited path: "done"
 *  once it is on disk (a no-op when nothing is pending). */
async function saveDay(owner: () => boolean, day: string): Promise<Outcome> {
  const saved = await writeOwned(owner, flushPage(day));
  if (saved.kind === "stale") return "stale";
  return saved.value ? "done" : "kept";
}

/** 4. The block is on disk: record `written`, then remove the item. */
async function acknowledge(inbox: ShareRecoveryStore, id: string, record: ShareRecovery): Promise<Outcome> {
  await inbox.prepare(id, { ...record, written: true });
  await inbox.commit(id);
  appended.delete(id);
  return "done";
}
