import { Show, For, createMemo, createSignal, useContext, createUniqueId, createEffect, onMount, onCleanup, type JSX } from "solid-js";
import { imeOwnsKey, shortcutKey } from "../shortcutKey";
import { autoEmbedVideoLinks } from "../pasteSettings";
import { msg, t as translate } from "../i18n";
import { codeWrapping } from "../codeDisplay";
import { videoInsertion } from "../videoUrl";
import { reportUiFailure } from "../uiFailure";
import { clearClipboardPayload, normalizeClipboardText, peekClipboardPayload, readClipboardText } from "../clipboard";
import { spellcheckEnabled } from "../spellcheckSettings";
import { pasteAsLinkEdit } from "../references";
import { touchPrimary } from "../inputCapability";
import { openJournalDatePicker } from "../journalSlash";
import { openDatePicker, autoPairing, typographyMode } from "../ui";
import { ResultWriteTargetContext, liveWriteTarget } from "../components/queryResultIdentity";
import { pushToast } from "../toasts";
import { copyBlockLink } from "../components/blockLinkCopy";
import { captureBinding, bindingCurrent } from "../binding";
import { graphOwner, readOwned } from "../owned";
import { registerTransientLayer } from "../transientLayers";
import { ctrlArrowCaret, editorKey } from "../ctrlArrowAlias";
import { inPageFindPreservesEditorBlur } from "../inpageFind";
import { registerFocusedEditorCommandBridge, type MobileEditorCommandId } from "../editorCommandBridge";
import { commentEditorHide, marginNavigation } from "../comments";
import { documentHasFocus, documentOf, isElementTag, listen, newResizeObserver, requestFrame, viewportOf } from "../windowRealm";
import {
  editingId,
  editingOwner,
  captureEditIntent,
  endEdit,
  noteSurfaceFocused,
  registerHistoryEditorTarget,
  startEditing,
  takeCaretFor,
  type CaretPos,
  takeHistoryEditorSelectionFor,
} from "../editorController";
import { codeFences, caretInFence, caretOnOpeningFence, caretInDisplayMath, OUTLINE_MAX_SOURCE_CHARS, pastedPlainBlocks, type OutlineNode, wrapLink, isPasteableUrl, type Edit, SHEET_CELL_HIDE, HIDE_ALL, calcSource, evalCalc, codeSourceCaret } from "../text";
import { pageByName, blockWritable, setRaw, makeOwnNumberedList, beginPageHeaderEdit, finishPageHeaderEdit, insertEditorOutline, outlineFits, pasteClipboardPayload, lookupOutlinePasteIds, isBlockMoving, depthOf, pinPageWhileDrafting, type PasteIdLookup, node as docNode, blockNodeBinding, prevVisible, type PendingEdit } from "../document";
import { surfacePane, takeTextPress, PRIMARY_SELECTION_GUARD_PLACEHOLDER, isPermittedTabGesture, isTabLikeEvent, selectionToolbarPlacement, rowPosition, selectAtPosition } from "../actions";
import {
  SheetCellContext, structuralSheetPasteNode, editsLikeOutline, gridBlocksCommand, gridEntry,
  gridNestedBlock, gridOutlineScope, openGridTarget, runGridOutline, structuralWriters,
} from "../sheet";
import { AstBody, CaptureCtx, CollapseSurfaceContext, CopyButton, EmbedNavExitContext, OutlineScopeContext, SurfaceContext, renderedClickOffset } from "../render";
import { CodeLanguage, blurToOwnCodeLanguage } from "../render/CodeLanguage";
import { BlockRenderBoundary } from "../render/BlockRenderBoundary";
import { codeGutterStyle, LineGutter } from "../render/LineGutter";
import { effectiveHeadingLevel, facetsOf, headingPropertyFacets } from "../render/facets";
import { propertyEditorSession } from "../render/propertySession";
import { annotationInfo } from "../render/annotation";
import { arrowLeave, blockDirAttr } from "../render/textDirection";
import { plainTextPaste } from "./plainTextPaste";
import { editorCompletions } from "./editorCompletions";
import { doubleRefKind } from "./autopair";
import { codeLanguageChange, editOnTypedChar, fullWidthOnCompositionEnd, propertyNameInputCaret, selectionWrapOnKey } from "./typingRules";
import { restoreMovedSelection, keepCaretThroughRewrite, syncTextareaToStore } from "./restoreMovedSelection";
import { navigateJournalDown } from "./journalNavigation";
import { focusMountedEditor } from "./surfaceFocus";
import { structuredHtmlPaste } from "./htmlPaste";
import { textCommandHandlers } from "./textCommands";
import { captureKeyIntent } from "./captureKeys";
import { essentialSelectionActions, secondarySelectionActions, type SelectionAction } from "./selectionActions";
import { selectionActionLabel } from "./SelectionActionLabel";
import { insertYoutubeTimestamp } from "./youtubeTimestampEdit";
import { editorAssets } from "./editorAssets";
import { clipboardEventFlavors } from "./clipboardFlavors";
import { EditorAutocomplete } from "./EditorAutocomplete";
import { caretAtFirstRow, caretAtLastRow, caretColumnOnVisualRow, caretOffsetOnLastRow, textareaCaretLineRect } from "./caretRows";
import { revealCaretColumn, revealCaretSettled } from "./caretReveal";
import { commitBlockEditorExit, editorCommit } from "./commitExit";
import { editorWindowFocus } from "./windowFocus";
import { createCodeBodyEditor } from "./codeBodyEditor";
import { codeBodyProjection, codeLanguageCaret } from "./codeFence";
import { captureEditorScrollAnchor, nearestScrollableY, resizeBlockEditor } from "./scrollAnchor";
import { commentKey } from "./commentKeys";
import { EditorGate } from "./EditorGate";
import { deleteEmptyCodeKey, outlineKeyIntent, sheetKeyIntent, type KeySplice } from "./keyIntent";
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
  const sheetCell = useContext(SheetCellContext);
  // Which surface (main pane / a specific sidebar item) this editor lives in —
  // drives edit-focus arbitration when the same block renders in several surfaces.
  const surfaceKey = useContext(SurfaceContext);
  const inheritedScope = useContext(OutlineScopeContext);
  const gridCell = !!sheetCell && editsLikeOutline(sheetCell);
  const outlineScope = gridCell ? gridOutlineScope(sheetCell!) : inheritedScope;
  const writers = structuralWriters({ records: !!sheetCell && !gridCell });
  const embedNavExit = useContext(EmbedNavExitContext);
  // Inside query results, the editor's pickers write only if no result changed meanwhile (GH #433 review).
  const inResults = useContext(ResultWriteTargetContext);
  const resultTarget = (id: string) => inResults(id) ? liveWriteTarget(id) : undefined;
  const collapseSurface = useContext(CollapseSurfaceContext);
  // Ref/query navigation and Enter's child stay in the rendered occurrence.
  // Other structural destinations may leave the results and use the source
  // outline (GH #341). Embeds keep both in their transclusion.
  const navigationSurface = () =>
    surfaceKey.startsWith("ref:") || surfaceKey.startsWith("embed:") ? surfaceKey : null;
  const editSurface = () => surfaceKey.startsWith("embed:") ? surfaceKey : null;
  // Where this row sits: a whole-block embed's root row stands for its host (D-20261030-EMB).
  const position = () => rowPosition(embedNavExit?.rowHost, props.id, outlineScope, surfaceKey);
  const { viewPrev, viewNext } = marginNavigation(props.id, outlineScope, surfaceKey, () => pageFmt());
  let ref!: HTMLTextAreaElement;
  let pendingScrollAnchor: ReturnType<typeof captureEditorScrollAnchor> | undefined;
  onCleanup(() => pendingScrollAnchor?.cancel());
  let editorMounted = true;
  onCleanup(() => {
    editorMounted = false;
  });
  const autocompleteLayerId = `block-completion-${createUniqueId()}`;
  const selectionOverflowLayerId = `block-selection-overflow-${createUniqueId()}`;
  const binding = blockNodeBinding(() => props.id, () => editorMounted);
  const { node, shownNode, live: liveNode } = binding;
  const replacedUnderEditor = () => !binding.writable();
  const sheetInitialRaw = sheetCell ? node()?.raw ?? "" : null;
  // Page format drives in-block list markers (`-` is an org bullet, not md).
  const pageFmt = (): "md" | "org" => (pageByName(node().page)?.format === "org" ? "org" : "md");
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
      // GH #515: capture once for the autosize frame, before live mirrors above react.
      if (pendingScrollAnchor === undefined) {
        pendingScrollAnchor = ref && documentOf(ref).activeElement === ref
          ? captureEditorScrollAnchor(ref, nearestScrollableY(ref)) : null;
      }
      autosize();
      keepCaretThroughRewrite(ref, !calc && !codeShown() && !compositionActive, apply);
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
    composing: () => compositionActive,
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
    element: () => ref, resultTarget: () => resultTarget(props.id),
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
  const { ac, acItems, acBlockState, acIndex, setAcIndex, acVisible, closeAc,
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
  let selectionOverflowRef: HTMLDivElement | undefined;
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
  createEffect(() => {
    if (!selectionOverflowOpen() || !hasSel()) return;
    const unregister = registerTransientLayer({
      id: selectionOverflowLayerId,
      root: () => selectionOverflowRef ?? null,
      trigger: () => ref ?? null,
      dismiss: () => {
        const start = ref.selectionStart;
        const end = ref.selectionEnd;
        const direction = ref.selectionDirection;
        setSelectionOverflowOpen(false);
        queueMicrotask(() => {
          if (!ref.isConnected) return;
          ref.focus();
          ref.setSelectionRange(start, end, direction);
        });
        return true;
      },
    });
    onCleanup(unregister);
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
    insert: (markdown, current) => {
      const start = ref.selectionStart, end = ref.selectionEnd;
      const newRaw = ref.value.slice(0, start) + markdown + ref.value.slice(end);
      commit(newRaw);
      const pos = start + markdown.length;
      queueMicrotask(() => {
        if (!current() || ref.value !== newRaw) return;
        ref.value = newRaw;
        ref.setSelectionRange(pos, pos);
        ref.focus();
        autosize();
      });
    },
  });
  const { uploadAsset, capturePhotoCmd, voiceMemoToggle, pasteClipboardFiles } = assets;

  const plainPaste = plainTextPaste();
  const clearPasteRaw = plainPaste.clearRaw;
  onCleanup(plainPaste.dispose);

  const pasteLiteralText = (text: string) => {
    const start = ref.selectionStart;
    const newRaw = ref.value.slice(0, start) + text + ref.value.slice(ref.selectionEnd);
    commit(newRaw);
    const pos = start + text.length;
    queueMicrotask(() => {
      syncTextareaToStore(ref, newRaw, textareaValue(), pos);
      autosize();
      refreshAutocompleteAfterInput();
    });
  };

  const capturePlainPaste = () => {
    const value = ref.value, start = ref.selectionStart, end = ref.selectionEnd;
    return {
      current: () => editorMounted && ref.isConnected && ref.ownerDocument.activeElement === ref
        && blockWritable(props.id) && !compositionActive && ref.value === value
        && ref.selectionStart === start && ref.selectionEnd === end,
      insert: pasteLiteralText,
    };
  };

  // Coalesce layout measurements; mount uses the immediate version.
  const resizeNow = () => resizeBlockEditor(ref);
  let autosizeRaf: (() => void) | undefined;
  const autosize = () => {
    if (autosizeRaf !== undefined) return; // already scheduled this frame
    autosizeRaf = requestFrame(ref, () => {
      autosizeRaf = undefined;
      resizeNow();
      pendingScrollAnchor?.restore();
      pendingScrollAnchor = undefined;
    });
  };

  const textareaValue = createMemo(() => isCalc() ? (calcLive() ?? "") : (codeShown()?.body ?? editorValue()));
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
    ref.focus({ preventScroll: true }); // the engine's own focus scroll differs; revealCaretSettled (onMount) owns it (GH #745)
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
      viewport: () => ({ editor: ref, scroller: nearestScrollableY(ref) }),
      focused: () => !!ref && documentOf(ref).activeElement === ref,
    });
    onCleanup(unregisterHistoryTarget);
    focusMountedEditor(props.id, surfaceKey, () => ref, focusNow);
    resizeNow();
    onCleanup(revealCaretSettled(ref, nearestScrollableY(ref)));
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

  // IMEs replace the textarea's transient composition range many times before
  // committing. Keep that range DOM-local: every setRaw() also dirties the page
  // and starts its save/reparse work. The finalized value has one canonical
  // commit at compositionend instead.
  let compositionActive = false;
  let compositionEndValue: string | null = null;
  // The composing text is not in the store yet, so a page reload from disk must
  // wait for it: hold the page for the composition (a deferred reload replays
  // when the hold is released). Ending the hold also ends the transaction: a
  // blur or teardown with no compositionend must not leave input swallowed.
  let releaseCompositionHold: (() => void) | null = null;
  const endCompositionHold = () => {
    compositionActive = false;
    releaseCompositionHold?.();
    releaseCompositionHold = null;
  };
  onCleanup(endCompositionHold);
  const beginComposition = () => {
    compositionActive = true;
    compositionEndValue = null;
    completion.pause();
    releaseCompositionHold ??= pinPageWhileDrafting(() => docNode(props.id)?.page ?? null);
  };
  const onInput = (e: InputEvent) => {
    // Some supported IMEs omit compositionstart but mark their composing input
    // (master f1c7de6e2). Enter the same transaction so the not-yet-committed
    // text stays DOM-local until compositionend.
    if (e.isComposing) {
      if (!compositionActive) beginComposition();
      return;
    }
    if (compositionActive) return;
    // Chromium-family engines can emit one ordinary input after compositionend.
    // Its DOM value has already committed above; suppress only that duplicate,
    // never a subsequent real edit with different text.
    const duplicate = compositionEndValue === ref.value;
    compositionEndValue = null;
    if (duplicate) return;
    if (e.inputType === "insertText" && e.data?.length === 1) {
      const start = ref.selectionStart, propertyCaret = propertyNameInputCaret(ref.value, start, e.data, !!sheetCell);
      const edit = propertyCaret === null && editOnTypedChar(ref.value, start, e.data, pageFmt(), isCalc() || !!codeShown(),
        autoPairing(), typographyMode() === "type", start === ref.selectionEnd);
      if (edit === "numbered") {
        if (makeOwnNumberedList(props.id, "")) {
          ref.value = "";
          ref.setSelectionRange(0, 0);
          autosize();
          refreshAutocompleteAfterInput();
          return;
        }
      } else if (edit) {
        ref.value = edit.value;
        if ("scaffold" in edit) {
          commit(edit.value);
          completion.openLanguagePicker(edit.value, edit.caret);
          return;
        }
        ref.setSelectionRange(edit.caret, edit.caret);
      } else if (propertyCaret !== null) ref.setSelectionRange(propertyCaret, propertyCaret);
    }
    commit(ref.value);
    autosize();
    refreshAutocompleteAfterInput();
  };
  const onCompositionEnd = () => {
    compositionActive = false;
    if (ref.selectionStart === ref.selectionEnd) {
      const edit = fullWidthOnCompositionEnd(ref.value, ref.selectionStart, autoPairing());
      if (edit) {
        ref.value = edit.value;
        ref.setSelectionRange(edit.caret, edit.caret);
      }
    }
    commit(ref.value);
    compositionEndValue = ref.value;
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
  const insertPairedRefTrigger = (open: "[[" | "((", close: "]]" | "))") => {
    const start = ref.selectionStart;
    const end = ref.selectionEnd;
    const selected = ref.value.slice(start, end);
    const insert = `${open}${selected}${close}`;
    const caret = start + open.length + selected.length;
    applyEdit({ text: ref.value.slice(0, start) + insert + ref.value.slice(end), start: caret, end: caret });
    queueMicrotask(() => void updateAutocomplete());
  };
  const insertSlashMenuTrigger = () => {
    const start = ref.selectionStart;
    const end = ref.selectionEnd;
    applyEdit({ text: ref.value.slice(0, start) + "/" + ref.value.slice(end), start: start + 1, end: start + 1 });
    queueMicrotask(() => void updateAutocomplete());
  };
  // GH #448 "Paste as link": the clipboard's URL or block ref becomes a link
  // around the selection (a bare link without one). A command, so it reads the
  // clipboard itself; ordinary paste is untouched.
  const pasteAsLinkCmd = async () => {
    const before = { value: ref.value, start: ref.selectionStart, end: ref.selectionEnd };
    let clipboard: string;
    try {
      clipboard = await readClipboardText();
    } catch {
      pushToast(msg("editor-block-couldn-t-read-the-clipboard"), "error");
      return;
    }
    // The user kept typing while the clipboard was read: the request is stale.
    if (!ref.isConnected || ref.value !== before.value) return;
    const edit = pasteAsLinkEdit(before.value, before.start, before.end, clipboard, pageFmt());
    if (!edit) {
      pushToast(msg("editor-block-the-clipboard-doesn-t-hold-a-link-or-a-block-ref"), "warn");
      return;
    }
    applyEdit(edit);
  };
  const openScheduledDatePicker = () => {
    const r = ref.getBoundingClientRect();
    openDatePicker(props.id, "scheduled", r.left, r.bottom + 4, resultTarget(props.id));
  };

  const spliceKey = ({ from, to, insert, caret }: KeySplice) =>
    applyEdit({ text: ref.value.slice(0, from) + insert + ref.value.slice(to), start: caret, end: caret });
  const keyRow = { id: props.id, scope: outlineScope, rowHost: embedNavExit?.rowHost };
  // Editor commands keyed by command id (see keybindings.ts). A command returns
  // whether it handled the key (false → native handling). Read ref at call time.
  const runEditorCmd: Record<string, () => boolean> = {
    ...textCommandHandlers({ text: () => ref.value, start: () => ref.selectionStart, apply: applyEdit, move: moveCaret }),
    ...editorCommandTable({
      ...keyMode, ...keyRow, cell: sheetCell, surface: surfaceKey, embedExit: embedNavExit, collapse: collapseSurface, capture: !!cap,
      ready: () => !compositionActive, current: () => binding.current() && edit.writable(), element: () => ref, text: () => ref.value,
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
    "editor/insert-youtube-timestamp": () => { insertYoutubeTimestamp(ref, applyEdit); return true; },
  };
  const dispatchMobileEditorCommand = (command: MobileEditorCommandId): boolean => runGridOutline(sheetCell, () => {
    if (!ref || !ref.isConnected) return false;
    if (sheetCell && gridBlocksCommand(props.id, sheetCell, command)) return true;
    ref.focus();
    switch (command) {
      case "editor/outdent":
      case "editor/indent":
      case "editor/move-block-up":
      case "editor/move-block-down":
      case "editor/select-embedding-block":
      case "editor/cycle-todo":
      case "editor/soft-newline":
        return runEditorCmd[command]();
      case "editor/upload-asset":
        uploadAsset();
        return true;
      case "editor/capture-photo":
        void capturePhotoCmd();
        return true;
      case "editor/voice-memo":
        void voiceMemoToggle();
        return true;
      case "editor/open-date-picker":
        openScheduledDatePicker();
        return true;
      case "editor/insert-page-ref":
        insertPairedRefTrigger("[[", "]]");
        return true;
      case "editor/insert-block-ref":
        insertPairedRefTrigger("((", "))");
        return true;
      case "editor/open-slash-menu":
        insertSlashMenuTrigger();
        return true;
      case "editor/paste-as-link":
        void pasteAsLinkCmd();
        return true;
      case "editor/paste-plain":
        plainPaste.request(capturePlainPaste);
        return true;
    }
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

  const handleSheetCellKey = (e: KeyboardEvent, command: string | null, start: number, end: number, raw: string): boolean => {
    if (!sheetCell) return false;
    const grid = editsLikeOutline(sheetCell);
    const handled = sheetKeyIntent(e, {
      id: props.id, cell: sheetCell, grid, command, raw, start, end, commit, softNewline: softNewlineCmd, ...keyMode, hide: hideFn, deleteSelection: deleteRange,
      cancel() {
        sheetCanceling = true;
        if (sheetInitialRaw !== null && node().raw !== sheetInitialRaw) setRaw(props.id, sheetInitialRaw, { timetracking: false });
      },
      edge() {
        const leave = arrowLeave(e.key, ref, start, end, raw.length);
        if (leave) return { move: leave === "forward" ? "right" : "left", col: 0 };
        if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return null;
        const before = raw.slice(0, start);
        const up = e.key === "ArrowUp" && !before.includes("\n") && caretAtFirstRow(ref, start);
        const down = e.key === "ArrowDown" && !raw.slice(start).includes("\n") && caretAtLastRow(ref, start);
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

  const onKeyDown = (e: KeyboardEvent) => runGridOutline(sheetCell, () => {
    // IME owns its key events until compositionend commits the finalized value.
    if (imeOwnsKey(e, compositionActive)) return;
    const key = editorKey(e);
    handleOutlineKey(key);
    ctrlArrowCaret(ref, key);
  });
  const handleOutlineKey = ({ original, navigation: e, command: cmd }: ReturnType<typeof editorKey>) => {
    if (codeView.leaveOnKey(e, ref)) { autosize(); return; }
    const start = ref.selectionStart;
    const end = ref.selectionEnd;
    const raw = ref.value;
    if (!sheetCell && deleteEmptyCodeKey(e, raw, emptyCodeKeys)) return;

    if (plainPaste.keydown(original, capturePlainPaste)) return;

    if (acVisible() && e.key === "Escape") {
      e.preventDefault(); closeAc(); return;
    }
    // Autocomplete popup takes priority for navigation/selection keys.
    if (ac() && acItems().length) {
      const n = acItems().length;
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setAcIndex((acIndex() + 1) % n);
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        setAcIndex((acIndex() - 1 + n) % n);
        return;
      }
      if (e.key === "Enter" || isPermittedTabGesture(e)) {
        e.preventDefault();
        selectAc(acItems()[acIndex()]);
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        closeAc();
        return;
      }
    }

    if (commentKey(original, props.id, softNewlineCmd, () => { commit(ref.value); endEdit("page-navigation"); })) return;
    if (handleSheetCellKey(e, cmd, start, end, raw)) return;

    // Raw Control is not represented by `mod` on macOS. Decline every
    // modified Tab before command lookup so it cannot become indent/outdent.
    if (isTabLikeEvent(e) && !isPermittedTabGesture(e)) return;

    const wrap = selectionWrapOnKey(original, cmd, start, end, () => raw);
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

    // Edit-mode Mod+C with NO text selected → copy a reference to this block
    // (`((uuid))`), matching OG. With a selection, fall through to the browser's
    // normal text copy. Persist current edits first so the id:: lands durably.
    if (
      (e.ctrlKey || e.metaKey) &&
      !e.shiftKey &&
      !e.altKey &&
      shortcutKey(e) === "c" &&
      start === end
    ) {
      e.preventDefault();
      commit(raw);
      void copyBlockLink(props.id, "ref");
      return;
    }

    // Configurable editor commands → one dispatch through the handler table
    // (runEditorCmd) instead of ~20 sequential matchesCommand checks. A handler
    // returns false to fall through — select-block does this off the block edge
    // so the textarea extends the selection by a wrapped line.
    if (sheetCell && cmd && gridBlocksCommand(props.id, sheetCell, cmd)) {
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
      if (captureIntent === "submit") { commit(raw); cap.submit(); }
      else cap.cancel();
      return;
    }

    try {
      if (outlineKeyIntent(e, () => ({ raw, start, end }), outlineKeys)) { e.preventDefault(); return; }
    } catch (error) {
      e.preventDefault();
      throw error;
    }
    if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey) {
      // GH #213: past the block's start, into the END of the previous visible
      // editor; past its end, into the START of the next. Shift keeps native
      // selection; Ctrl/Meta keep native word/line jumps. GH #823: which key that
      // is depends on the block's direction.
      const leave = arrowLeave(e.key, ref, start, end, raw.length);
      if (leave === "backward") {
        const prev = viewPrev();
        if (prev) {
          e.preventDefault();
          // A number caret clamps to the new editor's full text length at mount.
          startEditing(prev, Number.MAX_SAFE_INTEGER, null, navigationSurface());
        }
      } else if (leave === "forward") {
        const next = viewNext();
        if (next) {
          e.preventDefault();
          startEditing(next, 0, null, navigationSurface());
        }
      }
    } else if (e.key === "ArrowUp" && !e.shiftKey) {
      // Leave for the previous block only from the FIRST visual row; otherwise
      // let the textarea move the caret up one wrapped line. (A long single line
      // has no `\n` but still wraps — the source-`\n` test alone wrongly jumped
      // to the parent from the second visual row.)
      const before = raw.slice(0, start);
      if (!before.includes("\n") && caretAtFirstRow(ref, start)) {
        let prev = viewPrev();
        // GH #415: at the top of an embed ROOT there is no in-surface previous
        // block. Exit upward to the block preceding the embed on the host page
        // (editing the host itself would unmount the embed under the caret); the
        // destination mounts in the primary surface, not this embed surface.
        // og has no embed-scoped outline (master GH #341), so the source page's
        // predecessor of the embed root is not "none": the root itself is the test.
        const exitingEmbed = embedNavExit !== null && (!prev || embedNavExit.firstRoot() === props.id);
        if (exitingEmbed) prev = prevVisible(embedNavExit!.hostBlockId, null, "body");
        // A canonical page header is not normally an outline node. Materialize
        // its transient ordinary-editor representation only when the primary
        // page/pane caret crosses the first-body boundary; reference, embed and
        // right-sidebar copies must never synthesize it.
        if (
          !prev && !outlineScope
          && surfacePane(surfaceKey) !== null
          && pageByName(node().page)?.roots[0] === props.id
        ) {
          prev = beginPageHeaderEdit(node().page);
        }
        if (prev) {
          e.preventDefault();
          // Keep the caret's column on the previous block's bottom visual row.
          // Resolution happens after its textarea mounts, when wrapping is known.
          const entry = !exitingEmbed ? gridEntry(prev, "below", caretColumnOnVisualRow(ref, start) ?? start - (before.lastIndexOf("\n") + 1), surfaceKey) : null;
          if (entry) { commit(raw); openGridTarget(entry, navigationSurface() ?? undefined); return; }
          startEditing(prev, { col: start - (before.lastIndexOf("\n") + 1), edge: "last" }, null, exitingEmbed ? null : navigationSurface());
        }
      }
    } else if (e.key === "ArrowDown" && !e.shiftKey) {
      const after = raw.slice(start);
      if (!after.includes("\n") && caretAtLastRow(ref, start)) {
        // OG parity: keep the caret's VISUAL column — land it that many chars
        // into the first source line of the next block (clamped). A wrapped
        // source line can contain several visual rows; using its source column
        // here would jump to the end of the next block.
        const sourceCol = start - (raw.slice(0, start).lastIndexOf("\n") + 1);
        const col = caretColumnOnVisualRow(ref, start) ?? sourceCol;
        const entry = gridEntry(props.id, "above", col, surfaceKey);
        if (entry) { e.preventDefault(); commit(raw); openGridTarget(entry, navigationSurface() ?? undefined); return; }
        const next = viewNext();
        if (next) {
          e.preventDefault();
          startEditing(next, { col, edge: "first" }, null, navigationSurface());
        } else {
          // No next LOADED block. In the journal feed, pull in the next day so
          // Down-arrow keeps going past the loaded window (previously only a
          // mouse-wheel scroll grew the feed). Non-feed pages resolve to null → a
          // harmless no-op. Async: flush first, then step into the new day.
          if (!outlineScope) {
            e.preventDefault();
            commit(raw);
            void navigateJournalDown({
              id: props.id, col, surface: navigationSurface(), editor: ref,
              current: origin => editorMounted && ref === origin && docNode(props.id) === shownNode,
            });
          }
        }
      }
    } else if (e.key === "Escape") {
      e.preventDefault();
      const revealed = codeView.revealRaw(raw, commit);
      if (revealed !== null) {
        ref.value = revealed; ref.setSelectionRange(revealed.length, revealed.length);
        ref.focus(); autosize();
      } else selectAtPosition(position()); // exit raw editing into block selection
    }
  };

  const onBlur = (e: FocusEvent) => {
    plainPaste.dispose();
    queueMicrotask(endCompositionHold); // an IME cancelled by blur may send no compositionend (L9-18); after the commits below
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

  // Paste copied files/images as graph assets. Native file lists use path-based
  // imports; browser-only file payloads use a bounded byte fallback. Ordinary
  // text keeps the existing structural/outline/link behavior below.
  const onPaste = (e: ClipboardEvent) => {
    // Consume the modifier latch on EVERY paste, including file/image pastes.
    // Otherwise an intercepted shortcut could affect a later context-menu paste.
    const rawPaste = plainPaste.consume();
    const text = e.clipboardData?.getData("text/plain") ?? "";
    if (rawPaste) {
      e.preventDefault();
      // Empty text explicitly claims the gesture but leaves the block untouched;
      // never fall through to an HTML/file flavor.
      if (!text) return;
      // OG 6e7afa8eb src/main/frontend/handler/paste.cljs:262-271 deletes the
      // selection and inserts exactly the clipboard text, bypassing every
      // formatted/file/block branch.
      pasteLiteralText(text);
      return;
    }
    const html = e.clipboardData?.getData("text/html") ?? "";
    // File managers commonly include path text alongside the real file-list
    // clipboard flavor. Claim the paste synchronously so those paths never land
    // as text; actual paths are accepted only from the native clipboard API.
    const { eventFiles, ...flavors } = clipboardEventFlavors(e.clipboardData, text);
    if (flavors.hasFiles) {
      e.preventDefault();
      const [value, from, to] = [ref.value, ref.selectionStart, ref.selectionEnd];
      void pasteClipboardFiles(eventFiles, flavors.canFallbackToText ? () => {
        if (ref.value === value && ref.selectionStart === from && ref.selectionEnd === to) pasteTextClipboard(e, flavors.text, html, true);
      } : undefined);
      return;
    }
    pasteTextClipboard(e, flavors.text, html, flavors.text !== text);
  };

  const pasteTextClipboard = (e: ClipboardEvent, text: string, html: string, insertPlain = false) => {
    const start = ref.selectionStart;
    const syntaxSensitive = sheetCell && !gridNestedBlock(props.id, sheetCell) || isCalc() || codeShown() !== null || caretInFence(ref.value, start, pageFmt())
      || caretOnOpeningFence(ref.value, start, pageFmt()) || caretInDisplayMath(ref.value, start, pageFmt());
    const slot = peekClipboardPayload();
    if (!syntaxSensitive) {
      if (slot && text !== "" && normalizeClipboardText(text) === normalizeClipboardText(slot.text)) {
        e.preventDefault();
        // Association is intentionally text-only and can replay the user's last
        // private block copy when a foreign clipboard happens to contain equal
        // normalized text. Identity remains separately one-shot and validated.
        void readOwned(graphOwner(() => editorMounted), pasteClipboardPayload(props.id, slot))
          .then((result) => {
            if (result.kind === "stale") return; const lastId = result.value;
            if (lastId && docNode(lastId)) runGridOutline(sheetCell, () => startEditing(lastId, docNode(lastId).raw.length));
          })
          .catch((error) => reportUiFailure("clipboard-association", error));
        return;
      }
    }
    // A non-empty observed replacement makes stale private data unusable even
    // if a later external clipboard happens to restore the old text. Matching
    // text in a syntax-sensitive surface is only a bypass, not a replacement.
    if (slot && text !== "" && normalizeClipboardText(text) !== normalizeClipboardText(slot.text)) clearClipboardPayload();
    // A structural sheet copy (multiple grid cells) pasted into a block editor
    // rebuilds an actual subgrid nested here, rather than dumping the flat TSV
    // text (Martin's nit). Only fires when the clipboard is exactly our own
    // sheet copy; anything else falls through to normal paste.
    const sheetGridNode = structuralSheetPasteNode(text);
    if (sheetGridNode) {
      e.preventDefault();
      insertPastedOutline([sheetGridNode], "sheet-outline-paste", true);
      return;
    }
    // Preserve explicit clipboard HTML structure on ordinary editor surfaces.
    const htmlPaste = syntaxSensitive ? null : structuredHtmlPaste(html, text, pageFmt());
    if (htmlPaste) {
      e.preventDefault();
      if (htmlPaste.inlineText !== null) pasteLiteralText(htmlPaste.inlineText);
      else insertPastedOutline(htmlPaste.outline, "structured-paste");
      return;
    }
    if (text.includes("\n")) {
      e.preventDefault();
      if (text.length > OUTLINE_MAX_SOURCE_CHARS) { pushToast(msg("editor-block-pasted-text-is-too-large"), "error"); return; }
      if (syntaxSensitive) {
        pasteLiteralText(text);
        return;
      }
      // One outline-module answer (text/outline.ts): OG's bullet/heading test and paragraph split, with
      // literal source (fences, code) left whole. No blocks means the text is inserted as typed.
      const nodes = pastedPlainBlocks(text, pageFmt());
      if (!nodes) {
        pasteLiteralText(text);
        return;
      }
      if (!nodes.length) return;
      insertPastedOutline(nodes, "outline-paste");
      return;
    }
    // A bare URL pasted over a non-empty selection wraps the selection as a
    // link instead of replacing it (#23; logseq-copy-url-style QoL). Format
    // aware: md `[sel](url)` vs org `[[url][sel]]`. Skip in calc/code fences,
    // and when the selection is itself a URL (a normal replace is wanted then).
    {
      const start = ref.selectionStart;
      const end = ref.selectionEnd;
      const url = text.trim();
      if (
        start !== end &&
        isPasteableUrl(url) &&
        !isPasteableUrl(ref.value.slice(start, end)) &&
        !isCalc() &&
        codeShown() === null &&
        !caretInFence(ref.value, start, pageFmt()) &&
        !caretOnOpeningFence(ref.value, start, pageFmt())
      ) {
        e.preventDefault();
        applyEdit(wrapLink(ref.value, start, end, url, pageFmt()));
        queueMicrotask(updateSel);
        return;
      }
    }
    // OG 6e7afa8eb src/main/frontend/handler/paste.cljs:49-57,164-166 wraps
    // recognized bare video URLs only after selected-URL handling has declined.
    const videoMacro = autoEmbedVideoLinks() ? videoInsertion(text) : null;
    if (videoMacro && ref.selectionStart === ref.selectionEnd) {
      e.preventDefault();
      const start = ref.selectionStart;
      applyEdit({
        text: ref.value.slice(0, start) + videoMacro + ref.value.slice(ref.selectionEnd),
        start: start + videoMacro.length,
        end: start + videoMacro.length,
      });
      queueMicrotask(updateSel);
      return;
    }
    // URI-only payloads and asynchronous recovery have no browser text default.
    if (insertPlain && text) {
      e.preventDefault();
      pasteLiteralText(text);
      return;
    }
    // File/image event items were handled above. WebKitGTK can expose image
    // bytes without a file flavor, so retain the native image-reader fallback.
    // Single-line plain text still uses the browser's synchronous paste default.
    assets.pasteImage(e);
  };
  function insertPastedOutline(nodes: OutlineNode[], tag: string, asChildren = false) {
    const current = docNode(props.id);
    if (!current) return;
    if (!outlineFits(props.id, nodes, asChildren ? 1 : 0)) { pushToast(msg("editor-block-pasted-outline-is-too-deep"), "error"); return; }
    const rawAtPaste = ref.value;
    const pageAtPaste = current.page;
    const insert = (lookup: PasteIdLookup | null) => {
      if (!lookup || !ref.isConnected || ref.value !== rawAtPaste || docNode(props.id)?.page !== pageAtPaste) return;
      // One gesture (og-enter-family-1109): the text as typed and the pasted outline are written together,
      // once the kernel has answered; a refusal or a parser failure writes neither.
      const lastId = insertEditorOutline(props.id, nodes, stage(rawAtPaste), tag, { children: asChildren, hide: hideFn(), lookup,
        tooDeep: msg("editor-block-pasted-outline-is-too-deep"), refused: msg("editor-block-pasted-outline-was-refused") });
      if (!asChildren && lastId && docNode(lastId)) runGridOutline(sheetCell, () => startEditing(lastId, docNode(lastId).raw.length));
    };
    const prepared = lookupOutlinePasteIds(props.id, nodes);
    if (prepared instanceof Promise) void prepared.then(insert);
    else insert(prepared);
  }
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
        value={textareaValue()}
        placeholder={cap?.bulletHint?.() || PRIMARY_SELECTION_GUARD_PLACEHOLDER}
        onInput={onInput}
        onCompositionStart={beginComposition}
        onCompositionEnd={onCompositionEnd}
        onKeyDown={onKeyDown}
        onKeyUp={(e) => {
          if (shortcutKey(e) === "v") clearPasteRaw();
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
      <Show when={hasSel()}>
        <div ref={selToolbar.toolbar} class="sel-toolbar" classList={{ "sel-toolbar-mobile": touchPrimary() }} data-mobile-selection-toolbar={touchPrimary() ? "" : undefined} onMouseDown={(e) => e.preventDefault()}>
          <For each={essentialSelectionActions}>{(action) => (
            <button
              classList={{ "sel-action-page-link": action.id === "page-link" }}
              title={action.title}
              aria-label={action.title}
              data-selection-action={action.id}
              onClick={() => runSelectionAction(action)}
            >{selectionActionLabel(action)}</button>
          )}</For>
          <div class="sel-toolbar-secondary">
            <For each={secondarySelectionActions}>{(action) => (
              <button
                title={action.title}
                aria-label={action.title}
                data-selection-action={action.id}
                onClick={() => runSelectionAction(action)}
              >{selectionActionLabel(action)}</button>
            )}</For>
          </div>
          <button
            class="sel-toolbar-more"
            title={translate("editor-block-more-formatting")}
            aria-label={translate("editor-block-more-formatting")}
            aria-haspopup="menu"
            aria-expanded={selectionOverflowOpen()}
            onClick={() => setSelectionOverflowOpen((open) => !open)}
          >…</button>
          <Show when={!cap}>
            <button type="button" data-selection-action="comment" title={translate("comment-toolbar-shortcut")} aria-label={translate("comment-toolbar")}
              onClick={() => runEditorCmd["editor/comment"]()}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 11.5a8.5 8.5 0 0 1-8.5 8.5H4l-3 3V11.5a10 10 0 0 1 20 0Z" /></svg>
            </button>
          </Show>
          <Show when={selectionOverflowOpen()}>
            <div ref={selectionOverflowRef} class="sel-toolbar-overflow" role="menu" aria-label={translate("editor-block-more-formatting")}>
              <For each={secondarySelectionActions}>{(action) => (
                <button
                  role="menuitem"
                  title={action.title}
                  aria-label={action.title}
                  data-selection-action={action.id}
                  onClick={() => runSelectionAction(action)}
                >{selectionActionLabel(action)}</button>
              )}</For>
            </div>
          </Show>
        </div>
      </Show>
      <Show when={acVisible() && acRect()}>
        <EditorAutocomplete items={acItems()} index={acIndex()} style={acStyle()}
          listRef={(element) => { acListRef = element; queueMicrotask(updateAcRect); }} select={selectAc}
          blockState={acBlockState()} retry={() => void updateAutocomplete()} />
      </Show>
    </div>
  );
}
