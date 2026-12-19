import { msg, t, render, type Msg } from "../../i18n";
import { DialogActions } from "../../components/DialogActions";
import { optionsUpdater } from "../../components/primitives";
import { For, Show, createEffect, createMemo, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { graphOwner, readOwned, type Owner } from "../../owned";
import { reportUiFailure } from "../../uiFailure";
import { exportModal, closeExportModal, typographyMode, type ExportRequest } from "../../ui";
import { pushToast } from "../../toasts";
import { graphMeta } from "../../graphSession";
import { exportNodesFor, formatForPage } from "../../document";
import { backend } from "../../backend";
import { writeClipboardText } from "../../clipboard";
import { resolveBlockBatched, resolvedBlockRefSync } from "../../resolveBatch";
import { embedBlockTarget, embedPageTarget } from "../../embedTarget";
import { visibleBody } from "../../render/block";
import { splitTrailingMap } from "../../render/edn";
import { formFamilyForMacroName, isQueryMacroName } from "../../text";
import { builtin_macro } from "../../render/wasm/lsdoc_wasm.js";
import {
  exportOutline,
  DEFAULT_EXPORT_OPTIONS,
  type ExportContent,
  type ExportNode,
  type ExportOptions,
  type IndentStyle,
  type MaxDepth,
  exportOpml,
  exportHtml,
  exportDepthProjection,
  exportMacroArg as macroArg,
  exportMacroKey as macroKey,
  exportPreviewTargets,
} from "../../render/export";
import type { Format } from "../../render/ast";
import type { BlockDto, PageDto, QueryExportResult, QueryExportSpec, RefGroup } from "../../types";
import { registerModalLayer } from "../../transientLayers";
import { activeWindow, listen } from "../../windowRealm";
import { parseYoutubeTimestamp, formatYoutubeTimestamp } from "../../youtubeTimestamp";
import { pref, setPref } from "../../prefs";

type ExportFormat = "text" | "opml" | "html";

// Persist the last-used options so the modal opens the way you left it (the
// indent style especially — most people pick one and keep it).
function loadOptions(): ExportOptions {
  return { ...DEFAULT_EXPORT_OPTIONS, ...pref("exportOptions"), includeComments: true };
}
function saveOptions(o: ExportOptions): void {
  const { includeComments: _, ...saved } = o;
  setPref("exportOptions", saved);
}

// The two content choices name the OUTPUT the user gets, not the internal mode
// (GH #352: "Rendered"/"Source" left the preserve-Markdown option
// undiscoverable). Values stay "rendered"/"source" so saved settings still work.
const CONTENT_STYLES: { value: ExportContent; label: Msg; hint: Msg }[] = [
  { value: "rendered", label: msg("export-modal-plain-text"), hint: msg("export-modal-cleaned-the-text-as-displayed-without-markup-markers") },
  { value: "source", label: msg("export-modal-markdown"), hint: msg("export-modal-formatting-preserved-block-references-resolved-and-embeds-expanded") },
];

const FORMAT_STYLES: { value: ExportFormat; label: Msg }[] = [
  { value: "text", label: msg("export-modal-text") },
  { value: "opml", label: msg("export-modal-opml") },
  { value: "html", label: msg("export-modal-html") },
];

const INDENT_STYLES: { value: IndentStyle; label: Msg; hint: Msg }[] = [
  { value: "dashes", label: msg("export-modal-dashes"), hint: msg("export-modal-logseq-outline-bullets") },
  { value: "spaces", label: msg("export-modal-spaces"), hint: msg("export-modal-indent-no-bullets") },
  { value: "no-indent", label: msg("export-modal-no-indent"), hint: msg("export-modal-flat-no-bullets") },
];

const MAX_DEPTHS: MaxDepth[] = ["all", 1, 2, 3, 4, 5, 6, 7, 8, 9];

// `sourceOnly` toggles are moot in rendered mode (the markers are already gone).
type ExportToggle = { key: keyof ExportOptions; label: Msg; sourceOnly?: boolean; renderedOnly?: boolean };
const COMMON_TOGGLES: ExportToggle[] = [
  { key: "includeComments", label: msg("export-include-comments") },
  { key: "stripLinks", label: msg("export-modal-links-text") },
  { key: "removeEmphasis", label: msg("export-modal-remove-emphasis"), sourceOnly: true },
  { key: "removeTags", label: msg("export-modal-remove-tags") },
];
const TEXT_TOGGLES: ExportToggle[] = [
  { key: "removeProperties", label: msg("export-modal-remove-properties") },
  { key: "newlineAfterBlock", label: msg("export-modal-newline-after-block") },
  { key: "resolveRefsFully", label: msg("export-modal-resolve-refs-fully"), renderedOnly: true },
];

const EMBED_EXPORT_NODE_LIMIT = 2_000;

type WarmedMacro =
  | { kind: "text"; text: string }
  | { kind: "nodes"; nodes: ExportNode[]; emptyText?: string; note?: string; truncation?: string };

type ResolvedRefs = Map<string, RefGroup | null | undefined>;

function resolveExportBlockRef(uuid: string, owned?: ResolvedRefs) {
  const g = owned?.has(uuid) ? owned.get(uuid) : resolvedBlockRefSync(uuid);
  const block = g?.blocks[0];
  if (!block) return null;
  // Match what BlockRefView shows on screen by default: renderedText keeps the
  // first line unless the export's "resolve refs fully" option is enabled.
  return { raw: visibleBody(block.raw, formatForPage(g.page)).join("\n"), format: formatForPage(g.page) };
}

function builtInMacroKind(name: string, kinds: Map<string, string>): string {
  let kind = kinds.get(name);
  if (kind === undefined) kinds.set(name, (kind = builtin_macro(name)));
  return kind;
}

function resolveExportMacro(name: string, args: string[], kinds: Map<string, string>) {
  if (builtInMacroKind(name, kinds)) return null;
  const macros = graphMeta()?.macros;
  if (!macros || !Object.prototype.hasOwnProperty.call(macros, name)) return null;
  return { raw: macros[name], templateArgs: args, format: "md" as const };
}

/** Project a bounded DTO subtree into the export serializer's read-only forest.
 * Cost is O(blocks and descendants); it does not read or write the graph. */
export function blockDtosToExportNodes(
  blocks: BlockDto[], format: Format, hasParent = false, checked?: ReadonlyMap<string, BlockDto>,
): ExportNode[] {
  const convert = (rows: BlockDto[], parent: boolean, nested: boolean): ExportNode[] => rows.map(b => {
    const selection = checked?.get(b.id);
    return { id: b.id, raw: b.raw, format, hasParent: parent,
      ...(nested && selection && { checked: true }),
      ...(b.comment || selection?.comment ? { comment: { author: null, date: null } } : {}),
      children: convert(b.children, true, true) };
  });
  return convert(blocks, hasParent, false);
}

function pageToExportNodes(page: PageDto): ExportNode[] {
  return blockDtosToExportNodes(page.blocks, page.format ?? formatForPage(page.name));
}

function refGroupToExportNodes(group: RefGroup): ExportNode[] {
  return blockDtosToExportNodes(group.blocks, group.format ?? formatForPage(group.page, group.kind, group.path));
}

type PageReadCache = Map<string, Promise<PageDto | null>>;

function cachedPage(cache: PageReadCache, page: string, kind: "page" | "journal"): Promise<PageDto | null> {
  const key = `${kind}\0${page}`;
  let pending = cache.get(key);
  if (!pending) {
    pending = backend().getPage(page, kind);
    cache.set(key, pending);
  }
  return pending;
}

export function queryGroupsToExportNodes(result: QueryExportResult): ExportNode[] {
  return result.groups.map((group) => ({
    raw: group.page,
    format: "md",
    children: refGroupToExportNodes(group),
  }));
}

function literalBuiltInMacroText(kind: string, args: string[]): string | null {
  const arg = macroArg(args);
  switch (kind) {
    case "youtube-timestamp": {
      const seconds = parseYoutubeTimestamp(arg);
      return seconds === null ? "" : formatYoutubeTimestamp(seconds);
    }
    case "video": case "tweet": case "img": return arg.replace(/^\[\[|\]\]$/g, "");
    case "cloze": return arg.split(/\\\\/)[0]?.trim() ?? arg;
    case "namespace": case "zotero": return arg;
  }
  return null;
}

async function warmMacro(
  macro: { name: string; args: string[] },
  warmed: Map<string, WarmedMacro>,
  pages: PageReadCache,
  kinds: Map<string, string>,
  owner: Owner,
): Promise<void> {
  const key = macroKey(macro.name, macro.args);
  const kind = builtInMacroKind(macro.name, kinds);
  const arg = macroArg(macro.args);
  try {
    if (kind === "embed") {
      const uuid = embedBlockTarget(arg);
      if (uuid) {
        const result = await readOwned(owner, backend().previewBlock(uuid, EMBED_EXPORT_NODE_LIMIT));
        if (result.kind === "stale") return;
        const preview = result.value;
        if (preview) warmed.set(key, {
          kind: "nodes",
          nodes: refGroupToExportNodes(preview.group),
          truncation: preview.truncated > 0
            ? `[embed truncated: ${preview.truncated} descendant blocks omitted]`
            : undefined,
        });
        return;
      }
      const page = embedPageTarget(arg);
      if (page) {
        const result = await readOwned(owner, cachedPage(pages, page, "page"));
        if (result.kind === "stale") return;
        const dto = result.value;
        if (dto) warmed.set(key, { kind: "nodes", nodes: pageToExportNodes(dto) });
        return;
      }
    }
    const text = literalBuiltInMacroText(kind, macro.args);
    if (text != null) warmed.set(key, { kind: "text", text });
  } catch (error) {
    // Fall back to the literal macro text, and say so (I-9).
    if (owner()) reportUiFailure("export-preview", error);
  }
}

async function warmQueryMacros(
  macros: { name: string; args: string[] }[],
  warmed: Map<string, WarmedMacro>,
  owner: Owner,
): Promise<void> {
  if (!macros.length) return;
  const specs: QueryExportSpec[] = macros.map((macro) => {
    const { form } = splitTrailingMap(macroArg(macro.args));
    return {
      key: macroKey(macro.name, macro.args),
      query: form,
      // `{{tine-query}}` carries TQL; the macro name, not the text, chooses.
      ...(formFamilyForMacroName(macro.name) === "tql" ? { dialect: "tql" as const } : {}),
    };
  });
  try {
    const result = await readOwned(owner, backend().exportQuerySubtrees(specs));
    if (result.kind === "stale") return;
    const batch = result.value;
    const byKey = new Map(batch.results.map((result) => [result.key, result]));
    for (const spec of specs) {
      const result = byKey.get(spec.key);
      if (!result) {
        warmed.set(spec.key, {
          kind: "nodes",
          nodes: [],
          emptyText: "Query expansion omitted",
          truncation: `[query truncated: shared export budget supports the first ${batch.results.length} query macros; ${batch.omitted_queries} omitted]`,
        });
        continue;
      }
      warmed.set(spec.key, {
        kind: "nodes",
        nodes: queryGroupsToExportNodes(result),
        emptyText: "No results",
        truncation:
          result.total > result.shown || result.omitted_nodes > 0
            ? `[query truncated: showing first ${result.shown} of ${result.total} results${
              result.omitted_nodes > 0 ? `; ${result.omitted_nodes} descendant blocks omitted` : ""
            }]`
            : undefined,
      });
    }
  } catch (error) {
    // Leave the literal macro visible when native resolution rejects the bounded
    // request; never fall back to whole-page hydration in the WebView. The
    // failure is shown (I-9).
    if (owner()) reportUiFailure("export-preview", error);
  }
}

/** Resolve block refs and supported macros in export nodes into warmed.
 * Ref lookups run in parallel, query macros use one bounded native export
 * batch, and page embeds can read whole pages. Cost grows with refs, queries
 * and embedded page content. Failed resolutions generally leave the literal
 * macro for export; stale graph ownership stops later phases. */
export async function warmExportResolutionsOwned(nodes: ExportNode[], warmed: Map<string, WarmedMacro>, owner: Owner, refsOwned: ResolvedRefs = new Map()): Promise<void> {
  const targets = exportPreviewTargets(nodes, error => reportUiFailure("export-preview", error));
  const pages: PageReadCache = new Map();
  const kinds = new Map<string, string>();
  const seenRefs = new Set<string>(), seenMacros = new Set<string>();
  // Follow resolved targets too: refs inside refs and embeds share the same
  // graph-owned warming path. Bound work before each native read.
  for (let depth = 0; depth < 6; depth++) {
    for (let refDepth = 0; refDepth < 64; refDepth++) {
      const refs = [...targets.refs].filter(uuid => !seenRefs.has(uuid)).slice(0, 2000 - seenRefs.size);
      if (!refs.length) break;
      refs.forEach(uuid => seenRefs.add(uuid));
      await Promise.all(refs.map(async uuid => {
        const answer = await readOwned(owner, resolveBlockBatched(uuid).catch((error) => {
          if (owner()) reportUiFailure("export-preview", error);
          return null;
        }));
        if (owner() && answer.kind === "current" && answer.value) refsOwned.set(uuid, answer.value);
      }));
      if (!owner()) return;
      for (const uuid of refs) {
        const resolved = resolveExportBlockRef(uuid, refsOwned);
        if (resolved) targets.addBlock(resolved.raw, resolved.format);
      }
    }
    const macros = [...targets.macros.entries()].filter(([key]) => !seenMacros.has(key)).slice(0, 2000 - seenMacros.size);
    macros.forEach(([key]) => seenMacros.add(key));
    if (!macros.length) break;
    await warmQueryMacros(macros.map(([,macro]) => macro).filter(macro => isQueryMacroName(macro.name)), warmed, owner);
    await Promise.all(macros.map(([,macro]) => macro).filter(macro => !isQueryMacroName(macro.name))
      .map(macro => warmMacro(macro, warmed, pages, kinds, owner)));
    if (!owner()) return;
    for (const [key] of macros) {
      const result = warmed.get(key);
      if (result?.kind === "nodes") targets.addNodes(result.nodes);
    }
  }
}

// "Copy / Export" modal — live-preview Text/OPML/HTML export of a block forest,
// with per-format controls mirroring OG Logseq's dialog. Read-only preview;
// Copy writes the currently selected serializer payload to the clipboard.
/** Render the shared read-only export preview for document ids or a caller's
 * already materialized forest. Copy uses the currently selected serializer;
 * only clipboard failure is reported to the user. */
export function ExportModal(): JSX.Element {
  return (
    <Show when={exportModal()}>
      {(m) => <Modal request={m()} />}
    </Show>
  );
}

function Modal(props: { request: ExportRequest }): JSX.Element {
  let root: HTMLDivElement | undefined;
  createEffect(() => {
    const unregister = registerModalLayer({ id: "copy-export", root: () => root ?? null, dismiss: () => { closeExportModal(); return true; } });
    onCleanup(unregister);
  });
  const [opts, setOpts] = createSignal<ExportOptions>(loadOptions());
  const [format, setFormat] = createSignal<ExportFormat>("text");
  const [warmRev, setWarmRev] = createSignal(0);
  const [warming, setWarming] = createSignal(false);
  const warmedMacros = new Map<string, WarmedMacro>();
  // This preview owns its answers through Copy/close, beyond inactive-cache caps.
  const warmedRefs: ResolvedRefs = new Map();
  const resolveBlockRef = (uuid: string) => resolveExportBlockRef(uuid, warmedRefs);
  const update = optionsUpdater(opts, setOpts, saveOptions);

  // Build the node forest once (the selection is fixed while the modal is open);
  // the preview recomputes from it as options change. Rendered mode applies the
  // typographic glyphs exactly when the app displays them (not persisted).
  const nodes = "nodes" in props.request ? props.request.nodes : exportNodesFor(props.request.ids);
  const project = exportDepthProjection(nodes, "nodes" in props.request && props.request.groupedDepth);
  const depth = createMemo(() => opts().maxDepth ?? "all");
  const projection = createMemo(() => project(depth()));
  // Name the preserved syntax after the selection's actual format (GH #352).
  const sourceLabel = () => {
    const formats = new Set(nodes.map((n) => n.format ?? "md"));
    if (formats.size === 1 && formats.has("org")) return "Org";
    if (formats.size === 1) return "Markdown";
    return "Markdown/Org";
  };
  const payload = createMemo(() => {
    warmRev();
    const { nodes: visibleNodes, maxDepth } = projection();
    const markupOptions = {
      ...opts(), maxDepth, resolveBlockRef,
      resolveEmbed: (name: string, args: string[]) => {
        const result = warmedMacros.get(macroKey(name, args));
        return result?.kind === "nodes" ? [
          ...result.nodes,
          ...[result.note, result.truncation].filter((text): text is string => !!text).map(raw => ({raw, children:[]})),
        ] : null;
      },
    };
    if (format() === "opml") return exportOpml(visibleNodes, markupOptions);
    if (format() === "html") return exportHtml(visibleNodes, markupOptions);
    const expanding = new Set<string>(), kinds = new Map<string, string>();
    let expansions = 0;
    const resolveMacro = (name: string, args: string[]) => {
      const key = macroKey(name, args);
      const warmed = warmedMacros.get(key);
      if (warmed?.kind === "text") return { raw: "", format: "md" as const, text: warmed.text };
      if (warmed?.kind === "nodes") {
        // This callback reenters exportOutline, so its per-call rendering budget
        // cannot protect it. One preview owns the cycle/depth/fan-out budget.
        if (expanding.has(key) || expanding.size >= 64 || expansions >= EMBED_EXPORT_NODE_LIMIT) {
          return { raw: "", format: "md" as const, text: "[embed expansion omitted]" };
        }
        expansions++;
        expanding.add(key);
        try {
          const body = exportOutline(warmed.nodes, {
            ...opts(),
            content: "rendered",
            indent: "spaces",
            typographicGlyphs: typographyMode() === "render",
            resolveBlockRef,
            resolveMacro,
          });
          const lines = [body || warmed.emptyText, warmed.note, warmed.truncation].filter((s): s is string => !!s);
          return { raw: "", format: "md" as const, text: lines.join("\n") };
        } finally { expanding.delete(key); }
      }
      return resolveExportMacro(name, args, kinds);
    };
    return exportOutline(visibleNodes, {
      ...markupOptions,
      typographicGlyphs: typographyMode() === "render",
      resolveBlockRef,
      resolveMacro,
    });
  });

  const copy = () => {
    if (warming()) return;
    const request = exportModal();
    void writeClipboardText(payload())
      .then(() => { pushToast(msg("export-modal-copied-to-clipboard"), "success"); if (exportModal() === request) closeExportModal(); })
      .catch(() => pushToast(msg("export-modal-couldn-t-copy-clipboard-write-failed"), "error"));
  };

  let disposed = false;
  onCleanup(() => {
    disposed = true;
    warmedRefs.clear();
  });

  onMount(() => {
    setWarming(true);
    void warmExportResolutionsOwned(nodes, warmedMacros, graphOwner(() => !disposed), warmedRefs).finally(() => {
      if (disposed) return;
      setWarmRev(warmRev() + 1);
      setWarming(false);
    });

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
        e.preventDefault();
        copy();
      }
    };
    // The modal's own window (the window it was opened in); OG-MULTIWINDOW P1.
    onCleanup(listen(activeWindow(), "keydown", onKey, true));
  });

  const visibleToggles = () => format() === "text" ? [...COMMON_TOGGLES, ...TEXT_TOGGLES] : COMMON_TOGGLES;
  const toggleDisabled = (t: ExportToggle) =>
    format() === "text"
      && ((t.sourceOnly && opts().content === "rendered") || (t.renderedOnly && opts().content !== "rendered"));
  const toggleTitle = (toggle: ExportToggle) => {
    if (format() === "text" && toggle.sourceOnly && opts().content === "rendered") return t("export-prose-plain-text-output-has-no-markup-markers-to-remove");
    if (format() === "text" && toggle.renderedOnly && opts().content !== "rendered") return t("export-prose-only-applies-to-plain-text-output");
    return undefined;
  };

  const blockCount = "nodes" in props.request ? props.request.count : props.request.ids.length;
  return (
    <div class="modal-overlay" onClick={closeExportModal}>
      <div ref={root} class="export-modal" onClick={(e) => e.stopPropagation()}>
        <div class="export-head">{t("export-modal-copy-export")}<span class="export-count">{t("export-modal-block-count", { count: blockCount })}</span>
        </div>

        <textarea class="export-preview" readonly spellcheck={false} value={payload()} />

        <div class="export-opts">
          {/* OG 1.0.0 exposes Text/OPML/HTML together at
              src/main/frontend/components/export.cljs:148-162. */}
          <div class="export-opt-row export-indent">
            <span class="export-opt-label">{t("export-modal-format")}</span>
            <For each={FORMAT_STYLES}>
              {(s) => (
                <button
                  class="export-indent-btn"
                  classList={{ active: format() === s.value }}
                  onClick={() => setFormat(s.value)}
                >
                  {render(s.label)}
                </button>
              )}
            </For>
          </div>
          <Show when={format() === "text"}>
            {/* OG keeps content indentation, property, and newline controls
                Text-only (components/export.cljs:190-206,240-260). */}
            <div class="export-opt-row export-indent">
              <span class="export-opt-label">{t("export-modal-content")}</span>
              <For each={CONTENT_STYLES}>
                {(s) => (
                  <button
                    class="export-indent-btn"
                    classList={{ active: opts().content === s.value }}
                    title={render(s.hint)}
                    onClick={() => update({ content: s.value })}
                  >
                    {s.value === "source" ? sourceLabel() : render(s.label)}
                  </button>
                )}
              </For>
            </div>
            <div class="export-opt-row export-indent">
              <span class="export-opt-label">{t("export-modal-indent")}</span>
              <For each={INDENT_STYLES}>
                {(s) => (
                  <button
                    class="export-indent-btn"
                    classList={{ active: opts().indent === s.value }}
                    title={render(s.hint)}
                    onClick={() => update({ indent: s.value })}
                  >
                    {render(s.label)}
                  </button>
                )}
              </For>
            </div>
          </Show>
          <label class="export-opt-row export-indent">
            <span class="export-opt-label">{t("export-modal-level")}</span>
            <select
              value={opts().maxDepth}
              onChange={(e) => {
                const value = e.currentTarget.value;
                update({ maxDepth: value === "all" ? "all" : Number(value) });
              }}
            >
              <For each={MAX_DEPTHS}>
                {(depth) => <option value={depth}>{depth}</option>}
              </For>
            </select>
          </label>
          <div class="export-opt-row export-toggles">
            {/* Cleanup + depth are shared by Text/OPML/HTML in OG
                (components/export.cljs:207-238,262-275). */}
            <For each={visibleToggles()}>
              {(t) => (
                <label
                  class="export-toggle"
                  classList={{ "export-toggle-moot": toggleDisabled(t) }}
                  title={toggleTitle(t)}
                >
                  <input
                    type="checkbox"
                    disabled={toggleDisabled(t)}
                    checked={opts()[t.key] as boolean}
                    onChange={(e) => update({ [t.key]: e.currentTarget.checked } as Partial<ExportOptions>)}
                  />
                  <span>{render(t.label)}</span>
                </label>
              )}
            </For>
          </div>
        </div>

        <DialogActions
          cancel={<button class="export-btn-secondary" onClick={closeExportModal}>{t("export-modal-close")}</button>}
          primary={
            <button
              class="export-btn-primary"
              disabled={warming()}
              onClick={copy}
            >
              {warming() ? t("export-modal-resolving") : t("export-modal-copy")}
            </button>
          } />
      </div>
    </div>
  );
}
