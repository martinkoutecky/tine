import { selectedJournalDay } from "../document";
import { msg, t } from "../i18n";
import { isRtlContext } from "../base/dom";
import { createPeekBridge } from "./peekBridge";
import { previewsEnabled, resolveMediaEditorCommand } from "../prefs/state";
import { labelText, nestedRef, codeFences, isQueryMacroName, queryMacroExtentAtSpan, type MacroExtent } from "../text";
import { isFavoriteBlock, isFavoritesPage } from "../favorites";
// Inline markdown -> Solid components. Produces real interactive DOM (clickable
// [[links]] and #tags), not an innerHTML string. Used to render a block when it
// is not being edited.

import { createExpansionGate, expandTemplate, templateExpansionSize, MACRO_EXPANSION_LIMIT_LABEL } from "../text/expansionBudget";
export { expandTemplate } from "../text/expansionBudget";
import { leadingMarker, matchLeadingMarker } from "../markers";
import { For, Show, createEffect, createRenderEffect, createMemo, createResource, createSignal, onCleanup, useContext, type JSX } from "solid-js";
import { Dynamic } from "solid-js/web";
import { isPdfTarget } from "../media";
import { linkAuxClick, linkMouseDown, open, whereOf, openJournalDay, PaneContext, openOutboundLink, reportLinkOpenFailure } from "../navigation";
import { showBrackets, openWrittenContextMenu, openPageContextMenu, openBlockRefContextMenu, openLightbox, setAudioPlayer } from "../ui";
import { PageReferenceLabel } from "./PageReferenceLabel";
import { graphEpoch, graphMeta } from "../graphSession";
import { changed, changedAny, pageChangeKey } from "../changeKeys";
import { pushToast } from "../toasts";
import { outboundAnchorAttrs } from "./ExternalLink";
import {
  anchorDecision, filePathUrl, isSchemeLess, localTarget, mediaSource, webFileName, webUrlPrefix, type MediaSource,
} from "../names";
import { copyImageFromSrc } from "../copyImage";
import { parseBlock, parserReady } from "../text/parse";
import { mime_from_path } from "../interface/wasm/lsdoc_wasm";
import type { Inline, MacroInline, TimestampInline, EmailValue, Format, Span } from "../text/ast";
import { inlineRun, type Paint, shownInline, timestampText } from "./renderedText";
import { EmojiText } from "./emoji";
import { renderRawHtml, renderSanitizedHtml } from "./rawHtml";
export { renderRawHtml, renderSanitizedHtml } from "./rawHtml";
import { missingPageCue, PageRefCue } from "./PageRefCue";
import { describeWritten, fromRow, isGuide, resolveGuideLinkName } from "../names";
import { pageIdentityKey } from "../pageIdentity";
import { pageIcon } from "../pageIconBatch";
import { PageIcon } from "./PageIcon";
import { FOREIGN_SOURCE_ATTR, coarseSpanAttrs, literalSpanAttrs, utf8ByteToUtf16Offset, type SpanDomAttrs } from "./spans";
import { slots } from "./slots";
import { BodySourceContext, sourceText, type SourceText } from "./shown";
import { renderPlain, renderQuotedPlain } from "./plainText";
import { literalBlockOfLine } from "../text";
import { visibleBody } from "./block";
import { parseImageMetaBrace } from "./imageMeta";
import { AstBody } from "./body";
import { previewItems as itemsOf, type InlineLook } from "./previewItems";
import { backend, isQuickShareViewer, readOr } from "../interface";
import { captureBinding } from "../binding";
import { bindingOwner, graphOwner, readOwned, writeOwned } from "../owned";
import { acquireAssetBlob, acquireCachedAssetBlob, assetVersion } from "../assetCache";
import { mediaEditorForAsset } from "../mediaEditors";
import { acquireMediaBlobFallback, type MediaBlobLease } from "../mediaBlobFallback";
import { refreshAssetOnReturn } from "../assetRefresh";
import { ShareMedia } from "../quickShare/ShareMedia";
import { CopyButton } from "./CopyButton";
export { CopyButton } from "./CopyButton";
import { isMobilePlatform } from "../nativeChrome";
import { touchPrimary } from "../inputCapability";
import { blockRefTarget, resolveBlockBatched } from "../resolveBatch";
import { SourceTaskCheckbox } from "./SourceTaskCheckbox";
import { blockRef, setRaw, flushPage, formatForPage, formatForBlock, isBlockRefUuid, node as docNode, pageHeaderProperties } from "../document";
import { builtin_macro, nested_reference_ranges } from "../interface/wasm/lsdoc_wasm.js";
import { EmbedMacro, Invocation } from "./EmbedMacro";
import { VideoMacro, TweetMacro, YoutubeTimestamp, ClozeMacro, ZoteroMacro } from "./MediaMacros";
import { PeekPopup, PeekContext, capBlockTree } from "./PeekPopup";
import { annotationInfoForBlock } from "../document";
import { createLongPress, isLongPressContextMenu, shouldOpenTextContextMenu } from "../actions";
import { hiccupToHtml } from "./hiccup";
import { LinkDepthContext, MAX_DEPTH_OF_LINKS } from "./linkDepth";
import { fileUrlTitle } from "./ExternalLink";
import { ExternalPdfLink } from "./ExternalPdfLink";
import { PdfAssetLink } from "./PdfAssetLink";
import { RelativeFileLink } from "./RelativeFileLinkView";
import { galleryFor } from "../imageGallery";
import { queryItems } from "./queryItems";
import { QueryLocationContext, queryBlockLocation } from "./queryLocation";
import { windowOf } from "../windowRealm";
import { createGraphResource } from "../graphResource";

// ===========================================================================
// AST renderer (lsdoc). Renders an `Inline[]` produced by the Rust parser to
// interactive DOM — the replacement for the parseInline → renderSeg path.
// Reuses every component above (EmojiText, MathView, BlockRefView, AssetImage,
// MediaEmbed, the macros). See subagent-tasks/notes/ast-render-contract.md.
// ===========================================================================

// Shared `{{macro}}` dispatch, keyed off a reconstructed body string for built-ins.
// User macros get parser-supplied args from the AST path so quoted commas survive.
// `shown` is the macro as the text spells it, for one nothing stands in for.
// The query arm prefers the RAW source slice (`rawMacro`): mldoc splits macro
// arguments on commas and stops before the first `}`, so the AST body loses an
// options map's closing brace and a literal comma.
function renderMacroBody(raw: string, blockId?: string, userArgs?: string[], rawMacro?: MacroExtent, span?: Span, sourceOffset?: number, written?: Span, shown = () => `{{${raw}}}`): JSX.Element {
  const body = raw.trimStart();
  // A preview must not mount a live query editor through an inline macro.
  if (useContext(PeekContext) && (rawMacro || isQueryMacroName(body.split(" ", 1)[0]))) return <code>{shown()}</code>;
  if (rawMacro) { const { QueryMacro } = slots(); return <QueryMacro body={`${rawMacro.name} ${rawMacro.argument}`} blockId={blockId} sourceExtent={rawMacro} sourceRaw={blockId ? docNode(blockId)?.raw.slice(rawMacro.start, rawMacro.end) : undefined} />; }
  const um = /^(\S+)\s*([\s\S]*)$/.exec(body);
  const unknown = () => <span class="macro" {...(coarseSpanAttrs(span) ?? {})}>{shown()}</span>;
  if (!um) return unknown();
  const name = um[1];
  switch (builtin_macro(name)) {
    case "query": { const { QueryMacro } = slots(); return <QueryMacro body={body} blockId={blockId} sourceOffset={sourceOffset} />; }
    case "embed": return <EmbedMacro body={body} blockId={blockId} span={span} written={written} />;
    case "youtube-timestamp": return <YoutubeTimestamp body={body} />;
    case "video": return <VideoMacro body={body} />;
    case "tweet": return <TweetMacro body={body} />;
    case "img": {
      const target = localTarget({ text: userArgs?.[0] ?? "" }, "img-macro");
      return drawImage(body, mediaSource(target.route), blockId);
    }
    case "cloze": return <ClozeMacro body={body} />;
    case "zotero": return <ZoteroMacro body={body} />;
    case "namespace": {
      const root = body.replace(/^namespace\s+/i, "").trim();
      if (!root) return unknown();
      const { NamespaceMacro } = slots();
      return <NamespaceMacro root={root} />;
    }
  }
  const args = userArgs ?? (um[2].trim() ? um[2].split(",").map((a) => a.trim()) : []);
  // Tracked: a `:macros` edit in config.edn re-renders the blocks on screen
  // (a config change refreshes graphMeta, not the page data).
  const template = createMemo(() => {
    const macros = graphMeta()?.macros;
    return macros && Object.prototype.hasOwnProperty.call(macros, name) ? macros[name] : undefined;
  });
  return (
    <Show when={template() !== undefined ? { text: template()! } : undefined} keyed fallback={unknown()}>
      {(macro) => <Invocation.Provider value={written}>
        <UserMacroView name={name} template={macro.text} args={args} blockId={blockId} sourceOffset={sourceOffset} />
      </Invocation.Provider>}
    </Show>
  );
}

const paint: Paint<{ blockId: string | undefined; spanMode: boolean; macroExpansion: boolean; format: Format | undefined; source: SourceText | undefined }> = {
  plain({ blockId, spanMode }, s) {
    const quoted = spanMode && blockId ? useContext(slots().QuoteHighlightContext) : null;
    // Reactive only under a parent that may hold comments: a comment added,
    // edited or removed re-marks this run without re-rendering the block.
    if (quoted && quoted.blockId === blockId) {
      return <>{renderQuotedPlain(s, quoted.ranges(), quoted.drew) ?? renderPlain(s.text, s.span, s.span_map, spanMode)}</>;
    }
    return renderPlain(s.text, s.span, s.span_map, spanMode);
  },
  literal: ({ spanMode }, s) => (
      <span class="inline-copy-wrap">
        <code class="inline-code" {...((spanMode ? literalSpanAttrs(s.text, s.span) : undefined) ?? {})}>{s.text}</code>
        <CopyButton text={s.text} title={t("render-copy-code")} class="copy-inline" />
      </span>
    ),
  br: ({ spanMode }, s) => <br {...((spanMode ? coarseSpanAttrs(s.span) : undefined) ?? {})} />,
  group({ blockId, spanMode, macroExpansion, format, source }, s, tag) {
    const inner = renderInlines(s.children, blockId, spanMode, macroExpansion, format, undefined, source);
    const attrs = (spanMode ? coarseSpanAttrs(s.span) : undefined) ?? {};
    switch (tag) {
      case "strong": return <strong {...attrs}>{inner}</strong>;
      case "em": return <em {...attrs}>{inner}</em>;
      case "del": return <del {...attrs}>{inner}</del>;
      case "mark": return <mark {...attrs}>{inner}</mark>;
      case "u": return <u {...attrs}>{inner}</u>;
      case "sub": return <sub {...attrs}>{inner}</sub>;
      case "sup": return <sup {...attrs}>{inner}</sup>;
    }
    return inner;
  },
  link: ({ blockId, spanMode, macroExpansion, format, source }, s) => drawFace(linkFace(s, format, spanMode, macroExpansion), blockId, spanMode, macroExpansion, format, source),
  nested_link({ blockId, spanMode }, s) {
    const label = <PageReferenceLabel>{nestedLabel(s.content, blockId)}</PageReferenceLabel>;
    return <PageRef origin="written" name={nestedRef([s])!.name} alias={label} blockId={blockId} spanAttrs={spanMode ? coarseSpanAttrs(s.span) : undefined} />;
  },
  target: ({ spanMode }, s) => <span class="org-target" {...((spanMode ? coarseSpanAttrs(s.span) : undefined) ?? {})}>{s.text}</span>,
  tag({ blockId, spanMode }, s) {
    const nested = nestedRef(s.children);
    const label = nested && nestedLabel(nested.content, blockId);
    return <PageRef origin="written" name={nested?.name ?? tagText(s)} alias={label}
      blockId={blockId} tag spanAttrs={spanMode ? coarseSpanAttrs(s.span) : undefined} />;
  },
  macro: ({ blockId, spanMode, macroExpansion, source }, s) => renderMacroBody(macroBody(s), blockId, s.args, macroExpansion ? undefined : rawQueryMacro(s, blockId),
      hostSpan(s, spanMode, macroExpansion), s.span?.[0], macroExpansion ? useContext(Invocation) : s.span, s.span && source && (() => source(s.span!))),
  latex: ({ spanMode }, s) => <MathView tex={s.body} display={s.mode === "Displayed"} spanAttrs={spanMode ? coarseSpanAttrs(s.span) : undefined} />,
  timestamp: (_, s) => renderTimestamp(s),
  fnref: ({ spanMode }, s) => <sup class="footnote-ref" {...((spanMode ? coarseSpanAttrs(s.span) : undefined) ?? {})}>{s.name}</sup>,
  inline_html: ({ spanMode }, s) => renderRawHtml(s.text, spanMode ? coarseSpanAttrs(s.span) : undefined),
  email: ({ spanMode }, s) => renderEmail(s.text, spanMode ? coarseSpanAttrs(s.span) : undefined),
  entity: ({ spanMode }, s) => spanMode && s.span ? <span {...(coarseSpanAttrs(s.span) ?? {})}>{s.unicode}</span> : <>{s.unicode}</>,
  hiccup({ spanMode }, s) {
    // OG 6e7afa8eb inserts direct inline Hiccup only after safe-read,
    // serialization, and sanitization
    // (src/main/frontend/components/block.cljs:1554-1562 and
    // src/main/frontend/components/block.cljs:1617-1621). Tine's bounded
    // transcriber is the safe-read equivalent.
    const html = hiccupToHtml(s.v);
    if (html !== null) return renderSanitizedHtml(html, spanMode ? coarseSpanAttrs(s.span) : undefined);
    return spanMode && s.span ? <span {...(coarseSpanAttrs(s.span) ?? {})}>{s.v}</span> : <>{s.v}</>;
  },
};

/** Render a parsed inline run (lsdoc `Inline[]`) to interactive DOM. */
export function renderInlines(
  inlines: Inline[],
  blockId?: string,
  spanMode = true,
  macroExpansion = false,
  format?: Format,
  sourceRaw?: string,
  source = sourceRaw === undefined ? useContext(BodySourceContext)?.source : sourceText(sourceRaw),
): JSX.Element {
  const context = { blockId, spanMode, macroExpansion, format, source };
  const draw = (s: Inline) => shownInline(s, null, paint, context);
  if (inlines.some((s) => s.k === "macro" && isQueryMacroName(s.name))) {
    const raw = sourceRaw ?? (blockId ? docNode(blockId)?.raw : undefined);
    if (raw !== undefined) return <For each={queryItems(raw, format)(inlines)}>{({ inline, extent }) => extent
      ? renderMacroBody(`${extent.name} ${extent.argument}`, blockId, undefined, extent)
      : draw(inline)}</For>;
  }
  return <For each={inlines}>{draw}</For>;
}

/** Parts of a nested reference are links this deep; deeper text belongs to the deepest link. */
const NESTED_PART_DEPTH = 8;

/** What `[[a [[b]] c]]` draws between its own brackets (also the title of the page it names): each inner part is a link
 *  to its own page. One `block_regions::nested_targets` scan per call. */
export function nestedLabel(content: string, blockId?: string, text: (run: string) => JSX.Element = run => run): JSX.Element {
  const bytes = new TextEncoder().encode(content), decoder = new TextDecoder();
  const parts: [number, number, string][] = JSON.parse(nested_reference_ranges(content, content, 0, bytes.length));
  parts.pop(); // the reference itself closes last
  parts.sort((a, b) => a[0] - b[0]);
  let next = 0;
  const draw = (from: number, to: number, depth: number): JSX.Element[] => {
    const out: JSX.Element[] = [];
    let at = from;
    while (next < parts.length && parts[next][0] < to) {
      const [start, end, name] = parts[next++];
      if (depth > NESTED_PART_DEPTH) continue;
      const label = draw(start + 2, end - 2, depth + 1);
      out.push(text(decoder.decode(bytes.subarray(at, start + 2))), <PageRef origin="written" part name={name} alias={label} blockId={blockId} />);
      at = end - 2;
    }
    out.push(text(decoder.decode(bytes.subarray(at, to))));
    return out;
  };
  return draw(2, bytes.length - 2, 1);
}

/** The token's source span in its host block's raw (GH #417 occurrence actions):
 *  none for text that is not the host's own source (a macro expansion, a label). */
function hostSpan(s: Inline, spanMode: boolean, macroExpansion: boolean): Span | undefined {
  return spanMode && !macroExpansion ? s.span : undefined;
}

function macroBody(s: MacroInline): string {
  return s.args.length ? `${s.name} ${s.args.join(", ")}` : s.name;
}

/** A query macro's raw source slice, anchored by the node's source offset, or
 *  undefined (no span, no owning block, or no exact extent there): the caller
 *  then falls back to the reconstructed body. Ported from master inline.tsx. */
function rawQueryMacro(s: MacroInline, blockId?: string): MacroExtent | undefined {
  if (!isQueryMacroName(s.name) || !blockId || s.span === undefined) return undefined;
  const raw = docNode(blockId)?.raw;
  if (raw === undefined) return undefined;
  const extent = queryMacroExtentAtSpan(raw, s.span);
  return extent ?? undefined;
}

const PEEK_BLOCK_CAP = 50;

// A `[[page]]` / `#tag` anchor — shared by page_ref links, bare refs, and #tags.
// `file`: carry the physical claimant path for the alias group's Related pages row (R13-C4).
type PageRefOrigin =
  | { origin: "written"; file?: never; day?: never }
  | { origin: "selected"; file?: never; day?: number }
  | { origin?: never; file: true; day?: never };

type PageRefProps = PageRefOrigin & { name: string; tag?: boolean; blockId?: string };

/** The page a reference names, the way to it, and its preview beside the text that `anchor` answers. */
function pageReference(props: PageRefProps, anchor: () => HTMLElement | undefined) {
  const pane = useContext(PaneContext);
  const insidePeek = useContext(PeekContext);
  const sourcePage = () => (props.blockId ? docNode(props.blockId)?.page : undefined);
  const targetName = () => resolveGuideLinkName(props.name, sourcePage());
  // The display uses `names.describeWritten`. A written gesture keeps the spelling until the host answers.
  const description = () => describeWritten(props.name, {
    file: props.file, day: props.day, tag: props.tag, sourcePage: sourcePage(),
  });
  const target = () => {
    const info = description();
    return fromRow({ name: info.name, pageKind: info.kind, ...(props.file && info.path ? { path: info.path } : {}) });
  };
  const missing = () => description().missing;
  const followTo = (where: ReturnType<typeof whereOf>) => {
    if (props.day !== undefined && where !== "sidebar") void openJournalDay(props.day, where, pane?.router, pane?.paneId);
    else open(target(), where, { source: pane?.paneId, written: props.origin === "written" ? targetName() : undefined });
  };

  // Hover peek (GH #40): after a short dwell, fetch the target page and show its
  // read-only RefBlocks tree in a portaled popup. The fetch is lazy and guarded:
  // guide pages and links already inside a peek never arm another preview.
  // The graph's `:ui/enable-tooltip?` switch (GH #824) is the one other condition: off,
  // nothing arms or fetches, on hover or by long press.
  const peek = createPeekBridge(() => insidePeek || isGuide(targetName()) || !previewsEnabled());
  const [previewPage, setPreviewPage] = createSignal<string>();
  const [previewResource] = createGraphResource(
    // Source-page revisions include descendant folds and full key releases.
    // An alias also follows the canonical page the backend answered with.
    () => (peek.open() && !isGuide(targetName()) ? `${targetName()}\0${changedAny([
      ...new Set([pageChangeKey(targetName()), pageChangeKey(previewPage() ?? targetName())]),
    ])}` : null),
    async () => {
      if (props.day !== undefined) {
        const answer = await readOwned(graphOwner(() => peek.open()), backend().journalDay(props.day));
        return answer.kind === "current" ? selectedJournalDay(answer.value)?.page ?? null : null;
      }
      const { name, kind } = description();
      const result = await readOwned(graphOwner(), props.origin === "written"
        ? backend().getPage(targetName()) : backend().getPage(name, kind));
      if (result.kind === "stale") return null;
      setPreviewPage(result.value?.name);
      return result.value;
    },
  );
  // A hover preview that cannot be fetched shows no popup; a rejection used to
  // throw out of this read and cost the whole page region.
  const preview = () => readOr(previewResource, undefined, "page peek");
  const capped = createMemo(() => capBlockTree(preview()?.blocks ?? [], PEEK_BLOCK_CAP));
  const Preview = () => (
    <Show when={peek.open() && preview()}>
      <PeekPopup
        anchor={anchor}
        title={<span class="peek-popup-title-name"><EmojiText text={preview()!.title || preview()!.name} /></span>}
        blocks={() => capped().blocks}
        page={preview()!.name}
        path={preview()!.id}
        pageKind={preview()!.kind}
        properties={pageHeaderProperties(preview()!)}
        format={preview()!.format} stamp={preview()!.stamp}
        truncatedCount={() => capped().truncated}
        onPointerEnter={peek.popupEnter}
        onPointerLeave={peek.popupLeave}
        onDismiss={peek.dismiss} onHold={peek.setHeld}
      />
    </Show>
  );
  return { targetName, missing, followTo, peek, Preview };
}

/** `part`: an inner part of a nested reference. It owns its click, middle click and menu; hover, hold and icon are the
 *  whole reference's. */
export function PageRef(props: PageRefProps & { alias?: JSX.Element; part?: boolean; spanAttrs?: SpanDomAttrs }): JSX.Element {
  let anchorEl: HTMLAnchorElement | undefined;
  const { targetName, missing, followTo, peek, Preview } = pageReference(props, () => anchorEl);
  // The referenced page's `icon::`, shown as a prefix like OG (and Tine's own page
  // title / namespace macro). Emoji route through EmojiText → Twemoji SVG, since
  // WebKitGTK paints color-emoji webfonts blank. Reactive + batched + cached per
  // graph; an icon-less graph costs one IPC and no re-render (see pageIconBatch).
  const icon = () => (isGuide(targetName()) ? null : pageIcon(targetName()));
  // GH #655: native mobile holds open the shared page preview. Reuse the
  // deliberate-hold recognizer and its compatibility-click ownership; desktop
  // right-click and touch on desktop still use the page context menu, and so
  // does a hold on a reference that does not preview (GH #824: switch off).
  const longPress = createLongPress(() => anchorEl);
  onCleanup(longPress.dispose);
  const follow = (e: MouseEvent) => {
    if (longPress.consumeClick(e)) {
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    e.stopPropagation();
    // Shared modified-click contract (navigation/index.ts, GH #283/#438); a guide link's Shift opens here.
    const where = whereOf(e, { allows: isGuide(targetName()) ? ["here", "background", "pane"] : undefined });
    followTo(where);
  };

  return (
    <>
      <PageRefCue
        ref={anchorEl}
        class={props.tag ? "tag" : "page-ref"}
        data-ref={pageIdentityKey(props.name)}
        missing={missing()}
        {...(props.spanAttrs ?? {})}
        // Suppress the browser defaults the destinations replace: shift-range
        // selection (GH #42) and middle-button autoscroll / PRIMARY paste (GH #207).
        onMouseDown={linkMouseDown}
        onClick={follow}
        {...(props.part ? {} : {
          onPointerEnter: peek.anchorEnter, onPointerLeave: peek.anchorLeave,
          onPointerDown: longPress.onPointerDown, onPointerMove: longPress.onPointerMove,
          onPointerUp: longPress.onPointerUp, onPointerCancel: longPress.onPointerCancel,
        })}
        onAuxClick={(e) => {
          if (e.button === 1) e.stopPropagation();
          linkAuxClick(e, () => followTo("background"));
        }}
        onContextMenu={(e) => {
          // A touch hold on a part is the whole reference's hold.
          if (!shouldOpenTextContextMenu(e) || (props.part && touchPrimary())) return;
          e.preventDefault();
          e.stopPropagation();
          if (touchPrimary() && isLongPressContextMenu(e) && peek.hold()) return;
          if (!isGuide(targetName())) {
            if (props.origin === "written") openWrittenContextMenu(e.clientX, e.clientY, targetName());
            else openPageContextMenu(e.clientX, e.clientY, targetName());
          }
        }}
      >
        <Show when={!props.part && icon()}>
          <span class="page-icon page-ref-icon"><PageIcon value={icon()!} name={targetName()} /></span>
        </Show>
        <Show when={props.tag} fallback={
          <Show when={props.alias} fallback={<PageReferenceLabel>{props.name}</PageReferenceLabel>}>
            {props.alias}
          </Show>
        }>
          #{props.alias ?? props.name}
        </Show>
      </PageRefCue>
      <Preview />
    </>
  );
}

function slot(owner: "macro" | "block-ref") {
  return (el: HTMLElement) => el.setAttribute(FOREIGN_SOURCE_ATTR, owner);
}

function linkFace(s: Extract<Inline, { k: "link" }>, format: Format | undefined, spanMode: boolean, macroExpansion: boolean) {
  const { url } = s, spanAttrs = spanMode ? coarseSpanAttrs(s.span) : undefined;
  const label = s.label?.length ? s.label : undefined;
  const flat = () => label && labelText(label, "drawn");
  if (url.type === "block_ref") {
    return { kind: "ref", owner: slot("block-ref"), id: url.v, spanAttrs, span: hostSpan(s, spanMode, macroExpansion),
      bind: referenceBody(flat()) } as const;
  }
  if (url.type === "page_ref" && format !== "org") {
    return { kind: "page", name: url.v, label, spanAttrs } as const;
  }
  const orgBare = url.type === "page_ref" && format === "org";
  const origin = orgBare ? "org-bare" : format === "org" ? "org-link" : s.image ? "md-embed" : "md-link";
  const desktopPdf = (s.image || format === "org") && !isMobilePlatform && !isQuickShareViewer();
  const root = desktopPdf ? (graphMeta()?.root ?? "") : "";
  const { dest, decision, route, pdf } = localTarget({ url, full: s.full }, origin, root);
  if (route.kind === "page_ref") return { kind: "page", name: route.name, label, spanAttrs } as const;
  if (orgBare && route.kind === "drive") return { kind: "page", name: url.v, label, spanAttrs } as const;
  if (route.kind === "refused_malformed") return { kind: "refused", dest, label, spanAttrs } as const;
  const relative = isSchemeLess(decision);
  const web = decision === "web";
  const token: MediaToken = { full: s.full, metadata: s.metadata, span: spanMode ? s.span : undefined };
  const source = mediaSource(route);
  const assetTarget = source?.asset ?? null;
  if (orgBare && (relative || web)) {
    return { kind: "image", props: { source, alt: "", token, spanAttrs } } as const;
  }
  const file = route.kind === "graph_file" || route.kind === "outside_file" || route.kind === "drive" ? route : null;
  if (isQuickShareViewer() && (assetTarget !== null || file !== null)) return { kind: "share", dest } as const;
  if (desktopPdf && pdf?.kind === "outside_reader" && pdf.path) {
    const readerDest = route.kind === "file_url" ? dest : filePathUrl(pdf.path);
    return { kind: "externalPdf", props: { dest: readerDest, path: pdf.path, label: flat() ?? pdf.path.split("/").pop()!, spanAttrs } } as const;
  }
  if (pdf && (pdf.kind === "asset_reader" || (pdf.fallback !== null && s.image))) {
    const name = pdf.kind === "asset_reader" ? pdf.name : pdf.fallback;
    return { kind: "pdf", props: { name, page: pdf.page, fallback: pdf.label ?? "", label: flat(), spanAttrs } } as const;
  }
  // Logseq auto-embeds bare web URLs, leaving labelled links alone.
  const bareWeb = web && webUrlPrefix(s.full.trimStart());
  if ((s.image && (relative || web)) || bareWeb) {
    const path = assetTarget ?? ("path" in route ? route.path : "");
    const mime = mime_from_path(path);
    const { width, height } = parseImageMetaBrace(s.metadata);
    const alt = () => s.image ? flat() ?? "" : "";
    if (mime.startsWith("video/") || mime.startsWith("audio/"))
      return { kind: "media", dest, props: { source, kind: mime.startsWith("video/") ? "video" : "audio", alt: source ? alt() : path.split("/").pop(), width, token, spanAttrs } } as const;
    if (mime.startsWith("image/") || (s.image && !isPdfTarget(path || dest)))
      return { kind: "image", props: { source, alt: alt(), width, height, token, spanAttrs } } as const;
  }
  return { kind: "anchor", file, dest, decision, assetTarget, label, spanAttrs } as const;
}

function referenceBody(alias?: string) {
  return (raw: () => string | undefined, format: () => Format) => {
    if (alias !== undefined) {
      const lines = [alias];
      return { target: false, lines: () => lines, marker: () => null, code: () => false };
    }
    return {
      target: true,
      lines: () => { const text = raw(); return text ? visibleBody(text, format()) : undefined; },
      marker: () => { const text = raw(); return text ? leadingMarker(text, format()) : null; },
      code: () => codeFences(raw() ?? "", format()).some(f => f.closed),
    };
  };
}

type Face = ReturnType<typeof linkFace>;
function drawFace(face: Face, blockId: string | undefined, spanMode: boolean, macroExpansion: boolean, format?: Format, source?: SourceText): JSX.Element {
  const rich = (xs: Inline[]) => renderInlines(xs, blockId, spanMode, macroExpansion, format, undefined, source);
  switch (face.kind) {
    case "ref": return <BlockRefView face={face} blockId={blockId} />;
    case "page": {
      const alias = face.label && <PageReferenceLabel>{rich(face.label)}</PageReferenceLabel>;
      return <PageRef origin="written" name={face.name} blockId={blockId} spanAttrs={face.spanAttrs} alias={alias} />;
    }
    case "refused": {
      const { label, dest, spanAttrs } = face;
      return <span class="unsafe-link" {...(spanAttrs ?? {})}>{label ? rich(label) : dest}</span>;
    }
    case "share": return <ShareMedia url={face.dest} />;
    case "externalPdf": return <ExternalPdfLink {...face.props} />;
    case "pdf": return <PdfAssetLink {...face.props} />;
    case "media": return <MediaEmbed {...face.props} blockId={blockId} openFile={() => openOutboundLink(face.dest)} />;
    case "image": return <AssetImage {...face.props} blockId={blockId} />;
  }
  const { file, dest, decision, assetTarget, label, spanAttrs } = face;
  const activate = () => {
    if (assetTarget !== null) void readOwned(graphOwner(), backend().openAsset(assetTarget, backend().graphBindingGeneration())).catch((error) => reportLinkOpenFailure(dest, error));
    else void openOutboundLink(dest);
  };
  const content = () => label ? rich(label) : dest;
  return (
    <span class="link-copy-wrap">
      {file ? <RelativeFileLink dest={dest} decision={decision} target={file} spanAttrs={spanAttrs}>{content()}</RelativeFileLink>
        : <a class="external-link" title={fileUrlTitle(dest)} {...(spanAttrs ?? {})} {...outboundAnchorAttrs(dest, decision, activate)}>{content()}</a>}
      <CopyButton text={dest} title={t("links-copy-title")} class="copy-inline" />
    </span>
  );
}

// Org timestamp inline → the styled `<…>`(active)/`[…]`(inactive) badge. The
// display string comes from the ONE formatter shared with rendered-text export
// (render/renderedText.ts timestampText).
function renderTimestamp(s: TimestampInline): JSX.Element {
  const { text, active } = timestampText(s);
  return (
    <span class="org-timestamp" classList={{ inactive: !active }} {...(coarseSpanAttrs(s.span) ?? {})}>
      {text}
    </span>
  );
}

function renderEmail(text: EmailValue, spanAttrs?: SpanDomAttrs): JSX.Element {
  let addr = "";
  if (typeof text === "string") addr = text;
  else if (text && typeof text === "object") {
    const lp = (text as Record<string, unknown>).local_part;
    const dom = (text as Record<string, unknown>).domain;
    if (typeof lp === "string" && typeof dom === "string") addr = `${lp}@${dom}`;
  }
  const href = `mailto:${addr}`;
  return (
    <a class="external-link" {...(spanAttrs ?? {})} {...outboundAnchorAttrs(href, anchorDecision(href), () => void openOutboundLink(href))}>
      {addr}
    </a>
  );
}

// KaTeX is heavy (hundreds of KB) — load it on first actual math, not eagerly
// into the initial bundle, and cache the module promise so it loads once.
let katexMod: Promise<typeof import("katex").default> | null = null;
let katexLoaded: typeof import("katex").default | undefined;
function loadKatex() {
  if (!katexMod) {
    katexMod = (async () => {
      const m = await import("katex");
      // mhchem extends KaTeX with \ce{…}; registers on the (shared) katex instance.
      await import("katex/contrib/mhchem");
      return katexLoaded = m.default;
    })();
  }
  return katexMod;
}

// KaTeX-typeset math. KaTeX output is trusted HTML, so innerHTML is safe here.
// Shows the raw TeX until KaTeX has loaded, then upgrades. The typeset result is
// memoized so re-renders of this span don't re-run the (non-trivial) typesetter.
export function MathView(props: { tex: string; display: boolean; spanAttrs?: SpanDomAttrs }): JSX.Element {
  // Once loaded, a formula drawn again is typeset in the same frame: the editor opens with the text where it was.
  const [katex] = createResource(loadKatex, { initialValue: katexLoaded });
  const html = createMemo(() => {
    const k = readOr(katex, undefined, "KaTeX");
    if (!k) return null;
    try {
      return k.renderToString(props.tex, { throwOnError: false, displayMode: props.display });
    } catch {
      return null;
    }
  });
  return (
    <span class="math" classList={{ "math-display": props.display }} {...(props.spanAttrs ?? {})}>
      <Show when={html()} fallback={<span class="math-raw">{props.tex}</span>}>
        <span innerHTML={html()!} />
      </Show>
    </span>
  );
}

// The width `%` CSS resolves against is the nearest BLOCK-level ancestor's
// content box, so a drag-resize must measure that (not the inline image itself)
// to turn a pixel drag into a meaningful percentage.
function blockRefWidth(el: HTMLElement): number {
  let p = el.parentElement;
  while (p) {
    const d = getComputedStyle(p).display;
    if (d !== "inline" && d !== "inline-block" && d !== "contents") {
      return p.clientWidth || p.getBoundingClientRect().width;
    }
    p = p.parentElement;
  }
  return el.getBoundingClientRect().width;
}

/** The rendered media link a resize/trash edits: its exact source text (lsdoc
 *  `full`, trailing `{…}` metadata included) and, when rendered from the
 *  block's own text, its source span. */
interface MediaToken {
  full: string;
  metadata?: string;
  span?: Span;
}

// Where THIS token starts in the block's raw (C3 L16): at its source span when
// the text there is exactly the token; otherwise only an occurrence that is the
// ONLY one outside code. A duplicate earlier in the block, a lookalike inside a
// code fence, a label with markup, or a render that is not of this raw never
// redirects the edit to another token; null means "not found, edit nothing".
function locateMediaToken(blockId: string, raw: string, token: MediaToken): number | null {
  if (token.span) {
    const at = utf8ByteToUtf16Offset(raw, token.span[0]);
    if (raw.startsWith(token.full, at)) return at;
  }
  const literal = literalBlockOfLine(raw, formatForBlock(blockId) ?? "md");
  const hits: number[] = [];
  for (let p = raw.indexOf(token.full); p !== -1; p = raw.indexOf(token.full, p + 1)) {
    if (literal[raw.slice(0, p).split("\n").length - 1] === -1) hits.push(p);
  }
  return hits.length === 1 ? hits[0] : null;
}

// Persist a resized media width back into its block's raw text as the OG-native
// `{:width "N%"}` brace, on THIS token only (replacing its own `{…}`). Works for
// images AND video/audio in the `![alt](url)` form; width is stored as a
// percentage (Martin's choice — survives column width changes) and as a quoted
// string so it stays valid EDN OG can also read.
function writeMediaWidth(blockId: string, token: MediaToken | undefined, pct: number) {
  const node = docNode(blockId);
  if (!node || !token || !token.full.startsWith("![")) return;
  const at = locateMediaToken(blockId, node.raw, token);
  if (at === null) return;
  const meta = token.metadata && token.full.endsWith(token.metadata) ? token.metadata.length : 0;
  const base = token.full.slice(0, token.full.length - meta);
  const next = node.raw.slice(0, at) + `${base}{:width "${pct}%"}` + node.raw.slice(at + token.full.length);
  if (next !== node.raw) setRaw(blockId, next);
}

// Remove THIS media token from its block's raw — the "trash" affordance drops the
// reference (OG's delete-asset-of-block! also rewrites the block, then unlinks
// the file). Eats one preceding space so we don't leave a double space behind.
// True only when the reference is gone from the block's raw.
function removeMediaToken(blockId: string, token: MediaToken | undefined): boolean {
  const node = docNode(blockId);
  if (!node || !token) return false;
  const at = locateMediaToken(blockId, node.raw, token);
  if (at === null) return false;
  const from = at > 0 && node.raw[at - 1] === " " ? at - 1 : at;
  const next = node.raw.slice(0, from) + node.raw.slice(at + token.full.length);
  setRaw(blockId, next);
  return docNode(blockId)?.raw === next;
}

// One media resize lifecycle for images and video. The component owns every
// listener; only the initiating pointer and original graph/block can commit.
function mediaResizeGrip(
  wrapper: () => HTMLSpanElement | undefined,
  media: () => HTMLElement | undefined,
  blockId: () => string | undefined,
  token: () => MediaToken | undefined,
  minimum: number,
): (event: PointerEvent) => void {
  let alive = true, cancel = () => {};
  onCleanup(() => { alive = false; cancel(); });
  createEffect(() => { graphEpoch(); blockId(); token(); cancel(); });
  return (event) => {
    cancel();
    const wrap = wrapper(), id = blockId(), original = id && docNode(id), source = token();
    if (!wrap || !id || !original || event.button !== 0) return;
    const owner = bindingOwner(() => alive && docNode(id) === original);
    event.preventDefault(); event.stopPropagation();
    const grip = event.currentTarget as HTMLElement;
    const dragWindow = windowOf(event); // the drag's own window (P1)
    const refW = blockRefWidth(wrap), startX = event.clientX, startW = wrap.getBoundingClientRect().width;
    const resizeSign = isRtlContext(wrap) ? -1 : 1;
    const oldWidth = wrap.style.width, element = media(), oldMediaWidth = element?.style.width ?? "";
    if (element) element.style.width = "100%";
    const stop = (restore = true) => {
      dragWindow.removeEventListener("pointermove", move);
      dragWindow.removeEventListener("pointerup", up);
      dragWindow.removeEventListener("pointercancel", cancelled);
      dragWindow.removeEventListener("blur", cancel);
      grip.removeEventListener("lostpointercapture", cancelled);
      if (restore) { wrap.style.width = oldWidth; if (element) element.style.width = oldMediaWidth; }
      cancel = () => {};
    };
    const move = (next: PointerEvent) => {
      if (!owner()) { cancel(); return; }
      if (next.pointerId !== event.pointerId) return;
      wrap.style.width = `${Math.max(minimum, Math.min(refW, startW + (next.clientX - startX) * resizeSign))}px`;
    };
    const up = (next: PointerEvent) => {
      if (!owner()) { cancel(); return; }
      if (next.pointerId !== event.pointerId) return;
      const pct = Math.max(5, Math.min(100, Math.round(wrap.getBoundingClientRect().width / refW * 100)));
      stop(false);
      writeMediaWidth(id, source, pct);
    };
    const cancelled = (next: PointerEvent) => { if (next.pointerId === event.pointerId) cancel(); };
    cancel = () => stop();
    dragWindow.addEventListener("pointermove", move);
    dragWindow.addEventListener("pointerup", up);
    dragWindow.addEventListener("pointercancel", cancelled);
    dragWindow.addEventListener("blur", cancel);
    grip.addEventListener("lostpointercapture", cancelled);
  };
}

// Image embed: external URLs load directly; graph assets (`../assets/x.png`)
// are read from disk via the backend and shown as a blob URL. When rendered
// inside a real block (`blockId` set, not the lightbox/capture scratch), a
// corner grip lets you drag-resize; the result is written back as a width %.
export function AssetImage(props: {
  source: MediaSource;
  alt: string;
  width?: string;
  height?: string;
  blockId?: string;
  token?: MediaToken;
  spanAttrs?: SpanDomAttrs;
  onClick?: (event: MouseEvent) => void;
}): JSX.Element {
  if (isQuickShareViewer()) return <ShareMedia url={props.source?.web ?? ""} label={props.source?.asset?.split("/").pop() || props.alt} />;
  // Width sizes the WRAPPER, not the <img>: an inline-block sized by a
  // percentage child doesn't shrink to it, so the grip (positioned against the
  // wrapper) would otherwise stay at full column width after a resize. With the
  // width on the wrapper and the image filling it (width:100%), the wrapper is
  // exactly the image's box and the grip sits at the image's real corner. No
  // width set → the wrapper shrink-wraps the image's natural size.
  const wrapStyle = () => ({
    ...(props.width ? { width: props.width } : {}),
  });
  const imgStyle = () => ({
    ...(props.width ? { width: "100%" } : {}),
    ...(props.height ? { height: props.height } : {}),
  });
  const rel = () => props.source?.asset ?? null;
  // Served from a shared, graph-scoped blob cache so repeated references and
  // re-mounts don't re-read the file or mint duplicate blob URLs. The cache owns
  // the URL's lifetime (cleared on graph switch), so we don't revoke on unmount.
  // The source key folds in the per-asset version (GH #38) so an external edit —
  // which bumps that version after invalidating the cache — re-runs this resource
  // and the <img> re-reads the new bytes from disk.
  const [diskSrc, setDiskSrc] = createSignal("");
  const [previewUnavailable, setPreviewUnavailable] = createSignal(false);
  createRenderEffect(() => {
    setPreviewUnavailable(false);
    const r = rel();
    if (!r) {
      setDiskSrc("");
      return;
    }
    // Subscribe to external-edit invalidation before starting the acquisition.
    assetVersion(r);
    let active = true;
    let release: (() => void) | undefined;
    const cached = acquireCachedAssetBlob(r);
    setDiskSrc(cached?.url ?? "");
    release = cached?.release;
    if (!cached) void acquireAssetBlob(r).then((lease) => {
      if (!active) {
        lease.release();
        return;
      }
      release = lease.release;
      setPreviewUnavailable(!!lease.failure && lease.failure !== "not-found");
      setDiskSrc(lease.url);
    });
    onCleanup(() => {
      active = false;
      release?.();
    });
  });
  const src = () => props.source?.web ?? diskSrc();

  let wrapEl: HTMLSpanElement | undefined;
  let imgEl: HTMLImageElement | undefined;
  const onGripDown = mediaResizeGrip(() => wrapEl, () => imgEl, () => props.blockId, () => props.token, 24);

  // Hover actions (graph assets in a real block only — like OG's asset action bar):
  // copy the image to the OS clipboard, and trash it (drop the block reference + move
  // the file to the recoverable trash).
  const assetActions = () => !!rel() && !!props.blockId;
  const onCopyAsset = (e: MouseEvent) => {
    e.stopPropagation();
    const s = src();
    if (!s && !rel()) return;
    copyImageFromSrc(s, rel() || undefined)
      .then(() => pushToast(msg("render-image-copied-to-clipboard"), "success"))
      .catch(() => pushToast(msg("render-couldn-t-copy-the-image"), "error"));
  };
  const onTrashAsset = async (e: MouseEvent) => {
    e.stopPropagation();
    const binding = captureBinding();
    const owner = bindingOwner();
    const name = rel();
    if (!name || !props.blockId) return;
    const confirmed = await readOwned(owner, backend().confirm(
      t("render-move-to-the-trash-and-remove-it-from-this-block-it-stays-recoverable-in-logseq-tine-trash", { name: String(name) }),
      { title: t("confirm-trash-asset-title"), okLabel: t("confirm-move-to-trash"), cancelLabel: t("confirm-cancel") },
    ));
    if (confirmed.kind === "stale" || !confirmed.value) return;
    // Drop the reference first (saves the block). Trash the file only when the
    // reference is actually gone: otherwise the block keeps pointing at a file
    // that was moved away (C3 L16).
    if (!removeMediaToken(props.blockId, props.token)) {
      pushToast(msg("render-couldn-t-find-this-image-in-the-block-s-text-nothing-was-trashed"), "error");
      return;
    }
    // The backend trashes only a file the PUBLISHED graph no longer references,
    // and setRaw only schedules a debounced save: make the reference removal
    // durable first, or the trash races its own edit (GH #623, comment 17).
    const pageName = docNode(props.blockId)?.page;
    let saved = false;
    try {
      const flushed = pageName ? await writeOwned(owner, flushPage(pageName)) : null;
      if (flushed?.kind === "stale") return;
      saved = flushed?.value === true;
    } catch { /* reported below as an unsaved edit */ }
    if (!saved) {
      pushToast(msg("render-couldn-t-save-this-block-so-the-image-file-was-not-moved-to-the-trash"), "error");
      return;
    }
    try {
      const result = await writeOwned(owner, backend().trashAsset(name, binding.backendGeneration));
      if (result.kind === "stale") return;
      if (result.value === "referenced") {
        // Typed outcome: another place still uses the file. The block edit
        // stands and the file stays in assets/.
        pushToast(msg("render-image-removed-from-this-block-the-file-stays-in-assets-because-it-is-still-used-elsewhere"), "info");
        return;
      }
      pushToast(msg("render-asset-moved-to-trash"), "success");
    } catch (err) {
      pushToast(msg("render-image-removed-from-this-block-but-its-file-couldn-t-be-moved-to-the-trash", { detail: String(err) }), "error");
    }
  };

  // "Edit in <external editor>" (GH #38): shown only for a graph asset whose
  // filename matches a media-editor registry entry (e.g. *.drawio.svg). Launches
  // the configured command (empty = OS opener) and marks the asset to refresh
  // when Tine regains focus after the edit.
  const editor = () =>
    assetActions() && !isMobilePlatform ? mediaEditorForAsset(rel()) : undefined;
  const onEditAsset = async (e: MouseEvent) => {
    e.stopPropagation();
    const binding = captureBinding();
    const owner = bindingOwner();
    const name = rel();
    const ed = editor();
    if (!name || !ed) return;
    const command = await readOwned(owner, resolveMediaEditorCommand(ed));
    if (command.kind === "stale") return;
    void writeOwned(owner, backend().editAssetExternal(name, command.value, binding.backendGeneration))
      .catch(() => { pushToast(msg("render-couldn-t-open", { label: String(ed.label.replace(/^Edit in /, "")) }), "error"); });
    refreshAssetOnReturn(name);
  };

  return (
    <Show
      when={src() || previewUnavailable()}
      fallback={<span class="inline-image-missing" {...(props.spanAttrs ?? {})}>🖼 {props.alt || rel()}</span>}
    >
      <span ref={wrapEl} class="inline-image-wrap" style={wrapStyle()} {...(props.spanAttrs ?? {})}>
        <Show when={src()} fallback={
          <span class="inline-image-unavailable">🖼 {props.alt || rel()} — {t("render-image-preview-unavailable")}</span>
        }>
          <img
            ref={imgEl}
            class="inline-image"
            src={src()!}
            alt={props.alt}
            style={imgStyle()}
            onClick={props.onClick ?? ((e) => { e.stopPropagation(); openLightbox(src()!, galleryFor(e.currentTarget)); })}
          />
        </Show>
        <Show when={assetActions()}>
          <span class="asset-action-bar" aria-hidden="true">
            <Show when={editor()}>
              <button class="asset-action-btn" title={editor()!.label} onClick={onEditAsset}>
                <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2">
                  <path d="M12 20h9" />
                  <path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4Z" />
                </svg>
              </button>
            </Show>
            <button class="asset-action-btn" title={t("render-copy-image")} onClick={onCopyAsset}>
              <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2">
                <rect x="9" y="9" width="11" height="11" rx="2" />
                <path d="M5 15V5a2 2 0 0 1 2-2h10" />
              </svg>
            </button>
            <Show when={props.token}>
              <button class="asset-action-btn asset-action-trash" title={t("render-trash-image")} onClick={onTrashAsset}>
                <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2">
                  <path d="M3 6h18M8 6V4a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v2m2 0v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" />
                </svg>
              </button>
            </Show>
          </span>
        </Show>
        <Show when={props.blockId && props.token?.full.startsWith("![") && src()}>
          <span class="img-resize-grip" title={t("render-drag-to-resize")} onPointerDown={onGripDown} />
        </Show>
      </span>
    </Show>
  );
}

// `{{img url}}`, `{{img url W H}}`, `{{img url W H class}}`, or
// `{{img url left|right|center}}` (OG). Numeric W/H → px; left/right/center wrap
// the image in an alignment span (float / centered block); a 4th non-align token is
// treated as a user CSS class. Reuses AssetImage (graph assets + external URLs).
function drawImage(body: string, source: MediaSource, blockId?: string): JSX.Element {
  const [, w, h, style] = body.replace(/^img\s*/i, "").trim().split(/\s+/);
  const token = (h ? style : w)?.toLowerCase();
  const align = token && ["left", "right", "center"].includes(token) ? token : undefined;
  const px = (v?: string) => (v ? (/^\d+$/.test(v) ? `${v}px` : v) : undefined);
  const img = <AssetImage source={source} alt="" width={align && !h ? undefined : px(w)} height={px(h)} blockId={blockId} />;
  if (!align && !style) return img;
  const classes: Record<string, boolean> = {};
  classes[align ? `img-align-${align}` : style] = true;
  return <span class="img-macro" classList={classes}>{img}</span>;
}

// Video/audio asset: try inline playback through Tauri's range-aware native asset
// controls>), and on a media error — typically WebKitGTK lacking the mp4/h264
// codec — fall back to a click-to-open chip that launches the OS default player.
// Matches the user's "inline when it works, otherwise open externally" intent.
function MediaEmbed(props: {
  source: MediaSource;
  openFile: () => Promise<void>;
  kind: "video" | "audio";
  alt?: string;
  width?: string;
  blockId?: string;
  token?: MediaToken;
  spanAttrs?: SpanDomAttrs;
}): JSX.Element {
  if (isQuickShareViewer()) return <ShareMedia url={props.source?.web ?? ""} label={props.alt} />;
  const [failed, setFailed] = createSignal(false);
  const [blobFallback, setBlobFallback] = createSignal("");
  // Audio has no fullscreen; the "Expand" button (below) opens a wide overlay
  // player with a waveform scrubber instead of stretching the inline control.
  const rel = () => props.source?.asset ?? null;
  // Graph media uses native range requests.
  const [blobResource] = createGraphResource(
    rel,
    async (r) => {
      if (!r) return "";
      const result = await readOwned(graphOwner(), backend().streamAsset(r));
      return result.kind === "current" ? result.value : "";
    }
  );
  // An asset stream that fails leaves the native element without a src, which
  // is what `blobFallback()` above already exists to cover.
  const blob = () => readOr(blobResource, undefined, "inline audio asset");
  const src = () => blobFallback() || props.source?.web || blob();
  const label = () => !rel() && props.source?.web ? webFileName(props.source.web) : (rel() || props.alt || "").split("/").pop() ?? "";
  const open = (e: MouseEvent) => {
    e.stopPropagation();
    const r = rel();
    if (r) void readOwned(graphOwner(), backend().openAsset(r, backend().graphBindingGeneration())).catch((error) => reportLinkOpenFailure(r, error));
    else void props.openFile();
  };
  let tryingBlobFallback = false;
  let blobLease: MediaBlobLease | null = null;
  let fallbackAbort: AbortController | null = null;
  let disposed = false;
  const releaseBlobFallback = () => {
    fallbackAbort?.abort();
    fallbackAbort = null;
    blobLease?.release();
    blobLease = null;
  };
  onCleanup(() => {
    disposed = true;
    releaseBlobFallback();
  });
  const onMediaError = () => {
    const r = rel();
    // WebKitGTK's media pipeline can reject otherwise-supported audio and
    // Matroska when it arrives through a custom protocol. Retry those known
    // transport mismatches through a graph-scoped, size-bounded Blob. Audio
    // used this path before range streaming was introduced; the bound keeps a
    // very large recording from being copied wholesale into WebView memory.
    const canRetry = props.kind === "audio" || r?.toLowerCase().endsWith(".mkv");
    if (r && canRetry && !tryingBlobFallback && !blobFallback()) {
      tryingBlobFallback = true;
      const abort = new AbortController();
      fallbackAbort = abort;
      void acquireMediaBlobFallback(r, props.kind, mime_from_path(r), abort.signal).then((lease) => {
        if (disposed) {
          lease.release();
          return;
        }
        blobLease = lease;
        setBlobFallback(lease.url);
      }).catch(() => {
        releaseBlobFallback();
        if (!disposed) setFailed(true);
      });
      return;
    }
    releaseBlobFallback();
    setFailed(true);
  };

  // Video drag-resize: identical mechanic to images (size the WRAPPER, persist a
  // width %). Audio uses the widen toggle instead, so no grip there.
  let wrapEl: HTMLSpanElement | undefined;
  let mediaEl: HTMLVideoElement | HTMLAudioElement | undefined;
  const onGripDown = mediaResizeGrip(() => wrapEl, () => mediaEl, () => props.blockId, () => props.token, 80);

  // A persisted `{:width N%}` sizes the video wrapper (image fills it at 100%).
  const wrapStyle = () =>
    props.kind === "video" && props.width ? { width: props.width } : {};
  const mediaStyle = () =>
    props.kind === "video" && props.width ? { width: "100%" } : {};

  return (
    <Show
      when={!failed() && src()}
      fallback={
        <a class="media-chip" classList={{ audio: props.kind === "audio" }} onClick={open} title={t("render-open-in-the-default-player")}>
          <span class="media-chip-icon">{props.kind === "audio" ? "♪" : "▶"}</span>
          {label()}
        </a>
      }
    >
      {/* An EXPLICIT "open in the default player" button is always available (shown
          on hover), not just the onError fallback: WebKit sometimes renders the
          <video> as playable but the codec is actually broken, so the user needs
          a guaranteed escape hatch to the OS player even when no media error fires. */}
      <span
        ref={wrapEl}
        class="media-embed-wrap"
        classList={{ "media-audio-wrap": props.kind === "audio" }}
        style={wrapStyle()}
        {...(props.spanAttrs ?? {})}
      >
        <Dynamic
          component={props.kind}
          ref={(el: HTMLVideoElement | HTMLAudioElement) => (mediaEl = el)}
          class="media-embed"
          classList={{ "media-audio": props.kind === "audio" }}
          controls={true}
          src={src()!}
          style={mediaStyle()}
          onError={onMediaError}
          onClick={(e: MouseEvent) => e.stopPropagation()}
        />
        <button class="media-open-external" onClick={open} title={t("render-open-in-the-default-player-if-playback-here-is-broken")}>
          <svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true">
            <path d="M14 4h6v6M20 4l-8 8M18 13v6a1 1 0 01-1 1H5a1 1 0 01-1-1V7a1 1 0 011-1h6"
              fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
        <Show when={props.kind === "video" && props.blockId}>
          <span class="img-resize-grip media-resize-grip" title={t("render-drag-to-resize")} onPointerDown={onGripDown} />
        </Show>
        <Show when={props.kind === "audio"}>
          <button
            class="media-audio-widen"
            onClick={(e) => { e.stopPropagation(); setAudioPlayer({ source: props.source, name: label() }); }}
            title={t("render-open-the-expanded-player-waveform-precise-seeking")}
          >
            {t("render-expand")}</button>
        </Show>
      </span>
    </Show>
  );
}

/** Render a single line of inline markup (a property value, breadcrumb, ref-block
 *  preview line, …) — anything NOT a full block body. Parses via the in-browser
 *  wasm parser (src/text/parse.ts) and renders the inline run; `blockId` is
 *  threaded to inline `{{query}}` macros so they can rewrite the owning block.
 *  Pass a null format to display text whose source format is unknown. */
export function InlineText(props: { text: string; blockId?: string; format?: Format | null; macroExpansion?: boolean; preserveMarker?: boolean }): JSX.Element {
  // Only parse once the wasm parser is ready — `parseBlock` THROWS otherwise, and
  // unlike AstBody these callers (property values, breadcrumbs, ref previews, PDF
  // annotations) have no error boundary. When the parser isn't ready, OR when the
  // line is a block construct that yields no inline-flow content (`> quote`, `---`,
  // `| a | b |`, `[^1]: …`, `$$…$$`, …), fall back to the literal text so the
  // content is never dropped — matching the old inline-only renderer.
  const inlines = createMemo(() => {
    if (props.format === null || !parserReady()) return null;
    const inline = inlineRun(props.text, props.format ?? "md");
    // A reference has already separated its task state from the body. A task
    // word still in that body is literal content (e.g. `TODO TODO buy milk`),
    // even though the block parser projects it as a header facet on reparse.
    const marker = props.preserveMarker && matchLeadingMarker(props.text);
    if (marker && inline.length > 0) {
      const end = marker.end + (props.text[marker.end] === " " ? 1 : 0);
      return [{ k: "plain" as const, text: props.text.slice(0, end) }, ...inline];
    }
    return inline;
  });
  return (
    <Show when={inlines() && inlines()!.length > 0} fallback={<EmojiText text={props.text} />}>
      {renderInlines(inlines()!, props.blockId, false, props.macroExpansion ?? false, props.format ?? undefined, props.text)}
    </Show>
  );
}

// Expansion guard for user `:macros`. renderSegs uses <For>, which evaluates
// synchronously on creation, so a macro that expands to itself (or a mutually
// recursive pair) would render forever, and one that expands to itself several
// times would branch exponentially inside the depth cap. The shared gate caps
// nesting (grey literal) and each top-level tree's expansions/bytes (visible
// limit marker) — I-22, one budget with renderedText.ts.
const userMacroGate = createExpansionGate();

function expansionSlot(expanded: string, fmt?: Format) {
  const blocks = parseBlock(expanded, fmt === "org");
  const first = blocks[0];
  if (blocks.length === 1 && (first.kind === "paragraph" || (first.kind === "bullet" && first.size == null))) return null;
  return { owner: slot("macro"), heading: first?.kind === "heading" ? first.size ?? first.level ?? null
    : first?.kind === "bullet" ? first.size ?? null : null };
}

// `{{name a, b}}` where `name` is a user-defined `:macros` key: fill `$1..$N` with
// the args. Single-paragraph expansions stay inline; block-level expansions render
// through the block renderer, matching OG's macro parse/render split.
function UserMacroView(props: { name: string; template: string; args: string[]; blockId?: string; sourceOffset?: number }): JSX.Element {
  const host = useContext(QueryLocationContext) ?? (props.blockId ? queryBlockLocation(props.blockId) : "inline");
  return userMacroGate.expand(
    templateExpansionSize(props.template, props.args),
    () => <span class="macro">{`{{${props.name}}}`}</span>,
    () => (
      <span class="macro macro-expansion-limit" title={`{{${props.name}}}`}>
        {`{{${props.name}}} (${MACRO_EXPANSION_LIMIT_LABEL})`}
      </span>
    ),
    () => {
      const fmt = formatForBlock(props.blockId);
      const expanded = expandTemplate(props.template, props.args);
      const draw = () => {
        const block = parserReady() && expansionSlot(expanded, fmt);
        return block ? <div class="macro-blocks" ref={el => block.owner(el)}>
          <AstBody raw={expanded} blockId={props.blockId} format={fmt} headingLevel={block.heading} macroExpansion />
        </div> : <InlineText text={expanded} blockId={props.blockId} format={fmt} macroExpansion />;
      };
      return (
        <QueryLocationContext.Provider value={`${host}/macro/${props.sourceOffset ?? props.name}`}>
          {draw()}
        </QueryLocationContext.Provider>
      );
    },
  );
}

// Inline block reference. Bare `((uuid))` shows the referenced block's visible
// body, soft line breaks kept; the labeled form `[label](((uuid)))` shows the label instead. Both
// navigate to the source page on click and show a hover preview of the full
// referenced block (mirrors OG); a missing target, or an id that is not a
// UUID, shows its source `((id))` in full, as OG does (GH #589).
function BlockRefView(props: { face: Extract<Face, { kind: "ref" }>; blockId?: string }): JSX.Element {
  const { PdfAreaImage, createShownOccurrence, editOccurrence, occurrenceEditable, openAnnotationPdf, removeOccurrence, useOccurrenceOwner } = slots();
  const { id, span, spanAttrs, bind, owner: source } = props.face;
  const linkDepth = useContext(LinkDepthContext);
  if (linkDepth >= MAX_DEPTH_OF_LINKS) {
    return <span class="link-depth-warning">{t("render-reference-depth-is-too-deep")}</span>;
  }
  const pane = useContext(PaneContext);
  const insidePeek = useContext(PeekContext);
  let anchorEl: HTMLSpanElement | undefined;
  const [grpResource] = createGraphResource(
    // Not a UUID: nothing to resolve (OG's `parse-uuid` gate), so no lookup.
    () => isBlockRefUuid(id) && `${id}\0${changed(`block:${id}`)}`,
    async () => {
      const result = await readOwned(graphOwner(), resolveBlockBatched(id));
      return result.kind === "current" ? result.value : null;
    }
  );
  // `undefined` on failure, not `null`: `null` is an AUTHORITATIVE miss (see
  // targetRaw below) and a failed lookup has not established that. Undefined
  // keeps a loaded reactive node winning and otherwise shows the short id.
  const grp = () => readOr(grpResource, undefined, "block reference target");
  const peek = createPeekBridge(() => insidePeek || !previewsEnabled());
  // GH #231's deliberate hold opens this reference's menu on touch, where it is
  // the route to Edit link / Remove reference (GH #417).
  const longPress = createLongPress(() => anchorEl);
  onCleanup(longPress.dispose);
  // GH #417: this reference occurrence in its host block, for Edit link / Remove
  // (the preview's title row and the right-click / long-press menu).
  const owner = useOccurrenceOwner(() => props.blockId);
  const occurrence = createShownOccurrence(() =>
    insidePeek ? undefined : { host: props.blockId, span, kind: "ref", target: id });
  // A loaded target shares the editor's reactive node, so references update on
  // the keystroke without re-resolving every visible uuid after every save. The
  // backend snapshot remains the fallback for targets outside the working set;
  // visible fallback UUIDs are batch-refreshed after landed graph transactions.
  const liveTarget = () => docNode(id);
  const targetRaw = () => {
    const resolved = grp();
    // `undefined` is the initial/loading state, where a loaded reactive entity
    // may paint immediately. `null` is an authoritative post-transaction miss:
    // do not let an evicted/deleted page's stale working-set node win forever.
    if (resolved === null) return undefined;
    return liveTarget()?.raw ?? resolved?.blocks[0].raw;
  };
  // Where the checkbox writes: the same exact owner the click navigates to.
  const checkboxTarget = () => {
    const g = grp();
    if (g) return blockRefTarget(id, g);
    // Still resolving, but painted from the loaded node: that node's owner.
    return liveTarget() ? blockRef(id) : null;
  };
  // Parse the referenced block's text with ITS page's format (org refs render org).
  const fmt = () => liveTarget() ? formatForBlock(id) : formatForPage(grp()?.page);
  const { lines, marker, code, target } = bind(targetRaw, fmt);
  const hasCodeBody = createMemo(code);
  const annotation = () => {
    const block = grp()?.blocks[0];
    return block ? annotationInfoForBlock(block, fmt()) : null;
  };
  // Summary resolution stays shallow and graph-lifetime cached. Fetch the
  // descendant tree only after the hover dwell, through a backend operation
  // that applies the cap before DTO allocation and IPC serialization.
  const [previewResource] = createGraphResource(
    () => (peek.open() && grp() ? `${id}\0${changedAny([`block:${id}`, pageChangeKey(grp()!.page)])}` : null),
    async () => {
      const result = await readOwned(graphOwner(), backend().previewBlock(id, PEEK_BLOCK_CAP));
      return result.kind === "current" ? result.value : null;
    },
  );
  const preview = () => readOr(previewResource, undefined, "block reference peek");
  const capped = createMemo(() => capBlockTree(preview()?.group.blocks ?? [], PEEK_BLOCK_CAP));
  const previewTruncated = () => (preview()?.truncated ?? 0) + capped().truncated;
  return (
    <>
      <span
        ref={el => { anchorEl = el; source(el); el.className = "block-ref"; }}
        data-block-ref={id}
        classList={{ "block-ref-missing": !grp() }}
        {...(spanAttrs ?? {})}
        title={annotation() ? t("render-click-to-open-the-highlight-in-its-pdf-shift-click-sidebar-right-click-for-more") : t("render-click-to-go-to-the-block-shift-click-sidebar-right-click-for-more")}
        onMouseDown={linkMouseDown}
        onAuxClick={(e) => {
          if (e.button !== 1) return;
          e.stopPropagation();
          const g = grp();
          if (!g) return;
          const ref = blockRefTarget(id, g);
          linkAuxClick(e, () => open(fromRow({ name: ref.page, pageKind: ref.pageKind, path: ref.path, block: ref.uuid }), "background"));
        }}
        onPointerEnter={peek.anchorEnter}
        onPointerLeave={peek.anchorLeave}
        onPointerDown={longPress.onPointerDown}
        onPointerMove={longPress.onPointerMove}
        onPointerUp={longPress.onPointerUp}
        onPointerCancel={longPress.onPointerCancel}
        onContextMenu={(e) => {
          const g = grp();
          if (!g) return; // missing target → let the default menu through
          const ref = blockRefTarget(id, g);
          if (!shouldOpenTextContextMenu(e)) return;
          e.preventDefault();
          e.stopPropagation();
          const o = occurrence();
          openBlockRefContextMenu(e.clientX, e.clientY, ref.uuid, ref.page, ref.pageKind, ref.path,
            occurrenceEditable(o) ? { ...o, owner: owner() } : undefined);
        }}
        onClick={(e) => {
          e.stopPropagation();
          if (longPress.consumeClick(e)) { e.preventDefault(); return; }
          const g = grp();
          if (!g) return;
          const ref = blockRefTarget(id, g);
          const ann = annotation();
          const where = whereOf(e);
          // OG opens a referenced PDF annotation at its source page. Modifier
          // clicks keep the shared destinations (sidebar / tab / other pane).
          if (ann && where === "here") {
            openAnnotationPdf(g.page, ann.hlPage, id, g.kind);
            return;
          }
          // Shift-click opens the referenced block in the right sidebar, Ctrl/Cmd+click
          // in a background tab (GH #283), Alt+click in the other pane (GH #438).
          // Plain click: Tine scrolls + flashes the block in context (default); the
          // OG behavior — zoom into the block as its own page — is opt-in
          // (Settings → ref-click-zoom).
          open(fromRow({ name: ref.page, pageKind: ref.pageKind, path: ref.path, block: ref.uuid }), where, { source: pane?.paneId, show: "ref" });
        }}
      >
        <Show when={lines() !== undefined} fallback={<>(({id}))</>}>
          <Show when={isFavoriteBlock(id) && isFavoritesPage(props.blockId ? docNode(props.blockId)?.page : undefined)}><EmojiText text="⭐" />{" "}</Show>
          <LinkDepthContext.Provider value={linkDepth + 1}>
            <Show when={marker()}>
              {(m) => <>
                {/* GH #518: OG's block-checkbox inside a reference ticks the
                    referenced block (block.cljs build-block-title). No text node
                    before the chip, so the reference's text stays the source's. */}
                <Show when={!insidePeek}><SourceTaskCheckbox marker={m()} target={checkboxTarget} style={{ "margin-right": "0.3em" }} /></Show>
                <span class={`block-marker marker-${m().toLowerCase()}`}>{m()}</span>{" "}
              </>}
            </Show>
            <Show when={hasCodeBody()} fallback={<For each={lines()!}>
              {(line, index) => (
                <>
                  <Show when={index() > 0}><br /></Show>
                  <InlineText text={line} format={fmt()} preserveMarker={target} />
                </>
              )}
            </For>}>
              <AstBody raw={lines()!.join("\n")} format={fmt()} />
            </Show>
          </LinkDepthContext.Provider>
          <Show when={target && annotation()?.areaStamp}>
            {stamp => <PdfAreaImage page={grp()!.page} highlightId={id} hlPage={annotation()!.hlPage} stamp={stamp()} />}
          </Show>
        </Show>
      </span>
      <Show when={peek.open() && preview() && capped().blocks.length > 0}>
        <PeekPopup
          anchor={() => anchorEl}
          title={<span class="peek-popup-title-name">{preview()!.group.page}</span>}
          blocks={() => capped().blocks}
          page={preview()!.group.page}
          path={preview()!.group.path}
          format={preview()!.group.format} stamp={preview()!.group.stamp}
          pageKind={preview()!.group.kind}
          blockId={id}
          truncatedCount={previewTruncated}
          actions={<Show when={occurrenceEditable(occurrence()) ? occurrence() : undefined} keyed>
            {(o) => <>
              <button type="button" class="peek-ref-edit" title={t("ref-occurrence-edit-title")}
                onClick={() => { peek.dismiss(); editOccurrence(o, owner()); }}>{t("ref-occurrence-edit")}</button>
              <button type="button" class="peek-ref-remove" title={t("ref-occurrence-remove-ref-title")}
                onClick={() => { peek.dismiss(); removeOccurrence(o); }}>{t("ref-occurrence-remove")}</button>
            </>}
          </Show>}
          onPointerEnter={peek.popupEnter}
          onPointerLeave={peek.popupLeave}
          onDismiss={peek.dismiss} onHold={peek.setHeld}
        />
      </Show>
    </>
  );
}

const tagText = (s: Extract<Inline, { k: "tag" }>) => labelText(s.children, "drawn");
export const previewItems = (raw: string, format: Format) => itemsOf(raw, format, inlineLook);
function inlineLook(s: Inline, format: Format): InlineLook | null {
  let look = null as InlineLook | null;
  const only = (_: unknown, _s: unknown) => null;
  const page = (name: string, tag: boolean) => {
    const info = describeWritten(name, { tag });
    return pageIcon(name) ? null : { tagName: "span", class: tag ? "tag" : "page-ref",
      reference(el: HTMLElement, blockId: string, entered: PointerEvent) {
        const { followTo, peek, Preview } = pageReference({ origin: "written", name, tag, blockId }, () => el);
        const press = (event: MouseEvent) => {
          if (event.button !== 1) { peek.dismiss(); return; } // the text is being edited
          event.preventDefault(); // Chromium pastes at the release (GH #207)
          if (event.type === "auxclick") followTo("background");
        };
        for (const type of ["mousedown", "mouseup", "auxclick"] as const) el.addEventListener(type, press);
        el.addEventListener("pointerenter", event => peek.anchorEnter(event));
        el.addEventListener("pointerleave", peek.anchorLeave);
        peek.anchorEnter(entered);
        return <Preview />;
      },
      attributes: { "data-ref": pageIdentityKey(name), ...(info.missing ? missingPageCue : {}) } };
  };
  shownInline(s, null, { plain: only, br: only, nested_link: only, target: only, macro: only, latex: only, timestamp: only, fnref: only,
    inline_html: only, email: only, entity: only, hiccup: only,
    literal: () => { look = { tagName: "code", class: "inline-code" }; return null; },
    group: (_, __, tag) => { look = { tagName: tag }; return null; },
    tag: (_, item) => { look = page(tagText(item), true); return null; },
    link: (_, item) => {
      const face = linkFace(item, format, false, false);
      // The brackets a labelled reference shows are not in the source.
      if (face.kind === "page") {
        if (!showBrackets()) look = page(face.name, false);
        else if (!face.label && (look = page(face.name, false))) look.brackets = "bracket";
      }
      else if (face.kind === "anchor" && !face.file) look = { tagName: "span", class: "external-link" };
      return null;
    } }, null);
  return look;
}
