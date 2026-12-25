import { t } from "../i18n";
// Rendering of a BlockDto tree (read-only text; a task checkbox ticks the source block, GH #518). Shared by Linked References, query
// results, and embeds. Mirrors the rendered (non-editing) block look.
// Visits at most 64 ancestor levels per branch and shows a message below that;
// cost is O(rendered blocks), bounded by the supplied result tree.

import { For, Show, createMemo, createSignal, onCleanup, type JSX } from "solid-js";
import type { BlockDto, Format } from "../types";
import { pageProperties } from "./block";
import { effectiveHeadingLevel, facetsFromDto, renderedProperties, storedAuthorOf } from "../text";
import { taskCheckboxState } from "../markers";
import { OpeningText } from "./OpeningText";
import { AstBody } from "./body";
import { QueryLocationContext, queryBlockLocation, queryPageLocation } from "./queryLocation";
import { BlockRenderBoundary } from "./BlockRenderBoundary";
import { blockWritable, formatForPage, node as docNode, resolveBlockRef, setCollapsed, startEditing } from "../document";
import { loadSourcePage } from "../sourcePage";
import { graphOwner } from "../owned";
import { linkAuxClick, linkMouseDown, open, whereOf, type OpenTarget } from "../navigation";
import { authored, fromRow } from "../names";
import { PagePropertyValue } from "./PagePropertyValue";
import { PropertyKey, visiblePageProperties } from "./PropertyKey";
import { PropertyRows } from "./PropertyRows";
import { instanceOwnerOf, renderedClickOffset } from "./renderedSelection";
import { slots } from "./slots";
import { inspectBeginQuery } from "./beginQuery";
import { SourceTaskCheckbox } from "./SourceTaskCheckbox";
import { copyIn, folded as copyFolded, takeTextPress } from "../actions";
import { CalGlyph } from "./blockParts";
import { BulletTooltip } from "./BlockBullet";
import { blockDirAttr } from "../text";
import { noteLayoutDirAttr } from "../prefs/state";
import { annotationInfo } from "../document";
import { AnnotationBody } from "./AnnotationBody";
import { visibleBody } from "./block";
import { MeasuredContentWindow } from "./MeasuredContentWindow";
import { createBulletHistory } from "../seen/bulletHistory";

const MAX_REF_BLOCK_DEPTH = 64;
type CopyPress = (block: BlockDto, openIn: (row: Element) => void) => void;

// `page`/`pageKind` (where these blocks live) are threaded through so a
// shift-click can open the block live in the sidebar.
export function RefBlocks(props: {
  blocks: BlockDto[];
  page?: string;
  pageKind?: "journal" | "page";
  /** Exact source file for callers that open a path-bearing result. */
  path?: string;
  sourceFormat?: Format | null;
  /** The page clock when these blocks were read. */
  readAt: number;
  depth?: number;
  /** GH #486: a click on a page-property row edits that page's properties
   *  (the caller owns the source page's edit path). Absent: read-only row. */
  onEditPageProperties?: (event: MouseEvent) => void;
  onEditPreamble?: () => void;
  /** A text press on an ordinary row, which has no editor. `openIn` starts the edit at the
   *  pressed caret in the live row (`.ls-block`) of the same block. The browser keeps the press. */
  onPress?: CopyPress;
  readOnly?: boolean;
  /** Hover previews share the source's fold (GH #748). Unwritable or missing
   *  sources retain a local fold. Text remains read-only. */
  pageBody?: boolean;
  /** An embed's fallback copy preserves folds without writing the source. */
  localFolds?: boolean;
  onOpenBlock?: (id: string) => void;
}): JSX.Element {
  const format = createMemo(() => props.sourceFormat === undefined
    ? formatForPage(props.page, props.pageKind, props.path)
    : props.sourceFormat);
  return <RefBlocksAtDepth {...props} sourceFormat={format()} treeDepth={1} />;
}

function RefBlocksAtDepth(props: {
  blocks: BlockDto[];
  page?: string;
  pageKind?: "journal" | "page";
  path?: string;
  sourceFormat: Format | null;
  readAt: number;
  depth?: number;
  onEditPageProperties?: (event: MouseEvent) => void;
  onEditPreamble?: () => void;
  onPress?: CopyPress;
  readOnly?: boolean;
  pageBody?: boolean;
  localFolds?: boolean;
  onOpenBlock?: (id: string) => void;
  treeDepth: number;
}): JSX.Element {
  return (
    <For each={props.blocks}>
      {(b) => (
        <RefBlock
          block={b}
          page={props.page}
          pageKind={props.pageKind}
          path={props.path}
          sourceFormat={props.sourceFormat}
          readAt={props.readAt}
          onEditPageProperties={props.onEditPageProperties}
          onEditPreamble={props.onEditPreamble}
          onPress={props.onPress}
          readOnly={props.readOnly}
          pageBody={props.pageBody}
          localFolds={props.localFolds}
          onOpenBlock={props.onOpenBlock}
          depth={props.depth ?? b.breadcrumb?.length ?? 0}
          treeDepth={props.treeDepth}
        />
      )}
    </For>
  );
}

function RefBlock(props: {
  block: BlockDto;
  readAt: number;
  page?: string;
  pageKind?: "journal" | "page";
  path?: string;
  sourceFormat: Format | null;
  onEditPageProperties?: (event: MouseEvent) => void;
  onEditPreamble?: () => void;
  onPress?: CopyPress;
  readOnly?: boolean;
  pageBody?: boolean;
  localFolds?: boolean;
  onOpenBlock?: (id: string) => void;
  depth: number;
  treeDepth: number;
}): JSX.Element {
  // Header facts stay on the DTO's shipped fields (audit P3): no facet parse.
  // M-19: the body shares AstBody with Block, so fences and dates match the
  // live row. Measured: no slower on the normal path; slower only while a
  // source page cannot be read (D-20261023-VC, tine-agents evidence/m19-wave4).
  // A preamble row is opening text (D-20261119-PG): no task, heading, date or
  // property chrome; `OpeningText` shows its later groups as written.
  const facets = createMemo(() => facetsFromDto(props.block.page_preamble ? {} : props.block));
  const headingLevel = createMemo(() => effectiveHeadingLevel(facets(), props.depth));
  const annotation = () => annotationInfo(facets().properties);
  // Chosen once per row: a row's preamble flag is its DTO's.
  const body = (format: Format) => props.block.page_preamble
    ? <OpeningText raw={props.block.raw} format={format}
        pageKey={queryPageLocation(props.pageKind, props.page)} />
    : <QueryLocationContext.Provider value={queryBlockLocation(props.block.id)}>
        <AstBody raw={props.block.raw} format={format} headingLevel={headingLevel()} />
      </QueryLocationContext.Provider>;
  const beginQuery = createMemo(() =>
    props.sourceFormat && !props.readOnly
      ? inspectBeginQuery(props.block.raw, props.sourceFormat)
      : null
  );
  const properties = createMemo(() =>
    props.sourceFormat && props.block.page_property ? visiblePageProperties(pageProperties(props.block.raw, props.sourceFormat)) : []
  );
  const propertyChunks = createMemo(() => {
    const rows = properties();
    if (rows.length <= 80) return [rows];
    return Array.from({ length: Math.ceil(rows.length / 16) }, (_, i) => rows.slice(i * 16, (i + 1) * 16));
  });
  const propertyRows = (rows: readonly [string, string][], format: Format) => <For each={rows}>
    {([key, value], i) => <>
      <Show when={i() > 0}><br /></Show>
      <span class="page-property-reference-row">
        <span class="prop-key"><PropertyKey name={key} /></span>{": "}
        <span class="prop-value"><PagePropertyValue propertyKey={key} value={value} format={format}
          page={{ kind: props.pageKind, name: props.page }} /></span>
      </span>
    </>}
  </For>;
  const [localFold, setLocalFold] = createSignal<boolean>();
  const hasKids = () => props.block.children.length > 0;
  const refTarget = () => ({
    uuid: authored(props.block).external,
    page: props.page ?? "",
    pageKind: (props.pageKind ?? "page") as "journal" | "page",
    ...(props.path ? { path: props.path } : {}),
  });
  const sourceId = createMemo(() => props.pageBody && !props.localFolds && props.page ? resolveBlockRef(refTarget()) : null);
  let bullet!: HTMLSpanElement;
  const history = createBulletHistory(() => props.block.page_property || props.block.page_preamble ? null : resolveBlockRef(refTarget()),
    () => props.block.page_property ? t("macro-ref-blocks-page-property-reference") : t("macro-ref-blocks-shift-click-sidebar-ctrl-cmd-click-or-middle-click-new"));
  const home = (id: string | null) => {
    const source = id ? docNode(id) : undefined;
    const stored = source ? copyFolded(copyIn(null, source.id)) : props.block.collapsed;
    return id && blockWritable(id)
      ? { source: id, value: stored }
      : { source: null, value: localFold() ?? stored };
  };
  const folded = () => !!props.pageBody && hasKids() && home(sourceId()).value;
  let alive = true;
  let folding = false;
  onCleanup(() => { alive = false; });
  const toggleFold = async () => {
    if (!hasKids() || folding) return;
    const next = !folded();
    if (props.localFolds) { setLocalFold(next); return; }
    const ref = refTarget();
    const owner = graphOwner(() => alive);
    folding = true;
    try {
      // Same admission and identity resolution as reference-row edits. Never
      // load a preview DTO (which may be capped) as a whole source document.
      const loaded = ref.page && await loadSourcePage(ref, "The source fold was not changed.");
      if (!owner()) return;
      const id = home(loaded ? resolveBlockRef(ref) : null).source;
      if (id) {
        setLocalFold(undefined);
        setCollapsed(id, next); // ordinary undo and guarded save path
      } else setLocalFold(next);
    } catch {
      if (owner()) setLocalFold(next);
    } finally { folding = false; }
  };
  // A preamble row (CM step 2 batch 8) is the source page's prose before its
  // first block: no outline identity until the page promotes it (GH #85), so
  // every gesture that would open the block opens its page. A tab or the other
  // pane opens it by name (no path); here and the sidebar keep the path.
  const openRefRoute = (where: "background" | "pane"): void => {
    const t = refTarget();
    open(fromRow({ name: t.page, pageKind: t.pageKind, ...(props.block.page_preamble ? {} : { block: t.uuid }) }), where);
  };
  const pageTarget = (): OpenTarget => {
    const t = refTarget();
    return fromRow({ name: t.page, pageKind: t.pageKind, path: t.path });
  };
  return (
    <div
      class="ls-block ref-block"
      dir={noteLayoutDirAttr()}
      data-block-id={props.block.id}
      data-block-ref={authored(props.block).external}
      data-find-folded={folded() ? "" : undefined}
      data-author={storedAuthorOf(facets().properties) ?? undefined}
      classList={{ "page-property-reference": !!props.block.page_property, collapsed: folded() }}
    >
      <div class="block-main" classList={{ [`bullet-h${headingLevel()}`]: headingLevel() != null }}>
        <div class="block-controls">
          <Show when={props.pageBody}>
            <span
              class="collapse-toggle"
              classList={{ "has-children": hasKids() }}
              onClick={(e) => { e.stopPropagation(); void toggleFold(); }}
            >
              <Show when={hasKids()}>
                <svg viewBox="0 0 24 24" class="triangle"><path d="M8 5l8 7-8 7z" /></svg>
              </Show>
            </span>
          </Show>
          <span
            ref={bullet}
            class="bullet-container"
            classList={{ "bullet-closed": folded() }}
            title={history.nativeTitle()} onMouseEnter={history.enter} onMouseLeave={history.leave}
            onMouseDown={(e) => {
              // GH #207's other half: suppress shift-range selection and
              // middle-button autoscroll / PRIMARY-paste for the gestures this
              // bullet answers.
              if (!props.block.page_property) linkMouseDown(e);
            }}
            onClick={(e) => {
              if (props.block.page_property) return;
              // Sibling of the live outline's bullet (GH #456): the same one
              // decision, same destinations, minus the in-place zoom, which a
              // read-only reference has no equivalent of, so a plain click keeps
              // doing nothing.
              const where = whereOf(e);
              if (props.block.page_preamble && (where === "sidebar" || (where === "here" && props.onOpenBlock))) {
                e.stopPropagation();
                open(pageTarget(), where);
                return;
              }
              if (where === "here") {
                if (props.onOpenBlock) { e.stopPropagation(); props.onOpenBlock(authored(props.block).external); }
                return;
              }
              e.stopPropagation();
              if (where === "sidebar") open({ ...pageTarget(), block: refTarget().uuid }, "sidebar");
              else openRefRoute(where);
            }}
            onAuxClick={(e) => {
              if (props.block.page_property) return;
              if (linkAuxClick(e, () => openRefRoute("background"))) e.stopPropagation();
            }}
          >
            <span class="bullet" />
            <Show when={history.visible()}><BulletTooltip at={bullet} text={history.text()} /></Show>
          </span>
        </div>
        <div class="block-content-wrapper" onMouseDown={(event) => {
          const { block, sourceFormat: format, onPress } = props;
          if (!onPress || block.page_property || block.page_preamble || !takeTextPress(event, "copy")) return;
          const content = event.currentTarget.querySelector<HTMLElement>(".block-content");
          const offset = (content && format ? renderedClickOffset(content, block.raw, format, event) : null) ?? block.raw.length;
          onPress(block, row => {
            const owner = instanceOwnerOf(row);
            if (owner) startEditing(block.id, offset, owner);
          });
        }}>
          <BlockRenderBoundary raw={props.block.raw} onOpen={() => {
              if (props.block.page_preamble) open(pageTarget());
              else if (props.onOpenBlock) props.onOpenBlock(authored(props.block).external);
              else openRefRoute("background");
            }}>
          <div
            class="block-content"
            dir={props.sourceFormat ? blockDirAttr(props.block.raw, props.sourceFormat) : undefined}
            classList={{ done: facets().done, [`heading h${headingLevel() ?? ""}`]: !!props.sourceFormat && headingLevel() != null }}
            onClick={(event) => {
              const edit = (props.block.page_preamble && props.onEditPreamble)
                || (props.block.page_property && props.onEditPageProperties);
              if (!edit || !takeTextPress(event, "opening")) return;
              event.stopPropagation();
              edit(event);
            }}
          >
            <Show when={!props.readOnly && taskCheckboxState(facets().marker) !== null && !props.block.page_property}>
              {/* GH #518: ticks the SOURCE block through its own checkbox path
                  (OG block-checkbox on a referenced block). */}
              <SourceTaskCheckbox marker={facets().marker} target={refTarget}
                result={{ id: props.block.id, page: props.page ?? "", kind: props.pageKind, path: props.path, dto: props.block, readAt: props.readAt }} />{" "}
            </Show>
            <Show when={props.sourceFormat && facets().marker}>
              <span class={`block-marker marker-${facets().marker?.toLowerCase()}`}>
                {facets().marker}
              </span>{" "}
            </Show>
            <Show when={props.sourceFormat && facets().priority}>
              <span class={`block-priority priority-${facets().priority}`}>[#{facets().priority}]</span>{" "}
            </Show>
            <Show when={props.sourceFormat} fallback={props.block.raw}>
              {format => <>
                <Show
                  when={props.block.page_property}
                  fallback={
                    <Show when={!props.block.page_preamble && beginQuery()} fallback={
                      <Show when={annotation()?.areaImage} fallback={body(format())}>
                        <AnnotationBody page={props.page ?? ""} highlightId={authored(props.block).external}
                          color={annotation()!.color} hlPage={annotation()!.hlPage} areaImage={annotation()!.areaImage}
                          line={visibleBody(props.block.raw, format()).join("\n")} format={format()} />
                      </Show>
                    }>
                      {(match) => { const { BeginQuery } = slots(); return <BeginQuery match={match()} currentPage={props.page} findHost={props.block.id} />; }}
                    </Show>
                  }
                >
                  <For each={propertyChunks()}>{(rows, index) =>
                    <Show when={properties().length > 80} fallback={propertyRows(rows, format())}>
                      <MeasuredContentWindow heightKey={`properties:${props.block.id}:${index()}`} estimate={rows.length * 30}>{propertyRows(rows, format())}</MeasuredContentWindow>
                    </Show>
                  }</For>
                </Show>
                <Show when={!props.block.page_property && !props.block.page_preamble}>
                  <PropertyRows entries={renderedProperties(props.block.raw, format())} format={format()} blockId={props.block.id} />
                </Show>
              </>}
            </Show>
            <Show when={props.sourceFormat && facets().scheduled}>
              <span class="date-chip scheduled"><CalGlyph /> {facets().scheduled}</span>
            </Show>
            <Show when={props.sourceFormat && facets().deadline}>
              <span class="date-chip deadline"><CalGlyph /> {facets().deadline}</span>
            </Show>
          </div>
          </BlockRenderBoundary>
        </div>
      </div>
      <Show when={props.block.children.length && props.treeDepth < MAX_REF_BLOCK_DEPTH && !folded()}>
        <div class="block-children-container">
          <div class="block-children">
            <RefBlocksAtDepth blocks={props.block.children} page={props.page} pageKind={props.pageKind} path={props.path}
              sourceFormat={props.sourceFormat}
              readAt={props.readAt}
              onEditPageProperties={props.onEditPageProperties}
              onEditPreamble={props.onEditPreamble}
              onPress={props.onPress}
              readOnly={props.readOnly} pageBody={props.pageBody} localFolds={props.localFolds} onOpenBlock={props.onOpenBlock}
              depth={props.depth + 1} treeDepth={props.treeDepth + 1} />
          </div>
        </div>
      </Show>
      <Show when={props.block.children.length && props.treeDepth >= MAX_REF_BLOCK_DEPTH && !folded()}>
        <div class="ref-block-depth-warning">{t("macro-ref-blocks-more-nested-blocks-are-available-on-the-page")}</div>
      </Show>
    </div>
  );
}
