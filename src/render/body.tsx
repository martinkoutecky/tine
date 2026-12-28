import { calloutParts } from "./previewItems";
import { isInlineFlow, type Blocks, shownBlock } from "./renderedText";
import { bindCard, BodySourceContext, sourceText, type CodeEditAction } from "./shown";
import { t } from "../i18n";
import { codeWrapping } from "../codeDisplay";
import { codeGutterStyle, LineGutter } from "./LineGutter";
import { TableWrap, longCellClass } from "./TableWrap";
// Block-body rendering: splits a block's text lines into paragraphs, fenced
// code blocks (syntax-highlighted), and markdown tables.

import { For, Index, Show, createMemo, createRenderEffect, createResource, useContext, type JSX } from "solid-js";
import { Dynamic } from "solid-js/web";
import { renderInlines, renderRawHtml, renderSanitizedHtml, MathView, CopyButton } from "./inline";
import { labelText, evalCalc, isCalcLang, parseBody, renderedProperties, stripPlanningLines } from "../text";
import { EmojiText } from "./emoji";
import type { Block as AstBlock, Inline as AstInline, ListItem as AstListItem, Format } from "../text/ast";
import { hiccupToHtml } from "./hiccup";
import { coarseSpanAttrs, plainSpanAttrs, utf8ByteToUtf16Offset, type SpanDomAttrs } from "./spans";
import { toggleListItemAtIndex, formatForBlock, node as docNode } from "../document";
import { PropertyRows } from "./PropertyRows";
import { isPropertyLine } from "./block";
import { TableV2, tableV2Options, type TableV2Options } from "./tableV2";
import { isQuarantined, parsedPropertiesOf, parserReady } from "../text/parse";
import { createNearBlockMount } from "../actions";
import { slots } from "./slots";
import { inspectBeginQuery, type BeginQueryMatch } from "./beginQuery";
import { readOr } from "../interface";
import "./codeBlock.css";
import { hasQueryMacroCandidate, queryItems } from "./queryItems";
import { PeekContext } from "./PeekPopup";
import { CodeLanguage } from "./CodeLanguage";

function escapeHtml(code: string): string {
  return code.replace(/&/g, "&amp;").replace(/</g, "&lt;");
}

// highlight.js/common is large — load on first code block, cache the promise.
let hljsMod: Promise<typeof import("highlight.js/lib/common").default> | null = null;
function loadHljs() {
  if (!hljsMod) hljsMod = import("highlight.js/lib/common").then((m) => m.default);
  return hljsMod;
}

// A fenced code block: renders escaped (plain) immediately, then upgrades to
// syntax-highlighted once highlight.js loads. The highlight result is memoized
// (highlightAuto is expensive) so re-renders don't re-tokenize.
function CodeBlock(props: { code: string; lang: string; spanAttrs?: SpanDomAttrs }): JSX.Element {
  const editSource = useContext(BodySourceContext)?.codeEditAction;
  const lines = createMemo(() => (props.code.endsWith("\n") ? props.code.slice(0, -1) : props.code).split("\n"));
  const [hljs] = createResource(loadHljs);
  const html = createMemo(() => {
    const h = readOr(hljs, undefined, "highlight.js");
    if (!h) return escapeHtml(props.code);
    try {
      if (props.lang && h.getLanguage(props.lang)) {
        return h.highlight(props.code, { language: props.lang }).value;
      }
      return h.highlightAuto(props.code).value;
    } catch {
      return escapeHtml(props.code);
    }
  });
  return (
    <pre class="code-block" style={codeGutterStyle(lines().length)} classList={{ "code-wrapping": codeWrapping() }} {...(props.spanAttrs ?? {})}>
      <CodeLanguage lang={props.lang} onEdit={props.spanAttrs && editSource?.() ? () => editSource()?.(Number(props.spanAttrs!["data-so"])) : undefined} />
      <CopyButton text={props.code} title={t("render-copy-code")} class="code-copy" />
      {/* GH #970: the gutter lives inside the code, so its mirror inherits the code's text layout. */}
      <code class="hljs"><LineGutter lines={lines()} code /><span class="code-text" ref={text => {
        bindCard(text);
        createRenderEffect(() => {
          const markup = html();
          if (/[<&\r\0]/.test(markup)) text.innerHTML = markup;
          else text.textContent = markup;
        });
      }} /></code>
    </pre>
  );
}

// A ```calc block: each input line on the left, its evaluated result on the
// right (Logseq's calculator). The raw text is unchanged — render-only.
// Exported so the editor can show the SAME live results panel while you type.
export function CalcBlock(props: { src: string; spanAttrs?: SpanDomAttrs }): JSX.Element {
  const lines = createMemo(() => evalCalc(props.src));
  return (
    <div class="calc-block" {...(props.spanAttrs ?? {})}>
      <For each={lines()}>
        {(ln, i) => (
          <>
            <div class="calc-lineno">{i() + 1}</div>
            <div class="calc-in" classList={{ "calc-error": !!ln.error }}>{ln.input || " "}</div>
            <div class="calc-out" classList={{ "calc-error": !!ln.error }}>
              {ln.output ?? ""}
              <Show when={ln.output !== null && !ln.error}>
                <CopyButton text={ln.output!} title={t("render-copy-result")} class="calc-copy" />
              </Show>
            </div>
          </>
        )}
      </For>
    </div>
  );
}

// ===========================================================================
// AST block renderer (lsdoc). Renders a Tine block's parsed `Block[]`. The FIRST
// node is the header (bullet/heading); Block.tsx wraps it with marker/priority/
// heading chrome, so here we just render each block's content.
// See subagent-tasks/notes/ast-render-contract.md.
// ===========================================================================

const CALLOUT_TYPES = ["note", "tip", "important", "caution", "warning", "pinned"];

// OG 6e7afa8eb ui/admonition maps these six types to svg/note, svg/tip,
// svg/important, svg/caution, svg/warning, and svg/pinned respectively
// (og/src/main/frontend/ui.cljs:825-840); block dispatches the same types at
// og/src/main/frontend/components/block.cljs:3286-3302. Use Tine's existing
// Twemoji image renderer while preserving that one-distinct-icon-per-type contract.
const ADMONITION_ICONS: Record<string, string> = {
  note: "📝",
  tip: "💡",
  important: "❗",
  caution: "⚠️",
  warning: "🚨",
  pinned: "📌",
};

function AdmonitionIcon(props: { type: string }): JSX.Element {
  return (
    <span
      class={`admonition-icon admonition-icon-${props.type}`}
      role="img"
      aria-label={t("render-icon", { name: String(props.type) })}
      title={`${props.type[0].toUpperCase()}${props.type.slice(1)}`}
    >
      <EmojiText text={ADMONITION_ICONS[props.type]} />
    </span>
  );
}

/** An inline-flow block with NO visible content — empty inlines or only whitespace /
 *  line breaks. An empty block body (`- `) parses to `[empty bullet, paragraph " "]`,
 *  which `renderBlocks` would `<br>`-join into a stray second line box (≈2 lines tall) —
 *  making an empty/spacer bullet ~25px taller than its editor and jump on click (issue
 *  #12). Dropping these renders an empty block as one empty line (min-height keeps it
 *  clickable), matching the editor's height. */
function isEmptyInlineFlow(b: AstBlock): boolean {
  if (!isInlineFlow(b)) return false;
  return b.inline.every(
    (i) => (i.k === "plain" && i.text.trim() === "") || i.k === "break" || i.k === "hardbreak"
  );
}

const paint: Blocks<{ blockId: string | undefined; macroExpansion: boolean; format: Format; tableOptions: TableV2Options | undefined }> = {
  flow({ blockId, macroExpansion, format }, b, sz) {
    const inner = renderInlines(b.inline, blockId, true, macroExpansion, format);
    return sz != null && sz >= 1 && sz <= 6
      ? <span class={`heading-text h${sz}`} {...(coarseSpanAttrs(b.span) ?? {})}>{inner}</span> : inner;
  },
  fence: (_, b, lang) => isCalcLang(lang)
    ? <CalcBlock src={b.code} spanAttrs={coarseSpanAttrs(b.span)} />
    : <CodeBlock code={b.code} lang={lang} spanAttrs={coarseSpanAttrs(b.span)} />,
  quote: ({ blockId, macroExpansion, format, tableOptions }, b) => renderQuote(b, blockId, macroExpansion, format, tableOptions),
  custom: ({ blockId, macroExpansion, format, tableOptions }, b) => renderCustom(b, blockId, macroExpansion, format, tableOptions),
  list: ({ blockId, macroExpansion, format, tableOptions }, b) => <AstList items={b.items} blockId={blockId} spanAttrs={coarseSpanAttrs(b.span)} macroExpansion={macroExpansion} format={format} tableOptions={tableOptions} />,
  table: ({ blockId, macroExpansion, format, tableOptions }, b) => renderTable(b, blockId, macroExpansion, format, tableOptions),
  properties: ({ blockId, macroExpansion, format }, b) => renderProps(b, blockId, macroExpansion, format),
  hr: (_, b) => <hr class="md-hr" {...(coarseSpanAttrs(b.span) ?? {})} />,
  displayed_math: (_, b) => <MathView tex={b.text} display={true} spanAttrs={coarseSpanAttrs(b.span)} />,
  latex_env: (_, b) => <MathView tex={`\\begin{${b.name}}${b.content}\\end{${b.name}}`} display={true} spanAttrs={coarseSpanAttrs(b.span)} />,
  raw_html: (_, b) => renderRawHtml(b.text, coarseSpanAttrs(b.span)),
  footnote_def: ({ blockId, macroExpansion, format }, b) => (
      <div class="footnote-def" {...(coarseSpanAttrs(b.span) ?? {})}>
        <sup class="footnote-ref">{b.name}</sup> {renderInlines(b.inline, blockId, true, macroExpansion, format)}
      </div>
    ),
  hiccup(_, b) {
    // OG 6e7afa8eb inserts direct block Hiccup only after safe-read,
    // serialization, and sanitization
    // (src/main/frontend/components/block.cljs:1554-1562 and
    // src/main/frontend/components/block.cljs:3266-3271). Tine's bounded
    // transcriber is the safe-read equivalent.
    const html = hiccupToHtml(b.v);
    if (html !== null) return renderSanitizedHtml(html, coarseSpanAttrs(b.span));
    return <span class="ast-hiccup" {...(coarseSpanAttrs(b.span) ?? {})}>{b.v}</span>;
  },
};

/** Render a Tine block's parsed content (`Block[]`). Consecutive inline-flow
 *  blocks (header + continuation paragraphs) are `<br>`-joined to match the old
 *  line-stacked look; block-level constructs render standalone. */
export function renderBlocks(
  blocks: AstBlock[],
  blockId?: string,
  headingLevel?: number | null,
  macroExpansion = false,
  format: Format = "md",
  tableOptions?: TableV2Options,
): JSX.Element {
  const context = { blockId, macroExpansion, format, tableOptions };
  const draw = (b: AstBlock) => shownBlock(b, null, paint, context);
  const propertyEntries = renderedProperties(blocks, format);
  const first = blocks.find(block => block.kind === "properties");
  const displayBlocks = blocks.filter(block => block.kind !== "properties" || block === first)
    .map(block => block === first ? { ...first, props: propertyEntries } : block);
  const content = (
    <For each={displayBlocks}>
      {(b, i) => b.kind === "src" || b.kind === "example" ? draw(b) : (
        <>
          <Show when={i() > 0 && isInlineFlow(b) && isInlineFlow(displayBlocks[i() - 1])}>
            <br />
          </Show>
          {/* A `# heading` block's size applies ONLY to the heading's own line (the
              first inline-flow node), NOT to continuation constructs in the same block
              (e.g. a `> quote` under it) — matching OG. The heading level comes from
              the facet cache (facetsOf); we wrap just block 0. */}
          <Show when={i() === 0 && headingLevel && isInlineFlow(b) && b.kind !== "heading"} fallback={draw(b)}>
            <span class={`heading-text h${headingLevel}`} {...(coarseSpanAttrs(b.span) ?? {})}>{draw(b)}</span>
          </Show>
        </>
      )}
    </For>
  );
  if (!isQuarantined(blocks)) return content;
  return (
    <span class="parse-quarantine" title={t("render-this-block-couldn-t-be-parsed-and-is-shown-as-raw-text")}>
      {content}
    </span>
  );
}

function renderQuote(b: Extract<AstBlock, { kind: "quote" }>, blockId?: string, macroExpansion = false, format: Format = "md", tableOptions?: TableV2Options): JSX.Element {
  const parts = calloutParts(b);
  if (parts) {
    const { type, head, markup, body } = parts.split();
    return (
      <div class={`callout callout-${type}`} {...(coarseSpanAttrs(b.span) ?? {})}>
        <div class="callout-title">
          {head.span ? <span class="callout-label" {...plainSpanAttrs(head.span, head.span_map)}>{head.text}</span> : head.text}{renderInlines(markup, blockId, true, macroExpansion, format)}
        </div>
        <div class="callout-body">{renderBlocks(body, blockId, undefined, macroExpansion, format, tableOptions)}</div>
      </div>
    );
  }
  return <blockquote class="md-quote" {...(coarseSpanAttrs(b.span) ?? {})}>{renderBlocks(b.children, blockId, undefined, macroExpansion, format, tableOptions)}</blockquote>;
}

function renderCustom(b: Extract<AstBlock, { kind: "custom" }>, blockId?: string, macroExpansion = false, format: Format = "md", tableOptions?: TableV2Options): JSX.Element {
  const type = b.name.toLowerCase();
  if (CALLOUT_TYPES.includes(type)) {
    return (
      <div class={`callout callout-${type}`} {...(coarseSpanAttrs(b.span) ?? {})}>
        <div class="callout-title"><AdmonitionIcon type={type} />{type.toUpperCase()}</div>
        <Show when={b.children.length > 0}>
          <div class="callout-body">{renderBlocks(b.children, blockId, undefined, macroExpansion, format, tableOptions)}</div>
        </Show>
      </div>
    );
  }
  if (type === "quote") return <blockquote class="md-quote" {...(coarseSpanAttrs(b.span) ?? {})}>{renderBlocks(b.children, blockId, undefined, macroExpansion, format, tableOptions)}</blockquote>;
  // OG 6e7afa8eb preserves non-special Custom blocks in a div whose class is
  // the custom name (og/src/main/frontend/components/block.cljs:3309-3313).
  return <div class={type} {...(coarseSpanAttrs(b.span) ?? {})}>{renderBlocks(b.children, blockId, undefined, macroExpansion, format, tableOptions)}</div>;
}

function renderTable(b: Extract<AstBlock, { kind: "table" }>, blockId?: string, macroExpansion = false, format: Format = "md", tableOptions?: TableV2Options): JSX.Element {
  // OG dispatches table v2 only when the resolved component version is 2
  // (`og/src/main/frontend/components/block.cljs:3075-3079`). The
  // block-property resolver is built from the same parsed body that supplies
  // this table.
  if (tableOptions?.version === 2) {
    return (
      <TableV2
        table={b}
        options={tableOptions}
        spanAttrs={coarseSpanAttrs(b.span)}
        renderCell={(cell) => renderInlines(cell, blockId, true, macroExpansion, format)}
      />
    );
  }
  const al = (i: number) => {
    const align = b.aligns[i] ?? null;
    return align ? { "text-align": align } : undefined;
  };
  // One pane-bounded viewport for Markdown and Org tables (I-12).
  return (
    <TableWrap>
      <table class="md-table" {...(coarseSpanAttrs(b.span) ?? {})}>
        <Show when={b.header}>
          <thead>
            <tr>
              <For each={b.header!}>{(cell, i) => <th class={longCellClass(labelText(cell, "drawn"))} style={al(i())}>{renderInlines(cell, blockId, true, macroExpansion, format)}</th>}</For>
            </tr>
          </thead>
        </Show>
        <tbody>
          <For each={b.rows}>
            {(row) => (
              <tr>
                <For each={row}>{(cell, i) => <td class={longCellClass(labelText(cell, "drawn"))} style={al(i())}>{renderInlines(cell, blockId, true, macroExpansion, format)}</td>}</For>
              </tr>
            )}
          </For>
        </tbody>
      </table>
    </TableWrap>
  );
}

function renderProps(b: Extract<AstBlock, { kind: "properties" }>, blockId?: string, macroExpansion = false, format: Format = "md"): JSX.Element {
  return <PropertyRows entries={b.props} format={formatForBlock(blockId) ?? format} blockId={blockId} macroExpansion={macroExpansion} />;
}

// An in-block list from the AST (`ListItem[]`).
function AstList(props: { items: AstListItem[]; blockId?: string; spanAttrs?: SpanDomAttrs; macroExpansion?: boolean; format?: Format; tableOptions?: TableV2Options }): JSX.Element {
  const sourceRaw = useContext(BodySourceContext)?.raw;
  // A body with no block (the opening text, D-20261119-PG) has no line to
  // tick: its checkbox is drawn, inert, and a click on it is the host's.
  const detached = !props.blockId;
  const ordered = props.items[0]?.ordered ?? false;
  return (
    <Dynamic component={ordered ? "ol" : "ul"} class="md-list" {...(props.spanAttrs ?? {})}>
      <For each={props.items}>
        {(item) => (
          <li
            class="md-list-item"
            value={item.checkbox === undefined ? item.number : undefined}
            classList={{
              "has-checkbox": item.checkbox !== undefined,
              "has-term": !!item.name && item.name.length > 0,
            }}
          >
            <Show when={item.checkbox !== undefined}>
              <span
                class="block-checkbox"
                classList={{ checked: item.checkbox === true }}
                role="checkbox"
                aria-checked={item.checkbox === true}
                aria-disabled={detached || undefined}
                onClick={detached ? undefined : (e) => {
                  e.stopPropagation();
                  if (sourceRaw !== undefined) toggleAstCheckbox(props.blockId!, sourceRaw, item);
                }}
              />{" "}
            </Show>
            {/* Markdown definition-list term (`term\n: def`): the item's label,
                rendered inline before its definition body (lsdoc render contract). */}
            <Show when={item.name && item.name.length > 0}>
              <span class="md-list-term">{renderInlines(item.name!, props.blockId, true, props.macroExpansion ?? false, props.format)}</span>{" "}
            </Show>
            {renderBlocks(item.content, props.blockId, undefined, props.macroExpansion ?? false, props.format, props.tableOptions)}
            <Show when={item.items.length > 0}>
              <AstList items={item.items} blockId={props.blockId} macroExpansion={props.macroExpansion} format={props.format} tableOptions={props.tableOptions} />
            </Show>
          </li>
        )}
      </For>
    </Dynamic>
  );
}

/** The body's render blocks: the WHOLE re-bulleted raw parsed by lsdoc (one parse,
 *  shared with the facet cache), MINUS the nodes whose chrome Block.tsx draws —
 *  `properties` (chips) and standalone SCHEDULED/DEADLINE lines (date badges). The
 *  marker/priority/heading are facet FIELDS on `blocks[0]` (not inline), so the body
 *  renders markerless automatically. The bundle identifies the exact planning
 *  timestamps to hide, leaving any body text in the same inline flow. */
function bodyBlocks(parsed: AstBlock[], raw: string): AstBlock[] {
  if (isQuarantined(parsed)) return parsed;
  // Drop `properties` (chips in chrome), then remove only the parser-confirmed
  // whole-line planning timestamp from its inline flow. A trailing body line can
  // share that Paragraph (#75), so filtering the entire block would eat content.
  return stripPlanningLines(parsed, raw).filter(
    (b) => b.kind !== "properties" && !isEmptyInlineFlow(b)
  );
}

function renderBody(raw: string, format: Format, blockId?: string, headingLevel?: number | null, macroExpansion = false, codeEditAction?: CodeEditAction, untitled = false): JSX.Element {
  // One parse supplies both the visible body and its property-dependent table
  // presentation. This stays on AstBody's path, so SheetGrid cells inherit it.
  const parsed = parseBody(raw, format, untitled);
  const properties = parsedPropertiesOf(parsed);
  const blocks = bodyBlocks(parsed, raw);
  return <BodySourceContext.Provider value={{ raw, source: sourceText(raw), codeEditAction }}>
        {renderBlocks(blocks, blockId, headingLevel, macroExpansion, format, tableV2Options(properties))}
      </BodySourceContext.Provider>;
}

/** One parsed construct as the view draws it, where the editor shows it; `codeEditAction` edits a code card there. */
export function renderPreviewBlock(block: AstBlock, blockId: string, format: Format, codeEditAction: CodeEditAction): JSX.Element {
  return <BodySourceContext.Provider value={{ codeEditAction }}>
    {renderBlocks([block], blockId, block.kind === "bullet" ? block.size : undefined, false, format)}
  </BodySourceContext.Provider>;
}

/** Render a block's body. Parses the WHOLE block's `raw` (re-bulleted like OG, via
 *  `parseBody`) SYNCHRONOUSLY into lsdoc's AST and renders it (`bodyBlocks` →
 *  `renderBlocks`), skipping the property/planning nodes that Block.tsx renders as
 *  chrome. So lsdoc is the single source for the body AND (via the facet cache) the
 *  header chrome — no `blockView` re-derivation.
 *
 *  The parser is initialized once before first paint (main.tsx / capture.tsx). The
 *  `<Show>` fallback renders the raw text literally and only triggers if the wasm
 *  parser failed to load (degraded mode), so content is never silently blank. */
/** Deferred (off-screen) placeholder text: raw minus property lines (cheap, no
 *  parse) — a good height proxy, replaced by the real render once near. Split out
 *  of `AstBody` so a block ALREADY near (render-once-keep latches every block that
 *  has scrolled in) never computes a placeholder it will not show, and the line
 *  split happens once for the height reserve and the text together. */
function placeholderLines(raw: string): string[] {
  return raw.split("\n").filter((l) => !isPropertyLine(l));
}
function PlaceholderText(props: { raw: string }): JSX.Element {
  return <>{placeholderLines(props.raw).join("\n")}</>;
}

/** One line-flow of a body with inline query macros: its pieces, each query with its place in the text. */
interface QueryRun {
  source: ReturnType<typeof sourceText>;
  entries: { inline: AstInline; extent?: ReturnType<ReturnType<typeof queryItems>>[number]["extent"] }[];
  span: Extract<AstBlock, { kind: "paragraph" }>["span"];
  heading?: number | null;
}

/** `untitled`: `raw` is no block (a page's opening text): nothing on its first
 *  line is lifted as a block header (`parseBlock`). */
export function AstBody(props: { raw: string; blockId?: string; format?: Format; headingLevel?: number | null; macroExpansion?: boolean; codeEditAction?: CodeEditAction; untitled?: boolean }): JSX.Element {
  // P1 block-render virtualization (see docs/adr): defer the synchronous parse +
  // AST→DOM build until the block is near the viewport. Render-once-keep: once a
  // block has rendered (latched by id in `renderedBlocks`) it renders eagerly
  // forever — no second placeholder↔real transition, so zero scroll-height churn.
  const observe = createNearBlockMount(props);
  const insidePeek = useContext(PeekContext);
  // The general AST render rebuilds on raw text edits. Inline query blocks
  // own resources/editor state, so keep their inline slots and pass fresh
  // parser-owned spans as reactive props instead of rebuilding those hosts.
  // Admission stays near-viewport and parser-confirmed; other AST shapes and
  // previews retain their existing renderer.
  // A BEGIN_QUERY host stays while its query is the same: a fold of the block is a change of its text. A hover preview
  // never mounts a live query (GH #735). One memo finds both kinds, so an ordinary row pays for one.
  const queryHost = createMemo((before: { begin: BeginQueryMatch } | { runs: QueryRun[] } | undefined): typeof before => {
    if (!observe.near() || !parserReady() || insidePeek) return undefined;
    const format = props.format ?? "md";
    const begin = inspectBeginQuery(props.raw, format);
    if (begin) return before && "begin" in before && JSON.stringify(before.begin) === JSON.stringify(begin) ? before : { begin };
    if (props.macroExpansion || !props.raw.includes("{{")) return undefined;
    const parsed = parseBody(props.raw, format, props.untitled);
    if (isQuarantined(parsed)) return undefined;
    const blocks = bodyBlocks(parsed, props.raw);
    if (!blocks.every(isInlineFlow)) return undefined;
    const flows = blocks as Extract<AstBlock, { kind: "paragraph" | "bullet" | "heading" }>[];
    const candidates = flows.map(flow => hasQueryMacroCandidate(flow.inline));
    if (!candidates.some(Boolean)) return undefined;
    const items = queryItems(props.raw, format), source = sourceText(props.raw); // one walk of the text for all its entries
    const runs = blocks.map((block, index) => {
      const flow = block as Extract<AstBlock, { kind: "paragraph" | "bullet" | "heading" }>;
      return { source, entries: candidates[index] ? items(flow.inline)
        : flow.inline.map(inline => ({ inline, extent: undefined })), span: flow.span,
        heading: flow.kind === "heading" ? flow.size && flow.size >= 1 && flow.size <= 6 ? flow.size : undefined
          : index === 0 ? props.headingLevel : undefined };
    });
    return runs.some(run => run.entries.some(entry => entry.extent)) ? { runs } : undefined;
  }, undefined);
  const beginQuery = () => { const host = queryHost(); return host && "begin" in host ? host.begin : undefined; };
  const queryRuns = () => { const host = queryHost(); return host && "runs" in host ? host.runs : undefined; };
  return (
    <Show
      when={observe.near()}
      fallback={
        <span
          class="ast-fallback ast-deferred"
          style={estimateBodyReserve(placeholderLines(props.raw), props.headingLevel ?? null)}
          ref={observe}
        >
          <PlaceholderText raw={props.raw} />
        </span>
      }
    >
      <Show when={parserReady()} fallback={<span class="ast-fallback"><PlaceholderText raw={props.raw} /></span>}>
        <Show when={queryHost()} fallback={renderBody(props.raw, props.format ?? "md", props.blockId, props.headingLevel, props.macroExpansion ?? false, props.codeEditAction, props.untitled)}>
          <Show when={beginQuery()} keyed fallback={
          <Index each={queryRuns()}>{(run, blockIndex) => {
            const { QueryMacro } = slots();
            const content = <Index each={run().entries}>{entry => <Show when={!!entry().extent}
              fallback={renderInlines([entry().inline], props.blockId, true, false, props.format, props.raw, run().source)}>
              <QueryMacro body={`${entry().extent!.name} ${entry().extent!.argument}`} blockId={props.blockId}
                hostRaw={{ raw: props.raw, format: props.format ?? "md" }}
                sourceExtent={entry().extent} sourceRaw={props.raw.slice(entry().extent!.start, entry().extent!.end)} />
            </Show>}</Index>;
            return <><Show when={blockIndex > 0}><br /></Show>
              <Show when={run().heading} fallback={content}>
                <span class={`heading-text h${run().heading}`} {...(coarseSpanAttrs(run().span) ?? {})}>{content}</span>
              </Show>
            </>;
          }}</Index>}>
            {match => { const { BeginQuery } = slots(); return <BeginQuery match={match} currentPage={props.blockId ? docNode(props.blockId)?.page : undefined} findHost={props.blockId} />; }}
          </Show>
        </Show>
      </Show>
    </Show>
  );
}

/** A cheap `min-height` for the deferred (raw-text) placeholder, so the one-time
 *  first render-in doesn't visibly jump for constructs whose raw text is a poor
 *  height proxy. Prose / lists / fenced code / tables: raw line-count ≈ rendered,
 *  so no reserve. Headings render larger than their body-size raw line; display
 *  math (`$$…$$`) and media embeds render much taller than their single raw line.
 *  Pure — NO DOM measurement (a re-measure loop is the content-visibility trap
 *  that was reverted in e2cdfc7). Values are approximate; the goal is to shrink,
 *  not eliminate, the first-view delta. */
export function estimateBodyReserve(lines: string[], headingLevel: number | null): JSX.CSSProperties | undefined {
  if (headingLevel != null) {
    // h1 ≈ 2.1em … h6 ≈ 1.3em, tracking the heading scale in app.css.
    const em = Math.max(1.3, 2.1 - (headingLevel - 1) * 0.15);
    return { "min-height": `${em.toFixed(2)}em` };
  }
  for (const l of lines) {
    const t = l.trim();
    // Display math renders as a centered block ~2.4em tall from one raw `$$` line.
    if (t.startsWith("$$")) return { "min-height": "2.4em" };
    // Image/video/audio embed renders a media box far taller than `![](…)`. The
    // true height is decode-driven (and already reflows on load today), so this is
    // a rough typical to narrow the gap, not an exact reservation.
    if (/!\[[^\]]*\]\([^)]+\)/.test(t)) return { "min-height": "6em" };
  }
  return undefined;
}

/** The first source-positioned inline of a list item's label (depth-first). */
function firstInlineSpanStart(item: AstListItem): number | undefined {
  const inInlines = (xs: AstInline[] | undefined): number | undefined => {
    for (const x of xs ?? []) {
      if (x.span) return x.span[0];
      const nested = "children" in x && Array.isArray(x.children) ? inInlines(x.children as AstInline[]) : undefined;
      if (nested !== undefined) return nested;
    }
    return undefined;
  };
  for (const block of item.content) {
    const at = "inline" in block && Array.isArray(block.inline) ? inInlines(block.inline as AstInline[]) : undefined;
    if (at !== undefined) return at;
  }
  return inInlines(item.name);
}

// Flip the clicked item's own `[ ]`/`[x]`: its label's span (a UTF-8
// offset into `sourceRaw`) names its raw line, so literal content
// (code/src/example, `$$` math, drawers) and quoted items never mis-target, and two
// items with the same label stay independent. No second recognizer of "which line
// is checkbox N" (I-12). Refuses unless the line's text before the label ends in
// the checkbox, and unless `sourceRaw` is still the block's raw.
function toggleAstCheckbox(blockId: string, sourceRaw: string, item: AstListItem) {
  const node = docNode(blockId);
  if (!node || node.raw !== sourceRaw) return;
  const start = firstInlineSpanStart(item);
  if (start === undefined) return;
  const at = utf8ByteToUtf16Offset(sourceRaw, start);
  const lineStart = sourceRaw.lastIndexOf("\n", at - 1) + 1;
  const prefix = sourceRaw.slice(lineStart, at).trimEnd();
  const token = prefix.slice(-3);
  if (token !== "[ ]" && token !== "[x]" && token !== "[X]") return;
  toggleListItemAtIndex(blockId, sourceRaw.slice(0, lineStart).split("\n").length - 1, prefix.length - 3);
}
