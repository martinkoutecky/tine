import { Show, For, createMemo, createSignal, useContext, createUniqueId, createEffect, onMount, onCleanup, type JSX } from "solid-js";
import { spellcheckEnabled } from "../prefs/state";
import { t as translate } from "../i18n";
import { codeWrapping } from "../codeDisplay";
import { touchPrimary } from "../inputCapability";
import { openJournalDatePicker } from "../journalSlash";
import { autoPairing, typographyMode, inPageFindPreservesEditorBlur } from "../ui";
import { annotationInfo, loadedPage, blockWritable, setRaw, makeOwnNumberedList, finishPageHeaderEdit, isBlockMoving, depthOf, pinPageWhileDrafting, prevVisible, nextVisible, propertyEditorSession, node as docNode, blockNodeBinding, type PendingEdit } from "../document";
import { historyReplaying } from "../document";
import { captureBinding, bindingCurrent } from "../binding";
import { documentHasFocus, documentOf, isElementTag, listen, newResizeObserver, requestFrame, viewportOf } from "../windowRealm";
import {
  editingId,
  editingOwner,
  captureEditIntent,
  endEdit,
  noteSurfaceFocused,
  registerHistoryEditorTarget,
  takeCaretFor,
  type CaretPos,
  takeHistoryEditorSelectionFor,
} from "../document";
import { arrowLeave, blockDirAttr, codeFences, commentEditorHide, type Edit, SHEET_CELL_HIDE, HIDE_ALL, calcSource, evalCalc, codeSourceCaret, effectiveHeadingLevel, facetsOf, headingPropertyFacets } from "../text";
import { editorKey, registerFocusedEditorCommandBridge, registerTransientLayer, takeTextPress, isPermittedTabGesture, isTabLikeEvent, rowPosition, selectAtPosition, type MobileEditorCommandId } from "../actions";
import { imeOwnsKey, shortcutKey } from "../base/shortcutKey";
import { EditorCellContext, cellHost, commentHost } from "./hosts";
import { AstBody, CaptureCtx, CollapseSurfaceContext, CopyButton, EmbedNavExitContext, OutlineScopeContext, SurfaceContext, renderedClickOffset } from "../render";
import { CodeLanguage, blurToOwnCodeLanguage } from "../render/CodeLanguage";
import { BlockRenderBoundary } from "../render/BlockRenderBoundary";
import { codeGutterStyle, LineGutter } from "../render/LineGutter";
import { cm6CommandHandlers } from "./cm6Commands";
import { editorClipboard } from "./editorClipboard";
import { editorCompletions } from "./editorCompletions";
import { ctrlArrowCaret, navigateBlockHorizontal, navigateBlockVertical } from "./editorNavigation";
import { doubleRefKind } from "./autopair";
import { codeLanguageChange, editOnTypedChar, fullWidthOnCompositionEnd, selectionWrapOnKey, typedCharEdit } from "./typingRules";
import { restoreMovedSelection, keepCaretThroughRewrite, syncTextareaToStore } from "./restoreMovedSelection";
import { focusMountedEditor } from "./surfaceFocus";
import { captureKeyIntent } from "./captureKeys";
import type { SelectionAction } from "../actions";
import { SelectionToolbar } from "./SelectionToolbar";
import { selectionToolbarPlacement } from "./selectionToolbarPlacement";
import { PRIMARY_SELECTION_GUARD_PLACEHOLDER } from "./textareaPrimarySelection";
import { editorAssets } from "./editorAssets";
import { EditorAutocomplete } from "./EditorAutocomplete";
import { caretAtFirstRow, caretAtLastRow, caretColumnOnVisualRow, caretOffsetOnLastRow, textareaCaretLineRect } from "./caretRows";
import { revealCaret, revealCaretColumn } from "./caretReveal";
import { commitBlockEditorExit, editorCommit } from "./commitExit";
import { editorWindowFocus } from "./windowFocus";
import { createCodeBodyEditor } from "./codeBodyEditor";
import { codeBodyProjection, codeLanguageCaret } from "./codeFence";
import { nearestScrollableY, resizeBlockEditor } from "./scrollAnchor";
import { commentKey } from "./commentKeys";
import { EditorGate } from "./EditorGate";
import { deleteEmptyCodeKey, outlineKeyIntent, sheetKeyIntent, structuralWriters, type KeySplice } from "./keyIntent";
import { editorCommandTable } from "./editorCommands";

// Block editor for `props.id`. Inside quick capture, CaptureCtx repurposes
// Enter/Escape when autocomplete is closed to commit or dismiss the capture.

export function Editor(props: { id: string; propertySession?: ReturnType<typeof propertyEditorSession> }): JSX.Element {
  return <EditorGate {...props} surface={useContext(SurfaceContext)} scope={useContext(OutlineScopeContext)}
    classic={() => <EditorEngine {...props} />} />;
}

function EditorEngine(props: { id: string; propertySession?: ReturnType<typeof propertyEditorSession> }): JSX.Element {
  const propertySession = props.propertySession ?? propertyEditorSession();
  propertySession.begin();
  // Non-null only inside the quick-capture window (see CaptureCtx).
  const cap = useContext(CaptureCtx);
  const sheetCell = useContext(EditorCellContext);
  // Which surface (main pane / a specific sidebar item) this editor lives in —
  // drives edit-focus arbitration when the same block renders in several surfaces.
  const surfaceKey = useContext(SurfaceContext);
  const inheritedScope = useContext(OutlineScopeContext);
  const gridCell = !!sheetCell && cellHost().editsLikeOutline(sheetCell);
  const outlineScope = gridCell ? cellHost().gridOutlineScope(sheetCell!) : inheritedScope;
  const writers = structuralWriters({ records: !!sheetCell && !gridCell });
  const embedNavExit = useContext(EmbedNavExitContext);
  const collapseSurface = useContext(CollapseSurfaceContext);
  // Ref/query navigation and Enter's child stay in the rendered occurrence.
  // Other structural destinations may leave the results and use the source
  // outline (GH #341). Embeds keep both in their transclusion.
  const navigationSurface = () =>
    surfaceKey.startsWith("ref:") || surfaceKey.startsWith("embed:") ? surfaceKey : null;
  const editSurface = () => surfaceKey.startsWith("embed:") ? surfaceKey : null;
  // Where this row sits: a whole-block embed's root row stands for its host (D-20261030-EMB).
  const position = () => rowPosition(embedNavExit?.rowHost, props.id, outlineScope, surfaceKey);
  const { viewPrev, viewNext } = commentHost()?.marginNavigation(props.id, outlineScope, surfaceKey, () => pageFmt())
    ?? { viewPrev: () => prevVisible(props.id, outlineScope), viewNext: () => nextVisible(props.id, outlineScope) };
  let ref!: HTMLTextAreaElement;
  let editorMounted = true;
  onCleanup(() => {
    editorMounted = false;
  });
  const autocompleteLayerId = `block-completion-${createUniqueId()}`;
  const binding = blockNodeBinding(() => props.id, () => editorMounted);
  const { node, shownNode, live: liveNode } = binding;
  const replacedUnderEditor = () => !binding.writable();
  const sheetInitialRaw = sheetCell ? node()?.raw ?? "" : null;
  // Page format drives in-block list markers (`-` is an org bullet, not md).
  const pageFmt = (): "md" | "org" => (loadedPage(node().page)?.format === "org" ? "org" : "md");
  const commentHide = commentEditorHide(node(), propertySession.facets(node().raw, pageFmt()).properties, pageFmt(), docNode);
  const isAnnot = () => annotationInfo(propertySession.facets(node().raw, pageFmt()).properties) !== null;
  const hideFn = () => (isAnnot() ? HIDE_ALL : sheetCell ? SHEET_CELL_HIDE : commentHide);
  const editorParts = createMemo(() => propertySession.split(node().raw, hideFn(), pageFmt()));
  const editorValue = () => editorParts().visible;
  // GH #357: while the buffer IS one whole-block code fence the editor presents
  // as the same mono, no-wrap card the rendered face is (no re-layout jump).
  // Mixed content / ```calc keep their own modes; re-derived per keystroke.
  // OG parity: `components/editor.cljs get-editor-style-class` takes the level from the block's own `heading::`
  // property (`(:heading (:block/properties block))`), else from the content's `#` prefix, and gates on the content
  // being one line (`uniline-block`). The typed text answers the `#` prefix live; the hidden `heading::` property
  // is not in the editor text, so it comes from the whole block.
  const editorHeadingLevel = createMemo(() => {
    const visible = editorValue();
    if (visible.includes("\n")) return null;
    const typed = effectiveHeadingLevel(facetsOf(visible, pageFmt()), depthOf(props.id));
    if (typed !== null) return typed;
    return effectiveHeadingLevel(headingPropertyFacets(propertySession.facets(node().raw, pageFmt()).properties), depthOf(props.id));
  });
  // Live calc preview: when this editor opened on a ```calc fence, show the SAME
  // results panel as the rendered view, recomputed on every keystroke (onInput
  // commits to node().raw live, so editorValue() is current). Matches OG's
  // calculator, which stays live while you type instead of only computing after
  // you exit.
  // A ```calc block edits like OG: the textarea shows ONLY the fence-stripped
  // expressions (calcLive), with a line-number gutter + live results beside it,
  // and the fence is re-added on commit. Calc mode is captured at editor mount,
  // not re-derived from the latest committed raw, so an exit commit can still
  // preserve the fence even if the committed raw is temporarily malformed.
  const [editingCalc, setEditingCalc] = createSignal(calcSource(editorValue()) !== null);
  const calcLive = createMemo(() => {
    if (!editingCalc()) return null;
    return calcSource(editorValue()) ?? editorValue();
  });
  const isCalc = editingCalc;
  const calcRows = createMemo(() => (isCalc() ? evalCalc(calcLive() ?? "") : []));
  const edit = editorCommit({ id: props.id, binding, format: pageFmt, session: propertySession,
    hidden: () => editorParts().hidden, hide: hideFn, visible: editorValue, shown: () => textareaValue(),
    calc: isCalc, code: { join: body => codeView.join(body) }, element: () => ref, buffer: () => ref.value,
    write(apply, calc) {
      autosize();
      keepCaretThroughRewrite(ref, !calc && !codeShown() && !compositionActive(), apply);
    },
  });
  function stage(text: string): PendingEdit {
    text = codeLanguageChange(editorValue(), text, pageFmt(), isCalc() || !!codeShown())?.value ?? text;
    return edit.stage(text);
  }
  const commit = (text: string) => stage(text).write();
  /** Taking `from..to` out of the editor and the block, decided but not made: the textarea's counterpart of
   *  the CodeMirror editor's `deleteSelection`. Enter over a selection and a template completion's trigger
   *  removal stage it, ask the kernel about the text it leaves and write it only once it has answered. */
  const deleteRange = (from: number, to: number): PendingEdit => {
    const text = ref.value.slice(0, from) + ref.value.slice(to);
    const staged = stage(text);
    return {
      ...staged,
      write() {
        staged.write();
        queueMicrotask(() => {
          if (!editorMounted) return;
          syncTextareaToStore(ref, text, textareaValue(), from);
          autosize();
        });
      },
    };
  };

  const keyMode = { format: pageFmt, calc: isCalc, code: () => codeShown() !== null };

  const completion = editorCompletions({
    id: props.id, format: pageFmt,
    current: () => editorMounted && !!liveNode() && !!ref?.isConnected,
    composing: () => compositionActive(),
    // CM6-D9: a projected code body is code, as in CM6 (detectTrigger owns the raw-fence rule).
    suppressTriggers: () => isCalc() || isAnnot() || !!sheetCell || codeShown() !== null,
    text: () => ref.value, caret: () => ref.selectionStart,
    selection: () => [ref.selectionStart, ref.selectionEnd],
    rawBeforeCommit: edit.rawBeforeCommit, visible: editorValue,
    stageDelete: deleteRange,
    apply: (raw, start, end = start, focus = true, restoreGuard) => {
      commit(raw);
      queueMicrotask(() => {
        if (!editorMounted || (restoreGuard && !restoreGuard())) return;
        syncTextareaToStore(ref, raw, textareaValue(), start, end);
        if (focus) ref.focus();
        autosize();
        updateAcRect();
      });
    },
    replace: (raw, caret, close) => replaceCompletion(raw, caret, close),
    // DOM selection settles after Solid mirrors the committed text.
    afterEdit: callback => queueMicrotask(() => { if (editorMounted) { callback(); updateAcRect(); } }),
    languagePicker: active => { scaffoldLanguagePicker = active; },
    closed: () => {
      const scaffold = scaffoldLanguagePicker ? codeBodyProjection(editorValue(), pageFmt()) : null;
      scaffoldLanguagePicker = false;
      if (scaffold) {
        // Map the source selection into the body: input may already be committed there (GH #879).
        const at = (pos: number) => Math.max(0, Math.min(scaffold.body.length, pos - scaffold.open.length));
        const start = at(ref.selectionStart), end = at(ref.selectionEnd), direction = ref.selectionDirection;
        codeView.enter(scaffold.open.length);
        if (!codeShown()) return;
        queueMicrotask(() => {
          ref.value = scaffold.body;
          ref.setSelectionRange(start, end, direction);
          autosize();
        });
      }
    },
    element: () => ref,
    openJournal: () => queueMicrotask(() => {
      if (editorMounted) openJournalDatePicker(ref, commit, () => editorMounted, autosize);
    }),
    assets: {
      uploadAsset: () => assets.uploadAsset(),
      desktopVoiceMemoToggle: () => assets.desktopVoiceMemoToggle(),
      createDrawioDiagram: () => assets.createDrawioDiagram(),
    },
    quickSwitch: cap ? (query, limit) => cap.quickSwitch(query, limit) : undefined,
    refOwner: () => { const binding = captureBinding(); return () => bindingCurrent(binding); },
  });
  const { ac, acItems, acBlockState, acIndex, acVisible, closeAc,
    selectAc, updateAutocomplete, refresh: refreshAutocompleteAfterInput } = completion;
  const codeView = createCodeBodyEditor(editorValue, pageFmt, () => !sheetCell && !isCalc() && ac()?.kind !== "code-language", () => node().raw);
  const codeShown = codeView.shown;
  const mixedCodeContext = createMemo(() => {
    const p = codeShown();
    if (!p || !codeView.mixed()) return null;
    const raw = editorValue();
    const fence = codeFences(raw, pageFmt()).find(f => f.openEnd === p.open.length);
    return fence ? { before: raw.slice(0, fence.start), after: raw.slice(fence.end) } : null;
  });
  const codeEditing = createMemo(() => codeShown() !== null);
  const codeLines = createMemo(() => codeEditing() ? (codeShown()?.body ?? editorValue()).split("\n") : []);
  let scaffoldLanguagePicker = false;
  let acListRef: HTMLDivElement | undefined;
  // Anchor the autocomplete Portal to the caret, outside clipping ancestors.
  const [acRect, setAcRect] = createSignal<{ left: number; top: number; bottom: number } | null>(null);
  // The popup hangs against the CARET'S line (OG's caret-aware placement), not the
  // bottom of a tall editor: a page-properties block with many rows would
  // otherwise open its list below the last row, often off screen (GH #737). With
  // no layout (jsdom) it falls back to the editor's own box.
  const updateAcRect = () => {
    if (ref) {
      const r = ref.getBoundingClientRect();
      const line = textareaCaretLineRect(ref, ref.selectionStart);
      setAcRect({ left: r.left, top: line?.top ?? r.top, bottom: line?.bottom ?? r.bottom });
    }
  };
  createEffect(() => {
    ac(); // each trigger change (every keystroke) moves the caret line
    if (acVisible()) updateAcRect(); // re-anchor on open / each keystroke
  });
  // Flip the popup above the line when there isn't room below (near the viewport
  // bottom), and keep it inside the viewport's right edge, so it stays fully
  // visible - matches OG's caret-aware placement.
  const acStyle = (): Record<string, string> => {
    const r = acRect();
    if (!r) return {};
    const viewport = viewportOf(ref);
    const below = viewport.height - r.bottom;
    const openUp = below < 300 && r.top > below;
    // Popup width is content-sized (min 240px); measure the mounted one.
    const width = acListRef?.offsetWidth || 240;
    const left = Math.max(8, Math.min(r.left, viewport.width - width - 8));
    return openUp
      ? { left: `${left}px`, bottom: `${viewport.height - r.top + 2}px` }
      : { left: `${left}px`, top: `${r.bottom + 2}px` };
  };
  onMount(() => {
    const reanchor = () => { if (ac()) updateAcRect(); };
    // capture phase so an inner scroller (the feed, the sidebar body) also fires.
    // The editor's own window: a popup scrolls and resizes independently of main.
    onCleanup(listen(ref, "scroll", reanchor, true));
    onCleanup(listen(ref, "resize", reanchor));
  });

  // Page/block/tag/command/code completion is a real transient above its editor
  // and, on mobile, above the drawer. One Escape peels only this popup.
  createEffect(() => {
    if (!acVisible()) return;
    const unregister = registerTransientLayer({
      id: autocompleteLayerId,
      root: () => acListRef ?? null,
      trigger: () => ref ?? null,
      dismiss: () => { closeAc(); ref?.focus(); return true; },
    });
    onCleanup(unregister);
  });

  // Apply a pure text edit (format toggle / kill motion) to the textarea and
  // restore the resulting selection.
  const applyEdit = (ed: Edit) => {
    commit(ed.text);
    queueMicrotask(() => {
      syncTextareaToStore(ref, ed.text, textareaValue(), ed.start, ed.end, ed.direction);
      ref.focus();
      autosize();
    });
  };
  const moveCaret = (pos: number) => {
    ref.setSelectionRange(pos, pos);
  };

  // Floating selection toolbar (bold/italic/highlight/link) — shown while a
  // non-empty selection exists in this block's editor.
  const [hasSel, setHasSel] = createSignal(false);
  const [selectionOverflowOpen, setSelectionOverflowOpen] = createSignal(false);
  const selToolbar = selectionToolbarPlacement(() => ref, () => !touchPrimary() && hasSel());
  const updateSel = () => {
    if (!editorMounted || !ref.isConnected || !liveNode()) return;
    const selected = ref.selectionStart !== ref.selectionEnd;
    setHasSel(selected);
    if (!selected) setSelectionOverflowOpen(false);
    closeAutocompleteIfOutside();
    queueMicrotask(selToolbar.position);
  };
  // OG `close-autocomplete-if-outside` (editor.cljs, on click and keyup): page,
  // tag and block search end once the caret leaves their reference; a stale
  // popup would keep Arrow/Enter and rewrite the earlier link.
  const closeAutocompleteIfOutside = completion.selectionChanged;
  onMount(() => {
    const owner = ref.ownerDocument;
    const syncNativeSelection = () => {
      if (owner.activeElement === ref) updateSel();
    };
    // Native selection may notify the document or textarea without select or
    // mouseup (Android WebView, GH #375). Capture both, but only update the
    // editor that owns focus.
    owner.addEventListener("selectionchange", syncNativeSelection, true);
    onCleanup(() => owner.removeEventListener("selectionchange", syncNativeSelection, true));
    selToolbar.follow(ref);
  });
  const runSelectionAction = (action: SelectionAction) => {
    applyEdit(action.apply(ref.value, ref.selectionStart, ref.selectionEnd, pageFmt(), ref.selectionDirection));
    setSelectionOverflowOpen(false);
    queueMicrotask(updateSel);
  };

  // A completed scaffold maps into its body; existing source stays raw.
  const replaceCompletion = (raw: string, caret: number, close: () => void) => {
    // Let a calculator completion enter calc mode in the mounted editor (GH #57).
    const enteredCalc = !editingCalc() ? calcSource(raw) : null;
    // A completion that lands a COMPLETE code wrapper (the language pick on the
    // opener line) swaps to the body-only view: map the caret from raw into body
    // space, the same transition as calc above.
    const codeWrap = enteredCalc === null ? codeBodyProjection(raw, pageFmt()) : null;
    commit(raw);
    if (enteredCalc !== null) setEditingCalc(true);
    close();
    if (codeWrap && !codeShown()) codeView.enter(codeWrap.open.length);
    const projected = codeShown();
    queueMicrotask(() => {
      const shown = enteredCalc ?? projected?.body ?? raw;
      const openingEnd =
        enteredCalc !== null ? raw.indexOf("\n") + 1 : projected ? projected.open.length : 0;
      const shownCaret = enteredCalc !== null || projected
        ? Math.max(0, Math.min(shown.length, caret - openingEnd))
        : caret;
      ref.value = shown;
      ref.setSelectionRange(shownCaret, shownCaret);
      ref.focus();
      autosize();
    });
  };

  const assets = editorAssets({
    id: props.id, element: () => ref, mounted: () => editorMounted, capture: !!cap,
    settled: () => !compositionActive(),
    showsStored: () => !sheetCell && ref.value === textareaValue().replace(/\r\n?/g, "\n")
      && editorValue() === propertyEditorSession().split(node().raw, hideFn(), pageFmt()).visible,
    keepingPlace: write => {
      const { value, selectionStart: start, selectionEnd: end, selectionDirection: direction } = ref, body = codeShown()?.open.length;
      write();
      if (body !== undefined) codeView.enter(start + body, end + body); // the text around the code changed: stay in the code
      const restore = () => syncTextareaToStore(ref, value, ref.value, start, end, direction);
      // WebKit focuses a textarea whose selection is set, so one without the focus gets its selection back with it.
      if (documentOf(ref).activeElement === ref) restore();
      else ref.addEventListener("focus", restore, { once: true });
    },
    insert: (markdown, current) => {
      const start = ref.selectionStart, end = ref.selectionEnd;
      const newRaw = ref.value.slice(0, start) + markdown + ref.value.slice(end);
      commit(newRaw);
      queueMicrotask(() => {
        if (!current()) return;
        syncTextareaToStore(ref, newRaw, textareaValue(), start + markdown.length);
        ref.focus();
        autosize();
      });
    },
  });
  const { uploadAsset, capturePhotoCmd, voiceMemoToggle } = assets;

  const pasteLiteralText = (text: string) => {
    const start = ref.selectionStart;
    const newRaw = ref.value.slice(0, start) + text + ref.value.slice(ref.selectionEnd);
    commit(newRaw);
    const pos = start + text.length;
    queueMicrotask(() => {
      syncTextareaToStore(ref, newRaw, textareaValue(), pos);
      autosize();
      refreshAutocompleteAfterInput();
      updateSel();
    });
  };
  const clipboard = editorClipboard({
    id: props.id, format: pageFmt, cell: sheetCell,
    sheet: !!sheetCell && !cellHost().gridNestedBlock(props.id, sheetCell),
    hide: hideFn, assets,
    current: () => editorMounted,
    ready: () => editorMounted && !!ref?.isConnected && blockWritable(props.id), composing: () => compositionActive(),
    literal: () => isCalc() || codeShown() !== null,
    commit, stage,
    snapshot: () => ({
      text: ref.value, from: ref.selectionStart, to: ref.selectionEnd,
      hasFocus: documentOf(ref).activeElement === ref,
    }),
    unchanged: before => ref.value === before.text && ref.selectionStart === before.from && ref.selectionEnd === before.to,
    apply: edit => { applyEdit(edit); queueMicrotask(updateSel); },
    insertLiteral: pasteLiteralText,
  });
  onCleanup(clipboard.dispose);

  // Coalesce layout measurements; mount uses the immediate version.
  const resizeNow = () => resizeBlockEditor(ref);
  let autosizeRaf: (() => void) | undefined;
  const autosize = () => {
    if (autosizeRaf !== undefined) return; // already scheduled this frame
    autosizeRaf = requestFrame(ref, () => {
      autosizeRaf = undefined;
      resizeNow();
    });
  };

  const textareaValue = createMemo(() => isCalc() ? (calcLive() ?? "") : (codeShown()?.body ?? editorValue()));
  // Redrawing the textarea under an open composition resets the keyboard, so it waits for the end (finishComposition).
  // Undo and redo do not wait. A text whose save was refused stays on screen.
  const redrawn = (text: string) => compositionActive() && !historyReplaying() || edit.recovery.held() ? ref.value : (codeView.redrawn(), text);
  const editMixedContext = (event: MouseEvent, side: "before" | "after") => {
    const context = mixedCodeContext();
    if (!context || !takeTextPress(event, "mixed-code")) return;
    const raw = context[side];
    const offset = (side === "after" ? editorValue().length - raw.length : 0)
      + (renderedClickOffset(event.currentTarget as HTMLElement, raw, pageFmt(), event) ?? raw.length);
    // Parser-owned entry selects another code body or the surrounding source.
    codeView.enter(offset);
    ref.value = textareaValue();
    const caret = Math.max(0, Math.min(ref.value.length, offset - (codeShown()?.open.length ?? 0)));
    ref.focus();
    ref.setSelectionRange(caret, caret);
    resizeNow();
  };
  // GH #668: document-driven changes (planning dates, undo, external updates)
  // bypass commit/onInput. Resize from the same visible buffer bound to the DOM,
  // after Solid has assigned it, using the existing coalesced layout frame.
  createEffect(() => { textareaValue(); if (ref) autosize(); });
  onCleanup(() => autosizeRaf?.());
  createEffect(() => { codeWrapping(); if (ref && codeEditing()) autosize(); });
  /** `again`: a later request to this mounted editor (see focusMountedEditor), applied, not taken. */
  const focusNow = (again?: { offset: CaretPos }) => {
    // After its block took a calculator's text (a template in the empty block) the editor enters calc
    // mode, as a fresh mount would.
    if (!editingCalc() && calcSource(editorValue()) !== null) setEditingCalc(true);
    const historySelection = again ? null : takeHistoryEditorSelectionFor(props.id, surfaceKey);
    const want = again ? again.offset : takeCaretFor(props.id);
    const rawCaret = historySelection ? historySelection.codeBodyStart ?? null
      : want !== null && typeof want === "object" && "start" in want ? want.codeBodyStart ?? null
      : typeof want === "number" ? want : null;
    codeView.enter(rawCaret ?? 0); // a restored range may outrun a shorter body; it is clamped below
    ref.value = codeShown()?.body ?? (historySelection ? editorValue() : ref.value);
    ref.focus({ preventScroll: true }); // the engine's own focus scroll differs; the editor's one caret reveal a frame after mounting owns it (GH #745)
    const v = ref.value;
    if (historySelection) {
      const offset = codeShown()?.open.length ?? 0;
      const end = Math.min(historySelection.end - offset, v.length);
      const start = Math.min(historySelection.start - offset, end);
      ref.setSelectionRange(start, end);
      revealCaretColumn(ref, start);
      return;
    }
    if (want !== null && typeof want === "object" && "start" in want) {
      ref.setSelectionRange(want.start, want.end, want.direction);
      revealCaretColumn(ref, want.direction === "backward" ? want.start : want.end);
      return;
    }
    let offset: number;
    if (want == null) {
      offset = editorValue().length;
    } else if (typeof want === "number") {
      // Numeric targets arrive in RAW block coordinates. A body-only code editor
      // maps them through the wrapper: an opener hit snaps to the body start, a
      // closer/trailing hit to the body end.
      const p = codeShown();
      offset = p ? Math.max(0, Math.min(want - p.open.length, p.body.length)) : want;
    } else {
      // Cross-block navigation: Down targets the first source line; Up targets
      // the bottom visual row. The latter uses the mounted textarea's wrapping;
      // no-layout environments retain the old last-source-line fallback.
      if (want.edge === "first") {
        const nl = v.indexOf("\n");
        const lineLen = nl === -1 ? v.length : nl;
        offset = Math.min(want.col, lineLen);
      } else {
        const visualOffset = caretOffsetOnLastRow(ref, want.col);
        if (visualOffset !== null) offset = visualOffset;
        else {
          const lineStart = v.lastIndexOf("\n") + 1;
          offset = lineStart + Math.min(want.col, v.length - lineStart);
        }
      }
    }
    const o = Math.min(offset, v.length);
    ref.setSelectionRange(o, o);
    revealCaretColumn(ref, o);
  };
  onMount(() => {
    const unregisterHistoryTarget = registerHistoryEditorTarget({
      blockId: props.id,
      owner: editingOwner(),
      surface: surfaceKey,
      selection: () => codeView.selection(ref.selectionStart, ref.selectionEnd),
      focused: () => !!ref && documentOf(ref).activeElement === ref,
    });
    onCleanup(unregisterHistoryTarget);
    focusMountedEditor(props.id, surfaceKey, () => ref, focusNow);
    resizeNow();
    onCleanup(requestFrame(ref, () => revealCaret(ref, nearestScrollableY(ref))));
    // A split can change the editor's wrapping width after this mount-time
    // measurement. Observe width only so the height write in `resizeNow` cannot
    // feed an observer loop; `autosize` keeps repeated layout changes to one
    // measurement per animation frame.
    let observedWidth = ref.clientWidth;
    const resizeObserver = newResizeObserver(ref, () => {
      const width = ref.clientWidth;
      if (width === observedWidth) return;
      observedWidth = width;
      autosize();
    });
    if (resizeObserver) {
      resizeObserver.observe(ref);
      onCleanup(() => resizeObserver.disconnect());
    }
  });

  // Text on screen is in the store, composing or not (GH #767, the rule of cm6Typing.ts): a voice keyboard may
  // never end its composition. Normalization, completion and redrawing the textarea wait for the end.
  /** The text before the open composition; null when none is open. */
  const [compositionBefore, setCompositionBefore] = createSignal<string | null>(null);
  const compositionActive = () => compositionBefore() !== null;
  /** The last text a composition stored. */
  let compositionEndValue: string | null = null;
  // A page reload from disk would replace the textarea under the keyboard:
  // hold the page for the composition (a deferred reload replays
  // when the hold is released). Ending the hold also ends the transaction: a
  // blur or teardown with no compositionend must not leave input swallowed.
  let releaseCompositionHold: (() => void) | null = null;
  const endCompositionHold = () => {
    setCompositionBefore(null);
    releaseCompositionHold?.();
    releaseCompositionHold = null;
    assets.composed();
  };
  onCleanup(endCompositionHold);
  const beginComposition = () => {
    setCompositionBefore(before => before ?? textareaValue());
    compositionEndValue = null;
    completion.pause();
    releaseCompositionHold ??= pinPageWhileDrafting(() => docNode(props.id)?.page ?? null);
  };
  const onInput = (e: InputEvent) => {
    // Some supported IMEs omit compositionstart but mark their composing input
    // (master f1c7de6e2). Enter the same transaction.
    if (e.isComposing && !compositionActive()) beginComposition();
    if (compositionActive()) {
      edit.commit(compositionEndValue = ref.value);
      return;
    }
    // Chromium-family engines can emit one ordinary input after compositionend.
    // Its DOM value has already committed above; suppress only that duplicate,
    // never a subsequent real edit with different text.
    const duplicate = compositionEndValue === ref.value && textareaValue() === ref.value;
    compositionEndValue = null;
    if (duplicate) return;
    if (e.inputType === "insertText" && e.data?.length === 1) {
      const start = ref.selectionStart, data = e.data;
      const edit = typedCharEdit(ref.value, start, data, !!sheetCell, () => editOnTypedChar(ref.value, start, data, pageFmt(),
        isCalc() || !!codeShown(), autoPairing(), typographyMode() === "type", start === ref.selectionEnd));
      if (edit === "numbered") {
        if (makeOwnNumberedList(props.id, "")) {
          ref.value = "";
          ref.setSelectionRange(0, 0);
          autosize();
          refreshAutocompleteAfterInput();
          return;
        }
      } else if (edit && "propertyCaret" in edit) ref.setSelectionRange(edit.propertyCaret, edit.propertyCaret);
      else if (edit) {
        ref.value = edit.value;
        if ("scaffold" in edit) {
          commit(edit.value);
          completion.openLanguagePicker(edit.value, edit.caret);
          return;
        }
        ref.setSelectionRange(edit.caret, edit.caret);
      }
    }
    commit(ref.value);
    autosize();
    refreshAutocompleteAfterInput();
  };
  /** Store what no input event reported, take over what others wrote to the block meanwhile, then normalize. */
  const finishComposition = (pasted = false) => {
    const before = compositionBefore() ?? ref.value;
    if (ref.value !== compositionEndValue) edit.commit(ref.value);
    keepCaretThroughRewrite(ref, true, () => setCompositionBefore(null));
    const caret = ref.selectionStart, normal = codeLanguageChange(before, ref.value, pageFmt(), isCalc() || !!codeShown())
      ?? (caret === ref.selectionEnd && !pasted ? fullWidthOnCompositionEnd(ref.value, caret, autoPairing()) : null);
    if (normal) {
      ref.value = normal.value;
      ref.setSelectionRange(normal.caret, normal.caret);
    }
    commit(compositionEndValue = ref.value);
  };
  const onCompositionEnd = (e: CompositionEvent) => {
    finishComposition(e.detail === 1); // editorClipboard's own end
    endCompositionHold();
    autosize();
    refreshAutocompleteAfterInput();
  };

  const softNewlineCmd = () => {
    const start = ref.selectionStart;
    const end = ref.selectionEnd;
    closeAc();
    applyEdit({ text: ref.value.slice(0, start) + "\n" + ref.value.slice(end), start: start + 1, end: start + 1 });
  };

  const spliceKey = ({ from, to, insert, caret }: KeySplice) =>
    applyEdit({ text: ref.value.slice(0, from) + insert + ref.value.slice(to), start: caret, end: caret });
  const keyRow = { id: props.id, scope: outlineScope, rowHost: embedNavExit?.rowHost };
  // Editor commands keyed by command id (see keybindings.ts). A command returns
  // whether it handled the key (false → native handling). Read ref at call time.
  const runEditorCmd = cm6CommandHandlers({
    text: { text: () => ref.value, start: () => ref.selectionStart, apply: applyEdit, move: moveCaret },
    table: editorCommandTable({
      ...keyMode, ...keyRow, cell: sheetCell, surface: surfaceKey, embedExit: embedNavExit, collapse: collapseSurface, capture: !!cap,
      ready: () => !compositionActive(), current: () => binding.current() && edit.writable(), element: () => ref, text: () => ref.value,
      selection: () => ({ start: ref.selectionStart, end: ref.selectionEnd, direction: ref.selectionDirection, codeBodyStart: codeShown()?.open.length }),
      commit, edit: applyEdit, splice: spliceKey, softNewline: softNewlineCmd, closeCompletion: closeAc,
      // Shift+Up/Down select the block only from its first/last VISUAL row (source-`\n` pre-filter +
      // visual-row check), testing the selection's active end; elsewhere the textarea extends it natively.
      atEdge: dir => {
        const raw = ref.value, caret = ref.selectionDirection === "backward" ? ref.selectionStart : ref.selectionEnd;
        return dir > 0 ? !raw.slice(caret).includes("\n") && caretAtLastRow(ref, caret) : !raw.slice(0, caret).includes("\n") && caretAtFirstRow(ref, caret);
      },
      // The DOM reorder briefly blurs the textarea; cross-day it remounts.
      restoreMoved: s => {
        const moved = ref, restore = () => restoreMovedSelection(ref, props.id, s.start, s.end, s.direction);
        return settled => {
          const active = documentOf(ref).activeElement;
          if (settled ? active !== ref : ref === moved && moved.isConnected && editingId() === props.id
            && (active === moved || active === documentOf(moved).body)) restore();
        };
      },
    }),
    completion: completion.menuCommands(() => !compositionActive() && !!ref?.isConnected),
    clipboard: clipboard.commands,
    capture: () => { if (!cap) return false; commit(ref.value); cap.submit(); return true; },
    upload: () => { void uploadAsset(); },
    photo: () => { void capturePhotoCmd(); },
    voice: () => { void voiceMemoToggle(); },
  });
  const dispatchMobileEditorCommand = (command: MobileEditorCommandId): boolean => cellHost().runGridOutline(sheetCell, () => {
    if (!ref || !ref.isConnected) return false;
    if (sheetCell && cellHost().gridBlocksCommand(props.id, sheetCell, command)) return true;
    ref.focus();
    return runEditorCmd[command]?.() ?? false;
  });
  let unregisterFocusedEditorBridge: (() => void) | undefined;
  const registerFocusedEditorBridge = () => {
    unregisterFocusedEditorBridge?.();
    unregisterFocusedEditorBridge = registerFocusedEditorCommandBridge({
      blockId: props.id, cell: sheetCell ?? undefined,
      dispatch: dispatchMobileEditorCommand,
      blur: () => ref.blur(),
      textSelection: () => (ref && ref.selectionStart !== ref.selectionEnd
        ? { text: ref.value, start: ref.selectionStart, end: ref.selectionEnd }
        : null),
    });
  };
  const unregisterFocusedEditor = () => {
    unregisterFocusedEditorBridge?.();
    unregisterFocusedEditorBridge = undefined;
  };
  onCleanup(unregisterFocusedEditor);
  let sheetCanceling = false;

  const handleSheetCellKey = (e: KeyboardEvent, command: string | null, start: number, end: number, read: () => string): boolean => {
    if (!sheetCell) return false;
    const grid = cellHost().editsLikeOutline(sheetCell);
    const handled = sheetKeyIntent(e, {
      id: props.id, cell: sheetCell, grid, command, read, start, end, commit, softNewline: softNewlineCmd, ...keyMode, hide: hideFn, deleteSelection: deleteRange,
      cancel() {
        sheetCanceling = true;
        if (sheetInitialRaw !== null && node().raw !== sheetInitialRaw) setRaw(props.id, sheetInitialRaw, { timetracking: false });
      },
      edge() {
        if (e.key !== "ArrowLeft" && e.key !== "ArrowRight" && e.key !== "ArrowUp" && e.key !== "ArrowDown") return null;
        const text = read();
        const leave = arrowLeave(e.key, ref, start, end, text.length);
        if (leave) return { move: leave === "forward" ? "right" : "left", col: 0 };
        if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return null;
        const before = text.slice(0, start);
        const up = e.key === "ArrowUp" && !before.includes("\n") && caretAtFirstRow(ref, start);
        const down = e.key === "ArrowDown" && !text.slice(start).includes("\n") && caretAtLastRow(ref, start);
        if (!up && !down) return null;
        return { move: up ? "up" : "down", col: grid ? caretColumnOnVisualRow(ref, start) ?? start - (before.lastIndexOf("\n") + 1) : 0 };
      },
    });
    if (handled) e.preventDefault();
    return handled;
  };
  const emptyCodeKeys = { id: props.id, scope: outlineScope, surface: editSurface(), code: keyMode.code };
  const outlineKeys = {
    ...keyMode, ...keyRow, surface: editSurface(), navigationSurface: navigationSurface(),
    hide: hideFn, collapse: collapseSurface, annotation: isAnnot,
    commit, stage, deleteSelection: deleteRange, flushDomDraft: commit, nativeCalcNewline: true,
    softNewline() { softNewlineCmd(); return true; },
    splice: spliceKey,
    caret(offset: number, afterMerge?: boolean) {
      const restore = () => { ref.setSelectionRange(offset, offset); autosize(); };
      if (afterMerge) queueMicrotask(restore);
      else restore();
    },
    writers,
  };

  const onKeyDown = (e: KeyboardEvent) => cellHost().runGridOutline(sheetCell, () => {
    // IME owns its key events until compositionend commits the finalized value.
    if (imeOwnsKey(e, compositionActive())) return;
    const key = editorKey(e);
    handleOutlineKey(key);
    ctrlArrowCaret(ref, key);
  });
  const handleOutlineKey = ({ original, navigation: e, command: cmd }: ReturnType<typeof editorKey>) => {
    if (codeView.leaveOnKey(e, ref)) { autosize(); return; }
    const start = ref.selectionStart;
    const end = ref.selectionEnd;
    let cached: string | undefined;
    const read = () => cached ??= ref.value;
    if (!sheetCell && deleteEmptyCodeKey(e, read, emptyCodeKeys)) return;

    if (completion.keydown(e)) { e.preventDefault(); return; }

    if (commentKey(original, props.id, softNewlineCmd, () => { commit(ref.value); endEdit("page-navigation"); })) return;
    if (handleSheetCellKey(e, cmd, start, end, read)) return;

    // Raw Control is not represented by `mod` on macOS. Decline every
    // modified Tab before command lookup so it cannot become indent/outdent.
    if (isTabLikeEvent(e) && !isPermittedTabGesture(e)) return;

    const wrap = selectionWrapOnKey(original, cmd, start, end, read);
    if (wrap) {
      e.preventDefault();
      applyEdit(wrap);
      // applyEdit restores the textarea in a microtask. Then open the reference
      // search at the inner end of the doubled delimiter.
      if (doubleRefKind(wrap.text, wrap.start, wrap.end)) queueMicrotask(() => {
        ref.setSelectionRange(wrap.end, wrap.end);
        void updateAutocomplete();
      });
      return;
    }

    if (clipboard.keydown(original)) { original.preventDefault(); return; }

    // Configurable editor commands → one dispatch through the handler table
    // (runEditorCmd) instead of ~20 sequential matchesCommand checks. A handler
    // returns false to fall through — select-block does this off the block edge
    // so the textarea extends the selection by a wrapped line.
    if (sheetCell && cmd && cellHost().gridBlocksCommand(props.id, sheetCell, cmd)) {
      e.preventDefault();
      return;
    }
    if (cmd && runEditorCmd[cmd]?.()) { original.preventDefault(); return; }

    // Quick-capture window key handling (cap set only there). Runs AFTER the
    // autocomplete-popup block above, so when the popup is open Enter still
    // selects the highlighted item — only a popup-closed Enter files.
    const captureIntent = captureKeyIntent(original, cmd, cap);
    if (captureIntent && cap) {
      e.preventDefault();
      if (captureIntent === "submit") { commit(read()); cap.submit(); }
      else cap.cancel();
      return;
    }

    try {
      if (outlineKeyIntent(e, () => ({ raw: read(), start, end }), outlineKeys)) { e.preventDefault(); return; }
    } catch (error) {
      e.preventDefault();
      throw error;
    }
    if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey) {
      const leave = arrowLeave(e.key, ref, start, end, read().length);
      if (leave && navigateBlockHorizontal(leave, viewPrev, viewNext, navigationSurface())) e.preventDefault();
    } else if ((e.key === "ArrowUp" || e.key === "ArrowDown") && !e.shiftKey) {
      const text = read();
      const forward = e.key === "ArrowDown";
      const atEdge = forward
        ? !text.slice(start).includes("\n") && caretAtLastRow(ref, start)
        : !text.slice(0, start).includes("\n") && caretAtFirstRow(ref, start);
      if (atEdge) {
        const sourceCol = start - (text.slice(0, start).lastIndexOf("\n") + 1);
        const visualCol = caretColumnOnVisualRow(ref, start) ?? sourceCol;
        if (navigateBlockVertical(forward, forward ? visualCol : sourceCol, visualCol, {
          id: props.id, surface: surfaceKey, navigationSurface: navigationSurface(), scope: outlineScope,
          embedExit: embedNavExit, viewPrev, viewNext, text: () => text, commit,
          editor: () => ref, current: origin => editorMounted && ref === origin && docNode(props.id) === shownNode,
        })) e.preventDefault();
      }
    } else if (e.key === "Escape") {
      e.preventDefault();
      const revealed = codeView.revealRaw(read(), commit);
      if (revealed !== null) {
        ref.value = revealed; ref.setSelectionRange(revealed.length, revealed.length);
        ref.focus(); autosize();
      } else selectAtPosition(position()); // exit raw editing into block selection
    }
  };

  const onBlur = (e: FocusEvent) => {
    clipboard.dispose();
    if (compositionActive()) finishComposition();
    // An IME cancelled by blur may send no compositionend (L9-18); after the commits below.
    queueMicrotask(() => { endCompositionHold(); completion.resume(); });
    // The palette must retain the source occurrence until its contextual
    // Select embedding block action runs. Blur still commits the draft.
    if (embedNavExit && (e.relatedTarget as HTMLElement | null)?.closest?.(".switcher")) {
      commit(ref.value);
      windowFocus.remember();
      return;
    }
    unregisterFocusedEditor();
    if (sheetCanceling) return;
    // The engine's blur on a textarea removed by a page replacement: not the
    // user leaving the block. The carried editor (if any) owns editing now.
    if (replacedUnderEditor()) return;
    // A block-move reorder blurs us momentarily — stay in edit mode (the move
    // handler refocuses and restores the caret). Commit as-is, don't normalize.
    if (isBlockMoving()) {
      commit(ref.value);
      return;
    }
    // Find and the date picker temporarily own focus; keep this editor and its
    // caret mounted so dismissal can return to the same editing transaction.
    if ((e.relatedTarget as HTMLElement | null)?.closest?.(".date-picker") || inPageFindPreservesEditorBlur()) {
      commit(ref.value);
      windowFocus.remember();
      return;
    }
    // Android can blur the WebView editor before document.hasFocus() reflects
    // that the external camera/file-picker activity covered the app. Still the
    // same edit transaction: keep its identity and caret until durable import
    // and insertion finish (GH #493/#622), including a delayed return blur.
    // Graph/block changes stay guarded by assetEditorIsCurrent after the await.
    if (assets.holdsBlur()) {
      commit(ref.value);
      windowFocus.remember();
      return;
    }
    // The editor's own window lost focus (switched to another app or window): stay
    // in edit mode and remember the caret so windowFocus can resume exactly here.
    // Commit as-is — we're still editing, not exiting. If the window that gains
    // focus next is another Tine window, windowFocus ends the edit there.
    if (!documentHasFocus(ref)) {
      commit(ref.value);
      windowFocus.remember();
      return;
    }
    const target = e.relatedTarget;
    if (blurToOwnCodeLanguage(target, ref)) { commit(ref.value); return; }
    const sameBlockEditor = isElementTag(target, "textarea")
      && target.classList.contains("block-editor")
      && target.closest("[data-block-id]")?.getAttribute("data-block-id") === props.id;
    exitEditOnBlur(sameBlockEditor ? target : undefined);
  };

  // A real exit (clicking elsewhere, Escape, Enter→new block, another Tine window
  // taking focus): move any SCHEDULED/DEADLINE planning line to its canonical
  // position (OG layout) as we commit — type-anywhere-while-editing,
  // normalize-on-exit (M1c). The editor is closing, so there is no caret to preserve.
  const exitEditOnBlur = (handoff?: HTMLTextAreaElement) => {
    const intentIsCurrent = captureEditIntent();
    commitBlockEditorExit({ id: props.id, text: ref.value, format: pageFmt(), literal: isCalc() || !!codeShown(), handoff: !!handoff, commit });
    const endIfCurrent = () => {
      // Blur precedes the destination's focus event. Let it record the active
      // surface before deciding whether this occurrence still owns the exit.
      if (!intentIsCurrent() || editingId() !== props.id) return;
      if (handoff?.isConnected && documentOf(handoff).activeElement === handoff) return;
      if (handoff) finishPageHeaderEdit(props.id);
      endEdit("blur");
    };
    if (handoff) queueMicrotask(endIfCurrent);
    else endIfCurrent();
  };

  const windowFocus = editorWindowFocus({ id: props.id, element: () => ref,
    selection: () => ({ start: ref.selectionStart, end: ref.selectionEnd }),
    focus: saved => {
      ref.focus();
      resizeNow();
      if (saved) {
        const end = Math.min(saved.end, ref.value.length);
        ref.setSelectionRange(Math.min(saved.start, end), end);
      }
    },
    exit: () => exitEditOnBlur(),
  });

  const onPaste = (e: ClipboardEvent) => {
    if (clipboard.paste(e)) e.preventDefault();
  };
  const revealCodeLanguage = (caret: number) => {
    if (!blockWritable(props.id)) return;
    codeView.revealRaw(ref.value, commit);
    ref.value = editorValue(); ref.focus(); ref.setSelectionRange(caret, caret); autosize();
  };
  return (
    <div class="editor-wrap" dir={blockDirAttr(docNode(props.id)?.raw ?? "", pageFmt())} classList={{ "calc-wrap": isCalc(), "code-wrapping": codeEditing() && codeWrapping() }}>
      <Show when={mixedCodeContext()?.before}>{before => <div data-code-fragment="" class="block-content mixed-code-before" onMouseDown={event => editMixedContext(event, "before")}><BlockRenderBoundary raw={before()}><AstBody raw={before()} format={pageFmt()} headingLevel={effectiveHeadingLevel(propertySession.facets(node().raw, pageFmt()), depthOf(props.id))} codeEditAction={() => !blockWritable(props.id) ? undefined : byte => { const caret = codeSourceCaret(before(), pageFmt(), byte); if (caret !== null) revealCodeLanguage(caret); }} /></BlockRenderBoundary></div>}</Show>
      <div class="code-editor-region" style={codeGutterStyle(codeLines().length)} dir={codeEditing() || isCalc() ? "ltr" : undefined} classList={{ "mixed-code-region": !!mixedCodeContext() }}>
      <Show when={codeEditing()}>
        <CodeLanguage lang={codeShown()?.lang ?? ""} onEdit={!blockWritable(props.id) ? undefined : () => revealCodeLanguage(codeLanguageCaret(editorValue(), pageFmt(), codeShown()?.open.length))} />
        <Show when={codeShown()}>
          {code => <CopyButton text={code().body} title={translate("render-copy-code")} class="code-copy" preserveFocus />}
        </Show>
        <LineGutter lines={codeLines()} code />
      </Show>
      <Show when={isCalc()}><LineGutter lines={calcRows().map(row => row.input)} /></Show>
      <textarea
        ref={ref}
        class="block-editor"
        classList={{ [`h${editorHeadingLevel()}`]: editorHeadingLevel() != null, "code-edit": codeEditing() }}
        wrap={codeEditing() && !codeWrapping() ? "off" : "soft"}
        spellcheck={spellcheckEnabled()}
        // A frozen page (a delete, transfer, rename or graph switch) takes
        // no input at all, so nothing typed is shown and then dropped (Q-TS2).
        readOnly={!blockWritable(props.id)}
        value={redrawn(textareaValue())}
        placeholder={cap?.bulletHint?.() || PRIMARY_SELECTION_GUARD_PLACEHOLDER}
        onInput={onInput}
        onCompositionStart={beginComposition}
        onCompositionEnd={onCompositionEnd}
        onKeyDown={onKeyDown}
        onKeyUp={(e) => {
          if (shortcutKey(e) === "v") clipboard.clearRaw();
          if (e.key.startsWith("Arrow")) updateSel();
        }}
        onFocus={() => {
          noteSurfaceFocused(surfaceKey);
          registerFocusedEditorBridge();
        }}
        onBlur={onBlur}
        onPaste={onPaste}
        onSelect={updateSel}
        onMouseUp={updateSel}
        rows={1}
      />
      </div>
      <Show when={mixedCodeContext()?.after}>{after => <div data-code-fragment="" class="block-content mixed-code-after" onMouseDown={event => editMixedContext(event, "after")}><BlockRenderBoundary raw={after()}><AstBody raw={after()} format={pageFmt()} codeEditAction={() => !blockWritable(props.id) ? undefined : byte => { const caret = codeSourceCaret(after(), pageFmt(), byte); if (caret !== null) revealCodeLanguage(editorValue().length - after().length + caret); }} /></BlockRenderBoundary></div>}</Show>
      <Show when={isCalc()}>
        <div class="calc-results">
          <For each={calcRows()}>
            {(r) => (
              <div class="calc-out" classList={{ "calc-error": !!r.error }}>
                {r.output ?? ""}
                <Show when={r.output !== null && !r.error}>
                  <CopyButton text={r.output!} title={translate("editor-block-copy-result")} class="calc-copy" />
                </Show>
              </div>
            )}
          </For>
        </div>
      </Show>
      <SelectionToolbar
        shown={hasSel}
        overflow={selectionOverflowOpen}
        setOverflow={setSelectionOverflowOpen}
        toolbarRef={selToolbar.toolbar}
        trigger={() => ref ?? null}
        capture={!!cap}
        onAction={runSelectionAction}
        onComment={() => runEditorCmd["editor/comment"]()}
        onDismissOverflow={() => {
          const start = ref.selectionStart, end = ref.selectionEnd, direction = ref.selectionDirection;
          setSelectionOverflowOpen(false);
          queueMicrotask(() => {
            if (!ref.isConnected) return;
            ref.focus();
            ref.setSelectionRange(start, end, direction);
          });
        }}
      />
      <Show when={acVisible() && acRect()}>
        <EditorAutocomplete items={acItems()} index={acIndex()} style={acStyle()}
          listRef={(element) => { acListRef = element; queueMicrotask(updateAcRect); }} select={selectAc}
          blockState={acBlockState()} retry={() => void updateAutocomplete()} />
      </Show>
    </div>
  );
}
