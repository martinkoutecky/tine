import { t as translate } from "../i18n";
import { stickyParents } from "../stickyParents";
import { StickyAncestor } from "./StickyAncestor";
import { shownBody, splitProps, BUILTIN_HIDE, childrenSheetConfig, effectiveHeadingLevel, EMPTY_FACETS, type Facets } from "../text";
import { Show, Switch, Match, For, createMemo, createSignal, createContext, useContext, createUniqueId, createEffect, type JSX } from "solid-js";
import { formatForBlock, blockPageReadOnly, graphRewriteFrozen, orderedListMarker, depthOf, blockExternalId, blockHasPageEmbed, blockHasQueryBody, type OutlineScope, blockNodeBinding, loadedPage, node as docNode, isEditingId, editingOwner, editingSurface, propertyEditorSession } from "../document";
import { isSelected, registerOutlineBlankZone, takeTextPress, copiesIn, copyIn, folded, setFolds, type FoldView, followBlockSwipe, bindRowHost, bindRowPosition, rowPosition, type RowHost, beginEditGesture, dragId, dropInd, bindCollapseCommandSurface, createOutlineOwner, opensRowContextMenu } from "../actions";
import { BlockBullet } from "./BlockBullet";
import { Rendered, detectMacro } from "./Rendered";
import { drawingOf } from "./pressedPlace";
import { SeenRemoved, useSeenRow, useSeenThread } from "../seen/SeenHeader";
import { CollapseAllBorder, NO_THREAD_LINES, rowDecorationClasses, rowDecorationStyle, threadLineSettings, type ThreadLineDecoration } from "./block/rowChrome";
import { openContextMenu, blockReferencesRequest } from "../ui";
import { open } from "../navigation";
import { parserReady } from "../text/parse";
import { blockListProps } from "./BlockList";
import { noteInstanceOwner } from "./renderedSelection";
import { isBlockEmbedMacro } from "./blockParts";
import { slots, type AuthorNeighbors } from "./slots";
import { authorMarksHidden, noteLayoutDirAttr } from "../prefs/state";
// (The rendered-property hidden predicate is render/block.ts isRenderHiddenProp,
// shared with body.tsx's renderProps; its list is Rust's render_facets.rs.)

// Set ONLY by the quick-capture window (capture.tsx). Flows through the Block
// tree to every Editor so the capture's submit/cancel gestures and Enter mode
// work without prop-drilling. Absent (null) in the main app — normal editing.
export interface CaptureApi {
  submit: () => void;
  cancel: () => void;
  /** true → a plain Enter files; false → Enter is a new block, Cmd/Ctrl+Enter files. */
  enterFiles: () => boolean;
  /** Grey-italic placeholder for an empty capture bullet (e.g. "Edit as usual,
   *  Ctrl-Shift-Enter to submit"), with the live, configured submit shortcut. */
  bulletHint?: () => string;
  /** The capture WebView may only query page/tag candidates through its
   * dedicated native capability; it never receives the general graph route. */
  quickSwitch: (query: string, limit: number) => Promise<import("../types").PageEntry[]>;
}
export const CaptureCtx = createContext<CaptureApi | null>(null);

// Identifies the editing SURFACE a block is rendered in (the main pane vs a
// specific right-sidebar item). Defaults to "main"; RightSidebar overrides it per
// item. Used to arbitrate edit-focus when one block uuid renders in several
// surfaces at once (see startEditing's surface stamping).
export const SurfaceContext = createContext<string>("main");
export const OutlineScopeContext = createContext<OutlineScope | null>(null);
// GH #415: a block embed renders its target outline as a surface-local group. Up
// from the first visual row of the embed ROOT has no in-surface destination;
// LiveRefGroup carries the embed's host block here so the caret exits to the
// block preceding the embed on the host page (OG leaves the embed upward instead
// of trapping the caret).
// D-20261030-EMB: `rowHost` names the host a whole-block embed's one root row stands for.
export const EmbedNavExitContext = createContext<{ hostBlockId: string; hostSurface: string; firstRoot: () => string | undefined; rowHost: (id: string) => RowHost | null } | null>(null);
/** A plain bullet click opens the block here instead of zooming the pane (a
 *  hover preview opens it in a new tab, D-20261023-VQ). */
export const BulletOpenContext = createContext<((id: string) => void) | null>(null);
// Deliberate Tine divergence from OG Logseq: a block embed's root follows the
// source until its macro host records an explicit occurrence-owned collapse
// override; all inner page/block embed folds are the source's (D-20261030-EMB,
// GH #868). Reference/query results and read-only sources keep presentation
// folds. Keep the surface contract explicit when changing collapse parity.
export const CollapseSurfaceContext = createContext<FoldView | null>(null);
export const FoldCopiesContext = createContext<{ view: FoldView | null; copyOf: ReturnType<typeof copiesIn> } | null>(null);

/** Render and edit one document block through the document door. Work scales
 * with its visible descendants; a failed structured paste shows fixed text. */
export function Block(props: { id: string; hideRefCount?: boolean; forceExpanded?: boolean; authorNeighbors?: AuthorNeighbors }): JSX.Element {
  const { Editor, cm6EditorEnabled, BlockRefCountBadge, BlockReferences, SheetGrid, SheetTable, SheetBoard, SheetContainer, AuthorChip, CommentBelowChip, CommentComposer, CommentHeader, CommentMessages, CommentQuoteHeader, MarginMarker, QuoteHighlightProvider, commentFacts, marginOutline, quoteInGroup, hasDeclarativeDecoration, declarativeDecorationSetting } = slots();
  // Share one node read across this block's derivations.
  const node = createMemo(blockNodeBinding(() => props.id).node);
  const propertySession = propertyEditorSession();
  // Unique per rendered instance, so when one block uuid appears in several
  // surfaces only the instance that was clicked mounts the editor (the rest stay
  // rendered and reflect edits live). null owner = unscoped (keyboard nav).
  const instanceId = createUniqueId();
  // This block's edit "surface": the main pane, a sidebar item, or a secondary
  // "ref:…" reference view (agenda / {{query}} / {{embed}} / linked+block refs —
  // all keyed by LiveRefGroup). Drives which instance shows the editor.
  const surfaceKey = useContext(SurfaceContext);
  const outlineScope = useContext(OutlineScopeContext);
  const collapseSurface = useContext(CollapseSurfaceContext);
  const sharedCopies = (() => { const c = useContext(FoldCopiesContext); return c?.view === collapseSurface ? c.copyOf : undefined; })();
  const bulletOpen = useContext(BulletOpenContext);
  const seenRow = useSeenRow(props.id);
  const seenThread = useSeenThread();
  const editing = () => {
    if (!isEditingId(props.id)) return false;
    const owner = editingOwner();
    // Scoped (a click): only the exact instance that was clicked edits; every other
    // instance of this uuid stays rendered and reflects the edit live.
    if (owner !== null) return owner === instanceId;
    const scopedSurface = editingSurface();
    if (scopedSurface !== null) return scopedSurface === surfaceKey;
    // Unscoped (keyboard nav / split): edit in the PRIMARY surface where the caret
    // already was. A block that also appears in a secondary "ref:" surface (e.g. the
    // journal agenda re-lists today's scheduled/deadline bullets) must stay RENDERED
    // there — arrowing into the real bullet must not flip the agenda copy into an
    // editor. (Clicking a ref/agenda copy still edits it in place, via the branch
    // above.) Matches the sidebar rule: edit where you're editing, render elsewhere.
    return !surfaceKey.startsWith("ref:") && !surfaceKey.startsWith("embed:");
  };
  const embedRow = useContext(EmbedNavExitContext);
  const rowHost = () => embedRow?.rowHost(props.id) ?? null;
  const position = () => rowPosition(embedRow?.rowHost, props.id, outlineScope, surfaceKey);
  const foldRow = bindCollapseCommandSurface(() => props.id, collapseSurface, outlineScope, editing, rowHost);
  const copy = () => sharedCopies ? sharedCopies(props.id, node()?.page) : copyIn(collapseSurface, props.id);
  const collapsed = () => folded(copy());
  const readOnly = () => sharedCopies ? sharedCopies.readOnly(props.id, node()?.page) : graphRewriteFrozen() || blockPageReadOnly(props.id);
  const fmt = createMemo(() => formatForBlock(props.id));
  const blockFacets = createMemo<Facets>(() => {
    const n = node();
    return n ? propertySession.facets(n.raw, fmt()) : EMPTY_FACETS;
  });
  const { outlineChildren, marginComments, commentChildren, commentIndex, quoteCoverage } = marginOutline(node, surfaceKey, fmt);
  const groupedQuote = quoteInGroup(props.id);
  const hasChildren = () => outlineChildren().length > 0;
  const hasFoldableBody = () => hasChildren() || blockHasPageEmbed(props.id) || blockHasQueryBody(props.id) || shownBody(node().raw, fmt()).title !== null; // a query host folds its results (OG; GH #619), a title its body (#1135)
  // The part of the source this row draws: a folded block with a title only that (GH #1135). The title is asked first, so
  // only a block that has one follows whether the row is folded.
  const drawn = () => {
    const { raw } = node(), { title } = shownBody(raw, fmt());
    return title !== null && collapsed() ? title : raw;
  };
  // The children-source sheet this block owns (a query block's table/board is the macro's).
  const sheet = createMemo(() => childrenSheetConfig(blockFacets().properties, node().raw));
  // Bulletless comments keep their own presentation instead of outline threading.
  const threadLineDecoration = (withoutBullet: boolean): ThreadLineDecoration => {
    if (!(hasChildren() && sheet().view === null) || withoutBullet) return NO_THREAD_LINES;
    return threadLineSettings(hasDeclarativeDecoration("thread-lines"),
      key => declarativeDecorationSetting("thread-lines", key));
  };
  const headingLevel = createMemo(() => effectiveHeadingLevel(blockFacets(), depthOf(props.id)));
  // Editor-only: page load never runs splitProps over every block's text.
  const editorVisibleValue = () => {
    const n = node();
    if (!n) return "";
    return splitProps(n.raw, BUILTIN_HIDE, fmt()).visible;
  };
  const editorIsUniline = () => !editorVisibleValue().includes("\n");
  // Block-level "linked references" panel toggled by the reference-count badge.
  const [showRefs, setShowRefs] = createSignal(false);
  createEffect(() => {
    const requested = blockReferencesRequest()?.id;
    if (requested && parserReady()
      && (requested === props.id || requested === blockExternalId(props.id))) setShowRefs(true);
  });
  // Ordered-list label for THIS block's own bullet (OG numbers the block itself,
  // not its children); null for a normal bullet.
  const orderMarker = () => orderedListMarker(props.id, blockFacets().ownNumbered === true);
  // An org page Tine can't round-trip is shown but NOT editable (Tine must never
  // rewrite it). Clicking a block doesn't enter the editor on such a page.
  // D-20261030-EMB (0.8): a whole-block `{{embed ((uuid))}}` host shows no
  // controls of its own; the source root's row is its one bullet, standing at
  // the host's position (`rowHost`). Page embeds and hosts with text keep theirs.
  const macro = createMemo(() => detectMacro(node().raw, fmt())); // shared with `Rendered`
  const blockEmbedHost = createMemo(() => isBlockEmbedMacro(macro()));
  const { commentSelector, storedAuthor, author, showsAuthor, bulletless, commentClasses } = commentFacts(node, () => blockFacets().properties, fmt, {
    id: () => props.id, neighbours: () => props.authorNeighbors,
    // A thread runs through the rows drawn: the first child shown, and a prior sibling's last row (fold state as this surface draws it).
    firstChild: () => (props.forceExpanded || !collapsed()) && sheet().view === null ? outlineChildren()[0] : undefined,
    folded: id => folded(sharedCopies ? sharedCopies(id) : copyIn(collapseSurface, id)),
  });
  const hasCommentIdentity = createMemo(() => author() !== null || bulletless());
  // GH #893: the author mark is a faint tint behind the row's own text. Comments, replies and the
  // bulletless host of a whole-block embed keep their own presentation; the source block tints itself.
  const authorTinted = () => author() !== null && !bulletless() && !blockEmbedHost() && !authorMarksHidden();
  const authorChip = () => <Show when={showsAuthor() && !bulletless()}><AuthorChip author={author()} menuOf={props.id} /></Show>;
  let mainEl: HTMLDivElement | undefined; const expandThread = () => { setFolds([copy()], false, "collapse-descendants"); };
  const commentPresentation = createMemo(() => hasCommentIdentity() ? {
    quote: <CommentQuoteHeader parentId={node().parent} selector={groupedQuote() || !bulletless() ? null : commentSelector()} />,
    header: <Show when={bulletless()}><CommentHeader id={props.id} author={author()} folded={collapsed()} toggleFold={() => setFolds([copy()], !collapsed(), "collapse")} /></Show>,
    composer: <Show when={commentClasses()["comment-card"]}><CommentMessages id={props.id} collapsed={collapsed()} expand={expandThread} /><CommentComposer id={props.id} surface={surfaceKey} card={() => mainEl?.parentElement} collapsed={collapsed} expand={expandThread} /></Show>,
  } : null);
  const stickyParent = () => stickyParents() && !bulletless() && (macro() ? blockHasPageEmbed(props.id) && !editing() : hasChildren()) && (props.forceExpanded || !collapsed());
  return (
    <div
      class="ls-block"
      dir={noteLayoutDirAttr()}
      {...(() => {
        const comments = commentClasses(), thread = threadLineDecoration(!!comments["comment-in-thread"]);
        return {
          style: rowDecorationStyle(thread, thread.enabled && thread.levels ? depthOf(props.id) : 0),
          classList: {
            collapsed: collapsed(),
            "block-embed-host": blockEmbedHost(),
            ...comments,
            "author-tinted": authorTinted(),
            // The card of a thread with a message changed since the user last looked (DESIGN §12),
            // also while the thread is folded to "N replies" and its message rows are not drawn.
            "comment-seen-changed": !!commentClasses()["comment-card"] && seenThread(props.id),
            ...rowDecorationClasses(thread),
          },
        };
      })()}
      data-block-id={props.id} data-author={storedAuthor() ?? undefined}
      ref={(el) => { registerOutlineBlankZone(el); if (embedRow) bindRowHost(el, rowHost); bindRowPosition(el, position); }}
      data-sticky-parent={stickyParent() ? "" : undefined}
      data-find-folded={collapsed() && !props.forceExpanded && hasFoldableBody() ? "" : undefined}
      data-block-ref={parserReady() ? blockExternalId(props.id, propertySession.identity(node().raw, fmt())) ?? props.id : undefined}
    >
      <Show when={stickyParent() ? macro()?.kind ?? "outline" : false} keyed><StickyAncestor id={props.id} raw={macro()?.kind === "embed" ? macro()!.inner.slice("embed ".length) : node().raw} /></Show>
      {commentPresentation()?.quote}
      {commentPresentation()?.header}
      <div
        class="block-main"
        ref={(el) => {
          mainEl = el; registerOutlineBlankZone(el);
          // GH #501: touch swipes on the row while a touch input exists, following
          // it if it appears or goes away (src/actions/blockSwipe.ts).
          followBlockSwipe(el, { position, editorId: props.id, editing, readOnly: blockPageReadOnly });
        }}
        classList={{
          // Heading level on the row so the bullet column can match the (taller)
          // heading line box and the bullet stays centered on the first line. While
          // editing, apply the same offset only when the hidden-props-stripped editor
          // value is still a single line; multi-line heading blocks edit at body size in the textarea. The CM6
          // editor sizes the first line whatever follows it.
          [`bullet-h${headingLevel()}`]: headingLevel() != null && (!editing() || cm6EditorEnabled() || editorIsUniline()),
          "drop-before": dropInd()?.id === props.id && dropInd()?.position === "before",
          "drop-after": dropInd()?.id === props.id && dropInd()?.position === "after",
          "drop-child": dropInd()?.id === props.id && dropInd()?.position === "child",
          dragging: dragId() === props.id,
          selected: isSelected(props.id),
          // Marks the row being edited; drives dim-mode's active-block spotlight.
          editing: editing(),
          "seen-changed": seenRow.changed(),
        }}
        onContextMenu={(e) => {
          // GH #726: a nested result/embed row owns its menu (contextMenuPolicy).
          if (!opensRowContextMenu(e.target, mainEl)) return;
          e.preventDefault();
          openContextMenu(e.clientX, e.clientY, position().id, foldRow);
        }}
      >
        <Show when={!blockEmbedHost() && !bulletless()}>
        <div class="block-controls" data-sticky-row={macro()?.kind === "embed" ? "" : undefined}>
          <span
            class="collapse-toggle"
            classList={{ "has-children": hasFoldableBody() }}
            onClick={() => { if (hasFoldableBody()) setFolds([copy()], !collapsed(), "collapse"); }}
          >
            <Show when={hasFoldableBody()}>
              <svg viewBox="0 0 24 24" class="triangle">
                <path d="M8 5l8 7-8 7z" />
              </svg>
            </Show>
          </span>
          <BlockBullet id={props.id} owner={position().id} closed={hasFoldableBody() && collapsed()}
            order={orderMarker()} open={() => bulletOpen ? bulletOpen(props.id) : open(props.id)} />
        </div>
        </Show>

        <div
          ref={el => noteInstanceOwner(el, instanceId)}
          class="block-content-wrapper"
          classList={{ "read-only": readOnly() }}
          title={authorTinted() && !editing() ? translate("comment-written-by", { author: author()! }) : undefined}
          onMouseDown={(e) => {
            // Mousedown anywhere in the row (not on a link/chip) arms the same
            // click-or-drag gesture as block content. Read-only org pages don't edit.
            if (!editing() && !readOnly() && takeTextPress(e, "row-padding"))
              beginEditGesture(e, props.id, macro() ? null : drawingOf(e.currentTarget.querySelector(".block-content")!, node().raw, fmt(), undefined, 0, drawn().length).press(e), instanceId, !macro());
          }}
        >
          <Show
            when={editing() ? node() : undefined} keyed
            fallback={
              <QuoteHighlightProvider parentId={props.id} format={fmt()} when={node().children.length > 0} comments={commentChildren} coverage={quoteCoverage()}>
                {() => <Rendered
                  id={props.id}
                  node={node}
                  fmt={fmt}
                  facets={blockFacets}
                  headingLevel={headingLevel}
                  macro={macro}
                  drawn={drawn}
                  owner={instanceId}
                  refCountBadge={[
                    authorChip(),
                    <BlockRefCountBadge id={props.id} hidden={props.hideRefCount} open={showRefs()} toggle={() => setShowRefs((v) => !v)} />,
                  ]}
                />}
              </QuoteHighlightProvider>
            }
          >
            <div class="authored-editor">{/* @once */ authorChip()}<Editor id={props.id} propertySession={propertySession} /></div>
          </Show>
        </div>
        <Show when={node().children.length > 0}><MarginMarker parentId={props.id} comments={marginComments()} source={commentChildren} coverage={quoteCoverage()} />
        <CommentBelowChip id={props.id} collapsed={collapsed() && !props.forceExpanded && !bulletless()} expand={() => setFolds([copy()], false, "collapse")} /></Show>
      </div>
      <SeenRemoved first={props.id} />
      <Show when={showRefs()}>
        <div class="block-references">
          <BlockReferences id={props.id} />
        </div>
      </Show>
      <Show when={(hasChildren() || sheet().view === "grid" || sheet().view === "table" || sheet().view === "board") && (props.forceExpanded || !collapsed())}>
        <Switch>
          <Match when={sheet().view === "grid"}>
            <SheetContainer>
              <SheetGrid id={props.id} />
            </SheetContainer>
          </Match>
          <Match when={sheet().view === "table"}>
            <SheetContainer>
              <SheetTable ownerId={props.id} rowSource="children" />
            </SheetContainer>
          </Match>
          <Match when={sheet().view === "board"}>
            <SheetContainer>
              <SheetBoard ownerId={props.id} rowSource="children" groupBy={sheet().groupBy} />
            </SheetContainer>
          </Match>
          <Match when={true}>
            <div class="block-children-container" ref={registerOutlineBlankZone}>
              <CollapseAllBorder id={props.id} view={collapseSurface} copyOf={sharedCopies} />
              <div class="block-children" ref={registerOutlineBlankZone}>
                <For {...blockListProps(outlineChildren, (id, neighbours) => <Block id={id} authorNeighbors={neighbours} />,
                  { head: props.id, index: commentIndex, after: () => { const sides = props.authorNeighbors?.(); return sides?.results ? undefined : sides?.next ?? sides?.after; } })} />
              </div>
            </div>
          </Match>
        </Switch>
      </Show>
      {commentPresentation()?.composer}
      <SeenRemoved after={props.id} />
    </div>
  );
}

/** The one block a zoom or a sidebar card shows. It opens showing its children whatever its page says, and folds in this
 *  view only (GH #358, #1089); the blocks under it keep the page's folds. `outline`: the caller's, where it needs it too. */
export function RootBlock(props: { id: string; main?: boolean; outline?: { view: FoldView; scope: OutlineScope } }): JSX.Element {
  const { CommentSurface } = slots();
  const outline = props.outline ?? createOutlineOwner({ surface: useContext(SurfaceContext), root: () => props.id });
  return (
    <CollapseSurfaceContext.Provider value={outline.view}><OutlineScopeContext.Provider value={outline.scope}>
      <CommentSurface main={props.main} page={loadedPage(docNode(props.id)?.page ?? "")} roots={[props.id]}><Block id={props.id} /></CommentSurface>
    </OutlineScopeContext.Provider></CollapseSurfaceContext.Provider>
  );
}
