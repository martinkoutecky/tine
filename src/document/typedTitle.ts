// A title typed in a page's properties renames the page, once, when the user leaves them. From the first letter until
// then the page keeps its name: `projectPage` sends the title line of the name the page has, so no save renames
// anything, and the page's pin here keeps every other text off the words that were typed. The rename is the title
// bar's own (`startTitles`), from the page's name to the typed one; it writes the new title line itself.
import { batch } from "solid-js";
import { clearOnBindingInvalidated } from "../binding";
import { msg } from "../i18n";
import { graphMeta } from "../graphSession";
import { backend } from "../interface";
import { bindingOwner, readOwned, writeOwned } from "../owned";
import { filePref, readFileString } from "../prefs";
import { pushToastUnique } from "../toasts";
import { reportUiFailure } from "../uiFailure";
import { emptyPage, typedTitle, type TypedTitle } from "./convert";
import { captureHistoryEditorContext, editingId, restoreHistoryEditorContext } from "./editorController";
import { captureTyping } from "./edits/blocks";
import { isBlockMoving } from "./edits/moves";
import { readPageProperty, setPageProperty } from "./edits/properties";
import { graphRewriteFrozen } from "./graphRewriteState";
import { flushPage, isConflicted, markDirty, transferInProgress } from "./host/wiring";
import { doc, loadedPage, setDoc } from "./model";
import { admitPageFile, draftPinned, pinPageWhileDrafting, rekeyPageIdentityByPath } from "./workingSet";

/** Renames `page` to `title` (empty: to the name it has without one) as the title bar does, asking and telling the same.
 *  The name the page has then, or null when it was not renamed. */
type TitleRename = (page: { name: string; path?: string }, title: string) => Promise<string | null>;
let rename: TitleRename | null = null;

/** How long typing rests before the rename, which closes the editor for a moment, begins. */
const QUIET_MS = 400;
/** The pages with a {@link TypedTitle}. `refused`: the title whose rename did not happen, and is not begun again. */
const held = new Map<string, { unpin: () => void; refused?: string }>();
let timer: ReturnType<typeof setInterval> | undefined;
let running: { name: string; done: Promise<void> } | null = null;
let still = () => false;
/** The pages whose properties panel is open, and true for a block being dragged from any page. */
const panels = new Set<() => string | true | null | undefined>();
clearOnBindingInvalidated(() => {
  kept = ""; // the next binding of the graph reads it
  for (const entry of held.values()) entry.unpin();
  clearInterval(timer); timer = undefined;
  held.clear(); panels.clear();
});

/** The typed titles as they are kept on this device, by page: until the rename no file has them, and a kill would take
 *  them. A write waits for the one before. */
let kept = "", keeping: Promise<unknown> = Promise.resolve();
function keepTitles(): void {
  const titles = [...held.keys()].filter((name) => typedTitle(name)).map((name) => [name, readPageProperty(name, "title") ?? ""]);
  const value = titles.length ? JSON.stringify(titles) : "", draft = filePref("titleDraft", graphMeta()?.key), owner = bindingOwner();
  if (value === kept) return;
  kept = value;
  keeping = keeping.then(() => writeOwned(owner, backend().setAppString(draft.key, value))).catch((error) => reportUiFailure("title-draft", error));
}

/** After a graph opened: typed titles rename through `run`, and those a kill cut off are in their pages again, typed
 *  and left. A page that has another name by now, or none, was renamed. */
export async function startTitles(run: TitleRename): Promise<void> {
  rename = run;
  const owner = bindingOwner(), draft = filePref("titleDraft", graphMeta()?.key);
  try {
    const read = await readOwned(owner, readFileString(backend(), draft));
    if (read.kind === "stale" || !read.value) return;
    kept ||= read.value;
    for (const [name, title] of JSON.parse(read.value) as [string, string][]) {
      const page = await admitPageFile(name, "page", owner, emptyPage(name, "page"));
      if (page.kind === "stale") return;
      if (page.kind !== "admitted" || !page.target.file || page.target.name !== name) continue;
      setPageProperty(name, "title", title || null);
      if (typedTitle(name)) holdTitle(name);
    }
    keepTitles();
  } catch (error) { reportUiFailure("title-draft", error); }
}

/** Until the returned function runs the title of `page` waits, whose properties are open in a panel; of every page for
 *  `true`: a rename takes the blocks of a drag away. */
export function keepTitleOpen(page: () => string | true | null | undefined): () => void {
  panels.add(page);
  return () => { panels.delete(page); };
}

const caretIn = (name: string) => { const id = editingId(); return id !== null && loadedPage(name)?.roots[0] === id; };

/** A save of `name` found a typed title. */
export function holdTitle(name: string): void {
  if (held.has(name)) return keepTitles();
  const parts = [{}];
  held.set(name, { unpin: pinPageWhileDrafting(() => name, () => {
    const typed = running?.name === name || caretIn(name) ? null : typedTitle(name);
    return typed && !typed.spelling ? { page: name, text: `title:: ${typed.to}`, parts } : null;
  }) });
  keepTitles();
  timer ??= setInterval(() => {
    const quiet = still();
    still = captureTyping();
    if (quiet) void settleTitles((page) => ![...panels].some((panel) => [true, page].includes(panel()!)) && !draftPinned(page, 1));
  }, QUIET_MS);
}

/** The page has its title, or is about to leave memory under this name. */
export function releaseTitle(name: string): void {
  const entry = held.get(name);
  held.delete(name);
  if (!held.size) { clearInterval(timer); timer = undefined; }
  entry?.unpin();
  if (entry) keepTitles();
}

/** Rename every page whose title was typed and left, one after another. `ready`: of these only; without it, what still
 *  shows the page's properties counts as left too, but for a caret in them. */
export async function settleTitles(ready: (name: string) => boolean = () => true): Promise<void> {
  if (running) return running.done;
  for (const { name, kind } of doc.pages) if (kind === "page" && !held.has(name) && typedTitle(name)) holdTitle(name);
  for (const name of [...held.keys()]) {
    if (caretIn(name) || !ready(name)) continue;
    const done = settle(name);
    running = { name, done };
    try { await done; } finally { running = null; }
  }
}

/** The title to rename `name` for now, or null. */
function dueTitle(name: string): TypedTitle | null {
  const typed = typedTitle(name);
  if (typed === null || !loadedPage(name)) releaseTitle(name);
  const wait = !typed || caretIn(name) || held.get(name)?.refused === typed.to
    || graphRewriteFrozen() || isBlockMoving() || transferInProgress() || isConflicted(name);
  return wait ? null : typed;
}

async function settle(name: string): Promise<void> {
  const owner = bindingOwner();
  // The rest of the edit is in the file first: a page without one gets it, and the rename finds what it reads.
  if (!dueTitle(name) || !await flushPage(name) || !owner()) return;
  const typed = dueTitle(name), page = loadedPage(name);
  if (!typed || !page || !rename) return;
  const { id: path, titled } = page;
  if (typed.spelling) {
    releaseTitle(name);
    if (!path || !rekeyPageIdentityByPath(path, typed.to, true)) pushToastUnique(msg("document-wiring-saved-the-title-but-its-page-identity-could-not-be"), "error");
    return;
  }
  const editor = editorPlace();
  const now = await rename({ name, path }, typed.to);
  if (!owner()) return;
  if (now === null) {
    const entry = held.get(name);
    if (entry) entry.refused = typed.to;
    setPageProperty(name, "title", titled || null);
    if (!typedTitle(name)) releaseTitle(name);
  } else if (now !== name) {
    const admitted = await admitPageFile(now, "page", owner, emptyPage(now, "page"));
    if (admitted.kind !== "admitted") return;
    if (!typed.to) withoutTitle(admitted.target.name);
    editor?.(name, admitted.target.name);
  } else withoutTitle(name);
}

/** The file's own name is the page's: its title line goes. */
function withoutTitle(name: string): void {
  const index = doc.pages.findIndex((page) => page.name === name);
  if (index < 0) return;
  batch(() => {
    setPageProperty(name, "title", null);
    setDoc("pages", index, "titled", "");
    markDirty(name, "save-block");
  });
  releaseTitle(name);
}

/** The place of the open editor, for the page's next copy: the rename closes the editor and loads the page anew. */
function editorPlace(): ((from: string, to: string) => void) | undefined {
  const context = captureHistoryEditorContext(), at = context && doc.byId[context.blockId];
  if (!at) return;
  const page = loadedPage(at.page)!, way: number[] = [];
  for (let id = at.id, up = at.parent; ; id = up, up = doc.byId[up].parent) {
    const row = up ? doc.byId[up].children : page.roots;
    way.unshift(row.indexOf(id) - (up ? 0 : row.length));
    if (!up) break;
  }
  return (from, to) => {
    if (editingId()) return;
    const roots = loadedPage(page.name === from ? to : page.name)?.roots ?? [];
    // Counted from the end: a merge puts the page's blocks after the other page's, and a header is no block then.
    const id = way.slice(1).reduce<string | undefined>((up, i) => up && doc.byId[up]?.children[i], roots[roots.length + way[0]]);
    if (id) restoreHistoryEditorContext({ ...context, blockId: id, owner: null }, doc.byId[id].raw.length);
  };
}
