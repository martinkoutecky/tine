import { t } from "./i18n";
import "./backends/installBrowserBackend";
import "./shell/installRenderSlots";
import { dbg } from "./debug";
import { initDebug } from "./shell/initDebug";
import { Toasts } from "./components/Toasts";
import { LinkSchemePrompt } from "./components/LinkSchemePrompt";
import { captureContentHeight } from "./captureFit";
// Quick-capture mini window. A separate Tauri webview (capture.html) that the
// running app pops on a `tine --capture` signal. It renders the SAME block tree
// the main app uses (Block + Editor) over an isolated scratch store — so all
// autocomplete (`[[`/`#`/`((`/`/`), slash commands, the date picker and
// formatting behave identically, and Enter can create real new blocks. On submit
// the scratch is serialized to outline markdown and emitted; the MAIN window
// appends it to today's journal (App.tsx), keeping the single-writer design (this
// window never writes the graph itself — it never sets doc.loaded, so the
// persistence engine's saves are no-ops here).
import { render } from "solid-js/web";
import { For, Show, batch, createSignal, createEffect, onCleanup, onMount, untrack } from "solid-js";
import { initParser } from "./text/parse";
import { flushKeptTexts, keptBox, type Waiting } from "./keptText";
import { initLinkDefault, initSpellcheckSettings, initRefCompletionSettings, initPasteSettings } from "./prefs/state";
import { Block, CaptureCtx, type CaptureApi } from "./render";
import { cm6EditorEnabled, initCm6EditorSetting, installTextareaPrimarySelectionGuard, preloadChosenEditor } from "./editor";
import { DatePicker } from "./components/DatePicker";
import { applyTaskWorkflow, datePicker } from "./ui";
import { ensurePageLoaded, loadedPage, blockSubtreeMarkdown, deleteBlock, forgetPage, setRaw, node as docNode, endEdit, startEditing } from "./document";
import { installKeybindings } from "./actions/keybindings";
import { imeOwnsKey } from "./base/shortcutKey";
import { commandFor, bindOutlineSelection, createOutlineOwner, OutlineBlankOwner,
  installMiddleClickPasteGuard, bindingAlternatives } from "./actions";
import type { QuickCaptureAbandon, QuickCaptureRequest, ShortcutBinding, WindowEvents } from "./interface/ipc.gen";
import { filePref } from "./prefs";
import { backend, invokeNative } from "./interface";
import { initPinyinMatchingSetting, pinyinMatchingEnabled } from "./prefs/state";
import { startUiLanguage } from "./i18n/preference";
import { reportUiFailure } from "./uiFailure";
import { latestOwner, ownedWhen, readOwned, readOwnedResource, type Owner } from "./owned";
import { installBackendClock } from "./journal";
import { createCaptureBlurGate, captureRequests } from "./captureVisibility";
import {
  QUICK_CAPTURE_ACK_TIMEOUT_MS,
  createQuickCaptureRequestId,
  quickCaptureAckMatches,
  shouldRetryQuickCapture,
} from "./quickCaptureAck";
import { CAPTURE_SCRATCH_NAME, captureText, createCaptureScratchPage, type CaptureBlock } from "./captureSeed";
// theme.css MUST come first: it defines every CSS variable (--bg-primary,
// --bullet-color, --ls-block-bullet-size, --selection-bg) AND the
// html[data-theme="dark"] overrides. Without it the capture webview had no
// variable definitions → white background, invisible bullets (size 0), no
// selection highlight, and data-theme="dark" did nothing.
import "./styles/theme.css";
import "./plugins/lsShimInstall";
import "./styles/inter.css";
import "@fontsource-variable/noto-emoji/wght.css";
import { installEditableEmojiPlatform } from "./editableEmoji";
import "./styles/editableEmoji.css";
import "./styles/app.css";
import "./styles/capture.css";
import { endCaptureShow } from "./captureShow";

installEditableEmojiPlatform();
installTextareaPrimarySelectionGuard();
installMiddleClickPasteGuard();

const SCRATCH = CAPTURE_SCRATCH_NAME;

/** The live scratch-block editor, whichever engine mounted it: the textarea, or
 * the CodeMirror content element when the experimental editor is on. O(1). */
function captureEditor(within = ""): HTMLElement | null {
  return document.querySelector<HTMLElement>(`.capture-shell ${within} textarea, .capture-shell ${within} [data-cm6-editor]`);
}
const captureEditorIsCm6 = () => !!document.querySelector(".capture-shell [data-cm6-editor]");

// Pretty-print a binding string ("mod+shift+enter") for a hint ("Ctrl-Shift-Enter").
// "mod" is Ctrl on Linux/Windows (Cmd on macOS — but this app targets Linux).
function formatBinding(binding: ShortcutBinding): string {
  const label: Record<string, string> = {
    mod: "Ctrl", ctrl: "Ctrl", control: "Ctrl", cmd: "Cmd", meta: "Cmd",
    super: "Super", shift: "Shift", alt: "Alt", enter: "Enter", esc: "Esc",
    space: "Space", tab: "Tab", up: "↑", down: "↓", left: "←", right: "→",
  };
  return bindingAlternatives(binding).map((alternative) => alternative
    .split("+")
    .map((k) => label[k.toLowerCase()] ?? (k.length === 1 ? k.toUpperCase() : k[0].toUpperCase() + k.slice(1)))
    .join("-")).join(", ");
}

/** The parser is there, or it never will be. */
const parser = () => initParser().catch((error) => dbg(`quick-capture: no parser: ${String(error)}`));

function Capture() {
  const [ready, setReady] = createSignal(false);
  const [enterFiles, setEnterFiles] = createSignal(filePref("capture_enter_files").defaultValue);
  // Optional page title: filled → the capture becomes a NEW page; empty → it's
  // appended to today's journal. Plus the live merged shortcut map (from the main
  // window) so the hint text shows the user's ACTUAL submit shortcut.
  const [title, setTitle] = createSignal("");
  const [shortcuts, setShortcuts] = createSignal<Record<string, ShortcutBinding>>({});
  const [captureStatus, setCaptureStatus] = createSignal<"idle" | "saving" | "error">("idle");
  const [captureMessage, setCaptureMessage] = createSignal("");
  const [previousGraph, setPreviousGraph] = createSignal(false);
  // The graph window could not confirm a retried capture was ever saved.
  const [unproved, setUnproved] = createSignal(false);
  const submitBinding = () => shortcuts()["editor/quick-capture-file"] ?? "mod+shift+enter";
  const bulletHint = () => !bindingAlternatives(submitBinding()).length
    ? "Edit as usual; use File capture to submit"
    : `Edit as usual, ${formatBinding(submitBinding())} to submit`;
  let titleRef: HTMLInputElement | undefined;

  const roots = () => loadedPage(SCRATCH)?.roots ?? [];
  const selectionScope = { get roots() { return roots(); } };
  const outlineOwner = createOutlineOwner({ surface: "main", scope: selectionScope });

  /** Load the scratch page, empty or with the outline of `text`. That is no edit: Undo does not go behind it. */
  const seed = (text?: string) => {
    // The scratch page has no file, so nothing refuses it; if it were refused, no editor
    // would open on another page's block.
    forgetPage(SCRATCH);
    const refused = ensurePageLoaded(createCaptureScratchPage(undefined, text));
    const root = refused ? undefined : loadedPage(SCRATCH)?.roots.at(-1);
    if (root) startEditing(root, docNode(root)?.raw.length ?? 0, null);
    setReady(true);
  };

  // Reset to a single empty block (the page stays loaded; we just clear it).
  const clearScratch = () => {
    const page = loadedPage(SCRATCH);
    const rid = page?.roots[0];
    if (!page || !rid) return;
    for (const r of page.roots.slice(1)) deleteBlock(r);
    const first = docNode(rid);
    if (first) for (const c of [...first.children]) deleteBlock(c);
    setRaw(rid, "");
    startEditing(rid, 0, null);
  };

  // What is typed here waits in src/keptText.ts until it is filed or thrown away; the outline shows it. The box is
  // opened by each show, and shows nothing that is not in the outline, so nothing is offered in between.
  let opening = false;
  const box = keptBox(({ place }) => opening && place.kind === "capture", () => ({ kind: "capture", title: title() }));
  const outline = (ids: readonly string[] = roots()): CaptureBlock[] => ids.map((id) => ({ raw: docNode(id)?.raw ?? "", children: outline(docNode(id)?.children ?? []) }));
  const scratchMarkdown = () => roots().map((r) => blockSubtreeMarkdown(r)).join("\n");
  const blank = () => !title().trim() && scratchNodes().every((node) => !node.raw.trim());
  /** Whether the window shows `text`, or for none is empty. */
  const shows = (text: Waiting | undefined) => text?.place.kind === "capture" ? text.text === captureText(outline()) && text.place.title === title() : blank();
  createEffect(() => {
    if (ready() && !shows(untrack(box.waiting))) box.type(blank() ? null : captureText(outline()), { title: title() });
  });
  /** Show the capture that waits, unless something is typed here; and nothing that was thrown away elsewhere. */
  const restore = async () => {
    box.leave();
    await box.read();
    // What is read back shows its checkbox, heading and properties at once.
    await parser();
    opening = true;
    box.open();
    opening = false;
    const text = box.waiting();
    // What is typed here is in the box at once, so only what another window did, or an earlier start, differs.
    if (shows(text)) return;
    endAttempt();
    endEdit("blur");
    batch(() => {
      setTitle(text?.place.kind === "capture" ? text.place.title : "");
      seed(text?.text);
    });
  };

  const refit = () => {
    const ta = captureEditor();
    if (!ta) return;
    ta.focus();
    if (!(ta instanceof HTMLTextAreaElement)) return; // CodeMirror sizes itself
    ta.style.height = "auto";
    ta.style.height = `${ta.scrollHeight}px`;
  };

  // Moving focus to the title is a real editor blur: Block commits and exits
  // editing, so its textarea is unmounted. Plain title Enter must therefore
  // restart the real scratch-root editing lifecycle before refitting/focusing
  // the textarea; querying for the old node after blur can never work.
  const resumeScratchEditor = () => {
    const root = roots()[0];
    if (!root) return;
    if (!captureEditor(".page-blocks")) {
      startEditing(root, docNode(root)?.raw.length ?? 0, null);
    }
    // Solid mounts the real Editor synchronously from startEditing; defer the
    // capture-specific fit/focus until that lifecycle has attached its textarea.
    queueMicrotask(refit);
  };

  /** End the open editor so that the next one is the kind the setting names. A line half typed in the plain
   *  text box (native shows a page that answers late) goes on at its caret. Everything else ends here and
   *  `resumeScratchEditor` opens the first block: other text can read differently in the two editors, so an
   *  offset in one is no offset in the other. */
  const replaceEditor = () => {
    const box = captureEditor(".page-blocks");
    const id = box?.closest<HTMLElement>("[data-block-id]")?.dataset.blockId;
    const line = box instanceof HTMLTextAreaElement && box.selectionStart === box.selectionEnd && !box.value.includes("\n")
      ? { text: box.value, caret: box.selectionStart } : undefined;
    endEdit("blur");
    // Compared after the end, which may still store or normalize the text.
    if (!id || !line || docNode(id)?.raw !== line.text) return;
    startEditing(id, line.caret, null);
    // A hidden property line or a bare calculator opener: the new editor shows nothing of it.
    const next = captureEditor(".page-blocks");
    const shown = next instanceof HTMLTextAreaElement ? next.value : next?.textContent;
    if (line.text && !shown) endEdit("blur");
  };

  // --- auto-grow the window to fit its content + any open popup --------------
  // The capture window starts tiny (one line). As you add blocks, wrap lines, or
  // open an autocomplete popup / date picker, paint would overflow the OS window
  // and get clipped — so we measure what's actually rendered and resize the
  // window to fit (capped at HALF the screen). Rust resets it to the base size
  // on each show, so this only ever grows from the small base.
  let lastH = 0;
  const measureHeight = (): number => captureContentHeight(document);

  const fitWindow = async () => {
    try {
      const { getCurrentWindow, LogicalSize } = await import("@tauri-apps/api/window");
      const win = getCurrentWindow();
      if (!(await win.isVisible())) return;
      // Cap the auto-grow at HALF the screen, AND at a fixed 700px ceiling. The
      // fixed ceiling guards against an over-large `availHeight` reading on HiDPI
      // displays (WebKitGTK can report it in device pixels, while setSize takes
      // logical pixels — so `0.5 * availHeight` could exceed the real screen).
      const screenMax = Math.round((window.screen?.availHeight ?? 1000) * 0.5);
      const measured = measureHeight();
      // Floor of 140px: a touch taller than the bare title+first-bullet content,
      // so the page-title field and the "…to submit" hint are always fully
      // visible with breathing room (Martin: the tight fit clipped the hint).
      const h = Math.max(140, Math.min(measured, screenMax, 700));
      // Diagnostic (visible when launched from a terminal): if the window is ever
      // mis-sized, this shows whether the fault is the measurement or setSize.
      console.log("[capture] fit");
      if (Math.abs(h - lastH) < 2) return; // avoid churn / feedback loops
      lastH = h;
      await win.setSize(new LogicalSize(600, h));
    } catch {
      // not in Tauri (dev preview)
    }
  };

  const captureScope = {};
  let captureAlive = true;
  onCleanup(() => { captureAlive = false; });
  // Quick Capture is a separate WebView, so its module-local completion-policy
  // signal starts at the default and it has no graph binding. Do not acknowledge
  // an activation until this WebView has read the persisted policy *and* leased
  // the selected graph for quickSwitch; otherwise a fast first `[[…]]` can
  // either use adaptive or issue its query without any graph candidates.
  // A later show wins if refreshes overlap while the window is being hidden or
  // re-shown, so stale reads cannot activate an older lifecycle.
  let configRevision = 0;
  let configGeneration = 0;
  const refreshCaptureConfig = async (owner: Owner) => {
    const revision = configRevision;
    const result = await readOwned(owner, backend().bindCaptureGraph());
    // A live publication can arrive while a show or retry snapshot is in flight.
    if (result.kind === "current"
        && (revision === configRevision || configGeneration !== backend().graphBindingGeneration()))
      applyTaskWorkflow(result.value);
    return result;
  };
  let loadedEditor: ReturnType<typeof preloadChosenEditor>;
  const prepareShow = captureRequests(async generation => {
    comeBack();
    endCaptureShow();
    void initPinyinMatchingSetting();
    loadPref();
    void requestTheme();
    void requestShortcuts();
    const owner = latestOwner(captureScope, "policy", () => captureAlive);
    const result = await readOwned(owner, Promise.all([initCm6EditorSetting().then(loadedEditor), initLinkDefault(), refreshCaptureConfig(owner), restore()]));
    if (result.kind === "stale") return;
    // The editor opened at startup (before the stored CodeMirror choice was
    // read) or before a Settings change: replace it with the kind the setting
    // names.
    if (captureEditorIsCm6() !== cm6EditorEnabled()) replaceEditor();
    resumeScratchEditor();
    await Promise.resolve();
    const editor = captureEditor(".page-blocks");
    if (!owner() || !editor || document.activeElement !== editor) return;
    lastH = 0;
    await invokeNative("capture_frontend_ready", { generation });
    scheduleFit();
  });
  const blurGate = createCaptureBlurGate();
  let fitRaf: number | undefined;
  const scheduleFit = () => {
    if (fitRaf !== undefined) return;
    fitRaf = requestAnimationFrame(() => {
      fitRaf = undefined;
      void fitWindow();
    });
  };

  // tine#985: each show owns its outside-file prompts; hiding or a new show
  // ends them (a native close request hides too: native refuses that show).
  endCaptureShow();
  /** The user is in the window (again): a hide that still waits for a write is not for this showing. */
  const comeBack = () => latestOwner(captureScope, "hide");
  window.addEventListener("pointerdown", comeBack, true);
  onCleanup(() => window.removeEventListener("pointerdown", comeBack, true));
  const hideWindow = async () => {
    const leaving = latestOwner(captureScope, "hide");
    // A text that is in no file yet keeps the window open, and says so.
    if ((await flushKeptTexts()).length) {
      setCaptureStatus("error");
      setCaptureMessage(t("ui-failure-kept-text"));
      return;
    }
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    if (!leaving()) return;
    latestOwner(captureScope, "policy");
    endCaptureShow();
    blurGate.disarm();
    try {
      await getCurrentWindow().hide();
    } catch {
      // not in Tauri (dev preview)
    }
  };

  // The close-request handlers (below, and the native one) hide the window and keep the draft.
  const requestClose = () => void import("@tauri-apps/api/window")
    .then(({ getCurrentWindow }) => getCurrentWindow().close())
    .catch(error => reportUiFailure("window-action", error));

  const loadPref = () => {
    const owner = latestOwner(captureScope, "enter-files", () => captureAlive);
    void readOwned(owner, backend().getCaptureEnterFiles())
      .then((result) => { if (result.kind === "current") setEnterFiles(result.value); })
      .catch((error) => { if (owner()) reportUiFailure("capture-preference", error); });
  };

  type PendingCapture = {
    id: string;
    attemptsStarted: number;
    payload: QuickCaptureRequest;
    target: string;
    unlisten?: () => void;
    timer?: number;
  };
  let pendingCapture: PendingCapture | null = null;
  const disposePendingCapture = () => {
    if (!pendingCapture) return;
    if (pendingCapture.timer !== undefined) window.clearTimeout(pendingCapture.timer);
    pendingCapture.unlisten?.();
    pendingCapture = null;
  };
  onCleanup(disposePendingCapture);

  // The capture webview can't read the main window's chosen theme (localStorage
  // isn't shared across WebKitGTK webviews, and prefers-color-scheme doesn't
  // track the app theme). Ask the running main window for it; it replies (and
  // also broadcasts on every change) with `capture-apply-theme`.
  const applyThemeAttr = (t: string) => {
    if (t === "dark" || t === "light") document.documentElement.setAttribute("data-theme", t);
  };
  const requestTheme = async () => {
    const owner = latestOwner(captureScope, "theme-request", () => captureAlive);
    try {
      const { emitTo }: WindowEvents = await import("@tauri-apps/api/event");
      const result = await readOwned(owner, backend().captureTarget());
      if (result.kind === "stale") return;
      await emitTo(result.value, "capture-request-theme", { target: result.value });
    } catch {
      // not in Tauri
    }
  };

  // Ask the graph window for its merged config/device shortcut map.
  let disposeKeys: () => void = () => {};
  const requestShortcuts = async () => {
    const owner = latestOwner(captureScope, "shortcuts-request", () => captureAlive);
    try {
      const { emitTo }: WindowEvents = await import("@tauri-apps/api/event");
      const result = await readOwned(owner, backend().captureTarget());
      if (result.kind === "stale") return;
      await emitTo(result.value, "capture-request-shortcuts", { target: result.value });
    } catch {
      // not in Tauri
    }
  };

  const submitScope = {};
  let submitAlive = true;
  onCleanup(() => { submitAlive = false; });
  let scratchRevision = 0;
  let composing = false;
  let afterComposition: (() => void) | undefined;
  const endComposition = () => {
    composing = false;
    queueMicrotask(() => { const consume = afterComposition; afterComposition = undefined; consume?.(); });
  };
  // An IME cancelled by focus loss may send no compositionend (L9-18). Focus
  // moving between fields in the window shows as `focusout`; another window
  // taking native focus does not: WebKitGTK sends `blur` to the field and the
  // window and no `focusout` (seen in scripts/e2e-capture.mjs), so the window
  // blur ends it too.
  const endCompositionOnFocusLoss = () => { if (composing) endComposition(); };
  for (const leave of [endCompositionOnFocusLoss, box.leave]) {
    window.addEventListener("blur", leave);
    onCleanup(() => window.removeEventListener("blur", leave));
  }
  const scratchNodes = (): Array<{ id: string; raw: string }> => {
    const nodes: Array<{ id: string; raw: string }> = [];
    const visit = (id: string) => {
      const node = docNode(id);
      if (!node) return;
      nodes.push({ id, raw: node.raw });
      node.children.forEach(visit);
    };
    roots().forEach(visit);
    return nodes;
  };
  // Subtract only text whose identity and prefix still match. Work with the
  // outline's nodes, never with Markdown syntax or a replacement of the tree.
  const consumeSnapshot = (nodes: Array<{ id: string; raw: string }>) => {
    for (const prior of [...nodes].reverse()) {
      const node = docNode(prior.id);
      if (!node || !node.raw.startsWith(prior.raw)) continue;
      const remainder = node.raw.slice(prior.raw.length);
      if (!remainder && !node.children.length && (node.parent || roots().length > 1)) deleteBlock(prior.id);
      else setRaw(prior.id, remainder, { timetracking: false });
    }
    resumeScratchEditor();
  };
  // An unacknowledged insertion owns its snapshot across manual retries too.
  let retry: { id: string; of: string | undefined; scratch: string; nodes: ReturnType<typeof scratchNodes>; title: string; revision: number; generation: number; target?: string } | undefined;
  /** The attempt belongs to the text it was made from, and ends with it: what is filed is what is shown. */
  const attempt = () => { if (retry && retry.of !== untrack(box.waiting)?.id) endAttempt(); return retry; };
  /** Retire an uncertain attempt. The window that took it is told, so it keeps no proof nobody will ask for. */
  const endAttempt = () => {
    latestOwner(submitScope, "capture");
    if (retry?.target) {
      const abandoned: QuickCaptureAbandon = { id: retry.id, target: retry.target };
      void import("@tauri-apps/api/event").then(({ emitTo }: WindowEvents) => emitTo(abandoned.target, "quick-capture-abandon", abandoned))
        .catch((error) => dbg(`quick-capture-abandon not delivered to ${abandoned.target}: ${String(error)}`));
    }
    disposePendingCapture();
    retry = undefined;
    unconfirmedText = false;
    batch(() => { setPreviousGraph(false); setUnproved(false); setCaptureStatus("idle"); setCaptureMessage(""); });
  };
  let needsRebind = false;
  let rebinding = false;
  let unconfirmedText = false;
  const submit = () => {
    if (pendingCapture || rebinding) return;
    if (composing) return;
    const last = attempt(); // Before the owner: an attempt that ends takes it along.
    const submitOwner = latestOwner(submitScope, "capture", () => submitAlive);
    if (needsRebind && !last) {
      rebinding = true;
      void refreshCaptureConfig(submitOwner).then(result => {
        rebinding = false;
        if (result.kind === "stale") return;
        needsRebind = false;
        submit();
      }).catch(() => {
        rebinding = false;
        if (!submitOwner()) return;
        setCaptureStatus("error");
        setCaptureMessage(t("app-capture-couldn-t-be-saved-its-text"));
        scheduleFit();
      });
      return;
    }
    const snapshot = retry = last ?? { id: createQuickCaptureRequestId(), of: untrack(box.waiting)?.id, scratch: scratchMarkdown(), nodes: scratchNodes(), title: title(), revision: scratchRevision, generation: backend().graphBindingGeneration() };
    const submittedScratch = snapshot.scratch, submittedTitle = snapshot.title;
    const submittedRevision = snapshot.revision;
    const bindingGeneration = snapshot.generation;
    const md = submittedScratch.trim(), pageTitle = submittedTitle.trim();
    void (async () => {
      if (!md || (snapshot.nodes.length > 0 && snapshot.nodes.every(node => !node.raw.trim()))) {
        retry = undefined;
        if (pageTitle) {
          setCaptureStatus("error");
          setCaptureMessage(t("capture-title-needs-text"));
          scheduleFit();
          return;
        }
        setCaptureStatus("idle");
        setCaptureMessage("");
        clearScratch();
        setTitle("");
        await hideWindow();
        return;
      }
      // What is filed is taken out of the outline afterwards, and that needs the parser.
      await parser();
      if (!submitOwner()) return;
      unconfirmedText = true;
      const id = snapshot.id;
      let target: string;
      try {
        const result = await readOwned(submitOwner, backend().captureTarget());
        if (result.kind === "stale") return;
        target = snapshot.target ??= result.value;
      } catch {
        if (submitOwner()) {
          if (!snapshot.target) retry = undefined;
          setCaptureStatus("error");
          setCaptureMessage("No graph window is ready — text kept");
          scheduleFit();
        }
        return;
      }
      const pending: PendingCapture = {
        id,
        attemptsStarted: 0,
        payload: { id, target, bindingGeneration, text: md, title: pageTitle },
        target,
      };
      const finish = async (ok: boolean) => {
        if (pendingCapture !== pending) return;
        disposePendingCapture();
        if (ok) {
          retry = undefined;
          unconfirmedText = false;
          setCaptureStatus("idle");
          setCaptureMessage("");
          // The text it was made from is gone: what is typed now is another one, and nothing of it was filed.
          if (snapshot.of !== untrack(box.waiting)?.id) return setCaptureMessage(t("capture-snapshot-saved"));
          // Input revisions also cover DOM-local IME text.
          if (scratchRevision !== submittedRevision || scratchMarkdown() !== submittedScratch || title() !== submittedTitle) {
            if (composing) afterComposition = () => consumeSnapshot(snapshot.nodes);
            else consumeSnapshot(snapshot.nodes);
            setCaptureMessage(t("capture-snapshot-saved"));
            scheduleFit();
            return;
          }
          clearScratch();
          setTitle("");
          await hideWindow();
        } else {
          setCaptureStatus("error");
          setCaptureMessage("Capture couldn't be saved — text kept");
          scheduleFit();
        }
      };
      const giveUp = () => {
        if (pendingCapture !== pending) return;
        disposePendingCapture();
        setCaptureStatus("error");
        setPreviousGraph(false);
        setUnproved(false);
        setCaptureMessage(t("capture-retry-unconfirmed"));
        scheduleFit();
      };
      setCaptureStatus("saving");
      setCaptureMessage("saving…");
      pendingCapture = pending;
      let eventApi: WindowEvents;
      try {
        eventApi = await import("@tauri-apps/api/event");
      } catch {
        giveUp();
        return;
      }
      if (pendingCapture !== pending) return;
      const { emitTo, listen } = eventApi;
      const scheduleTimeout = () => {
        pending.timer = window.setTimeout(() => {
          if (pendingCapture !== pending) return;
          if (shouldRetryQuickCapture(pending.attemptsStarted)) {
            void emitAttempt();
          } else {
            giveUp();
          }
        }, QUICK_CAPTURE_ACK_TIMEOUT_MS);
      };
      const emitAttempt = async () => {
        if (pending.timer !== undefined) {
          window.clearTimeout(pending.timer);
          pending.timer = undefined;
        }
        pending.attemptsStarted += 1;
        try {
          // `title` set → the main window files this as a NEW page; empty → today.
          await emitTo(pending.target, "quick-capture", pending.payload);
        } catch {
          giveUp();
          return;
        }
        if (pendingCapture === pending) scheduleTimeout();
      };
      try {
        const unlisten = await listen("quick-capture-ack", (e) => {
          if (!quickCaptureAckMatches(pending.id, e.payload)) return;
          if (!e.payload.ok && !e.payload.landed) {
            retry = undefined;
            needsRebind = true;
          }
          void finish(e.payload.ok).then(() => {
            if (!submitOwner()) return;
            setPreviousGraph(!!e.payload.closedGraph);
            setUnproved(!!e.payload.unproved);
            if (e.payload.closedGraph) setCaptureMessage(t("capture-previous-graph"));
            else if (e.payload.unproved) setCaptureMessage(t("capture-unproved"));
          });
        });
        if (pendingCapture !== pending) {
          unlisten();
          return;
        }
        pending.unlisten = unlisten;
      } catch {
        giveUp();
        return;
      }
      await emitAttempt();
    })();
  };

  /** Escape: the window closes and keeps the text. */
  const cancel = () => {
    latestOwner(submitScope, "capture");
    disposePendingCapture();
    // An unproved insertion may already be in a host; even a proved refusal
    // leaves attempted text in custody. Hide without discarding either scratch
    // or an uncertain retry identity.
    if (attempt() || unconfirmedText) {
      setCaptureStatus("error");
      if (retry && !previousGraph() && !unproved()) setCaptureMessage(t("capture-retry-unconfirmed"));
    } else {
      setCaptureStatus("idle");
      setCaptureMessage("");
    }
    void hideWindow();
  };

  const startNewCapture = () => {
    if (pendingCapture) return;
    // Explicitly retire the uncertain attempt, keeping every character for the
    // user to reconcile against the previous graph before filing a new request.
    const message = t(unproved() ? "capture-new-request-unproved" : "capture-new-request");
    const unconfirmed = unconfirmedText;
    endAttempt();
    unconfirmedText = unconfirmed;
    setCaptureMessage(message);
  };

  const throwAway = () => {
    if (pendingCapture) return;
    endAttempt();
    clearScratch();
    setTitle("");
  };

  const captureApi: CaptureApi = {
    submit,
    cancel,
    enterFiles,
    bulletHint,
    quickSwitch: (query, limit) => backend().captureQuickSwitch(query, limit, pinyinMatchingEnabled()),
  };

  // Refit after content, editor autosizing, popup or status changes.
  createEffect(() => {
    datePicker();
    captureMessage();
    scheduleFit();
  });

  onMount(() => {
    void initDebug();
    // Populate the keybinding table so editor shortcuts (bold/italic/…) work the
    // same as the main window — defaults until the main window sends the merged
    // map (see the capture-apply-shortcuts listener). Its global handler is
    // harmless here.
    disposeKeys = installKeybindings({}, requestClose);
    onCleanup(() => disposeKeys());
    loadPref();
    void initPinyinMatchingSetting();
    // Mirror the main window's spellcheck pref in this separate webview context.
    void initSpellcheckSettings();
    void initRefCompletionSettings();
    void initPasteSettings();
    // Resolve and preload the stored editor choice while the window is hidden.
    void initCm6EditorSetting();
    loadedEditor = preloadChosenEditor();
    seed();
    let stopConfig = () => {};
    onCleanup(() => stopConfig());
    void readOwnedResource(ownedWhen(() => captureAlive), backend().onGraphConfigChanged(change => {
      if (captureAlive && change.binding_generation === backend().graphBindingGeneration()) {
        configRevision++;
        configGeneration = change.binding_generation;
        applyTaskWorkflow(change.meta);
      }
    }), stop => stop()).then(result => {
      if (result.kind === "current") {
        if (captureAlive) stopConfig = result.value;
        else result.value();
      }
    }).catch(error => { if (captureAlive) reportUiFailure("capture-preference", error); });

    // The boxes that float over the capture are at the end of the body.
    const mo = new MutationObserver(scheduleFit);
    mo.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["style", "data-needs-bottom"],
    });
    onCleanup(() => mo.disconnect());

    void (async () => {
      try {
        const { emitTo, listen }: WindowEvents = await import("@tauri-apps/api/event");
        const unTheme = await listen("capture-apply-theme", (e) =>
          applyThemeAttr(e.payload.theme)
        );
        const unKeys = await listen("capture-apply-shortcuts", (e) => {
          disposeKeys();
          disposeKeys = installKeybindings(e.payload ?? {}, requestClose);
          setShortcuts(e.payload ?? {}); // keep the hint's submit shortcut current
        });
        // Tine is about to end, and this window is not asked to close.
        const unAsked = await listen("capture-request-unsaved", async (e) => {
          const titles = (await flushKeptTexts()).map(({ place }) => place.kind === "capture" ? place.title : "");
          await emitTo(e.payload.target, "capture-unsaved", { titles });
        });
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        // Let WebKit process the close chord before hiding its keyboard target.
        const unClose = await getCurrentWindow().onCloseRequested(event => {
          event.preventDefault();
          void hideWindow();
        });
        const unShown = await listen("capture-shown", e => {
          void prepareShow(e.payload).catch(error => reportUiFailure("capture-preference", error));
        });
        onCleanup(() => {
          unTheme();
          unKeys();
          unShown();
          unAsked();
          unClose();
        });
        await prepareShow(await invokeNative("capture_frontend_ready", { generation: null }));
      } catch {
        // not in Tauri
      }
    })();
    void (async () => {
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        await getCurrentWindow().onFocusChanged(({ payload: focused }) => {
          if (focused) {
            comeBack();
            blurGate.focusChanged(true);
            scheduleFit();
          } else {
            // Dismiss on blur. The text is kept (only filing it or Throw away ends it)
            // so an accidental focus loss can't lose it. A newly mapped
            // window may emit an initial false transition before the WM honors
            // activation; wait until this show has actually held focus.
            if (blurGate.focusChanged(false)) void hideWindow();
          }
        });
      } catch {
        // not in Tauri
      }
    })();
  });

  return (
    <CaptureCtx.Provider value={captureApi}>
      <div class="capture-shell" onInput={() => { scratchRevision++; }} onCompositionStart={() => { composing = true; scratchRevision++; }}
        onCompositionEnd={endComposition}
        onFocusOut={endCompositionOnFocusLoss}>
        <Show when={ready()}>
          {/* Optional page title. Filled → the capture becomes a NEW page; empty →
              appended to today. Plain Enter drops into the bullet; the submit
              shortcut / Esc work here too. */}
          <input
            ref={titleRef}
            class="capture-title"
            data-typed={box.kept}
            type="text"
            value={title()}
            placeholder={t("capture-page-title-optional-if-empty-appended-to-today")}
            onInput={(e) => setTitle(e.currentTarget.value)}
            onKeyDown={(e) => {
              // The global capture dispatcher declines IME Escape, so the title
              // target must do the same rather than falling through to submit,
              // cancellation, or title-to-editor focus movement.
              if (imeOwnsKey(e)) return;
              if (commandFor(e, "editor") === "editor/quick-capture-file") {
                e.preventDefault();
                submit();
              } else if (e.key === "Escape") {
                e.preventDefault();
                cancel();
              } else if (e.key === "Enter" && !e.shiftKey && !e.ctrlKey && !e.metaKey) {
                e.preventDefault();
                resumeScratchEditor();
              }
            }}
          />
          <OutlineBlankOwner.Provider value={outlineOwner}>
            <div class="page-blocks" ref={el => bindOutlineSelection(el, outlineOwner)}>
              <For each={roots()}>{(rid) => <Block id={rid} />}</For>
            </div>
          </OutlineBlankOwner.Provider>
          <Show when={!blank() || !bindingAlternatives(submitBinding()).length}>
            <div class="capture-actions">
              <Show when={!blank()}><button type="button" onClick={throwAway} disabled={captureStatus() === "saving"}>{t("unsaved-recovery-throw-away")}</button></Show>
              <Show when={!bindingAlternatives(submitBinding()).length}><button type="button" onClick={submit} disabled={captureStatus() === "saving"}>{t("capture-file-capture")}</button></Show>
            </div>
          </Show>
          <Show when={captureMessage()}>
            <div
              class="capture-status"
              classList={{ "capture-status-error": captureStatus() === "error" }}
            >
              {captureMessage()}
              <Show when={previousGraph() || unproved()}>
                <button type="button" data-testid="capture-start-new" disabled={captureStatus() === "saving"} onClick={startNewCapture}>{t("capture-start-new")}</button>
              </Show>
            </div>
          </Show>
        </Show>
      </div>
      <DatePicker />
      <LinkSchemePrompt />
      <Toasts />
    </CaptureCtx.Provider>
  );
}

// Render the capture window IMMEDIATELY — it opens to an empty editing block, which
// needs no parser for first paint, so we must NOT gate capture-open latency on the
// wasm init. The parser loads in the background; any block that renders before it's
// ready falls back to raw text (AstBody/InlineText) and swaps in once `parserReady`
// flips (typically tens of ms, well before you finish typing the first block).
void initParser().catch(() => console.error("lsdoc-wasm init failed"));
installBackendClock(() => backend().localClock());
// The UI language is the one wait: a local settings read (bounded) and, for a
// non-English locale, its catalog chunk, so the first frame is not English (G3).
void startUiLanguage().finally(() => render(() => <Capture />, document.getElementById("capture-root")!));
