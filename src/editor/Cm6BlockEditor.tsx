// Experimental editor. lsdoc owns structural spans; highlight.js supplies code tokens.
import { createEffect, createMemo, createSignal, For, Show, getOwner, onCleanup, onMount, runWithOwner, untrack, useContext, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { Annotation, Compartment, EditorSelection, EditorState, StateEffect, StateField, type Range, type Transaction } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, keymap, type DecorationSet, type ViewUpdate } from "@codemirror/view";
import { cursorLineDown, cursorLineUp, defaultKeymap } from "@codemirror/commands";
import { annotationInfo, depthOf, finishPageHeaderEdit, historyReplaying, isBlockMoving, nextVisible, node, loadedPage, prevVisible, propertyEditorSession, type OutlineScope, type PendingEdit, blockNodeBinding, captureEditIntent, editingId, editingOwner, endEdit, noteSurfaceFocused, registerHistoryEditorTarget, takeCaretFor, takeHistoryEditorSelectionFor, type CaretPos } from "../document";
import { focusMountedEditor } from "./surfaceFocus";
import { cm6CaretReveal } from "./cm6CaretReveal";
import { cm6EmptyCaret } from "./cm6EmptyCaret";
import { cm6CodeHighlight, refreshCodeHighlight } from "./cm6CodeHighlight";
import { SHEET_CELL_HIDE, blockDirAttr, codeFences, codeSourceCaret, calcSource, commentEditorHide, evalCalc, effectiveHeadingLevel } from "../text";
import { commitBlockEditorExit, editorCommit } from "./commitExit";
import { LENT_FOCUS, editorWindowFocus } from "./windowFocus";
import { glyphsShown, inPageFindPreservesEditorBlur, openContextMenu } from "../ui";
import { concealedSpans, glyphDecorations, glyphRevealChanges, type InlineLook, type PreviewSpan } from "./cm6Preview";
import { GlyphWidget, PreviewWidget } from "./cm6PreviewWidget";
import { cm6Formatting } from "./cm6Formatting";
import { cm6Structure } from "./cm6Structure";
import { cm6Press, drawnAsPressed, keyShowsMarkup, markupShownAt, openedByPress } from "./cm6Press";
import { commentKey } from "./commentKeys";
import { AstBody, CaptureCtx, CollapseSurfaceContext, CopyButton, EmbedNavExitContext, previewItems, drawingOf } from "../render";
import { cm6Emoji } from "./cm6Emoji";
import { captureKeyIntent } from "./captureKeys";
import { cm6CommandHandlers } from "./cm6Commands";
import { EditorCellContext, cellHost, commentHost } from "./hosts";
import { structuralWriters } from "./keyIntent";
import { isPermittedTabGesture, isWebviewReloadChord, takeTextPress, editorKey, registerFocusedEditorCommandBridge } from "../actions";
import { imeOwnsKey } from "../base/shortcutKey";
import { cm6SheetKeys } from "./cm6SheetKeys";
import { editorClipboard } from "./editorClipboard";
import { editorAssets } from "./editorAssets";
import { cm6Completions } from "./cm6Completions";
import { cm6Typing } from "./cm6Typing";
import { offsetThroughRewrite } from "./caretThroughRewrite";
import { spellcheckEnabled } from "../prefs/state";
import { documentHasFocus, isNodeValue } from "../windowRealm";
import { createCodeBodyEditor } from "./codeBodyEditor";
import { codeBodyProjection, codeLanguageCaret } from "./codeFence";
import { CodeLanguage, blurToOwnCodeLanguage } from "../render/CodeLanguage";
import { codeWrapping } from "../codeDisplay";
import { codeGutterStyle, LineGutter } from "../render/LineGutter";
import { t as translate } from "../i18n";
import { touchPrimary } from "../inputCapability";
import { parserReady } from "../text/parse";
import "../components/cm6-editor.css";

const HIDDEN = Decoration.replace({});

export function Cm6BlockEditor(props: { id: string; surface: string; scope: OutlineScope | null; propertySession?: ReturnType<typeof propertyEditorSession> }): JSX.Element {
  const owner = getOwner();
  let host!: HTMLDivElement;
  let editorHost!: HTMLDivElement;
  let view: EditorView | undefined;
  let removeKeys: (() => void) | undefined;
  let removeCommandBridge: (() => void) | undefined;
  let alive = true;
  const propertySession = props.propertySession ?? propertyEditorSession();
  propertySession.begin();
  const binding = blockNodeBinding(() => props.id, () => alive);
  const { shownNode } = binding;
  const format = loadedPage(shownNode.page)?.format === "org" ? "org" : "md";
  const current = () => alive && binding.current() && edit.writable();
  const cell = useContext(EditorCellContext);
  const capture = useContext(CaptureCtx);
  const hiddenProperties = cell ? SHEET_CELL_HIDE
    : commentEditorHide(shownNode, propertySession.facets(shownNode.raw, format).properties, format, node);
  // A directly mounted editor can outlive its node during graph replacement.
  // Its projections fall back to the node captured at mount.
  const source = () => binding.node().raw;
  const parts = () => propertySession.split(source(), hiddenProperties, format);
  const visible = () => parts().visible;
  const [isCalc, setCalc] = createSignal(calcSource(visible()) !== null);
  const [pickingLanguage, setPickingLanguage] = createSignal(false);
  const codeView = createCodeBodyEditor(visible, () => format, () => !cell && !isCalc() && !pickingLanguage(), source, () => edit.recovery.held());
  const code = codeView.shown;
  const literal = () => isCalc() || code() !== null;
  const shown = () => isCalc() ? calcSource(visible()) ?? visible() : code()?.body ?? visible();
  const codeEditing = () => code() !== null;
  const codeLines = createMemo(() => codeEditing() ? shown().split("\n") : []);
  const calcRows = createMemo(() => isCalc() ? evalCalc(shown()) : []);
  const mixedContext = createMemo(() => {
    const p = code();
    if (!p || !codeView.mixed()) return null;
    const raw = visible(), fence = codeFences(raw, format).find(f => f.openEnd === p.open.length);
    return fence ? { before: raw.slice(0, fence.start), after: raw.slice(fence.end) } : null;
  });
  const projection = Annotation.define<boolean>();
  const wrapping = new Compartment();
  const editability = new Compartment();
  const spellcheck = new Compartment();
  const refreshPreview = StateEffect.define<null>();
  let updating = false;
  const edit = editorCommit({ id: props.id, binding, format: () => format, session: propertySession,
    hidden: () => parts().hidden, hide: () => hiddenProperties, visible, shown, calc: isCalc, code: codeView,
    element: () => view?.contentDOM, buffer: () => view?.state.doc.toString() ?? "",
    write(apply) {
      apply();
    },
  });
  const { stage, commit } = edit;
  /** Deleting `from..to` as a staged edit. Its write takes the text out of the view as a projection, so
   *  the typing listener does not commit it a second time; `stage` publishes it once. */
  const deleteSelection = (v: EditorView, from: number, to: number): PendingEdit => {
    const staged = stage(v.state.doc.sliceString(0, from) + v.state.doc.sliceString(to));
    return { ...staged, write() { v.dispatch({ changes: { from, to }, annotations: projection.of(true) }); staged.write(); } };
  };
  // Projection transactions change the local coordinate space only. Never
  // publish those replacements as edits or run completion/typing transforms.
  const showText = (v: EditorView, text: string, anchor: number, head = anchor) => {
    const norm = text.replace(/\r\n?/g, "\n"), limit = (n: number) => Math.max(0, Math.min(norm.length, n));
    v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: norm },
      selection: { anchor: limit(anchor), head: limit(head) }, annotations: projection.of(true) });
  };
  const syncView = (ended = false) => {
    // Redrawing under an open composition resets the keyboard: typing calls this when it ended. Undo and redo do not wait.
    if (!view || updating || !current() || typing.active() && !ended && !historyReplaying() || edit.recovery.held()) return;
    codeView.redrawn();
    const text = shown().replace(/\r\n?/g, "\n"), before = view.state.doc.toString(), s = view.state.selection.main;
    if (text !== before) showText(view, text, offsetThroughRewrite(before, text, s.anchor), offsetThroughRewrite(before, text, s.head));
    view.contentDOM.classList.toggle("code-edit", codeEditing());
  };
  const editMixedContext = (event: MouseEvent, side: "before" | "after") => {
    const context = mixedContext();
    if (!view || !context || !takeTextPress(event, "mixed-code")) return;
    const raw = context[side];
    const place = drawingOf(event.currentTarget as HTMLElement, raw, format).pressed(event);
    const offset = place === null ? visible().length : place + (side === "after" ? visible().length - raw.length : 0);
    codeView.enter(offset);
    showText(view, shown(), offset - (code()?.open.length ?? 0));
    view.focus();
  };
  const embedExit = useContext(EmbedNavExitContext);
  const gridCell = !!cell && cellHost().editsLikeOutline(cell);
  const scope = gridCell ? cellHost().gridOutlineScope(cell!) : props.scope;
  const structure = cm6Structure({ ...props, scope, cell, format, current, composing: () => typing.active(), commit, stage, deleteSelection, embedExit, code: () => code()?.open.length ?? null, calc: isCalc,
    view: () => view, capture: !!capture, edit: edit => formatting.apply(edit), closeCompletion: () => completion.close(),
    writers: structuralWriters({ records: !!cell && !gridCell }),
    annotation: () => annotationInfo(propertySession.facets(source(), format).properties) !== null,
    collapse: useContext(CollapseSurfaceContext),
    ...(commentHost()?.marginNavigation(props.id, scope, props.surface, () => format)
      ?? { viewPrev: () => prevVisible(props.id, scope), viewNext: () => nextVisible(props.id, scope) }),
  });
  const sheet = cell ? cm6SheetKeys(props.id, cell, commit, { format: () => format, calc: isCalc, code: () => code() !== null, hide: () => hiddenProperties, deleteSelection }) : null;
  /** Insert at the caret, however late. Text CodeMirror still holds goes in first; the insertion would drop it (GH #767). */
  const insertAtCaret = (text: string) => {
    typing.beforeKey();
    view!.dispatch(view!.state.replaceSelection(text), { userEvent: "input.paste", scrollIntoView: true });
  };
  const assets = editorAssets({ id: props.id, element: () => view!.contentDOM, mounted: current, capture: !!capture,
    settled: () => { typing.beforeKey(); return !typing.active(); },
    insert: markup => {
      if (!view) return;
      insertAtCaret(markup);
      view.focus();
    },
  });
  const clipboard = editorClipboard({
    id: props.id, format: () => format, current, commit, stage, literal, assets, cell,
    sheet: !!cell && !cellHost().gridNestedBlock(props.id, cell), hide: () => hiddenProperties,
    ready: () => current() && !!view?.dom.isConnected, composing: () => typing.active(),
    snapshot: () => {
      typing.beforeKey();
      const s = view!.state.selection.main;
      return { text: view!.state.doc.toString(), from: s.from, to: s.to, hasFocus: view!.hasFocus };
    },
    unchanged: before => !!view && view.state.doc.toString() === before.text
      && view.state.selection.main.from === before.from && view.state.selection.main.to === before.to,
    apply: edit => view!.dispatch({ changes: { from: 0, to: view!.state.doc.length, insert: edit.text },
      selection: { anchor: edit.start, head: edit.end }, userEvent: "input.paste", scrollIntoView: true }),
    insertLiteral: insertAtCaret,
  });
  const completion = cm6Completions({ ...props, format, current, composing: () => typing.active(), literal, sheet: !!cell, view: () => view, visible, rawBeforeCommit: edit.rawBeforeCommit,
    stageDelete: (from, to) => deleteSelection(view!, from, to),
    annotation: () => annotationInfo(propertySession.facets(source(), format).properties) !== null,
    assets,
    languagePicker: active => {
      const closing = pickingLanguage() && !active, selection = view?.state.selection.main;
      setPickingLanguage(active);
      if (!closing || !view || !selection) return;
      const scaffold = codeBodyProjection(visible(), format);
      if (scaffold) codeView.enter(scaffold.open.length);
      const body = code();
      if (body) queueMicrotask(() => {
        if (view && current() && code() === body) showText(view, body.body, selection.anchor - body.open.length, selection.head - body.open.length);
      });
    },
    completeRegion: (text, caret) => {
      if (!view) return;
      const calc = calcSource(text);
      if (calc !== null) setCalc(true);
      const p = code();
      if (calc !== null || p) showText(view, shown(), caret - (calc !== null ? text.indexOf("\n") + 1 : p!.open.length));
    },
  });
  const typing = cm6Typing({ id: props.id, format, sheet: !!cell, current, view: () => view, commit, projection,
    literal, sync: syncView, scaffold: completion.scaffold, refresh: completion.refresh, pauseCompletion: completion.pause,
    composed: assets.composed });
  const formatting = cm6Formatting({ format, current, composing: typing.active, view: () => view, comment: () => void structure.commands["editor/comment"](),
    closeCompletion: completion.close, refreshCompletion: completion.refresh });
  const submitCapture = () => {
    if (!capture || !view) return false;
    commit(view.state.doc.toString());
    capture.submit();
    return true;
  };
  const commands = cm6CommandHandlers({
    text: {
      text: () => view!.state.doc.toString(), start: () => view!.state.selection.main.from,
      apply: edit => {
        completion.close();
        view!.dispatch({ changes: { from: 0, to: view!.state.doc.length, insert: edit.text },
          selection: { anchor: edit.start, head: edit.end }, scrollIntoView: true, userEvent: "input" });
      },
      move: pos => view!.dispatch({ selection: { anchor: pos }, scrollIntoView: true }),
      showWholeBlock: () => { const raw = codeView.leaveMixed(); if (raw !== null) showText(view!, raw, 0); },
    },
    table: structure.commands, completion: completion.commands, clipboard: clipboard.commands,
    capture: submitCapture, upload: () => { void assets.uploadAsset(); },
    photo: () => { void assets.capturePhotoCmd(); }, voice: () => { void assets.voiceMemoToggle(); },
  });
  const command = (id: string) => cellHost().runGridOutline(cell, () => sheet?.blocks(id) || commands[id]?.() || false);
  const registerCommandBridge = () => {
    removeCommandBridge?.();
    removeCommandBridge = registerFocusedEditorCommandBridge({
      blockId: props.id,
      cell: cell ?? undefined,
      blur: () => view?.contentDOM.blur(),
      replaceText: (text, container) => {
        if (!view || !current() || typing.active() || !container.contains(view.contentDOM)) return false;
        view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text }, selection: { anchor: text.length }, userEvent: "input" });
        return true;
      },
      textSelection: () => {
        const s = view?.state.selection.main;
        return view && s && !s.empty ? { text: view.state.doc.toString(), start: s.from, end: s.to } : null;
      },
      textCaret: () => view?.hasFocus && current()
        ? { text: view.state.doc.toString(), caret: view.state.selection.main.head } : null,
      dispatch: id => {
        typing.beforeKey();
        if (!view || !current() || typing.active()) return false;
        return command(id);
      },
    });
  };
  const exitEditOnBlur = (v: EditorView, handoff?: HTMLElement, intentIsCurrent = captureEditIntent()) => {
    commitBlockEditorExit({ id: props.id, text: v.state.doc.toString(), format, literal: literal(), handoff: !!handoff, commit });
    const endIfCurrent = () => {
      if (!intentIsCurrent() || editingId() !== props.id) return;
      if (handoff?.isConnected && handoff.ownerDocument.activeElement === handoff) return;
      if (handoff) finishPageHeaderEdit(props.id);
      endEdit("blur");
    };
    if (handoff) queueMicrotask(endIfCurrent);
    else endIfCurrent();
  };
  const windowFocus = editorWindowFocus({ id: props.id, element: () => view?.contentDOM,
    selection: () => ({ anchor: view!.state.selection.main.anchor, head: view!.state.selection.main.head }),
    focus: saved => {
      if (!view || !current()) return;
      if (saved) view.dispatch({ selection: { anchor: Math.min(saved.anchor, view.state.doc.length), head: Math.min(saved.head, view.state.doc.length) } });
      view.focus();
    },
    exit: () => { if (view && current()) exitEditOnBlur(view); },
  });
  // The view wraps a heading block's header line in `<span class="heading-text hN">` inside the block's own
  // line box; the editor wraps its first line in the same span, so both resolve the line box the same way
  // and entering or leaving edit does not move anything (CM6-HEADING). Level 1..6 from the block's own facets
  // (the `heading::` property is not in the editor text), the depth for `heading:: true`.
  const headingLevel = createMemo(() => effectiveHeadingLevel(propertySession.facets(source(), format), depthOf(props.id)));
  // The layout-changing previews (constructs, block widgets) are this field's; glyphs come from `glyphLayer`, built
  // only for what is in view. `concealed` is null when nothing is drawn (literal, parser not ready).
  type Preview = { decorations: DecorationSet; raw: string; spans: readonly PreviewSpan[]; glyphs: readonly PreviewSpan[]; concealed: readonly PreviewSpan[] | null;
    /** How each construct is drawn while concealed, made once per text; and those a widget draws, with all inside them. */
    drawn: Map<PreviewSpan, readonly Range<Decoration>[]>; widgets: readonly PreviewSpan[] };
  const NOTHING_CONCEALED: readonly PreviewSpan[] = [];
  /* What the view draws as typed, with no emoji images: code, math and raw markup. */
  const DRAWN_AS_TYPED = new Set(["code", "latex", "inline_html", "hiccup", "src", "example", "raw_html", "displayed_math", "latex_env", "export"]);
  const NO_PREVIEW: Preview = { decorations: Decoration.none, raw: "", spans: [], glyphs: [], concealed: null, drawn: new Map(), widgets: [] };
  /** A construct's own text stays the editor's text, in the view's element, with the markup around it hidden. `inclusive`
   *  puts that element around a widget that draws all of the text (one with an escape in it). */
  const asText = (span: PreviewSpan): readonly Range<Decoration>[] | null => {
    const { text } = span, look = text && (text.look ? text.look() : { tagName: "" });
    if (!text || !look) return null;
    const { tagName, brackets } = look, inner = brackets ? span : text, own: Range<Decoration>[] = [];
    if (tagName) own.push(Decoration.mark({ ...look, inclusive: true, attributes: { ...look.attributes, "data-cm6-construct": span.kind } }).range(inner.from, inner.to));
    for (const [from, to] of [[span.from, text.from], [text.to, span.to]])
      if (from < to) own.push((brackets ? Decoration.mark({ class: brackets }) : HIDDEN).range(from, to));
    return own;
  };
  /** `prev` is passed on a selection-only change: the document (and so its parse) is the same, and when the same
   *  constructs stay concealed the previous decorations are kept as they are. */
  const buildPreview = (state: EditorState, prev?: Preview): Preview => {
    if (!parserReady() || literal()) return NO_PREVIEW;
    const same = prev?.concealed ? prev : undefined;
    const raw = same ? same.raw : state.doc.toString();
    const { spans, glyphs } = same ?? previewItems(raw, format);
    // Explicit source mode keeps every construct of a fenced block raw, wherever the caret is. Plain runs keep their
    // glyphs, as the view draws them per run (render/plainText.tsx).
    const sourceMode = spans.some(span => span.kind === "src" || span.kind === "example");
    // A press that opened the editor keeps even that block as it was drawn until the release.
    const drawn = same?.drawn ?? new Map<PreviewSpan, readonly Range<Decoration>[]>();
    const concealed = sourceMode && !drawnAsPressed(state) ? NOTHING_CONCEALED : concealedSpans(spans, markupShownAt(state), span => {
      if (!drawn.has(span)) drawn.set(span, asText(span)
        ?? [Decoration.replace({ widget: new PreviewWidget(span, raw, format, owner, props.id), block: !!span.block }).range(span.from, span.to)]);
      return !drawn.get(span)!.some(range => range.value.spec.widget);
    });
    if (same && same.concealed!.length === concealed.length && concealed.every((span, i) => span === same.concealed![i])) return same;
    const ranges: Range<Decoration>[] = [];
    const level = sourceMode ? null : headingLevel();
    const headerEnd = state.doc.line(1).to;
    // The view keeps a drawn marker and priority outside the heading's letters.
    const chips = concealed.filter(span => span.to <= headerEnd && (span.kind === "task" || span.kind === "priority")), title = Math.max(0, ...chips.map(span => span.to));
    if (level !== null && headerEnd > title) ranges.push(Decoration.mark({ class: `heading-text h${level}` }).range(title, headerEnd));
    for (const span of concealed) ranges.push(...drawn.get(span)!);
    return { decorations: Decoration.set(ranges, true), raw, spans, glyphs, concealed, drawn,
      widgets: concealed.filter(span => drawn.get(span)!.some(range => range.value.spec.widget)) };
  };
  /** The references kept as text that the pointer has met: each does what the view's link does beside its click. */
  const references = new Map<HTMLElement, () => void>();
  const meetReference = (event: PointerEvent, v: EditorView) => {
    const el = (event.target as Element).closest?.<HTMLElement>(".cm-line [data-ref][data-cm6-construct]");
    if (!el || references.has(el)) return false;
    const pos = v.posAtDOM(el), { concealed, drawn } = v.state.field(decorations);
    const reference = concealed?.flatMap(span => span.from <= pos && pos <= span.to ? drawn.get(span)! : [])
      .map(range => range.value.spec.reference as InlineLook["reference"]).filter(Boolean).pop();
    if (reference) references.set(el, runWithOwner(owner, () => render(() => reference(el, props.id, event), v.dom.ownerDocument.createElement("span")))!);
    return false;
  };
  const leaveReferences = (all = false) => { for (const [el, dispose] of references) if (all || !el.isConnected) { references.delete(el); dispose(); } };
  const refreshes = (tr: Transaction) => tr.effects.some(effect => effect.is(refreshPreview));
  const decorations = StateField.define<Preview>({
    create: state => buildPreview(state),
    update: (value, tr) => tr.docChanged || refreshes(tr) ? buildPreview(tr.state) : markupShownAt(tr.state) !== markupShownAt(tr.startState) ? buildPreview(tr.state, value) : value,
    provide: field => EditorView.decorations.from(field, value => value.decorations),
  });
  // The glyphs the view substitutes in plain text (render/plainText.tsx), drawn over the ASCII the file keeps, only
  // while the view draws them (glyphsShown) and only in view. A caret move that reveals or hides no glyph and changes
  // no concealed construct does no glyph work.
  const glyphLayer = ViewPlugin.fromClass(class {
    decorations: DecorationSet;
    constructor(v: EditorView) { this.decorations = this.build(v); }
    update(u: ViewUpdate) {
      // Turning glyphs on again (Find closing, the setting) arrives as a refresh.
      if (!glyphsShown()) { this.decorations = Decoration.none; return; }
      const now = u.state.field(decorations);
      if (u.docChanged || u.viewportChanged || now !== u.startState.field(decorations) || u.transactions.some(refreshes)
        || (markupShownAt(u.startState) !== markupShownAt(u.state) && glyphRevealChanges(now.glyphs, markupShownAt(u.startState), markupShownAt(u.state), u.view.visibleRanges)))
        this.decorations = this.build(u.view);
    }
    build(v: EditorView): DecorationSet {
      const { glyphs, concealed, widgets } = v.state.field(decorations);
      if (!concealed || !glyphs.length || !glyphsShown()) return Decoration.none;
      return Decoration.set(glyphDecorations(glyphs, v.visibleRanges, widgets, markupShownAt(v.state),
        glyph => Decoration.replace({ widget: new GlyphWidget(glyph.glyph!) }).range(glyph.from, glyph.to)));
    }
  }, { decorations: plugin => plugin.decorations });
  const emojiLayer = cm6Emoji(state => literal() ? null
    : state.field(decorations).spans.filter(span => DRAWN_AS_TYPED.has(span.kind)));
  // A calculator line wraps as it does in the view; its number and result take that line's height.
  const [calcHeights, setCalcHeights] = createSignal<number[]>([], { equals: (a, b) => a.join() === b.join() });
  const calcRowMeasure = { key: "calc-rows", read: (v: EditorView) =>
    Array.from({ length: v.state.doc.lines }, (_, i) => v.lineBlockAt(v.state.doc.line(i + 1).from).height),
    write: (heights: number[]) => setCalcHeights(heights) };
  onMount(() => {
    view = new EditorView({
      parent: editorHost,
      dispatchTransactions: (transactions, v) => {
        updating = true;
        try { v.update(transactions); } finally { updating = false; }
        syncView();
      },
      state: EditorState.create({ doc: shown(), extensions: [
        cm6CodeHighlight(state => {
          if (isCalc()) return [];
          const projected = code();
          if (projected) return [{ from: 0, to: state.doc.length, lang: projected.lang }];
          return codeFences(state.doc.toString(), format).filter(f => !f.calc && f.openEnd < f.closeStart)
            .map(f => ({ from: f.openEnd, to: Math.min(f.closeStart, state.doc.length), lang: f.kind === "example" ? "" : f.lang }));
        }),
        cm6Press, decorations, glyphLayer, emojiLayer, wrapping.of(!codeEditing() || codeWrapping() ? EditorView.lineWrapping : []),
        editability.of([EditorState.readOnly.of(!current()), EditorView.editable.of(current())]), typing.filter,
        spellcheck.of(EditorView.contentAttributes.of({ spellcheck: String(spellcheckEnabled()) })),
        EditorView.editorAttributes.of({ "data-block-editor": "cm6" }),
        EditorView.contentAttributes.of({ "data-cm6-editor": props.id, "aria-label": "" }),
        keymap.of([...defaultKeymap,
          // GH #986: macOS has Ctrl-p / Ctrl-n in defaultKeymap; Logseq binds them everywhere.
          { linux: "Ctrl-p", win: "Ctrl-p", run: cursorLineUp }, { linux: "Ctrl-n", win: "Ctrl-n", run: cursorLineDown }]), cm6EmptyCaret(),
        EditorView.clipboardInputFilter.of(clipboard.engineInput),
        EditorView.domEventHandlers({
          focus: () => { noteSurfaceFocused(props.surface); registerCommandBridge(); return false; },
          blur: (event, v) => {
            clipboard.dispose();
            const abandoned = typing.active() && !typing.settling(); // preedit still open at blur (L9-18)
            const intentIsCurrent = captureEditIntent();
            // Reorders can blur a retained editor; the structural gesture owns
            // its focus restoration. Palette actions still need embed context.
            const leave = () => {
              if (!current() || !intentIsCurrent() || editingId() !== props.id) return;
              if (assets.holdsBlur() || isBlockMoving() || (event.relatedTarget as HTMLElement | null)?.closest?.(LENT_FOCUS)
                || inPageFindPreservesEditorBlur()
                || embedExit && (event.relatedTarget as HTMLElement | null)?.closest?.(".switcher")
                || !documentHasFocus(v.contentDOM)) {
                commit(v.state.doc.toString());
                windowFocus.remember();
                return;
              }
              if (v.hasFocus || blurToOwnCodeLanguage(event.relatedTarget, v.contentDOM)) { commit(v.state.doc.toString()); return; }
              const target = event.relatedTarget as HTMLElement | null;
              const handoff = target?.matches('[data-cm6-editor]')
                && target.getAttribute("data-cm6-editor") === props.id ? target : null;
              exitEditOnBlur(v, handoff ?? undefined, intentIsCurrent);
            };
            // compositionend's pending DOM reconciliation owns its last flush.
            // A preedit abandoned by the blur finishes now (normalization included),
            // before leave() commits and may unmount the editor.
            if (abandoned) typing.finish();
            if (typing.settling()) queueMicrotask(leave);
            else leave();
            // An IME cancelled by blur may send no compositionend, and CM never clears its own composing flag
            // without one. End the preedit as the IME would, but only after leave() has committed the live buffer
            // (ending it first defers leave() and loses the draft), so the next ordinary edit is not swallowed.
            if (abandoned) v.contentDOM.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true }));
            return false;
          },
          beforeinput: event => { if ((event as InputEvent).isComposing) typing.begin(); return !current(); },
          input: event => { if (typing.input(event as InputEvent) && !typing.active()) completion.input(); return false; },
          compositionstart: () => { typing.begin(); return false; },
          compositionend: event => { typing.end(event); return false; },
          paste: event => clipboard.paste(event),
          pointerover: meetReference,
          contextmenu: (event, v) => {
            if (!codeEditing() || touchPrimary() || !v.state.selection.main.empty) return false;
            event.preventDefault(); event.stopPropagation();
            openContextMenu(event.clientX, event.clientY, props.id);
            return true;
          },
          // CM defaults to copying/cutting a whole line without a selection.
          // Tine's empty-selection Mod+C is the durable block-ref command;
          // other empty-selection clipboard events keep the source unchanged.
          copy: (_event, v) => v.state.selection.main.empty,
          cut: (_event, v) => !current() || v.state.selection.main.empty,
          keyup: event => { if (event.key.toLowerCase() === "v") clipboard.clearRaw(); return false; },
        }),
        EditorView.updateListener.of(update => {
          formatting.changed(update);
          leaveReferences();
          if (isCalc() && (update.geometryChanged || update.docChanged)) update.view.requestMeasure(calcRowMeasure);
          if (update.transactions.every(tr => tr.annotation(projection))) return;
          if (typing.changed(update) && !typing.active()) completion.changed(update);
        }),
      ] }),
    });
    completion.mount();
    formatting.mount();
    onCleanup(registerHistoryEditorTarget({ blockId: props.id, owner: editingOwner(), surface: props.surface,
      selection: () => { const s = view!.state.selection.main; return codeView.selection(s.from, s.to); },
      focused: () => !!view?.hasFocus }));
    // Keep application/CM commands out of native IME preedit. Ordinary history
    // belongs to the document, just like the mobile toolbar and textarea.
    const compositionKeys = (event: KeyboardEvent) => {
      if (!isNodeValue(event.target) || !view?.contentDOM.contains(event.target)) return;
      if (keyShowsMarkup(view, event, view.state.field(decorations).spans)) { event.preventDefault(); event.stopImmediatePropagation(); return; }
      if (!imeOwnsKey(event)) typing.beforeKey();
      // composing becomes true only after the first DOM change; the public
      // compositionStarted also covers preedit before that first change.
      // Leave the native IME default action intact, but keep application and
      // CM keymaps out of both modern and legacy-229 composition key events.
      if (imeOwnsKey(event, typing.active())) event.stopImmediatePropagation();
    };
    const structuralKeys = (event: KeyboardEvent) => {
      if (!view || !view.contentDOM.contains(event.target as Node) || !current()
        || (event.target as Element | null)?.closest?.("button.code-language")
        || imeOwnsKey(event, typing.active())) return;
      // Global capture (including transient/suspension ownership) runs first.
      // Tab and native reload chords are pre-cancelled there while their bound
      // editor commands still own dispatch. Transients stop propagation upstream.
      const preCancelled = event.defaultPrevented && !isPermittedTabGesture(event);
      if (preCancelled && !isWebviewReloadChord(event)) return;
      const { original, navigation, command: id } = editorKey(event);
      if (preCancelled && !id) return;
      // Run before CM's target handler: desktop WebKit suppresses its keymaps
      // just after compositionend, including an already committed plain Enter.
      if (completion.keydown(navigation)) {
        event.preventDefault(); event.stopImmediatePropagation(); return;
      }
      if (commentKey(original, props.id, () => view!.dispatch(view!.state.replaceSelection("\n"), { userEvent: "input" }), () => { commit(view!.state.doc.toString()); endEdit("page-navigation"); })) {
        event.stopImmediatePropagation(); return;
      }
      const intent = captureKeyIntent(original, id, capture);
      if (intent) {
        if (intent === "submit") submitCapture();
        else capture!.cancel();
        event.preventDefault(); event.stopImmediatePropagation(); return;
      }
      if (event.key === "Escape" && !event.ctrlKey && !event.metaKey && !event.altKey) {
        const raw = codeView.revealRaw(view.state.doc.toString(), commit);
        if (raw !== null) {
          showText(view, raw, raw.length);
          view.focus();
          event.preventDefault(); event.stopImmediatePropagation(); return;
        }
      }
      const s = view.state.selection.main;
      const leave = code() && codeView.leaveRange(navigation, view.state.doc.toString(), s.from, s.to);
      if (leave && leave !== "stay") showText(view, visible(), leave.anchor, leave.head);
      let handled: boolean;
      try {
        handled = !!cellHost().runGridOutline(cell, () => leave || clipboard.keydown(original) || sheet?.keydown(navigation, view!, id)
          || id && command(id) || formatting.keydown(original, id) || structure.keydown(navigation, view!));
      } catch (error) {
        // A command that threw (a refused commit, a parser trap before the kernel answered) still
        // owns its key: CodeMirror's own binding would put the Enter or Tab into the text, and the
        // next keystroke would act on that instead (og-wasm-enter-trap). The error stays uncaught.
        event.preventDefault();
        event.stopImmediatePropagation();
        throw error;
      }
      if (handled) {
        event.preventDefault();
        event.stopImmediatePropagation();
      }
    };
    host.ownerDocument.defaultView!.addEventListener("keydown", compositionKeys, true);
    host.addEventListener("keydown", structuralKeys, true);
    // Android's EditContext takes the composition events the element would otherwise get (GH #767).
    const context = (view.contentDOM as HTMLElement & { editContext?: EventTarget | null }).editContext;
    context?.addEventListener("compositionstart", typing.begin);
    context?.addEventListener("compositionend", typing.end);
    removeKeys = () => {
      host.ownerDocument.defaultView!.removeEventListener("keydown", compositionKeys, true);
      host.removeEventListener("keydown", structuralKeys, true);
      context?.removeEventListener("compositionstart", typing.begin);
      context?.removeEventListener("compositionend", typing.end);
    };
    /** `again`: a later request to this mounted view (see focusMountedEditor), applied, not taken. */
    const focusNow = (again?: { offset: CaretPos }) => {
      if (!view) return;
      // Mirrored occurrences share this request. Only the view taking focus
      // may consume it, including when a stale surface stamp needs a fallback.
      // After its block took a calculator's text (a template in the empty block) the view enters calc
      // mode, as a fresh mount would.
      if (!isCalc() && calcSource(visible()) !== null) setCalc(true);
      const request = again ? again.offset : takeCaretFor(props.id);
      const pressed = request && typeof request === "object" && "press" in request ? request : null;
      const want = pressed ? pressed.offset ?? Infinity : request;
      const historySelection = again ? null : takeHistoryEditorSelectionFor(props.id, props.surface);
      // Numeric and history targets use visible-source coordinates; structural
      // remounts carry their body start separately from editor coordinates.
      if (!isCalc()) {
        if (historySelection) codeView.enter(historySelection.codeBodyStart ?? 0); // range clamped below
        else if (typeof want === "number") codeView.enter(want);
        else codeView.enter(want && "start" in want ? want.codeBodyStart ?? 0 : 0);
        syncView();
      }
      // A numeric target counts from the start of the block; the view of a code body or a calculator begins below the opener.
      const opener = code()?.open.length ?? (isCalc() ? visible().indexOf("\n") + 1 : 0);
      if (pressed && !pressed.over() && openedByPress(view, { ...pressed, offset: pressed.offset && Math.max(0, pressed.offset - opener) }, () => view!.state.field(decorations).widgets)) return;
      let anchor = view.state.doc.length, head = anchor;
      if (historySelection) { anchor = historySelection.start; head = historySelection.end; }
      else if (typeof want === "number") anchor = head = Math.max(0, want - opener);
      else if (want && "start" in want) {
        anchor = want.direction === "backward" ? want.end : want.start;
        head = want.direction === "backward" ? want.start : want.end;
      }
      else if (want && "edge" in want) {
        const edge = want.edge === "first" ? 0 : view.state.doc.length;
        // Reveal the destination source before measuring its row: a concealed
        // planning line otherwise shares the header's visual line box.
        view.dispatch({ selection: { anchor: edge } });
        const row = view.moveToLineBoundary(EditorSelection.cursor(edge), false).head;
        const end = view.moveToLineBoundary(EditorSelection.cursor(edge), true).head;
        anchor = head = Math.min(row + want.col, end);
      }
      if (code() && historySelection) {
        anchor -= code()!.open.length; head -= code()!.open.length;
      }
      view.dispatch({ selection: { anchor: Math.min(anchor, view.state.doc.length), head: Math.min(head, view.state.doc.length) }, scrollIntoView: true });
      view.focus();
    };
    focusMountedEditor(props.id, props.surface, () => view!.contentDOM, again => {
      if (current()) focusNow(again);
    });
    const caretReveal = cm6CaretReveal(view);
    view.dispatch({ effects: StateEffect.appendConfig.of(caretReveal.extension) });
    onCleanup(caretReveal.cancel);
    if (view.hasFocus) registerCommandBridge();
  });
  createEffect(() => {
    if (!current()) return;
    shown(); codeEditing();
    syncView();
  });
  // Raw text invalidates these policies, but usually leaves their values
  // unchanged. Reconfigure only when the policy changes, and keep reads made
  // by CM's synchronous listeners outside the reactive subscription.
  const wrapPolicy = createMemo(() => !codeEditing() || codeWrapping());
  const writablePolicy = createMemo(current);
  createEffect(() => {
    const wrap = wrapPolicy();
    untrack(() => view?.dispatch({ effects: wrapping.reconfigure(wrap ? EditorView.lineWrapping : []) }));
  });
  createEffect(() => {
    const writable = writablePolicy();
    untrack(() => view?.dispatch({ effects: editability.reconfigure([EditorState.readOnly.of(!writable), EditorView.editable.of(writable)]) }));
  });
  createEffect(() => {
    const enabled = spellcheckEnabled();
    untrack(() => view?.dispatch({ effects: spellcheck.reconfigure(EditorView.contentAttributes.of({ spellcheck: String(enabled) })) }));
  });
  createEffect(() => {
    if (parserReady()) untrack(() => view?.dispatch({ effects: refreshPreview.of(null) }));
  });
  const highlightContext = createMemo(() => JSON.stringify([parserReady(), isCalc(), code()?.lang]));
  createEffect(() => {
    highlightContext();
    untrack(() => view?.dispatch({ effects: refreshCodeHighlight.of(null) }));
  });
  createEffect(() => {
    headingLevel();
    glyphsShown();
    untrack(() => view?.dispatch({ effects: refreshPreview.of(null) }));
  });
  onCleanup(() => {
    removeKeys?.(); // first: the last flush below must not run an Enter as a split
    typing.dispose(); // needs the live editor
    leaveReferences(true);
    alive = false; clipboard.dispose(); removeCommandBridge?.();
    // Detaching Android's EditContext during blur blocks typing in the next
    // input. Let native focus finish moving before CM clears that context.
    if (view && "editContext" in view.contentDOM && view.contentDOM.editContext) queueMicrotask(() => view?.destroy());
    else view?.destroy();
  });
  const revealCodeLanguage = (caret: number) => {
    if (!view || !current()) return;
    codeView.revealRaw(view.state.doc.toString(), commit);
    showText(view, visible(), caret); view.focus();
  };
  return <div class="cm6-block-editor editor-wrap" dir={blockDirAttr(source(), format)} classList={{ "calc-wrap": isCalc(), "code-wrapping": codeEditing() && codeWrapping() }} ref={host}>
    <Show when={mixedContext()?.before}>{before => <div data-code-fragment="" class="block-content mixed-code-before" onMouseDown={event => editMixedContext(event, "before")}><AstBody raw={before()} format={format} headingLevel={effectiveHeadingLevel(propertySession.facets(source(), format), depthOf(props.id))} codeEditAction={() => !current() ? undefined : byte => { const caret = codeSourceCaret(before(), format, byte); if (caret !== null) revealCodeLanguage(caret); }} /></div>}</Show>
    <div class="code-editor-region" style={codeGutterStyle(codeLines().length)} dir={codeEditing() || isCalc() ? "ltr" : undefined} classList={{ "mixed-code-region": !!mixedContext() }}>
      <Show when={codeEditing()}>
        <CodeLanguage lang={code()?.lang ?? ""} onEdit={!current() ? undefined : () => revealCodeLanguage(codeLanguageCaret(visible(), format, code()?.open.length))} />
        <Show when={code()}>
          {body => <CopyButton text={body().body} title={translate("render-copy-code")} class="code-copy" preserveFocus />}
        </Show>
        <LineGutter lines={codeLines()} code />
      </Show>
      <Show when={isCalc()}><LineGutter lines={calcRows().map(row => row.input)} heights={calcHeights()} /></Show>
      <div ref={editorHost} />
    </div>
    <Show when={mixedContext()?.after}>{after => <div data-code-fragment="" class="block-content mixed-code-after" onMouseDown={event => editMixedContext(event, "after")}><AstBody raw={after()} format={format} codeEditAction={() => !current() ? undefined : byte => { const caret = codeSourceCaret(after(), format, byte); if (caret !== null) revealCodeLanguage(visible().length - after().length + caret); }} /></div>}</Show>
    <Show when={isCalc()}><div class="calc-results"><For each={calcRows()}>{(row, i) =>
      <div class="calc-out" style={{ height: calcHeights()[i()] ? `${calcHeights()[i()]}px` : undefined }} classList={{ "calc-error": !!row.error }}>{row.output ?? ""}
        <Show when={row.output !== null && !row.error}><CopyButton text={row.output!} title={translate("editor-block-copy-result")} class="calc-copy" /></Show>
      </div>
    }</For></div></Show>
    <completion.Popup />
    <formatting.Toolbar />
  </div>;
}
