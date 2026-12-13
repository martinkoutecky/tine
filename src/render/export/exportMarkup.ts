import { editBlock, parseBlock, blockRegions, propertyValueInline } from "../parse";
import { isRenderHiddenProp } from "../block";
import type { RenderedTextOptions } from "../renderedText";
import { embedBlockTarget } from "../../embedTarget";
import type { Block, Format, Inline, ListItem, Span } from "../ast";
import type { ExportNode, MaxDepth } from "./exportText";
import { isCommentPresentationKey } from "../../comments/comments";
import { projectExportNodes } from "./exportProjection";
import { HIDE_ALL, joinProps, splitProps } from "../../text";

export interface MarkupExportOptions {
  includeComments?: boolean;
  preserveCommentMetadata?: boolean;
  stripLinks: boolean;
  removeEmphasis: boolean;
  removeTags: boolean;
  maxDepth?: MaxDepth;
  resolveBlockRef?: RenderedTextOptions["resolveBlockRef"];
  /** Read-only embedded outlines already resolved by the caller; null keeps the literal. */
  resolveEmbed?: (name: string, args: string[]) => ExportNode[] | null;
}

/** Roots are level 1, matching OG's shared `keep-only-level<=n` transform. */
export function includesChildren(level: number, maxDepth: MaxDepth | undefined): boolean {
  return maxDepth === undefined || maxDepth === "all" || level < maxDepth;
}

// A replaced inline owns its whole span. Property spans start at the value.
function walkExportMarkup(
  text: string, format: Format, visit: (node: Inline, base: number) => "skip" | void,
  preserveCommentMetadata = false, hidden?: (line: Span) => void,
) {
  function inlines(run: Inline[], base = 0) {
    for (const node of run) {
      if (visit(node, base) === "skip") continue;
      if ("children" in node) inlines(node.children, base);
      else if (node.k === "link" && node.label) inlines(node.label, base);
    }
  }
  function items(list: ListItem[]) {
    for (const item of list) {
      if (item.name) inlines(item.name);
      blocks(item.content);
      items(item.items);
    }
  }
  function blocks(tree: Block[]) {
    for (const block of tree) {
      if ("inline" in block) inlines(block.inline);
      else if ("children" in block) blocks(block.children);
      else if (block.kind === "list") items(block.items);
      else if (block.kind === "table") {
        if (block.header) for (const cell of block.header) inlines(cell);
        for (const row of block.rows) for (const cell of row) inlines(cell);
      }
    }
  }
  blocks(parseBlock(text, format === "org"));
  for (const property of blockRegions(text, format).properties) {
    if (isRenderHiddenProp(property.key) && !(preserveCommentMetadata && isCommentPresentationKey(property.key, true))) {
      hidden?.(property.line);
    } else inlines(propertyValueInline(property, format), property.value_range[0]);
  }
}

/** Cache key shared by discovery, native query requests and preview lookup. */
export function exportMacroKey(name: string, args: string[]): string {
  return JSON.stringify([name.toLowerCase(), args]);
}

/** Reassemble the argument used for embed targets and built-in macros. */
export function exportMacroArg(args: string[]): string {
  return args.join(", ").trim();
}

/** Collect distinct preview targets in traversal order, including later
 * resolutions. O(supplied content). A failed block reports and leaves its
 * children eligible for discovery. */
export function exportPreviewTargets(nodes: ExportNode[], onError: (error: unknown) => void) {
  const refs = new Set<string>();
  const macros = new Map<string, { name: string; args: string[] }>();
  const collect = (node: Inline) => {
    if (node.k === "link" && node.url.type === "block_ref") refs.add(node.url.v);
    if (node.k === "macro") {
      const { name, args } = node;
      macros.set(exportMacroKey(name, args), { name, args });
      if (name.toLowerCase() === "embed") {
        const uuid = embedBlockTarget(exportMacroArg(args));
        if (uuid) refs.add(uuid);
      }
    }
  };
  function addBlock(raw: string, format: Format) {
    try { walkExportMarkup(raw, format, collect); }
    catch (error) { onError(error); }
  }
  function addNodes(forest: ExportNode[]) {
    for (const node of forest) {
      addBlock(node.raw, node.format ?? "md");
      addNodes(node.children);
    }
  }
  addNodes(nodes);
  return { refs, macros, addBlock, addNodes };
}

/** Export cleanup is a policy over accepted AST spans. Literal nodes are never
 * traversed. Source mode retains all unselected bytes; HTML escapes graph text
 * and adds only serializer-owned emphasis tags. O(source bytes + AST nodes),
 * cached block parses, no regex recognition or per-line reparsing. Resolved
 * references keep target inlines with markup; literals and missing refs remain.
 * Render-hidden metadata is omitted independently of the cleanup toggles. */
export function cleanInline(text: string, format: Format, options: MarkupExportOptions, html = false): string {
  return cleanInlineResolved(text, format, options, html, new Set(), undefined, {remaining:2000});
}

function cleanInlineResolved(text: string, format: Format, options: MarkupExportOptions, html: boolean, refs: Set<string>, embeds: {raw:string; nodes:ExportNode[]}[] | undefined, budget: {remaining:number}): string {
  const patches: { start: number; end: number; text: string; tag?: boolean; embedded?:ExportNode[] }[] = [];
  const range = (span: readonly number[], base: number) => ({start:span[0] + base, end:span[1] + base});
  const escaped = (s: string) => html ? escapeXmlText(s) : s;
  walkExportMarkup(text, format, (n, base) => {
    if (!n.span) return;
    const r = range(n.span, base);
    if (n.k === "link" && n.url.type === "block_ref" && options.resolveBlockRef) {
      const uuid = n.url.v;
      const target = refs.has(uuid) || refs.size >= 64 || budget.remaining <= 0 ? null : options.resolveBlockRef(uuid);
      if (target) {
        budget.remaining--;
        const next = new Set(refs).add(uuid);
        const body = editBlock(target.raw, target.format, {kind:"visible"});
        const first = parseBlock(body, target.format === "org")[0];
        const inline = first && "inline" in first ? first.inline : [];
        const start = inline[0]?.span?.[0], end = inline[inline.length - 1]?.span?.[1];
        const raw = start !== undefined && end !== undefined
          ? new TextDecoder().decode(new TextEncoder().encode(body).slice(start, end)) : "";
        patches.push({...r, text: cleanInlineResolved(raw, target.format, options, html, next, embeds, budget)});
      }
      return "skip";
    }
    if (n.k === "macro" && n.name.toLowerCase() === "embed" && embeds) {
      const nodes = options.resolveEmbed?.(n.name, n.args);
      if (nodes) patches.push({...r, text:"", embedded:nodes});
      return "skip";
    }
    if (n.k === "tag" && options.removeTags) {
      patches.push({...r, text:"", tag:true}); return "skip";
    }
    if (n.k === "link" && options.stripLinks && n.url.type === "page_ref" && !n.label?.length) {
      patches.push({...r, text:escaped(n.url.v)}); return "skip";
    }
    if (n.k === "emphasis" && (options.removeEmphasis || html)) {
      const children = n.children;
      const first = children[0]?.span;
      const last = children[children.length - 1]?.span;
      if (first && last) {
        const tag = ({Bold:"strong", Italic:"em", Underline:"u", Strike_through:"del", Highlight:"mark"})[n.emph];
        patches.push({start:r.start, end:range(first, base).start, text:html && !options.removeEmphasis ? `<${tag}>` : ""});
        patches.push({start:range(last, base).end, end:r.end, text:html && !options.removeEmphasis ? `</${tag}>` : ""});
      }
    }
  }, options.preserveCommentMetadata, ([start, end]) => patches.push({ start, end, text: "" }));
  patches.sort((a,b) => a.start - b.start || a.end - b.end);
  // Convert sorted byte coordinates in one forward pass; no per-character map
  // and no repeated encoding/decoding for individual spans.
  let byte = 0, unit = 0;
  const toUnits = (target:number) => {
    while (byte < target && unit < text.length) {
      const cp = text.codePointAt(unit)!;
      byte += cp <= 0x7f ? 1 : cp <= 0x7ff ? 2 : cp <= 0xffff ? 3 : 4;
      unit += cp > 0xffff ? 2 : 1;
    }
    return unit;
  };
  let out = "", at = 0;
  for (const p of patches) {
    let start = toUnits(p.start);
    const end = toUnits(p.end);
    // Named presentation policy: tidy one space adjoining a removed tag.
    if (p.tag && text[start - 1] === " " && (text[end] === " " || end === text.length || text[end] === "\n" || text[end] === "\r")) start--;
    if (start < at) continue;
    out += escaped(text.slice(at,start)) + p.text;
    if (p.embedded && embeds) { embeds.push({raw:out, nodes:p.embedded}); out = ""; }
    at = end;
  }
  return out + escaped(text.slice(at));
}

/** Shared OG ref/embed transform before destination cleanup. O(admitted source
 * bytes + expanded nodes); embed depth is five (common.cljs), with a 2000-node
 * expansion budget. Missing/cyclic targets stay literal; no I/O or graph writes.
 * Callers supply semantic resolvers and need no parser offsets. */
export function expandExportNodes(nodes: ExportNode[], options: MarkupExportOptions): ExportNode[] {
  let remaining = 2000, truncated = false;
  const refBudget = {remaining:2000};
  const walk = (forest: ExportNode[], depth: number, expanded = false): ExportNode[] => forest.flatMap(node => {
    if (expanded && remaining-- <= 0) { truncated = true; return []; }
    const policy = {...options, preserveCommentMetadata: !!node.comment, stripLinks:false, removeTags:false, removeEmphasis:false};
    // Resolve refs first; embeds in the resulting inlines then splice in order.
    const resolved = cleanInlineResolved(node.raw, node.format ?? "md", {
      ...policy, resolveEmbed:undefined,
    }, false, new Set(), undefined, refBudget);
    const embedded: {raw:string; nodes:ExportNode[]}[] = [];
    const tail = cleanInlineResolved(resolved, node.format ?? "md", {
      ...policy, resolveBlockRef:undefined,
      resolveEmbed: depth < 5 && remaining > 0 ? options.resolveEmbed : undefined,
    }, false, new Set(), embedded, refBudget);
    const children = walk(node.children, depth, expanded);
    if (!embedded.length) return [{...node, raw:tail, children}];
    if (node.comment) {
      // The comment owns the expansion. Keep its source properties on this
      // root, with the materialized body/replies below it, so reimporting the
      // outline cannot turn expanded content into ordinary body siblings.
      const format = node.format ?? "md";
      const { hidden } = splitProps(node.raw, HIDE_ALL, format);
      const body = (raw: string) => splitProps(raw, HIDE_ALL, format).visible.trim();
      const nested: ExportNode[] = [];
      const continuation = (raw: string) => {
        const text = body(raw);
        if (text) nested.push({raw:text, format, children:[], hasParent:true, comment:node.comment});
      };
      embedded.forEach((segment, ix) => {
        if (ix) continuation(segment.raw);
        nested.push(...walk(projectExportNodes(segment.nodes, options.includeComments, true), depth + 1, true));
      });
      continuation(tail);
      return [{...node, raw:joinProps(body(embedded[0].raw), hidden, format), children:[...nested, ...children]}];
    }
    const result: ExportNode[] = [];
    for (const segment of embedded) {
      if (segment.raw.trim()) result.push({...node, raw:segment.raw.trimEnd(), children:[]});
      result.push(...walk(projectExportNodes(segment.nodes, options.includeComments), depth + 1, true));
    }
    if (tail.trim()) result.push({...node, raw:tail.trimStart(), children:[]});
    if (result.length) result[result.length - 1].children.push(...children);
    else result.push(...children);
    return result;
  });
  const result = walk(projectExportNodes(nodes, options.includeComments), 0);
  if (truncated) result.push({raw:"[embed expansion truncated]", children:[]});
  return result;
}

/** Parser-owned visible body for OPML/HTML: canonical metadata is omitted,
 * literals and Org body drawers remain. O(block bytes), no file I/O; parser
 * refusal propagates so export cannot silently discard content. */
export function nodeText(node: ExportNode, options: MarkupExportOptions): string {
  const format = node.format ?? "md";
  const kept = cleanInline(editBlock(node.raw, format, { kind: "visible" }), format, {...options, resolveBlockRef:undefined}).split("\n");
  while (kept.length > 1 && kept[kept.length - 1].trim() === "") kept.pop();
  return kept.join("\n");
}

export function escapeXmlText(text: string): string {
  return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

export function escapeXmlAttribute(text: string): string {
  return escapeXmlText(text)
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;")
    .replace(/\t/g, "&#9;")
    .replace(/\r\n?|\n/g, "&#10;");
}

export function nodeHtml(node: ExportNode, options: MarkupExportOptions): string {
  const format = node.format ?? "md";
  return cleanInline(editBlock(node.raw, format, {kind:"visible"}), format, {...options, resolveBlockRef:undefined}, true).trimEnd().split("\n").join("<br>\n");
}
