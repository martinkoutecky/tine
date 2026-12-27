// A title typed in a page's properties renames the page, once, when the user leaves them. Until then the page's text
// has the typed title and its file the title lines it had: `textForFile`, on the way to the host, is the one place where
// the two differ, so no save renames anything, and the page's pin here keeps every other text off the words that were
// typed. The rename is the title bar's own (`startTitles`), from the page's name to the typed one. Only the timer here
// begins it, never a save or a flush.
import { batch } from "solid-js";
import { clearOnBindingInvalidated } from "../binding";
import { msg } from "../i18n";
import { graphMeta } from "../graphSession";
import { backend } from "../interface";
import { bindingOwner, readOwned, writeOwned, type Owner } from "../owned";
import { filePref, readFileString } from "../prefs";
import { pushToast, pushToastUnique } from "../toasts";
import { reportUiFailure } from "../uiFailure";
import { anyWindowVisible } from "../windowRealm";
import { emptyPage, noteFileTitle, projectPage, typedTitle, type TypedTitle } from "./convert";
import { captureHistoryEditorContext, editingId, restoreHistoryEditorContext } from "./editorController";
import { captureTyping } from "./edits/blocks";
import { isBlockMoving } from "./edits/moves";
import { pageHeaderRoot, pageWritable, setPageProperty, setPageTitleLines } from "./edits/properties";
import { graphRewriteFrozen } from "./graphRewriteState";
import { fileNow, flushPage, isConflicted, markDirty, transferInProgress, transferring } from "./host/wiring";
import { doc, loadedPage } from "./model";
import { admitPageFile, draftPinned, pinPageWhileDrafting, rekeyPageIdentityByPath } from "./workingSet";

/** Renames `page` to `title` (empty: to the name it has without one) as the title bar does, asking and telling the same.
 *  `still`: asked once every question is answered, whether the rename is still wanted. The name the page has then, and
 *  whether it is another page it was merged into; null when it was not renamed. */
type TitleRename = (page: { name: string; path?: string }, title: string, still: () => boolean) => Promise<{ name: string; merged: boolean } | null>;
let rename: TitleRename | null = null;

/** How long typing rests before the rename, which closes the editor for a moment, begins. */
const QUIET_MS = 400;
/** A typed title (empty: one taken away) and the file it was typed for: its path, and the revisions it can have. `unpin`:
 *  it stands in its page, which is pinned; without it a kill cut it off, and it is not yet in its page again. `mine`:
 *  that page's file was found to be the one. `refused`: the title whose rename did not happen, not begun again. */
interface Held { title: string; path: string | null; revs: (string | null)[]; unpin?: () => void; mine?: boolean; refused?: string }
/** The one list of the typed titles whose rename has not run, by page: what the device keeps is this list. */
const held = new Map<string, Held>();
let timer: ReturnType<typeof setInterval> | undefined;
let running = false;
let still = () => false;
/** The pages whose properties panel is open, and true for a block being dragged from any page. */
const panels = new Set<() => string | true | null | undefined>();
clearOnBindingInvalidated(() => {
  kept = ""; unkept = running = false; // the next binding of the graph reads it
  for (const entry of held.values()) entry.unpin?.();
  held.clear(); panels.clear();
  beat();
});

/** `held` as it stands on this device: until the rename no file has the titles, and a kill would take them. A write
 *  waits for the one before. `unkept`: the last one failed. */
let kept = "", unkept = false, keeping: Promise<unknown> = Promise.resolve();
function keepTitles(): void {
  const value = held.size ? JSON.stringify([...held].map(([name, { title, path, revs }]) => [name, title, path, revs])) : "";
  const draft = filePref("titleDraft", graphMeta()?.key), owner = bindingOwner();
  if (value === kept) return;
  kept = value;
  keeping = keeping.then(() => writeOwned(owner, backend().setAppString(draft.key, value)))
    .then(() => { unkept = false; }, (error) => { unkept = true; reportUiFailure("title-draft", error); });
}
/** Every typed title so far is on the device, or the failure was told. */
export async function keptTitles(): Promise<void> { await keeping; }

function beat(): void {
  if (!held.size) { clearInterval(timer); timer = undefined; }
  else timer ??= setInterval(() => {
    const quiet = still();
    still = captureTyping();
    if (quiet && !running && anyWindowVisible()) void settleTitles();
  }, QUIET_MS);
}

/** After a graph opened: typed titles rename through `run`, and those a kill cut off go into their pages again, typed
 *  and left. */
export async function startTitles(run: TitleRename): Promise<void> {
  rename = run;
  const owner = bindingOwner(), draft = filePref("titleDraft", graphMeta()?.key);
  try {
    const read = await readOwned(owner, readFileString(backend(), draft));
    if (read.kind === "stale" || !read.value) return;
    kept ||= read.value;
    for (const [name, title, path, revs] of JSON.parse(read.value) as [string, string, string | null, (string | null)[]][])
      if (!held.has(name)) held.set(name, { title, path, revs });
    beat();
  } catch (error) { reportUiFailure("title-draft", error); }
}

/** Put a title that a kill cut off into its page, once the page takes input. Only the file it was typed for gets it:
 *  another one that has the name by now, or one changed since, stays as it is, and the user is told the title. */
async function restore(name: string, entry: Held): Promise<void> {
  const owner = bindingOwner();
  if (!entry.mine) {
    const read = await readOwned(owner, entry.path ? backend().getPageByPath(entry.path) : backend().getPage(name, "page"));
    if (read.kind === "stale" || held.get(name) !== entry) return;
    if (!entry.revs.includes(read.value?.rev ?? null) || (read.value && read.value.name !== name)) {
      // The page that has the title now is this one, renamed before the end.
      const done = entry.title ? await readOwned(owner, backend().getPage(entry.title, "page")) : null;
      if (done?.kind === "stale" || held.get(name) !== entry) return;
      releaseTitle(name);
      if (entry.title && !done?.value) pushToast(msg("graph-typed-title-not-applied", { page: name, title: entry.title }), "warn", { sticky: true });
      return;
    }
    entry.mine = true;
  }
  if (!loadedPage(name)) {
    const page = await admitPageFile(name, "page", owner, emptyPage(name, "page"));
    if (page.kind !== "admitted" || held.get(name) !== entry) return;
  }
  if (!pageWritable(name)) return;
  setPageProperty(name, "title", entry.title || null);
  const typed = typedTitle(name);
  if (typed) noteTitle(name, typed); else releaseTitle(name);
}

/** Until the returned function runs the title of `page` waits, whose properties are open in a panel; of every page for
 *  `true`: a rename takes the blocks of a drag away. */
export function keepTitleOpen(page: () => string | true | null | undefined): () => void {
  panels.add(page);
  return () => { panels.delete(page); };
}

/** The user has left the properties of `name`: no caret in them, no panel open on them, no block of any page dragged. */
function left(name: string): boolean {
  const id = editingId(), page = loadedPage(name);
  return !(id && page && pageHeaderRoot(page)?.id === id)
    && ![...panels].some((panel) => [true, name].includes(panel()!));
}

/** A text of page `name` goes to its file, with this title typed in it, or none. */
export function noteTitle(name: string, typed: TypedTitle | null): void {
  const entry = held.get(name);
  // A title still to be put back is not taken away by a save that does not know it.
  if (!typed) { if (entry?.unpin) releaseTitle(name); return; }
  const now: Held = entry ?? { title: typed.to, path: null, revs: [] };
  now.title = typed.to;
  held.set(name, now);
  now.unpin ??= pinPageWhileDrafting(() => transferring(name) ? null : name,
    () => unkept && typedTitle(name) ? { page: name, text: `title:: ${now.title}`, parts: [now] } : null);
  if (!noteTitleRevs(name)) keepTitles();
  beat();
}

/** The host took a text of `name`, or its file has one: what the kept title knows its file by. */
export function noteTitleRevs(name: string): boolean {
  const entry = held.get(name);
  if (!entry?.unpin) return false;
  const { path, revs } = fileNow(name);
  // Nothing older than the proved revision comes back.
  entry.path = path;
  entry.revs = [...new Set([...entry.revs.slice(Math.max(0, entry.revs.indexOf(revs[0]))), ...revs])];
  keepTitles();
  return true;
}

/** The page has its title, or is about to leave memory under this name. */
export function releaseTitle(name: string): void {
  const entry = held.get(name);
  if (!entry) return;
  held.delete(name);
  entry.unpin?.();
  keepTitles();
  beat();
}

/** Rename every page whose title was typed and left, one after another. */
async function settleTitles(): Promise<void> {
  running = true;
  const owner = bindingOwner();
  try {
    for (const [name, entry] of [...held]) {
      if (!owner()) return;
      if (entry.unpin) await settle(name, owner);
      else await restore(name, entry).catch((error) => {
        // Kept for the next start.
        if (owner() && held.get(name) === entry) { held.delete(name); beat(); reportUiFailure("title-draft", error); }
      });
    }
  } finally { if (owner()) running = false; }
}

/** The title to rename `name` for now, or null. */
function dueTitle(name: string): TypedTitle | null {
  const typed = typedTitle(name);
  if (typed === null || !loadedPage(name)) releaseTitle(name);
  const wait = !typed || !left(name) || held.get(name)?.refused === typed.to || draftPinned(name, 1)
    || graphRewriteFrozen() || isBlockMoving() || transferInProgress() || isConflicted(name);
  return wait ? null : typed;
}

async function settle(name: string, owner: Owner): Promise<void> {
  // The rest of the edit is in the file first: a page without one gets it, and the rename finds what it reads.
  if (!dueTitle(name) || !await flushPage(name) || !owner()) return;
  await keptTitles();
  const typed = owner() && dueTitle(name), page = loadedPage(name);
  if (!typed || !page || !rename) return;
  const { id: path, filed } = page;
  if (typed.spelling) {
    releaseTitle(name);
    if (!path || !rekeyPageIdentityByPath(path, typed.to, true)) pushToastUnique(msg("document-wiring-saved-the-title-but-its-page-identity-could-not-be"), "error");
    return;
  }
  // The title at the end of the edit is the one that stands when the rename writes, not when it was asked about.
  let changed = false, editor: ReturnType<typeof editorPlace>;
  const now = await rename({ name, path }, typed.to, () => {
    editor ??= editorPlace(name);
    changed = !left(name) || typedTitle(name)?.to !== typed.to;
    return !changed;
  });
  if (!owner()) return;
  if (now === null) {
    if (changed || typedTitle(name)?.to !== typed.to) return; // typed on meanwhile: that title's turn comes
    const entry = held.get(name);
    if (entry) entry.refused = typed.to;
    setPageTitleLines(name, filed?.header?.text ?? "");
    if (!typedTitle(name)) releaseTitle(name);
  } else if (now.name !== name) {
    const admitted = await admitPageFile(now.name, "page", owner, emptyPage(now.name, "page"));
    if (admitted.kind !== "admitted") return;
    // A removed title stays removed from its own file; a page it was merged into keeps its title.
    if (!typed.to && !now.merged) withoutTitle(admitted.target.name);
    editor?.(admitted.target.name);
  } else withoutTitle(name);
}

/** The file's own name is the page's: its title line goes. */
function withoutTitle(name: string): void {
  batch(() => {
    setPageProperty(name, "title", null);
    const text = projectPage(name)?.dto;
    if (text) noteFileTitle(name, text);
    markDirty(name, "save-block");
  });
  releaseTitle(name);
}

/** The place of the open editor, for its page's next copy: the rename of `renamed` closes the editor and loads the page
 *  anew. A merge puts the renamed page's blocks after the other page's, so there a root is counted from the end; on
 *  every other page from the start, without the properties, which are no block then. */
function editorPlace(renamed: string): ((to: string) => void) | undefined {
  const context = captureHistoryEditorContext(), at = context && doc.byId[context.blockId];
  if (!at) return;
  const from = loadedPage(at.page)!, way: number[] = [], moved = from.name === renamed;
  const base = (page: typeof from) => moved ? page.roots.length : pageHeaderRoot(page) ? 1 : 0;
  for (let id = at.id, up = at.parent; ; id = up, up = doc.byId[up].parent) {
    way.unshift(up ? doc.byId[up].children.indexOf(id) : from.roots.indexOf(id) - base(from));
    if (!up) break;
  }
  return (to) => {
    const page = loadedPage(moved ? to : from.name);
    if (editingId() || !page) return;
    const id = way.slice(1).reduce<string | undefined>((up, i) => up && doc.byId[up]?.children[i], page.roots[base(page) + way[0]]);
    if (id) restoreHistoryEditorContext({ ...context, blockId: id, owner: null }, doc.byId[id].raw.length);
  };
}
