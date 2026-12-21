import { backend, type TypedCall } from "../../interface";
import { clearOnBindingInvalidated } from "../../binding";
import { loadedDayDestination, sameDayDestination, selectedJournalDay, type DayDestination } from "../dayDestination";
import { graphMeta } from "../../graphSession";
import type { ShareContent, ShareIntakeItem, ShareRecovery } from "../../interface/ipc.gen";
import { journalClock, journalTitle } from "../../journal";
import { assetFileName, assetMarkdown } from "../../media";
import { bindingOwner, readOwned, writeOwned, type WriteOwner } from "../../owned";
import { asOutlineBlock, captureTime, shapeShare } from "../../shareShape";
import type { PageRead } from "../../types";
import { admitRead } from "../readAdmission";
import { trackAssetWrite } from "../assetWrites";
import { flushPage, watchCapture } from "../host/wiring";
import { pageInstanceGeneration } from "../instance";
import { formatForPage, pageByName } from "../model";
import { admitSelectedJournalDay } from "../workingSet";
import { appendToJournalDay, appendToSelectedJournalDay } from "./capture";

interface ShareRecoveryStore {
  prepare(id: string, recovery: ShareRecovery): Promise<void>;
  commit(id: string): Promise<void>;
}

type ShareAppend =
  | { kind: "written"; message: "share-ingest-captured"; receipt: ShareReceipt; reveal: boolean }
  | { kind: "pending"; message: "share-ingest-shared-item-retry" | null }
  | { kind: "refused"; message: null };

let shareReveal: ((day: DayDestination, block: string) => void) | null = null;
/** Navigation installs the Android share-receipt reveal handler (F3). */
export function installShareReveal(handler: (day: DayDestination, block: string) => void): void { shareReveal = handler; }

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
    if (!block || !reveal || !reveal.owner()) return;
    shareReveal?.(reveal.day, block);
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
  call: TypedCall,
  owner: WriteOwner,
): Promise<ShareInboxListing> {
  const { items, rejected } = await call("share_inbox_list");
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

interface WatchedShare {
  day: string;
  path: string | undefined;
  instance: number | null;
  ids: string[];
  watch: ReturnType<typeof watchCapture>;
}

function adoptAdmittedPath(entry: WatchedShare): ReturnType<typeof pageByName> {
  const page = pageByName(entry.day);
  if (entry.path === undefined && page && pageInstanceGeneration(entry.day) === entry.instance) {
    entry.path = page.id ?? page.proposalPath;
  }
  return page;
}

const appended = new Map<string, WatchedShare>();
clearOnBindingInvalidated(clearWatchedShares);

function clearWatchedShares(): void {
  for (const { watch } of appended.values()) watch?.release();
  appended.clear();
}

export { clearWatchedShares as resetShareAppendsForTests };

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
    time: captureTime(item.created ? new Date(item.created) : journalClock.now()),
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
  let prepared = prior;
  if (!prepared) {
    const { at, day: ordinal } = journalClock.select();
    prepared = { graph, day: journalTitle(at), markdown: null, assets: [], armed: null, written: false, ordinal };
    await inbox.prepare(id, prepared);
    if (!owner()) return stale;
  }
  const mine = appended.get(id);
  if (prepared.written) return acknowledge(inbox, id, prepared, mine);
  if (prepared.graph !== graph) return elsewhere;
  if (mine?.watch?.proved) return acknowledge(inbox, id, prepared, mine);

  const nativeOwner = bindingOwner(owner);
  let selected: ReturnType<typeof selectedJournalDay> = null;
  if (prepared.ordinal !== undefined) {
    const read = await readOwned(nativeOwner, backend().journalDay(prepared.ordinal));
    if (read.kind === "stale") return stale;
    selected = selectedJournalDay(read.value);
    if (!selected) return retry;
    if (prepared.destination) {
      if (!sameDayDestination(prepared.destination, selected.target)) return retry;
    } else {
      prepared = { ...prepared, destination: { path: selected.target.path, proposed: selected.target.proposed } };
      await inbox.prepare(id, prepared);
      if (!owner()) return stale;
    }
  }
  if (mine) {
    const page = adoptAdmittedPath(mine);
    if (!page || (page.id ?? page.proposalPath) !== mine.path
      || (mine.path === undefined && pageInstanceGeneration(mine.day) !== mine.instance)
      || (selected && selected.target.path !== mine.path)) return retry;
    mine.watch ??= watchCapture(mine.day, mine.ids);
    const flushed = await writeOwned(owner, flushPage(mine.day));
    if (flushed.kind === "stale") return stale;
    return mine.watch?.proved ? acknowledge(inbox, id, prepared, mine) : retry;
  }
  if (prepared.markdown === null) {
    // 2. Import and shape once; recorded before any append.
    const shaped = await shape(content, prepared.day, owner, selected?.page);
    if (shaped === "stale") return stale;
    // Nothing to write (a template that drops every field): keep the item.
    if (shaped.markdown === null) return retry;
    prepared = { ...prepared, markdown: shaped.markdown, assets: shaped.assets };
    await inbox.prepare(id, prepared);
    if (!owner()) return stale;
  }
  // 3. Arm inside the admitted read, then append into exactly the recorded day.
  const record = prepared;
  const { markdown } = record;
  if (markdown === null) return retry;
  let armed = record;
  const arm = async (before: string | null) => {
    armed = { ...record, armed: { before } };
    await inbox.prepare(id, armed);
    return true;
  };
  const inserted = (ids: string[], day: string) => {
    if (!ids.length) return;
    const page = pageByName(day);
    appended.set(id, { day, path: page?.id ?? page?.proposalPath, instance: pageInstanceGeneration(day), ids, watch: watchCapture(day, ids) });
  };
  let append: Promise<boolean>;
  if (selected) {
    const selection = selected;
    const admission = await admitRead(nativeOwner, () => Promise.resolve(selection), ({ page }) => [page.name],
      day => admitSelectedJournalDay(day, "Nothing was captured into it."));
    if (admission.kind === "stale") return stale;
    if (!admission.value) return retry;
    const { name } = admission.value;
    append = appendToSelectedJournalDay(admission.value, markdown, arm, ids => inserted(ids, name));
  } else {
    append = appendToJournalDay(record.day, markdown, arm, ids => inserted(ids, record.day));
  }
  const written = await writeOwned(owner, append);
  if (written.kind === "stale") return stale;
  const entry = appended.get(id);
  if (entry) adoptAdmittedPath(entry);
  if (!entry?.watch?.proved) return retry;
  const saved = reveal ? pageByName(entry.day) : undefined;
  const day = saved && saved.id === entry.path ? loadedDayDestination(saved) : undefined;
  return acknowledge(inbox, id, armed, entry, day && { day, owner });
}

/** 4. Record the observed publication before removing the item. */
async function acknowledge(inbox: ShareRecoveryStore, id: string, record: ShareRecovery, entry?: WatchedShare,
  reveal?: { day: DayDestination; owner: WriteOwner }): Promise<ShareAppend> {
  entry?.watch?.release();
  if (!record.written) await inbox.prepare(id, { ...record, written: true });
  await inbox.commit(id);
  if (appended.get(id) === entry) appended.delete(id);
  return shareWritten(entry?.ids, reveal);
}
