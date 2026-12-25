import { backend, type TypedCall } from "../../interface";
import { clearOnBindingInvalidated } from "../../binding";
import { holdsLoadedAddress, loadedAddress, loadedDayDestination, selectedJournalDay, type DayDestination } from "../dayDestination";
import { graphKey, graphMeta, graphTransitioning } from "../../graphSession";
import { ShareReceipt, type ShareInboxListing } from "../../nativeTineLinks";
type ShareAppend = Awaited<ReturnType<ShareInboxListing["appendToDay"]>>;
import type { ShareContent, ShareRecovery } from "../../interface/ipc.gen";
import { msg } from "../../i18n";
import { journalClock, journalTitle } from "../../journal";
import { assetFileName, assetMarkdown } from "../../media";
import { bindingOwner, readOwned, writeOwned, type WriteOwner } from "../../owned";
import { asOutlineBlock, captureTime, shapeShare } from "../../shareShape";
import type { PageRead } from "../../types";
import { admitRead } from "../readAdmission";
import { trackAssetWrite } from "../assetWrites";
import { flushPage, watchCapture } from "../host/wiring";
import { pageInstanceGeneration } from "../instance";
import { formatForPage, loadedPage } from "../model";
import { admitSelectedJournalDay } from "../workingSet";
import { appendToJournalDay, appendToSelectedJournalDay, templateBeforeCapture } from "./capture";

interface ShareRecoveryStore {
  prepare(id: string, recovery: ShareRecovery): Promise<void>;
  commit(id: string): Promise<void>;
}

let shareReveal: ((day: DayDestination, block: string) => void) | null = null;
/** Navigation installs the Android share-receipt reveal handler (F3). */
export function installShareReveal(handler: (day: DayDestination, block: string) => void): void { shareReveal = handler; }

function shareWritten(ids: readonly string[] = [], reveal?: { day: DayDestination; owner: WriteOwner }): ShareAppend {
  const block = ids[0];
  const receipt = new ShareReceipt(() => { if (block && reveal?.owner()) shareReveal?.(reveal.day, block); });
  return { kind: "written", message: msg("share-ingest-captured"), receipt, reveal: !!reveal };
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

const retry = { kind: "pending", message: msg("share-ingest-shared-item-retry") } as const;
const elsewhere = { kind: "pending", message: null } as const;
const stale = { kind: "refused", message: null } as const;

interface WatchedShare {
  day: string;
  path: string | undefined;
  instance: number | null;
  ids: string[];
  watch: ReturnType<typeof watchCapture>;
}

function adoptAdmittedPath(entry: WatchedShare): ReturnType<typeof loadedPage> {
  const page = loadedPage(entry.day);
  if (entry.path === undefined && page && pageInstanceGeneration(entry.day) === entry.instance) {
    entry.path = loadedAddress(page);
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

/** Import the item's files into the bound graph, unless `imported` names them, and shape its block (OG
 * transcription in shareShape.ts). */
async function shape(item: ShareContent, day: string, live: () => boolean, imported: readonly string[], page?: PageRead): Promise<{ markdown: string | null; assets: string[] } | "stale"> {
  const owner = bindingOwner(live);
  const format = page ? page.format ?? "md" : formatForPage(day);
  const pagePath = page ? page.id : loadedPage(day)?.id;
  const names: string[] = [];
  const links: string[] = [];
  for (const [i, resource] of item.resources.entries()) {
    // A graph being left or moved takes no new files: they would miss the copy.
    if (!imported[i] && graphTransitioning()) return "stale";
    const label = resource.name || basename(resource.path) || undefined;
    const asset = imported[i] ? { kind: "current" as const, value: imported[i] } : await writeOwned(owner, trackAssetWrite(
      backend().importAsset(resource.path, assetFileName(label), backend().graphBindingGeneration())));
    if (asset.kind === "stale") return "stale";
    names.push(asset.value);
    links.push(assetMarkdown(asset.value, { label, pagePath, format }));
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
 *  new append (two with attachments) or a replay, one more for each change of
 *  the page meanwhile, none on a written replay. The item lands in the file that
 *  is its day when it is appended. An unavailable day, or one two files hold,
 *  keeps the item pending. Transport failures reject with their original error. */
async function appendToDay(
  id: string, content: ShareContent, prior: ShareRecovery | null, inbox: ShareRecoveryStore, owner: WriteOwner,
): Promise<ShareAppend> {
  const graph = graphKey();
  if (!graph) return stale;
  const reveal = !prior && content.source === "android";
  let prepared: ShareRecovery;
  if (prior) prepared = prior;
  else {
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
  const { ordinal } = prepared;
  // A new append to today comes after today's daily template.
  if (!mine && ordinal !== undefined) {
    await templateBeforeCapture(ordinal);
    if (!nativeOwner()) return stale;
  }
  // The day's owner answers which file is the day now, again after importing the
  // item's files, which can take long. The recorded path is only asked whether it
  // still holds the day too: then two files do, and the user must pick.
  // All of it is the read a write admits: a page that changes meanwhile asks again.
  const dayOf = async (): Promise<ReturnType<typeof selectedJournalDay> | ShareAppend> => {
    let selected: ReturnType<typeof selectedJournalDay> = null;
    if (ordinal !== undefined) {
      const read = await readOwned(nativeOwner, backend().journalDay(ordinal));
      if (read.kind === "stale") return stale;
      selected = selectedJournalDay(read.value);
      if (!selected) return retry;
      const { path, proposed } = selected.target;
      const chosen: ShareRecovery["destination"] = prepared.destination;
      if (chosen && chosen.path !== path) {
        const other = await readOwned(nativeOwner, backend().getPageByPath(chosen.path));
        if (other.kind === "stale") return stale;
        if (other.value?.day === ordinal) return { kind: "pending", message: msg("share-ingest-two-day-files", { first: chosen.path, second: path }) };
      }
      if (chosen?.path !== path || chosen.proposed !== proposed) {
        // The shaped text is spelled for one file's format and place.
        prepared = { ...prepared, destination: { path, proposed }, ...(chosen && chosen.path !== path ? { markdown: null } : {}) };
        await inbox.prepare(id, prepared);
        if (!owner()) return stale;
      }
    }
    if (mine || prepared.markdown !== null) return selected;
    // 2. Import and shape once; recorded before any append.
    const shaped = await shape(content, prepared.day, owner, prepared.assets, selected?.page);
    if (shaped === "stale") return stale;
    // Nothing to write (a template that drops every field): keep the item.
    if (shaped.markdown === null) return retry;
    prepared = { ...prepared, markdown: shaped.markdown, assets: shaped.assets };
    await inbox.prepare(id, prepared);
    if (!owner()) return stale;
    return shaped.assets.length ? dayOf() : selected;
  };
  const admission = await admitRead(nativeOwner, dayOf, day => day && "target" in day && !mine ? [day.page.name] : [],
    day => ({ day, target: day && "target" in day && !mine ? admitSelectedJournalDay(day, "Nothing was captured into it.") : null }));
  if (admission.kind === "stale") return stale;
  const { day: selected, target } = admission.value;
  if (selected && "kind" in selected) return selected;
  if (mine) {
    const page = adoptAdmittedPath(mine);
    if (!holdsLoadedAddress(page, mine.path)
      || (mine.path === undefined && pageInstanceGeneration(mine.day) !== mine.instance)
      || (selected && selected.target.path !== mine.path)) return retry;
    mine.watch ??= watchCapture(mine.day, mine.ids);
    const flushed = await writeOwned(owner, flushPage(mine.day));
    if (flushed.kind === "stale") return stale;
    return mine.watch?.proved ? acknowledge(inbox, id, prepared, mine) : retry;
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
    appended.set(id, { day, path: loadedAddress(loadedPage(day)), instance: pageInstanceGeneration(day), ids, watch: watchCapture(day, ids) });
  };
  let append: Promise<boolean>;
  if (selected) {
    if (!target) return retry;
    append = appendToSelectedJournalDay(target, markdown, arm, ids => inserted(ids, target.name));
  } else {
    append = appendToJournalDay(record.day, markdown, arm, ids => inserted(ids, record.day));
  }
  const written = await writeOwned(owner, append);
  if (written.kind === "stale") return stale;
  const entry = appended.get(id);
  if (entry) adoptAdmittedPath(entry);
  if (!entry?.watch?.proved) return retry;
  const saved = reveal ? loadedPage(entry.day) : undefined;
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
