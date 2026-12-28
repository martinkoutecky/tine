// Block and page embeds ({{embed ((uuid))}} / {{embed [[page]]}}), split out of Macro.tsx (size ratchet).
import { For, Show, createComputed, createContext, createSignal, on, untrack, useContext, type JSX } from "solid-js";
import { backend } from "../interface";
import { utf8ToUtf16Cursor } from "../text/utf16Cursor";
import { pageIdentityKey } from "../pageIdentity";
import { graphOwner, readOwned } from "../owned";
import { answerRead, blockHasPageEmbed, loadedPage, pageHeaderProperties, resolveBlockRef, resolveGuidePageDto, node as docNode } from "../document";
import { nearestAncestors } from "./blockTrail";
import { AncestorCrumb } from "./AncestorCrumb";
import { CollapseSurfaceContext, SurfaceContext } from "./BlockView";
import { bindOutlineSelection, copyIn, createOutlineOwner, folded } from "../actions";
import { resolveBlockBatched } from "../resolveBatch";
import { embedBlockTarget, embedMacroArg, embedPageTarget } from "../embedTarget";
import { changed, pageChangeKey } from "../changeKeys";
import { PageEmbedHeader } from "./PageEmbedHeader";
import { PageRef } from "./inline";
import { styleKnobValues } from "../prefs/themes";
import { PeekContext } from "./PeekPopup";
import { RefBlocks } from "./RefBlocks";
import type { RefGroup } from "../types";
import { LinkDepthContext, LinkDepthWarning, MAX_DEPTH_OF_LINKS } from "./linkDepth";
import { readOr } from "../interface";
import { t } from "../i18n";
import type { Span } from "../text/ast";
import { blockRefTarget } from "../resolveBatch";
import { open, whereOf, type OpenTarget, PaneContext } from "../navigation";
import { authored, exactAuthoredId, fromFile as file, fromRow, presentPageRead } from "../names";
import { slots } from "./slots";

/** The property value being drawn: its embeds' spans index `value`, not the block. */
export const EmbedProperty = createContext<{ value: string; blockId?: string; page?: { name?: string }; propertyKey?: string; macroExpansion?: boolean }>();
/** The span of the user macro written in the text, for the embeds it expands to. */
export const Invocation = createContext<Span>();

/** Which written `{{…}}` shows this embed: a surface key that names it, and a watch that
 *  ends a selection made in it once that exact text is gone from its block or page property. */
function embedSource(id: string | undefined, span: Span | undefined, body: string) {
  const surface = useContext(SurfaceContext), property = useContext(EmbedProperty);
  const page = id ? undefined : property?.page?.name, key = page && property?.propertyKey;
  const inValue = property && !property.macroExpansion && property.blockId === id;
  const raw = inValue ? property.value : id && docNode(id)?.raw;
  if (!raw || !span || (!id && !page)) return;
  const offset = utf8ToUtf16Cursor(raw), text = raw.slice(offset(span[0]), offset(span[1]));
  const header = () => loadedPage(page!);
  const changed = () => id ? docNode(id)?.raw : [header()?.preBlock, docNode(header()?.roots[0]!)?.raw];
  const present = () => {
    if (id) return docNode(id)?.raw.includes(text);
    const host = header();
    return host && pageHeaderProperties(host).some(([name, value]) => name === key && value.includes(text));
  };
  return {
    surfaceKey: `embed:${JSON.stringify([surface, id, page, key, text, body])}`, // a CSS selector finds its cells: no control character
    embed: (end: () => void) => createComputed(on(changed, () => { if (!present()) end(); }, { defer: true })),
  };
}

/** `span` is the macro's UTF-8 position in its host block's raw text (`blockId`); with
 *  it, the embed offers Edit link and Remove for this one occurrence (GH #417).
 *  `written` is the span of the macro the text spells, also where a user macro drew this embed. */
export function EmbedMacro(props: { body: string; blockId?: string; span?: Span; written?: Span }): JSX.Element {
  const { LiveRefGroup, blocksContainEdit, createMembershipResource, createShownOccurrence, editOccurrence, occurrenceEditable, removeOccurrence, useOccurrenceOwner } = slots();
  const insidePeek = useContext(PeekContext);
  const linkDepth = useContext(LinkDepthContext);
  const collapseSurface = useContext(CollapseSurfaceContext);
  const pane = useContext(PaneContext);
  const owner = useOccurrenceOwner(() => props.blockId);
  if (linkDepth > MAX_DEPTH_OF_LINKS) return <LinkDepthWarning />;

  const target = () => embedMacroArg(props.body);
  const pageTarget = () => embedPageTarget(target()) ?? undefined;
  const blockTarget = () => { const id = embedBlockTarget(target()); return id ? exactAuthoredId(id) : undefined; };
  const selfPageEmbed = () => {
    const sourcePage = props.blockId ? docNode(props.blockId)?.page : undefined;
    const targetPage = pageTarget();
    return !!sourcePage
      && loadedPage(sourcePage)?.kind === "page"
      && !!targetPage
      && pageIdentityKey(sourcePage) === pageIdentityKey(targetPage);
  };

  // The host may answer a page embed under another spelling (journal day, case,
  // a Guide page); the summary names the page it answered, so key on both.
  const [answeredPage, setAnsweredPage] = createSignal<string>();
  const pageRevision = () => {
    const requested = pageChangeKey(pageTarget() ?? "");
    const answered = answeredPage();
    const answeredKey = answered === undefined ? requested : pageChangeKey(answered);
    return answeredKey === requested ? changed(requested) : `${changed(requested)}\0${changed(answeredKey)}`;
  };
  const [data] = createMembershipResource<string, (RefGroup & { embedId?: string }) | null>(
    () => selfPageEmbed() ? null : target(),
    target,
    async () => {
    const uuid = blockTarget();
    if (uuid) {
      const g = await resolveBlockBatched(uuid);
      // embedId = the embedded block's own id, so its ref-count badge is hidden
      // inside the embed (OG hide-block-refs-count?); its children keep theirs.
      return { rev: "0", answer: g ? { page: g.page, kind: g.kind, path: g.path, format: g.format, blocks: g.blocks, readAt: g.readAt, embedId: g.blocks[0]?.id } : null };
    }
    const pageName = pageTarget();
    if (pageName) {
      // Backend miss → the virtual in-app Guide, matched by bare title (the embed
      // carries no source context to remap the name). No-op for real graphs.
      const result = await readOwned(graphOwner(), answerRead(() => backend().getPage(pageName)));
      if (result.kind === "stale") return undefined;
      const p = presentPageRead(pageName, result.value, resolveGuidePageDto);
      setAnsweredPage(p?.name);
      return { rev: "0", answer: p ? { page: p.name, kind: p.kind, path: result.value?.id, format: p.format, blocks: p.blocks, readAt: p.readAt, embedId: undefined } : null };
    }
    return { rev: "0", answer: null };
  }, (value, id) => !!value && blocksContainEdit(value.blocks, id), () => true, false,
  () => blockTarget() ? changed(`block:${blockTarget()}`) : pageRevision());

  const embedded = () => readOr(data, undefined, "embed");
  const foldedPageBody = () => {
    if (!pageTarget() || !props.blockId || !blockHasPageEmbed(props.blockId)) return false;
    return folded(copyIn(collapseSurface, props.blockId));
  };
  // GH #417: actions on this occurrence, in a toolbar above the embed's top-right
  // corner (desktop hover; on touch while a block inside the embed is edited).
  const occurrence = createShownOccurrence(() =>
    insidePeek ? undefined : { host: props.blockId, span: props.span, kind: "embed", target: target() });
  const editable = () => (occurrenceEditable(occurrence()) ? occurrence() : undefined);
  const source = (): OpenTarget | null => {
    const e = embedded();
    if (!e) return null;
    const uuid = blockTarget();
    const ref = uuid ? blockRefTarget(uuid, e) : null;
    return ref ? fromRow({ name: ref.page, pageKind: ref.pageKind, path: ref.path, block: ref.uuid }) : e.path ? file(e.path, e.page, e.kind) : fromRow({ name: e.page, pageKind: e.kind });
  };
  const sourceTrail = () => {
    const e = embedded();
    const dto = e?.embedId ? e.blocks[0] : undefined;
    const id = e && dto ? resolveBlockRef({ uuid: authored(dto).external, page: e.page, pageKind: e.kind, ...(e.path ? { path: e.path } : {}) }) : null;
    return id && docNode(id) ? nearestAncestors(id) : null;
  };
  const outlineOwner = createOutlineOwner();
  return (
    <div class="embed-block" ref={el => bindOutlineSelection(el, outlineOwner)} data-foreign-source="embed" classList={{ "embed-page": !!pageTarget() }}
      data-find-host={props.blockId} data-find-answered={!!embedded() && !foldedPageBody() && !selfPageEmbed()}>
      <Show when={!insidePeek && (editable() || source())}>
        {/* mousedown: not the host's edit gesture, and keep a touch editor's focus.
            click: an embed rendered inside a block reference must not also run
            that reference's navigation after Open source. */}
        <div class="embed-actions" role="toolbar" aria-label={t("ref-occurrence-actions")}
          onMouseDown={(e) => { e.preventDefault(); e.stopPropagation(); }}
          onClick={(e) => e.stopPropagation()}>
          {/* keyed: each shown host text gets fresh buttons bound to it. */}
          <Show when={editable()} keyed>
            {(o) => <button type="button" class="embed-action-edit" title={t("ref-occurrence-edit")} aria-label={t("ref-occurrence-edit")}
              onClick={() => editOccurrence(o, owner())}>
              <svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
                <path d="M9 15l6-6M10 6l1-1a4 4 0 015.7 5.7l-1 1M14 18l-1 1a4 4 0 01-5.7-5.7l1-1" />
              </svg>
              <span class="embed-action-label">{t("ref-occurrence-edit")}</span>
            </button>}
          </Show>
          <Show when={source()}>
            <button type="button" class="embed-action-source" title={t("preview-open-source")} aria-label={t("preview-open-source")}
              onClick={(e) => open(source()!, whereOf(e), { source: pane?.paneId, show: "ref" })}>
              <svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                <path d="M14 3h7v7M21 3l-9 9M10 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-5" />
              </svg>
              <span class="embed-action-label">{t("preview-open-source")}</span>
            </button>
          </Show>
          <Show when={editable()} keyed>
            {(o) => <button type="button" class="embed-action-remove" title={t("ref-occurrence-remove-embed-title")}
              onClick={() => removeOccurrence(o)}>
              <svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                <path d="M3 6h18M8 6V4a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v2m2 0v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" />
              </svg>
              {t("ref-occurrence-remove")}
            </button>}
          </Show>
        </div>
      </Show>
      {/* GH #439: a page embed names its page (OG block.cljs `page-embed` header). */}
      <Show when={pageTarget() && (selfPageEmbed() || embedded() || foldedPageBody())}>
        <PageEmbedHeader name={embedded()?.page ?? pageTarget()!} blockId={props.blockId} />
      </Show>
      <Show when={!selfPageEmbed() && !foldedPageBody()}>
        <Show when={embedded()} fallback={<div class="embed-missing">{`{{${props.body}}}`}</div>}>
          <Show when={!pageTarget() && styleKnobValues()["embed-breadcrumbs"] === true}>
            {/* GH #440: the page, then the embedded block's nearest ancestors
                (OG `breadcrumb`, as Linked References shows them); the backend
                row carries no trail, so it is read from the loaded source. */}
            <div class="embed-source-breadcrumb">
              {/* OG breadcrumb names the page via page-cp: no link brackets. */}
              <PageRef origin="selected" name={embedded()!.page} alias={embedded()!.page} />
              <Show when={sourceTrail()?.more || (!sourceTrail() && (embedded()!.blocks[0]?.breadcrumb?.length ?? 0) > 3)}><span class="ref-crumb-sep">›</span><span class="ref-crumb">…</span></Show>
              <Show when={sourceTrail()} fallback={
                <For each={(embedded()!.blocks[0]?.breadcrumb ?? []).slice(-3)}>{(label) => <><span class="ref-crumb-sep">›</span><span class="ref-crumb"><AncestorCrumb text={label} format={embedded()!.format} /></span></>}</For>
              }>
                {/* GH #779: every ancestor crumb opens that block, at the shared link
                    destination (plain: here/zoom, Shift: sidebar, Ctrl/Cmd: tab, Alt:
                    other pane), like the Open source button. Linked References' plain
                    click grows its own group's context root, which an embed (fixed to
                    its one block) has no counterpart for. */}
                <For each={sourceTrail()!.ids}>{(id) => <><span class="ref-crumb-sep">›</span>
                  <span role="button" tabIndex={0} class="ref-crumb" onKeyDown={(event) => {
                    if (event.target !== event.currentTarget || (event.key !== "Enter" && event.key !== " ")) return;
                    event.preventDefault();
                    event.currentTarget.click();
                  }} onClick={(event) => {
                    event.stopPropagation();
                    if (!docNode(id)) return;
                    open(id, whereOf(event), { source: pane?.paneId, show: "ref" });
                  }}><AncestorCrumb id={id} /></span></>}</For>
              </Show>
            </div>
          </Show>
          <Show when={!insidePeek} fallback={
            <LinkDepthContext.Provider value={linkDepth + 1}>
              <RefBlocks page={embedded()!.page} pageKind={embedded()!.kind} path={embedded()!.path}
                sourceFormat={embedded()!.format} readAt={embedded()!.readAt} blocks={embedded()!.blocks} readOnly pageBody localFolds />
            </LinkDepthContext.Provider>
          }>
            {untrack(() => { // once per draw: the group keeps the key and watch it starts with
              const origin = embedSource(props.blockId, props.written ?? props.span, props.body);
              return <LiveRefGroup selectionOwner={outlineOwner} page={embedded()!.page} kind={embedded()!.kind} path={embedded()!.path} format={embedded()!.format} readAt={embedded()!.readAt} blocks={embedded()!.blocks} embedId={embedded()!.embedId} wholePage={!!pageTarget()} hostBlockId={props.blockId} surfaceKey={origin?.surfaceKey} embed={origin?.embed} surface="embed" />;
            })}
          </Show>
        </Show>
      </Show>
    </div>
  );
}
