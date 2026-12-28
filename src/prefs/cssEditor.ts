import { batch, createSignal } from "solid-js";
import { keptBox } from "../keptText";
import { backend, isPublishedExport } from "../interface";
import { graphOwner, bindingOwner, ownedWhen, readOwned, writeOwned, type WriteOwner } from "../owned";
import { applyCustomCss, applyGlobalCss, customCssVersion } from "./customCss";
import { pushToast } from "../toasts";
import { msg, t } from "../i18n";
import { reportUiFailure } from "../uiFailure";

/** `box` has what is typed (src/keptText.ts), with the version it was typed on; `file` is the file as it was read
 *  or saved last. */
type CssVersion = { text: string; revision?: string };
type CssSession = { global: boolean; file: CssVersion; owner: WriteOwner; box: ReturnType<typeof keptBox> };
const [session, setSession] = createSignal<CssSession | null>(null);
export const cssEditorSession = session;
/** The revision that Save may write over: that of the version typed on, or of the file when nothing is typed. */
const baseRevision = ({ box, file }: CssSession): string | undefined => {
  const place = box.waiting()?.place;
  return place?.kind === "css" ? place.revision ?? undefined : file.revision;
};
export const cssEditorText = (): string => { const now = session(); return now ? now.box.waiting()?.text ?? now.file.text : ""; };
/** Something is typed when the text differs from the file as it was read: `cssEditorText` shows that otherwise. */
export function setCssEditorText(text: string): void {
  const now = session();
  if (!now) return;
  if (text !== now.file.text) return now.box.type(text);
  if (!now.box.waiting()) return;
  now.box.type(null);
  // What was said was about the text that is gone; the disk may be newer than the file as read, too.
  setCssEditorProblem("");
  void checkCssEditorDisk(now.global);
}
export const [cssEditorProblem, setCssEditorProblem] = createSignal("");
export const [cssEditorBusy, setCssEditorBusy] = createSignal(false);
let saving: Promise<boolean> | null = null;
let opening = 0;

/** A graph rebind retires only its graph editor. Device CSS remains editable
 * across graph bindings. */
export function retireGraphCssEditor(): void {
  if (session() && !session()!.global) { ++opening; setSession(null); setCssEditorBusy(false); }
}

/** Desktop handoff for the two fixed CSS paths. Native code owns creation and
 * path selection; opener errors always reach the existing error toast. */
export async function openCssInDefaultApp(global: boolean): Promise<void> {
  const owner = ownedWhen(global ? () => true : bindingOwner());
  try {
    await writeOwned(owner, global ? backend().editGlobalCss() : backend().editCustomCss());
  } catch (error) {
    pushToast(t("css-open-failed", { error: String(error) }), "error");
  }
}

/** One editor for the two fixed files. What was typed for a file and not saved
 * comes back with the text and the revision it was typed on. */
export async function openCssEditor(global: boolean, closeSettings: () => void): Promise<void> {
  if (cssEditorBusy()) return;
  const generation = ++opening;
  const baseOwner = global ? ownedWhen(() => true) : bindingOwner();
  const requestOwner = ownedWhen(baseOwner, () => generation === opening);
  // A failed read must not retire the editor it was going to replace. The
  // session owns its visible identity, independently of pending open requests.
  const owner: WriteOwner = ownedWhen(baseOwner, () => session()?.owner === owner);
  setCssEditorBusy(true);
  try {
    const result = await readOwned(requestOwner, backend().readCssFile(global));
    if (result.kind !== "current") return;
    const box = keptBox(
      ({ place }) => place.kind === "css" && place.global === global,
      () => { const { text: saved, revision } = session()!.file; return { kind: "css", global, saved, revision }; },
    );
    if ((await readOwned(requestOwner, box.read())).kind !== "current") return;
    const { text, revision } = result.value;
    session()?.box.leave();
    box.open();
    // Tine ended after the save and before the draft was removed.
    while (box.waiting()?.text === text) { box.drop(); box.open(); }
    setSession({ global, owner, file: { text, revision: revision ?? undefined }, box });
    setCssEditorProblem(box.waiting() ? t("css-draft-recovered") : "");
    closeSettings();
  } catch (error) {
    if (requestOwner()) pushToast(t("css-read-failed", { error: String(error) }), "error");
  } finally { if (generation === opening) setCssEditorBusy(false); }
}

/** Save. Uses the revision from the read, never a newly fetched revision for a
 * stale full-file buffer; a refused save keeps the text. */
export function saveCssEditor(): Promise<boolean> {
  if (saving) return saving;
  const current = session();
  if (!current?.box.waiting()) return Promise.resolve(true);
  if (!current.owner()) return Promise.resolve(false);
  const text = cssEditorText();
  const owner = ownedWhen(current.owner);
  setCssEditorBusy(true);
  saving = (async () => {
    try {
      const result = await writeOwned(owner, backend().saveCssFile(current.global, text, baseRevision(current) ?? null));
      if (result.kind !== "current") return false;
      batch(() => {
        current.box.drop();
        setSession({ ...current, file: { text, revision: result.value } });
      });
      setCssEditorProblem("");
      (current.global ? applyGlobalCss : applyCustomCss)(text);
      // A watcher read started before this IPC reply may contain NEWER bytes.
      // Retire those reads and start a fresh one after the durable save.
      await (current.global ? loadGlobalCss() : injectCustomCss(true));
      await checkCssEditorDisk(current.global, true);
      return owner();
    } catch (error) {
      const failed = { error: String(error) };
      if (session()?.owner === current.owner) setCssEditorProblem(t("css-save-failed", failed));
      pushToast(msg("css-save-failed", failed), "error");
      return false;
    } finally { setCssEditorBusy(false); saving = null; }
  })();
  return saving;
}

/** Escape, Back, a click beside the editor: it closes and keeps what is typed. */
export function leaveCssEditor(): void {
  if (cssEditorBusy()) return;
  session()?.box.leave();
  ++opening;
  setSession(null);
}

/** Save & close. */
export async function closeCssEditor(): Promise<void> {
  if (!cssEditorBusy() && await saveCssEditor()) leaveCssEditor();
}

/** Whether what is typed may go: asked, unless nothing is. */
async function mayThrowAway(current: CssSession, question: string, action: string): Promise<boolean> {
  if (!current.box.waiting()) return true;
  const answer = await readOwned(ownedWhen(current.owner), backend().confirm(question,
    { title: t("css-editor-title"), okLabel: action, cancelLabel: t("confirm-keep-editing") }));
  return answer.kind === "current" && answer.value && session() === current && !cssEditorBusy();
}

/** Cancel: closes without saving. */
export async function cancelCssEditor(): Promise<void> {
  const current = session();
  if (!current || cssEditorBusy()) return;
  if (!await mayThrowAway(current, t("css-discard-confirm"), t("confirm-discard-changes"))) return;
  current.box.drop();
  leaveCssEditor();
}

export async function reloadCssEditor(): Promise<void> {
  const current = session();
  if (!current || cssEditorBusy()) return;
  if (!await mayThrowAway(current, t("css-reload-confirm"), t("confirm-discard-and-reload"))) return;
  setCssEditorBusy(true);
  try {
    const result = await readOwned(ownedWhen(current.owner), backend().readCssFile(current.global));
    if (result.kind !== "current") return;
    // Only now that there is something to show instead.
    batch(() => {
      current.box.drop();
      setSession({ ...current, file: { text: result.value.text, revision: result.value.revision ?? undefined } });
    });
    setCssEditorProblem("");
  } catch (error) { if (current.owner()) setCssEditorProblem(t("css-read-failed", { error: String(error) })); }
  finally { setCssEditorBusy(false); }
}

/** Watcher/focus notification: keep the editor's base and buffer on a change.
 * The subsequent Save still has the authoritative guarded revision check. */
export async function checkCssEditorDisk(global: boolean, afterSave = false): Promise<void> {
  const current = session();
  if (!current || current.global !== global || !current.owner() || (cssEditorBusy() && !afterSave)) return;
  const owner = ownedWhen(current.owner);
  try {
    const result = await readOwned(owner, backend().readCssFile(global));
    if (result.kind !== "current" || session() !== current) return;
    if ((result.value.revision ?? undefined) !== baseRevision(current)) setCssEditorProblem(t("css-external-conflict"));
  } catch (error) { if (current.owner()) setCssEditorProblem(t("css-read-failed", { error: String(error) })); }
}

let globalReadGeneration = 0;
export async function loadGlobalCss(): Promise<void> {
  // A published site has no access to the native app's per-user config.
  if (isPublishedExport()) return;
  const generation = ++globalReadGeneration;
  const version = customCssVersion(true);
  try {
    const result = await readOwned(ownedWhen(() => generation === globalReadGeneration && version === customCssVersion(true)), backend().readCssFile(true));
    if (result.kind === "current") applyGlobalCss(result.value.text);
  } catch (error) { pushToast(t("css-read-failed", { error: String(error) }), "error"); }
}

/** Newest custom.css read: an older read that lands after a newer one is dropped. */
let customCssRead = 0;
/** A live re-read that fails once is tried again after this pause, so an editor's
 *  delete-then-write save (or a Windows editor briefly holding the file) is not
 *  reported. One retry, not a poll. */
const CUSTOM_CSS_LIVE_RETRY_MS = 400;

/** Load the graph's logseq/custom.css into a <style> tag (user theming).
 *  `live` is a re-read after an outside edit: a read that fails keeps the last
 *  applied stylesheet (it is not blanked), is retried once, and is reported only
 *  if the retry fails too. The graph-open read blanks on failure (nothing of a
 *  previous graph may stay applied). Latest read wins. */
export async function injectCustomCss(live = false): Promise<void> {
  const seq = ++customCssRead;
  const version = customCssVersion();
  const owner = graphOwner(() => seq === customCssRead);
  for (let attempt = 0; ; attempt++) {
    try {
      const result = await readOwned(owner, backend().readCustomCss());
      if (result.kind === "stale") return;
      if (!owner()) return;
      if (version !== customCssVersion()) return;
      applyCustomCss(result.value);
      return;
    } catch (error) {
      if (version !== customCssVersion()) return;
      if (!owner()) return;
      if (live && attempt === 0) {
        await new Promise((resolve) => setTimeout(resolve, CUSTOM_CSS_LIVE_RETRY_MS));
        if (!owner()) return;
        continue;
      }
      reportUiFailure("custom-css", error);
      if (!live) applyCustomCss("");
      return;
    }
  }
}
