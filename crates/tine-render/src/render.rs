//! HTML byte rendering for print and static publication.

use crate::output_comments::{collect_wanted_doc_blocks, flat_text, OutlineNode};
use crate::print::PrintOpts;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use lsdoc::ast::{Block, Url};
use serde_json::json;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::{io, sync::Arc};
use tine_base::format::Format;
use tine_index::model::{BlockPreview, RefGroup};
use tine_index::projection::{block_to_bounded_dto, subtree_node_count};
use tine_index::{Corpus, CorpusPage};
use tine_names::link::{AssetName, Link};
use tine_names::{PageId, PageKind, PublishedSet};
use tine_query::{begin_query_payload, macro_dialect, FormFamily};
use tine_store::{Area, Store, WholeGraph};
use tine_text::authored::AuthoredId;
use tine_text::block_regions::{block_id, embed_page};
use tine_text::doc::{self, DocBlock};

mod facets;
mod lookups;
mod macro_budget;
mod query_cache;
pub(crate) mod query_source;
mod sheets;
use facets::{emit_header_facets, emit_trailer_facets, Ordinal};
use macro_budget::within as budgeted;
use query_cache::{QueryCache, QueryCacheKey, SharedQueryCache};
use sheets::SheetPath;
pub use sheets::{sheet_inputs, SheetExport, SheetIndex, SheetInput};

#[cfg(test)]
#[path = "render_tests.rs"]
mod review_tests;

pub(crate) struct RenderGraph<'a> {
    pub include_comments: bool,
    pub corpus: &'a Corpus,
    pub whole: &'a WholeGraph,
    pub store: &'a Store,
    /// The app's computed sheets (`render_sheets`); `None` when the export has no
    /// frontend, which keeps every sheet block a plain outline.
    pub sheets: Option<&'a SheetIndex>,
    /// Selected-query exports suppress counts of rows outside the selection.
    pub query_export: bool,
    /// The names the app shows as favorites; a site marks those it exports.
    pub favorites: Vec<String>,
    lookups: lookups::Lookups,
    /// The graph's `:block-hidden-properties`, read once per export.
    hidden_props: Vec<String>,
}

impl<'a> RenderGraph<'a> {
    pub(crate) fn new(
        corpus: &'a Corpus,
        whole: &'a WholeGraph,
        store: &'a Store,
        sheets: Option<&'a SheetIndex>,
    ) -> Self {
        Self {
            include_comments: true,
            corpus,
            whole,
            store,
            sheets,
            query_export: false,
            favorites: crate::publication_snapshot::HomePage::favorites(whole),
            lookups: Default::default(),
            hidden_props: whole.config().config.block_hidden_properties.clone(),
        }
    }

    /// A render of the pages in `corpus` only (single-page print): embeds,
    /// block references and query results reach other pages through the
    /// view's keyed indexes, never a whole-graph corpus (I-13, D-10).
    pub(crate) fn for_pages(
        corpus: &'a Corpus,
        whole: &'a WholeGraph,
        store: &'a Store,
        sheets: Option<&'a SheetIndex>,
    ) -> Self {
        let mut graph = Self::new(corpus, whole, store, sheets);
        graph.lookups.keyed = true;
        graph
    }

    /// The bounded preview of a block and whether its page is Org.
    fn publish_preview_block(&self, uuid: &str) -> Option<(BlockPreview, bool, bool)> {
        let hit = self.lookups.block(self.corpus, self.whole, uuid)?;
        let (block, comment) = hit.block();
        if comment && !self.include_comments {
            return None;
        }
        let page = &hit.page;
        let total = subtree_node_count(block);
        let mut remaining_nodes = 10_000;
        let mut remaining_bytes = 8 * 1024 * 1024;
        let blocks = block_to_bounded_dto(block, &mut remaining_nodes, &mut remaining_bytes)
            .into_iter()
            .collect();
        let preview = BlockPreview {
            group: RefGroup {
                page: page.name.clone(),
                kind: page.kind,
                format: Some(Format::from_path(page.id.as_str().as_ref())),
                blocks,
                evidence: Vec::new(),
            },
            truncated: total.saturating_sub(10_000 - remaining_nodes),
        };
        Some((preview, block.is_org(), comment))
    }

    fn list_pages(&self) -> Vec<&CorpusPage> {
        self.corpus.pages.iter().collect()
    }

    // Shallow query rows carry no ancestor properties. Reuse source hydration
    // (one parsed-page walk per result group) to identify excluded threads.
    fn retain_output_rows(&self, group: &mut RefGroup) {
        if self.include_comments {
            return;
        }
        let Some(doc) = self
            .lookups
            .doc(self.corpus, self.whole, &group.page, group.kind)
        else {
            group.blocks.clear();
            return;
        };
        let wanted = group.blocks.iter().map(|block| block.id.as_str()).collect();
        let mut found = HashMap::new();
        collect_wanted_doc_blocks(&doc.roots, &wanted, &mut found);
        let kept: HashSet<_> = found
            .into_iter()
            .filter_map(|(_, (block, comment))| (!comment).then(|| block.uuid.clone()))
            .collect();
        group.blocks.retain(|block| {
            block.page_property || block.page_preamble || kept.contains(&block.id.as_str().into())
        });
    }

    fn read_asset_limited(
        &self,
        name: &str,
        limit: u64,
    ) -> Result<Vec<u8>, tine_store::StoreError> {
        let id = self.store.file_id(Area::Assets, name)?;
        self.store.read(&id, Some(limit)).map(|(bytes, _)| bytes)
    }
}

/// URL/file-safe slug for a page name (links and filenames must match).
pub(crate) fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// Output slugs for the exported pages' names, assigned after filenames.
type SlugMap = std::collections::HashMap<String, String>; // keyed by `tine_names::page_key`

/// FNV-1a 64-bit hash → 8 lowercase hex chars. Deterministic across runs (unlike
/// std's `DefaultHasher`/`RandomState`, which are randomly seeded), so re-exports
/// of the same graph produce identical filenames and diffs stay small.
fn short_hash(s: &str) -> String {
    format!("{:08x}", tine_base::hash::fnv1a64(s.as_bytes()) as u32)
}

/// The base slug for a page name, made NONEMPTY: `slug(name)` when it has any
/// ASCII-alnum content, else a stable `page-<hash>` token (a title of only
/// punctuation / non-ASCII would otherwise slug to the empty string).
fn base_slug(name: &str) -> String {
    let s = slug(name);
    if s.is_empty() {
        format!("page-{}", short_hash(name))
    } else {
        s
    }
}

/// Build the per-export name→slug map guaranteeing every page a UNIQUE, NONEMPTY
/// filename. `names` must be in a deterministic order (the caller sorts by name)
/// so the same graph always yields the same assignment. On a collision the loser
/// gets a stable `-<hash>` suffix (hash of its own name, so it's stable across
/// runs — not a mutable counter); a `-<n>` counter is only a last resort if even
/// the hashed slug collides. Returns the map plus the list of `(name, base,
/// chosen)` renames so the caller can warn about them. O(n) over pages.
/// Reserved site file stems count as used, so a page named `Pages` gets `pages-<hash>`.
fn build_slug_map(names: &[&str]) -> (SlugMap, Vec<(String, String, String)>) {
    let mut map = SlugMap::with_capacity(names.len());
    // The site's own `index.html` / `pages.html` are taken before any page.
    let mut used: HashSet<String> = ["index", "pages"].map(String::from).into();
    let mut collisions = Vec::new();
    for name in names {
        let base = base_slug(name);
        let mut chosen = base.clone();
        if used.contains(&chosen) {
            chosen = format!("{base}-{}", short_hash(name));
            // Vanishingly unlikely, but stay correct: if the hashed slug also
            // collides, disambiguate with a deterministic counter.
            if used.contains(&chosen) {
                let stem = chosen.clone();
                let mut k = 2u32;
                while used.contains(&chosen) {
                    chosen = format!("{stem}-{k}");
                    k += 1;
                }
            }
            collisions.push((name.to_string(), base, chosen.clone()));
        }
        used.insert(chosen.clone());
        map.insert(tine_names::page_key(name).into_string(), chosen);
    }
    (map, collisions)
}

/// Where an exported link to the written `name` goes: the file the owner
/// opens for it (one owner call), when that file is public; `None` renders
/// the link inert. Single-page print, which has no public set, keeps the raw
/// slug.
fn link_slug(ctx: &Ctx, name: &str) -> Option<String> {
    let (Some(files), Some(graph)) = (ctx.files, ctx.graph) else {
        return Some(ctx.slug_for(name));
    };
    let file = graph.whole.resolve_written(name).file()?.clone();
    files.get(file.as_str()).cloned()
}

pub(crate) fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A print document crosses Rust -> IPC -> WebKit and base64 expands its inputs.
/// Bound both one pathological file and the complete export before any bytes are
/// read. The cumulative input ceiling keeps the resulting HTML below roughly
/// 43 MiB even when many otherwise-valid images are present.
const PRINT_ASSET_MAX_BYTES: u64 = 12 * 1024 * 1024;
const PRINT_ASSETS_TOTAL_MAX_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug)]
struct PrintAssetBudget {
    per_asset: u64,
    remaining: u64,
}

impl PrintAssetBudget {
    fn standard() -> Self {
        Self {
            per_asset: PRINT_ASSET_MAX_BYTES,
            remaining: PRINT_ASSETS_TOTAL_MAX_BYTES,
        }
    }
}

/// How an exported label that cannot open ends: the reason, and its span. The
/// label itself follows `<span class="unexported">`.
fn unexported_close(outside: bool) -> &'static str {
    if outside {
        " <small>(a file on the author’s computer)</small></span>"
    } else {
        " <small>(a file not included here)</small></span>"
    }
}

/// A picture or recording the exported page cannot show: its label (else its
/// file name) and the reason, or `unsafe_text` for a refused address.
fn omitted_media(link: &Link, label: &str, unsafe_text: &str, out: &mut String) {
    match link.exported_media().err().and_then(|why| why.outside()) {
        Some(outside) => {
            let name = link.file_label();
            let label = if label.is_empty() { &name } else { label };
            let close = unexported_close(outside);
            out.push_str(&format!("<span class=\"unexported\">{}{close}", esc(label)));
        }
        None => out.push_str(&format!("<span class=\"unsafe-link\">{unsafe_text}</span>")),
    }
}

/// Read an attached image and return it as a self-contained `data:` URI for
/// single-page print/PDF export.
fn inline_print_asset_data_uri(ctx: &Ctx, asset: &AssetName) -> Option<String> {
    let graph = ctx.graph?;
    let budget_cell = ctx.print_asset_budget?;
    let mut budget = budget_cell.borrow_mut();
    let admission_limit = budget.per_asset.min(budget.remaining);
    let bytes = graph
        .read_asset_limited(asset.as_str(), admission_limit)
        .ok()?;
    budget.remaining = budget.remaining.saturating_sub(bytes.len() as u64);
    let mime = tine_base::media_mime::from_path(asset.as_str());
    let mime = if mime.starts_with("image/") {
        mime
    } else {
        "application/octet-stream"
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

/// Where a block lives — its target page slug + its first content line — keyed by
/// the block's `id::` uuid, built from the exported (public) pages so that
/// `((block refs))` can link to the actual block (`<slug>.html#<uuid>`).
struct RefTarget {
    slug: String,
    text: String,
}
type RefIndex = std::collections::HashMap<String, RefTarget>;

struct Referrer {
    slug: String,
    page: String,
    anchor: String,
    text: String,
}
type ReverseRefIndex = std::collections::HashMap<String, Vec<Referrer>>;

fn collect_block_refs(blocks: &[DocBlock], slug: &str, refs: &mut RefIndex) {
    for b in blocks {
        if let Some(id) = block_id(b.raw(), b.is_org()) {
            refs.insert(
                id,
                RefTarget {
                    slug: slug.to_string(),
                    text: ref_target_text(b.raw(), b.is_org()),
                },
            );
        }
        collect_block_refs(&b.children, slug, refs);
    }
}

fn collect_reverse_refs(
    blocks: &[DocBlock],
    slug: &str,
    page: &str,
    anchors: &PageAnchors,
    public_targets: &RefIndex,
    reverse: &mut ReverseRefIndex,
) {
    for block in blocks {
        let anchor = anchors.get(block);
        let mut seen = HashSet::new();
        for target in block.projection().block_refs() {
            if !public_targets.contains_key(target) || !seen.insert(target.as_str()) {
                continue;
            }
            reverse.entry(target.clone()).or_default().push(Referrer {
                slug: slug.to_string(),
                page: page.to_string(),
                anchor: anchor.clone(),
                text: ref_target_text(block.raw(), block.is_org()),
            });
        }
        collect_reverse_refs(
            &block.children,
            slug,
            page,
            anchors,
            public_targets,
            reverse,
        );
    }
}

/// Append `s` HTML-escaped for an ATTRIBUTE value (`& < > " '`) — matches lsdoc's
/// `esc_attr`, so a re-emitted attribute (asset src, alt) round-trips identically.
fn esc_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Encode an opaque block id for the URL-fragment context. The same raw value is
/// HTML-escaped separately when emitted as an `id` attribute; treating these as
/// distinct contexts prevents a user-controlled `id::` from breaking either.
fn fragment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Render a block's AST to static-export HTML via `lsdoc::render_html_with`
/// without reparsing `data-*` attributes from an intermediate HTML string.
/// `depth` bounds macro recursion; outer bodies start the shared expansion budget.
fn render_body_html(blocks: &[Block], org: bool, ctx: &Ctx, depth: u8) -> String {
    macro_budget::begin_body(depth);
    struct StaticHooks<'a, 'b> {
        ctx: &'a Ctx<'b>,
        depth: u8,
        org: bool,
        snippet: bool,
    }
    impl lsdoc::RenderHooks for StaticHooks<'_, '_> {
        fn code_block(&mut self, lang: &str, code: &str, out: &mut String) {
            out.push_str("<pre class=\"code-block\"><code class=\"hljs");
            if !lang.is_empty() {
                out.push_str(" language-");
                out.push_str(&esc_attr(lang));
            }
            out.push_str("\">");
            out.push_str(&esc(code));
            out.push_str("</code></pre>");
        }
        fn math(&mut self, tex: &str, display: bool, out: &mut String) {
            let (l, r, cls) = if display {
                ("\\[", "\\]", "math math-display")
            } else {
                ("\\(", "\\)", "math")
            };
            out.push_str(&format!("<span class=\"{cls}\">{l}{}{r}</span>", esc(tex)));
        }
        fn raw_html(&mut self, raw: &str, out: &mut String) {
            out.push_str(&tine_names::html_sanitize::sanitize(raw, false));
        }
        fn hiccup_rendered(&mut self, out: &mut String, start: usize) {
            let clean = tine_names::html_sanitize::sanitize(&out[start..], false);
            out.truncate(start);
            out.push_str(&clean);
        }
        fn export_snippet(&mut self, name: &str, content: &str, out: &mut String) {
            if name == "html" {
                // Raw: the whole block is cleaned below.
                self.snippet = true;
                out.push_str(content);
            }
        }
        fn page_ref_open(&mut self, page: &str, has_label: bool, out: &mut String) -> &'static str {
            if self.org && tine_names::link::is_ambiguous_drive(page) {
                if !has_label {
                    out.push_str(&esc(page));
                }
                return "";
            }
            let key = esc_attr(tine_names::page_key(page).as_str());
            let close = match link_slug(self.ctx, page) {
                Some(slug) => {
                    out.push_str(&format!(
                        "<a class=\"ref\" href=\"{slug}.html\" data-ref=\"{key}\">"
                    ));
                    "</a>"
                }
                None => {
                    out.push_str(&format!(
                        "<span class=\"ref ref-outside\" data-ref=\"{key}\">"
                    ));
                    "</span>"
                }
            };
            if !has_label {
                out.push_str(&esc(page));
            }
            close
        }
        fn tag(&mut self, name: &str, out: &mut String) {
            let key = esc_attr(tine_names::page_key(name).as_str());
            let body = esc(name);
            match link_slug(self.ctx, name) {
                Some(slug) => out.push_str(&format!(
                    "<a class=\"tag\" href=\"{slug}.html\" data-ref=\"{key}\">#{body}</a>"
                )),
                None => out.push_str(&format!(
                    "<span class=\"tag tag-outside\" data-ref=\"{key}\">#{body}</span>"
                )),
            }
        }
        fn block_ref(&mut self, id: &str, label: Option<&str>, out: &mut String) {
            let key = &AuthoredId::folded(id);
            match self.ctx.refs.get(key) {
                Some(t) => {
                    let text = label.map_or_else(|| esc(&t.text), esc);
                    out.push_str(&format!(
                        "<a class=\"ref block-ref\" href=\"{}.html#{}\">{text}</a>",
                        t.slug,
                        fragment(key),
                    ));
                }
                None => {
                    let text = label
                        .map(str::to_owned)
                        .or_else(|| self.ctx.printed_target(id))
                        .unwrap_or_else(|| format!("(({id}))"));
                    let text = esc(&text);
                    out.push_str(&format!("<span class=\"block-ref\">{text}</span>"));
                }
            }
        }
        fn macro_call(&mut self, name: &str, args: &[String], out: &mut String) {
            out.push_str(&expand_macro(name, args, self.ctx, self.depth));
        }
        fn image(&mut self, dest: &str, alt: &str, _metadata: &str, out: &mut String) {
            let link = Link::written(dest, true);
            if link.pdf().is_some() {
                // A PDF is a document, shown as its link; no browser draws it as a picture.
                let close = self.external_link_open(dest, true, out);
                let label = match alt.is_empty() {
                    true => link.file_label(),
                    false => alt.to_owned(),
                };
                out.push_str(&format!("\u{1F4C4} {}{close}", esc(&label)));
            } else if self.ctx.inline_assets {
                let inlined = (link.attachment())
                    .and_then(|asset| inline_print_asset_data_uri(self.ctx, asset));
                if let Some(inlined) = inlined {
                    out.push_str(&format!(
                        "<img class=\"inline-image\" src=\"{}\" alt=\"{}\">",
                        esc_attr(&inlined),
                        esc_attr(alt)
                    ));
                } else {
                    out.push_str("<span class=\"print-asset-omitted\">[Image omitted from PDF: unavailable or exceeds the print size limit]</span>");
                }
            } else if let Ok(src) = link.exported_media() {
                out.push_str(&format!(
                    "<img class=\"inline-image\" src=\"{}\" alt=\"{}\">",
                    esc_attr(&src),
                    esc_attr(alt)
                ));
            } else {
                omitted_media(&link, alt, "[Unsafe image URL omitted]", out);
            }
        }
        fn media(&mut self, kind: &str, dest: &str, _metadata: &str, out: &mut String) {
            let link = Link::written(dest, true);
            if let Ok(src) = link.exported_media() {
                out.push_str(&format!(
                    "<{kind} class=\"media-embed\" controls src=\"{}\"></{kind}>",
                    esc_attr(&src)
                ));
            } else {
                omitted_media(&link, "", "[Unsafe media URL omitted]", out);
            }
        }
        fn external_link_open(&mut self, href: &str, pdf: bool, out: &mut String) -> &'static str {
            match Link::written(href, false).exported() {
                Ok(url) => {
                    let cls = if pdf {
                        "external-link pdf-link"
                    } else {
                        "external-link"
                    };
                    out.push_str(&format!("<a class=\"{cls}\" href=\"{}\">", esc_attr(&url)));
                    "</a>"
                }
                Err(why) => match why.outside() {
                    Some(outside) => {
                        out.push_str("<span class=\"unexported\">");
                        unexported_close(outside)
                    }
                    None => {
                        out.push_str("<span class=\"unsafe-link\">");
                        "</span>"
                    }
                },
            }
        }
    }
    let mut hooks = StaticHooks {
        ctx,
        depth,
        org,
        snippet: false,
    };
    let html = lsdoc::render_html_with(blocks, &render_opts(org), &mut hooks);
    // The only way out for a raw snippet. Cleaning the block at once lets a tag
    // open in one snippet and close in another; an unclosed one ends here.
    if hooks.snippet {
        tine_names::html_sanitize::sanitize(&html, true)
    } else {
        html
    }
}

/// Plain text of a block's (already property/planning-filtered) body, off the same
/// lsdoc AST the renderer uses — the unit indexed for search + snippets. Whitespace is
/// collapsed; empty for a structural-only block. NO second markup stripper.
fn ast_plain_text(blocks: &[Block]) -> String {
    tine_text::render::flatten_search_blocks(blocks, push_written_destination)
}

/// A link's written destination in search text, asked of the single link owner
/// (`tine_names::link::complex_destination`).
fn push_written_destination(url: &Url, full: &str, out: &mut String) {
    match url {
        Url::Complex { protocol, link } => out.push_str(&tine_names::link::complex_destination(
            protocol.as_deref(),
            link.as_deref(),
            Some(full),
        )),
        Url::PageRef { v }
        | Url::BlockRef { v }
        | Url::Search { v }
        | Url::File { v }
        | Url::EmbedData { v } => out.push_str(v),
    }
}

/// Parse + property/planning-filter one block body the way `render_block` does — the
/// shared front of the render and search-index paths (one lsdoc parse per call).
fn body_blocks(raw: &str, org: bool) -> Vec<Block> {
    body_blocks_with_queries(raw, org).0
}

fn body_blocks_with_queries(raw: &str, org: bool) -> (Vec<Block>, query_source::QuerySources) {
    let mut text = parsed_body(raw, org);
    let queries = query_source::restore(&mut text, raw);
    (std::mem::take(text.tree_mut()), queries)
}

pub(crate) fn parsed_body(raw: &str, org: bool) -> tine_text::BlockText {
    let mut parsed = tine_text::render::parse_block(raw, org);
    if !org {
        // Metadata rows a final quote swallowed (GH #721): the editor hides them, so
        // every native consumer of the body (HTML, print, search text) drops them too.
        tine_text::block_regions::strip_swallowed_rows(raw, &mut parsed);
    }
    tine_text::doc::strip_planning_lines(&mut parsed, raw);
    parsed
        .tree_mut()
        .retain(|b| !matches!(b, Block::Properties { .. }));
    // lsdoc's `render_html_with` formats `Url::Complex { protocol: Some(p), link: Some(l) }`
    // as `{p}://{l}`, which would turn single-colon ambiguous drives like `[[/C:docs/note.txt][x]]`
    // into `/C://docs/note.txt` before `StaticHooks` sees them. Normalize them through the single
    // link owner once here so every export hook receives the authored destination.
    if raw.contains(':') {
        let _: Result<(), std::convert::Infallible> =
            tine_text::render::walk_inlines_mut(parsed.tree_mut(), |inlines| {
                for inline in inlines {
                    if let lsdoc::ast::Inline::Link {
                        url: Url::Complex { protocol, link },
                        full,
                        ..
                    } = inline
                    {
                        if protocol.is_some() {
                            let dest = tine_names::link::complex_destination(
                                protocol.as_deref(),
                                link.as_deref(),
                                Some(full),
                            );
                            if tine_names::link::is_ambiguous_drive(&dest) {
                                *protocol = None;
                                *link = Some(dest);
                            }
                        }
                    }
                }
                Ok(())
            });
    }
    parsed
}

pub(crate) use query_source::query_for_export;

struct BeginQuery {
    title: Option<String>,
    query: String,
    /// `:remove-block-children? false` in the BEGIN_QUERY map (GH #651).
    keeps_block_children: bool,
}

enum BeginQueryInspection {
    Supported(BeginQuery),
    Unsupported,
}

/// Inspect raw authored text and use the parsed AST only as a confirmation that
/// the whole container is the one custom/query node the frontend would dispatch.
/// EDN is always sliced from `raw`; rendered/flattened AST text is never rebuilt.
fn inspect_begin_query(raw: &str, blocks: &[Block]) -> Option<BeginQueryInspection> {
    let payload = begin_query_payload(raw)?;
    if !is_query_body(blocks) {
        return Some(BeginQueryInspection::Unsupported);
    }
    Some(match tine_query::query_edn::inspect_begin_query(payload) {
        tine_query::query_edn::BeginQueryMatch::Supported {
            title,
            query,
            keeps_block_children,
        } => BeginQueryInspection::Supported(BeginQuery {
            title,
            query,
            keeps_block_children,
        }),
        tine_query::query_edn::BeginQueryMatch::Unsupported { .. } => {
            BeginQueryInspection::Unsupported
        }
    })
}

pub(crate) fn is_query_body(blocks: &[Block]) -> bool {
    let body = match blocks {
        [Block::Bullet { .. } | Block::Heading { .. }, rest @ ..] => rest,
        _ => blocks,
    };
    matches!(body, [Block::Custom { name, .. }] if name.eq_ignore_ascii_case("query"))
}

/// The first visible block's plain text — a `((block ref))`'s shown label when it has none.
fn ref_target_text(raw: &str, org: bool) -> String {
    let first: Vec<Block> = body_blocks(raw, org).into_iter().take(1).collect();
    ast_plain_text(&first)
}

/// Render context threaded through `render_block`/`decorate`: the block-ref index
/// (always) and the graph (present in a real export, absent in inline-decorator unit
/// tests — when absent, macros drop instead of expanding).
struct Ctx<'a> {
    current_page: Option<&'a str>,
    refs: &'a RefIndex,
    reverse_refs: Option<&'a ReverseRefIndex>,
    graph: Option<&'a RenderGraph<'a>>,
    /// Restricted publication lookup owned by `tine-names` (whole-graph site
    /// export). `None` for single-page print export and inline-decorator tests.
    published: Option<&'a PublishedSet>,
    /// When true (the single-page PDF/print export), rewrite each `data-asset`
    /// image `src` to a self-contained `data:` URI by reading the asset bytes,
    /// so the printed document needs no sibling `assets/` folder. The whole-graph
    /// site export keeps the relative `../assets/<file>` links (`false`).
    inline_assets: bool,
    /// Shared admission state for every image in one print document. Present
    /// exactly when `inline_assets` is true; all images therefore consume one
    /// cumulative byte ceiling before base64/IPC/DOM amplification.
    print_asset_budget: Option<&'a RefCell<PrintAssetBudget>>,
    /// Export-local query memo; absent for print and decorator tests.
    query_cache: Option<&'a SharedQueryCache>,
    /// Public page documents keyed by their physical graph-relative path.
    pages: Option<&'a HashMap<&'a str, &'a doc::Document>>,
    /// The site export's public files and their slugs: where a link goes.
    files: Option<&'a HashMap<&'a str, String>>,
}

impl Ctx<'_> {
    /// The graph's hidden property keys; none without a graph (decorator tests).
    fn hidden_props(&self) -> &[String] {
        self.graph
            .map_or(&[], |graph| graph.hidden_props.as_slice())
    }

    pub(super) fn allows_page(&self, page: &str) -> bool {
        self.published.is_none_or(|set| set.allows_page(page))
    }

    /// The text of a referenced block on another page, for a print of one page:
    /// paper has nowhere to link to. A published site says nothing about a block
    /// it does not hold.
    fn printed_target(&self, id: &str) -> Option<String> {
        let graph = self.graph.filter(|_| self.published.is_none())?;
        let hit = graph.lookups.block(graph.corpus, graph.whole, id)?;
        let (block, comment) = hit.block();
        let text = ref_target_text(block.raw(), block.is_org());
        ((!comment || graph.include_comments) && !text.is_empty()).then_some(text)
    }

    fn allows_file(&self, page: &str, path: &str) -> bool {
        self.published.is_none_or(|set| set.allows_file(page, path))
    }

    fn slug_for(&self, name: &str) -> String {
        self.published
            .and_then(|set| set.slug(name))
            .map(str::to_owned)
            .unwrap_or_else(|| slug(name))
    }
}

/// lsdoc render options for a block body in its page's format (the canonical
/// skeleton the export decorates).
fn render_opts(org: bool) -> lsdoc::RenderOpts {
    lsdoc::RenderOpts {
        format: if org {
            lsdoc::Format::Org
        } else {
            lsdoc::Format::Md
        },
    }
}

/// Render one block's inner: header facets + the decorated body + trailer facets.
/// Shared by the top-level renderer and the embedded/query-result renderers so a
/// task in a query result looks exactly like a task on its own page.
fn emit_block_inner(raw: &str, org: bool, out: &mut String, ctx: &Ctx, depth: u8) {
    let mut blk = DocBlock::new(raw);
    blk.set_org(org);
    out.push_str(if blk.marker() == Some("DONE") {
        "<div class=\"b done\">"
    } else {
        "<div class=\"b\">"
    });
    emit_header_facets(blk.marker(), blk.priority(), out);
    let body = render_body_html(&body_blocks(raw, org), org, ctx, depth);
    out.push_str(&body);
    out.push_str("</div>");
    emit_trailer_facets(&blk, raw, &blk.properties(), ctx.hidden_props(), out);
}

const MAX_RENDER_TREE_DEPTH: usize = 128;

/// Render an embedded or query-result block as an `<li>` with its facets and
/// children, at `depth` (bounds macro recursion) and `tree_depth` (bounds the
/// outline). `org` is the format of the page the block lives on.
fn render_outline_item<N: OutlineNode>(
    node: &N,
    org: bool,
    out: &mut String,
    ctx: &Ctx,
    depth: u8,
    tree_depth: usize,
    in_comment: bool,
) {
    let comment = in_comment
        || crate::output_comments::is_comment_properties(node.properties(), tree_depth > 0);
    if comment && ctx.graph.is_some_and(|graph| !graph.include_comments) {
        return;
    }
    out.push_str("<li>");
    if comment {
        crate::output_comments::open_annotation(node.properties(), out);
    }
    if tree_depth >= MAX_RENDER_TREE_DEPTH {
        out.push_str("<pre class=\"outline-flat\">");
        out.push_str(&esc(&flat_text(node)));
        out.push_str("</pre>");
        if comment {
            out.push_str("</aside>");
        }
        out.push_str("</li>");
        return;
    }
    emit_block_inner(node.raw_text(), org, out, ctx, depth);
    if !node.child_nodes().is_empty() {
        out.push_str("<ul>");
        for child in node.child_nodes() {
            render_outline_item(child, org, out, ctx, depth, tree_depth + 1, comment);
        }
        out.push_str("</ul>");
    }
    if comment {
        out.push_str("</aside>");
    }
    out.push_str("</li>");
}

/// Query DTOs intentionally carry shallow membership rows. Static publishing
/// has the source graph in-process, so hydrate each result subtree directly from
/// its page once instead of shipping/caching overlapping owned DTO trees.
fn render_query_groups(
    graph: &RenderGraph<'_>,
    groups: &[RefGroup],
    out: &mut String,
    ctx: &Ctx,
    depth: u8,
) {
    for group in groups {
        // The export-wide page index; a result without a source in this exact
        // projection has no publication capability. Never fall back to DTO bytes.
        let Some(doc) = (graph.lookups).doc(graph.corpus, graph.whole, &group.page, group.kind)
        else {
            continue;
        };
        let wanted = group
            .blocks
            .iter()
            .map(|block| block.id.as_str())
            .collect::<std::collections::HashSet<_>>();
        let mut found = std::collections::HashMap::with_capacity(wanted.len());
        collect_wanted_doc_blocks(&doc.roots, &wanted, &mut found);
        for block in &group.blocks {
            if let Some((source, comment)) = found.get(block.id.as_str()) {
                render_outline_item(*source, source.is_org(), out, ctx, depth, 0, *comment);
            }
        }
    }
}

/// Expand one `{{macro …}}` within `depth` (circular embeds) and `macro_budget` (fan-out, I-22).
fn expand_macro(name: &str, args: &[String], ctx: &Ctx, depth: u8) -> String {
    let Some(graph) = ctx.graph else {
        return String::new();
    };
    if depth >= 4 {
        return format!("<span class=\"macro-raw\">{{{{{} …}}}}</span>", esc(name));
    }
    let arg0 = args.first().map(|s| s.as_str()).unwrap_or("").trim();
    match tine_text::render::builtin_macro(name, true) {
        Some("embed") => budgeted(name, || render_embed(graph, arg0, ctx, depth + 1)),
        Some("query") => budgeted(name, || {
            render_query_with_title(graph, arg0, None, macro_dialect(name), ctx, depth + 1)
        }),
        Some("video") => render_video(arg0),
        Some("namespace") => render_namespace(graph, arg0, ctx),
        _ => format!(
            "<span class=\"macro-raw\">{{{{{} {}}}}}</span>",
            esc(name),
            esc(&args.join(" "))
        ),
    }
}

fn render_query_with_title(
    graph: &RenderGraph<'_>,
    src: &str,
    title: Option<&str>,
    family: FormFamily,
    ctx: &Ctx,
    depth: u8,
) -> String {
    if !tine_query::query_source_within_limit(src) {
        return format!(
            "<div class=\"query query-too-large\">Query source exceeds the {} KiB publication limit.</div>",
            tine_query::QUERY_SOURCE_MAX_BYTES / 1024
        );
    }
    if !tine_query::query_nesting_within_limit(src) {
        return "<div class=\"query query-too-large\">Query nesting is too deep to publish safely.</div>".to_string();
    }
    let is_advanced = tine_query::is_advanced(src);
    let dialect = family.into();
    let bounded = if let Some(cache) = ctx.query_cache {
        let key = if family == FormFamily::Tql {
            QueryCacheKey::Tql(src.to_string(), ctx.current_page.map(str::to_owned))
        } else if is_advanced {
            QueryCacheKey::Advanced(src.to_string(), ctx.current_page.map(str::to_owned))
        } else {
            QueryCacheKey::Simple(src.to_string(), ctx.current_page.map(str::to_owned))
        };
        let cached = cache.borrow().get(&key);
        if let Some(groups) = cached {
            groups
        } else {
            let groups = graph.query_bounded(src, dialect, ctx.current_page);
            cache.borrow_mut().insert(key, groups.clone());
            groups
        }
    } else {
        graph.query_bounded(src, dialect, ctx.current_page)
    };
    if let Some(html) = bounded.notice_html() {
        return html;
    }
    // Keep query rows inside this export's physical owner-page set.
    let pre_filter_total: usize = bounded.total;
    let pages: Vec<_> = bounded
        .pages
        .into_iter()
        .filter(|page| ctx.allows_file(&page.name, &page.path))
        .collect();
    let groups: Vec<RefGroup> = bounded
        .groups
        .into_iter()
        .filter(|group| ctx.allows_page(&group.page))
        .collect();
    let total: usize = groups.iter().map(|g| g.blocks.len()).sum::<usize>() + pages.len();
    let omitted = pre_filter_total.saturating_sub(total);
    let mut out = format!(
        "<div class=\"query\"><div class=\"query-head\">{} <span class=\"query-count\">{}</span></div>",
        esc(title.unwrap_or("Query")),
        total
    );
    if total == 0 {
        out.push_str("<div class=\"query-empty\">No matching blocks.</div>");
    } else {
        out.push_str("<ul class=\"query-results\">");
        render_query_groups(graph, &groups, &mut out, ctx, depth);
        for page in &pages {
            out.push_str(&format!(
                "<li><a class=\"ref\" href=\"{}.html\" data-ref=\"{}\">{}</a></li>",
                esc(&ctx.slug_for(&page.name)),
                esc_attr(tine_names::page_key(&page.name).as_str()),
                esc(&page.name)
            ));
        }
        out.push_str("</ul>");
    }
    if omitted > 0 && !graph.query_export {
        out.push_str(&format!(
            "<div class=\"query-omitted\">{} result{} on non-public pages omitted.</div>",
            omitted,
            if omitted == 1 { "" } else { "s" }
        ));
    }
    out.push_str("</div>");
    out
}

/// Inline an `{{embed ((uuid))}}` or `{{embed [[Page]]}}`.
fn render_embed(graph: &RenderGraph<'_>, arg: &str, ctx: &Ctx, depth: u8) -> String {
    if let Some(uuid) = arg.strip_prefix("((").and_then(|s| s.strip_suffix("))")) {
        let uuid = &AuthoredId::folded(uuid);
        if ctx.pages.is_some() && !ctx.refs.contains_key(uuid) {
            return "<div class=\"embed embed-missing\">Embedded content is not public.</div>"
                .into();
        }
        return match graph.publish_preview_block(uuid) {
            Some((preview, org, comment)) if ctx.allows_page(&preview.group.page) => {
                let mut out = String::from(
                    "<div class=\"embed block-embed single-root\"><ul class=\"embed-outline\">",
                );
                for blk in &preview.group.blocks {
                    render_outline_item(blk, org, &mut out, ctx, depth, 0, comment);
                }
                if preview.truncated > 0 {
                    out.push_str(&format!(
                        "<li class=\"query-truncated\">{} more blocks omitted</li>",
                        preview.truncated
                    ));
                }
                out.push_str("</ul></div>");
                out
            }
            Some(_) => {
                "<div class=\"embed embed-missing\">Embedded content is not public.</div>".into()
            }
            None => "<div class=\"embed embed-missing\">Embedded block not found.</div>".into(),
        };
    }
    if let Some(page) = embed_page(arg) {
        if let Some(doc) = ctx
            .published
            .and_then(|set| set.file(page))
            .and_then(|file| {
                ctx.pages
                    .and_then(|pages| pages.get(file.as_str()).copied())
            })
        {
            return render_page_embed_doc(page, doc, ctx, depth);
        }
        if ctx.pages.is_some() {
            return "<div class=\"embed embed-missing\">Embedded content is not public.</div>"
                .into();
        }
        return match load_page_doc(graph, page) {
            Some(doc) => render_page_embed_doc(page, &doc, ctx, depth),
            None => "<div class=\"embed embed-missing\">Embedded page not found.</div>".into(),
        };
    }
    format!(
        "<span class=\"macro-raw\">{{{{embed {}}}}}</span>",
        esc(arg)
    )
}

/// Embed a video: a YouTube URL becomes an iframe; anything else, a link.
fn render_video(url: &str) -> String {
    if let Some(id) = tine_text::render::static_youtube_id(url) {
        return format!(
            "<div class=\"video-embed\"><iframe src=\"https://www.youtube.com/embed/{}\" \
             allowfullscreen loading=\"lazy\" frameborder=\"0\"></iframe></div>",
            esc_attr(id)
        );
    }
    match Link::written(url, false).exported_media() {
        Ok(src) => format!(
            "<div class=\"video-embed\"><a href=\"{}\">{}</a></div>",
            esc_attr(&src),
            esc(url)
        ),
        Err(_) => format!("<div class=\"video-embed unsafe-link\">{}</div>", esc(url)),
    }
}

/// List every page under a `{{namespace X}}` prefix (`X/…`, any depth) as links.
fn render_namespace(graph: &RenderGraph<'_>, ns: &str, ctx: &Ctx) -> String {
    let prefix = format!("{}/", ns.trim());
    let mut children = graph.lookups.names_under(graph.whole, &prefix);
    children.retain(|name| ctx.allows_page(name));
    if children.is_empty() {
        return format!(
            "<div class=\"namespace-macro\">No pages under {}.</div>",
            esc(ns)
        );
    }
    let mut out = format!(
        "<div class=\"namespace-macro\"><div class=\"ns-head\">{}</div><ul>",
        esc(ns)
    );
    for c in &children {
        out.push_str(&format!(
            "<li><a class=\"ref\" href=\"{}.html\" data-ref=\"{}\">{}</a></li>",
            ctx.slug_for(c),
            esc_attr(tine_names::page_key(c).as_str()),
            esc(c)
        ));
    }
    out.push_str("</ul></div>");
    out
}

fn render_page_embed_doc(page: &str, doc: &doc::Document, ctx: &Ctx, depth: u8) -> String {
    let mut out = format!(
        "<div class=\"embed page-embed\"><a class=\"embed-title ref\" href=\"{}.html\" data-ref=\"{}\">{}</a><ul>",
        ctx.slug_for(page),
        esc_attr(tine_names::page_key(page).as_str()),
        esc(page)
    );
    for b in &doc.roots {
        render_outline_item(b, b.is_org(), &mut out, ctx, depth, 0, false);
    }
    out.push_str("</ul></div>");
    out
}

/// Find a parsed page by name in the supplied corpus, case-insensitively.
fn load_page_doc(graph: &RenderGraph<'_>, name: &str) -> Option<Arc<doc::Document>> {
    graph.lookups.embedded_doc(graph.corpus, graph.whole, name)
}

/// Every block's anchor on one page: its `id::` value, else `b{n}` in source
/// pre-order skipping every authored id. The one answer for `<li id>`, search
/// entries, sheet rows and "referenced by" links (I-12). Keyed by block address
/// within the one document that is rendered; never dereferenced.
pub(super) struct PageAnchors(HashMap<*const DocBlock, String>);

impl PageAnchors {
    fn of(roots: &[DocBlock]) -> Self {
        let mut authored = HashSet::new();
        let mut stack: Vec<&DocBlock> = roots.iter().rev().collect();
        let mut order = Vec::new();
        while let Some(block) = stack.pop() {
            authored.extend(block_id(block.raw(), block.is_org()));
            order.push(block);
            stack.extend(block.children.iter().rev());
        }
        let mut counter = 0u32;
        let mut anchors = HashMap::with_capacity(order.len());
        for block in order {
            let anchor = block_id(block.raw(), block.is_org()).unwrap_or_else(|| loop {
                let generated = format!("b{counter}");
                counter += 1;
                if !authored.contains(&generated) {
                    break generated;
                }
            });
            anchors.insert(block as *const DocBlock, anchor);
        }
        Self(anchors)
    }

    pub(super) fn get(&self, block: &DocBlock) -> String {
        (self.0.get(&(block as *const DocBlock)).cloned()).unwrap_or_default()
    }
}

fn render_block(
    b: &DocBlock,
    out: &mut String,
    ctx: &Ctx,
    slug: &str,
    title: &str,
    anchors: &PageAnchors,
    index: &mut Vec<serde_json::Value>,
    opts: PrintOpts,
    ord: Ordinal,
    tree_depth: usize,
    at: &SheetPath,
    in_comment: bool,
) {
    let comment = in_comment || crate::output_comments::is_comment(b, tree_depth > 0);
    if tree_depth >= MAX_RENDER_TREE_DEPTH {
        out.push_str("<li><pre class=\"outline-flat\">");
        if comment {
            out.push_str("[Comment] ");
        }
        out.push_str(&esc(&flat_text(b)));
        out.push_str("</pre></li>");
        return;
    }
    let blocks = body_blocks(b.raw(), b.is_org());
    // BEGIN_QUERY is a static-site feature. The print context deliberately has
    // no public-page capability (`pages: None`) and retains its prior rendering
    // and whole-graph query behavior.
    let begin_query = ctx
        .pages
        .and_then(|_| inspect_begin_query(b.raw(), &blocks));

    // Every block gets a stable anchor so a search hit can deep-link straight to it: its
    // `id::` value when present, else a generated per-page `b{n}` that skips all
    // authored IDs. Emitting the `<li id>` and the search-index entry in the SAME place
    // keeps the HTML anchor and the index in lock-step.
    let anchor = anchors.get(b);
    let view_fold = ctx.pages.is_some() && !b.children.is_empty();
    let class = if view_fold && ord.marker().is_some() {
        " class=\"outline-parent ol-item\""
    } else if view_fold {
        " class=\"outline-parent\""
    } else if ord.marker().is_some() {
        " class=\"ol-item\""
    } else {
        ""
    };
    out.push_str(&format!("<li id=\"{}\"{class}>", esc_attr(&anchor)));
    if comment {
        crate::output_comments::open_annotation(b.projection().properties(), out);
    }
    // The container payload is executable/configuration source, not visible
    // page prose. In particular, malformed payload bytes must not be copied to
    // the publication search index after the visible block fails closed.
    let text = if begin_query.is_some() {
        String::new()
    } else {
        ast_plain_text(&blocks)
    };
    if !text.is_empty() {
        index.push(json!({"slug": slug, "title": title, "anchor": anchor, "text": text}));
    }

    if view_fold {
        out.push_str(if b.collapsed() {
            "<details class=\"outline-fold\">"
        } else {
            "<details class=\"outline-fold\" open>"
        });
    }
    out.push_str(if view_fold && b.marker() == Some("DONE") {
        "<summary class=\"b done\">"
    } else if view_fold {
        "<summary class=\"b\">"
    } else if b.marker() == Some("DONE") {
        "<div class=\"b done\">"
    } else {
        "<div class=\"b\">"
    });
    if let Some(marker) = ord.marker() {
        out.push_str(&format!("<span class=\"ord-marker\">{marker}</span> "));
    }
    emit_header_facets(b.marker(), b.priority(), out);
    match &begin_query {
        Some(BeginQueryInspection::Supported(begin)) => {
            if let Some(graph) = ctx.graph {
                // The live view forwards the option in the macro's trailing options map
                // (BeginQuery.tsx); the export builds the same macro text.
                let query = if begin.keeps_block_children {
                    format!("{} {{:remove-block-children? false}}", begin.query)
                } else {
                    begin.query.clone()
                };
                out.push_str(&render_query_with_title(
                    graph,
                    &query,
                    begin.title.as_deref(),
                    FormFamily::Edn,
                    ctx,
                    0,
                ));
            } else {
                out.push_str("<div class=\"query-unsupported begin-query-unsupported\" role=\"alert\">Unsupported BEGIN_QUERY.</div>");
            }
        }
        Some(BeginQueryInspection::Unsupported) => out.push_str(
            "<div class=\"query-unsupported begin-query-unsupported\" role=\"alert\">Unsupported BEGIN_QUERY.</div>",
        ),
        None => {
            // A block whose whole body is one `{{query}}` and that asks for a
            // table or board presents the results as that sheet.
            let sheet = sheets::sole_query_macro(b).filter(|found| {
                let mut emit = sheets::Emit {
                    ctx,
                    slug,
                    title,
                    anchors,
                    anchored: Default::default(),
                    index,
                    opts,
                    tree_depth,
                };
                sheets::emit_query(b, at, found, &mut emit, out)
            });
            if sheet.is_none() {
                out.push_str(&render_body_html(&blocks, b.is_org(), ctx, 0));
            }
        }
    }
    out.push_str(if view_fold { "</summary>" } else { "</div>" });
    // A sheet owner's `tine.*` view configuration is chrome (it drove the layout
    // above), not a property chip; every other block keeps all its properties.
    let mut props = b.properties();
    if sheets::is_laid_out(ctx, title, at) {
        props.retain(|(key, _)| {
            !tine_base::property_key::fold_property_key(key).starts_with("tine.")
        });
    }
    emit_trailer_facets(b, b.raw(), &props, ctx.hidden_props(), out);
    if let (Some(id), Some(reverse)) = (block_id(b.raw(), b.is_org()), ctx.reverse_refs) {
        if let Some(referrers) = reverse.get(&id).filter(|items| !items.is_empty()) {
            let count = referrers.len();
            out.push_str(&format!(
                "<details class=\"block-referrers\"><summary class=\"ref-count\" aria-label=\"{count} block reference{}\">{count}</summary><ul>",
                if count == 1 { "" } else { "s" }
            ));
            for referrer in referrers {
                let text = if referrer.text.is_empty() {
                    "Referenced block"
                } else {
                    &referrer.text
                };
                out.push_str(&format!(
                    "<li><a href=\"{}.html#{}\"><span class=\"referrer-page\">{}</span>: {}</a></li>",
                    referrer.slug,
                    fragment(&referrer.anchor),
                    esc(&referrer.page),
                    esc(text)
                ));
            }
            out.push_str("</ul></details>");
        }
    }

    if view_fold || opts.expand_collapsed || !b.collapsed() {
        let mut emit = sheets::Emit {
            ctx,
            slug,
            title,
            anchors,
            anchored: Default::default(),
            index,
            opts,
            tree_depth,
        };
        if sheets::emit(b, at, &mut emit, out) {
            // The sheet replaced the plain child outline.
        } else if !b.children.is_empty() {
            out.push_str("<ul>");
            for (i, (c, child_ord)) in b.children.iter().zip(ord.children(b)).enumerate() {
                render_block(
                    c,
                    out,
                    ctx,
                    slug,
                    title,
                    anchors,
                    index,
                    opts,
                    child_ord,
                    tree_depth + 1,
                    &at.child(i),
                    comment,
                );
            }
            out.push_str("</ul>");
        }
    }
    if view_fold {
        out.push_str("</details>");
    }
    if comment {
        out.push_str("</aside>");
    }
    out.push_str("</li>");
}

fn page_html(
    title: &str,
    slug: &str,
    doc: &doc::Document,
    kind: PageKind,
    ctx: &Ctx,
    blocks: &mut Vec<serde_json::Value>,
    home_href: &str,
) -> String {
    let mut body = String::new();
    body.push_str("<ul class=\"outline\">");
    let anchors = PageAnchors::of(&doc.roots);
    for (i, (b, ord)) in doc
        .roots
        .iter()
        .zip(facets::siblings(&doc.roots, 0))
        .enumerate()
    {
        // The whole-graph site export always expands (no fold state on paper).
        render_block(
            b,
            &mut body,
            ctx,
            slug,
            title,
            &anchors,
            blocks,
            PrintOpts::default(),
            ord,
            0,
            &SheetPath::root(i),
            false,
        );
    }
    body.push_str("</ul>");
    // Journal titles get a leading calendar glyph, like Logseq.
    let cal = "<svg class=\"cal\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" \
stroke=\"currentColor\" stroke-width=\"1.7\"><rect x=\"4\" y=\"5\" width=\"16\" height=\"16\" rx=\"2\"/>\
<line x1=\"4\" y1=\"9.5\" x2=\"20\" y2=\"9.5\"/><line x1=\"8.5\" y1=\"3\" x2=\"8.5\" y2=\"7\"/>\
<line x1=\"15.5\" y1=\"3\" x2=\"15.5\" y2=\"7\"/></svg>";
    let heading = if kind == PageKind::Journal {
        format!("<h1 class=\"page\">{}{}</h1>", cal, esc(title))
    } else {
        format!("<h1 class=\"page\">{}</h1>", esc(title))
    };
    shell(title, &format!("{heading}{body}"), home_href)
}

/// The shared two-column document shell used by every generated page: `<head>` +
/// the persistent sidebar (home link, search box, and a `#tine-pages` list filled
/// by `app.js`) + the page's `<main>` + the export scripts. The sidebar markup is
/// identical on every page; `app.js` reads the embedded `search-index.js` globals
/// (`window.__tinePages` / `__tineBlocks`) — read as `<script>` globals, never
/// `fetch`ed — so navigation and search work offline / opened straight off disk
/// (`file://`, where `fetch` of a sibling file is blocked but `<script src>` is not).
fn shell(title: &str, main: &str, home_href: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self'; base-uri 'none'; object-src 'none'; form-action 'none'; script-src 'self' https://cdn.jsdelivr.net; style-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net; font-src 'self' data: https://cdn.jsdelivr.net; img-src 'self' data: https: http:; media-src 'self' blob: https: http:; frame-src https://www.youtube.com https://player.vimeo.com\">\
<title>{title}</title>\
<link rel=\"stylesheet\" href=\"style.css\">{katex}{hljs}</head><body>\
<aside class=\"sidebar\">\
<a class=\"home\" href=\"{home_href}\">\u{2302} Home</a>\
<a class=\"home pages-link\" href=\"pages.html\">All pages</a>\
<input id=\"tine-search\" type=\"search\" placeholder=\"Search\u{2026}\" autocomplete=\"off\" spellcheck=\"false\">\
<div id=\"tine-results\" hidden></div>\
<button class=\"pages-toggle\" type=\"button\" aria-expanded=\"false\" aria-controls=\"tine-pages\">Pages</button>\
<nav id=\"tine-pages\"></nav>\
</aside><main>{main}</main>\
<script src=\"search-index.js\"></script><script src=\"fuse.min.js\"></script><script src=\"app.js\"></script><script defer src=\"enhance.js\"></script>\
</body></html>",
        title = esc(title),
        katex = KATEX_HEAD,
        hljs = HLJS_HEAD,
        main = main,
        home_href = esc_attr(home_href),
    )
}

/// A **self-contained single page** for the print-to-PDF export: the same block
/// render as a published page, but with the stylesheet + print rules inlined and
/// no sidebar / search / scripts — so the returned document cannot execute in the
/// privileged Tauri origin. Assets are inlined as `data:` URIs upstream
/// (`inline_assets`). The frontend upgrades math/code with its locally bundled
/// KaTeX/highlight.js before placing this static document in a script-disabled
/// sandbox.
// Inter faces bundled INTO the print document as `@font-face` data URIs. The print
// doc is a separate document from the app, so it does NOT inherit the app's Inter
// `@font-face` rules; without this it falls back to a system font, and if that font
// lacks an italic face WebKitGTK *synthesizes* one — which its PDF (Cairo) backend
// renders garbled (emphasis in particular). Embedding real normal/italic/bold faces
// fixes that and makes the PDF self-contained + Inter-faithful. Latin subset only
// (~120 KB); non-latin falls back to the system font, same as before.
const INTER_FACES: &[(&[u8], u32, &str)] = &[
    (
        include_bytes!("../assets/fonts/inter-400-normal.woff2"),
        400,
        "normal",
    ),
    (
        include_bytes!("../assets/fonts/inter-400-italic.woff2"),
        400,
        "italic",
    ),
    (
        include_bytes!("../assets/fonts/inter-600-normal.woff2"),
        600,
        "normal",
    ),
    (
        include_bytes!("../assets/fonts/inter-700-normal.woff2"),
        700,
        "normal",
    ),
    (
        include_bytes!("../assets/fonts/inter-700-italic.woff2"),
        700,
        "italic",
    ),
];

fn print_fontface() -> String {
    let mut css = String::new();
    for (bytes, weight, style) in INTER_FACES {
        css.push_str(&format!(
            "@font-face{{font-family:'Inter';font-weight:{weight};font-style:{style};font-display:swap;\
src:url(data:font/woff2;base64,{}) format('woff2')}}\n",
            STANDARD.encode(bytes),
        ));
    }
    css
}

fn print_shell(title: &str, main: &str, opts: PrintOpts) -> String {
    // Dialog-driven knobs (font size + page margin) are appended AFTER PRINT_STYLE so
    // they win over its `@page`/font defaults. Clamped to sane bounds.
    let font = opts.font_px.clamp(8, 40);
    let margin = opts.margin_mm.clamp(0, 50);
    let tuned = format!("@page{{margin:{margin}mm}}\nbody.print{{font-size:{font}px}}");
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title>\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'none'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; img-src 'self' data:; media-src 'self' data:; connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'\">\
<style>{fonts}{style}\n{print}\n{tuned}</style></head><body class=\"print\">\
<main>{main}</main></body></html>",
        title = esc(title),
        fonts = print_fontface(),
        style = STYLE,
        print = PRINT_STYLE,
        tuned = tuned,
        main = main,
    )
}

/// Print/PDF-only overrides layered on top of `STYLE`. The published-site `STYLE`
/// lays out a two-column app shell (flex body + sticky sidebar); with no sidebar
/// here we drop the flex row, widen `main` to the page, set page margins, and add
/// print niceties (avoid breaking a block across pages, un-style links to plain
/// text so a printed link isn't a mystery blue word).
const PRINT_STYLE: &str = r#"
@page{margin:16mm 14mm}
/* Force a LIGHT, printable document even if the OS/webview is in dark mode — a PDF
   should never be white-on-black. These come AFTER STYLE in the same <style>, so
   they override STYLE's own prefers-color-scheme:dark block (both the default and
   the dark media query are pinned to the light palette). */
:root{color-scheme:light;
  --bg:#fff;--fg:#1c1d1e;--muted:#8a8f98;--line:#e4e4e8;--accent:#10b981;--link:#0b5cad;--code:#f4f5f7;}
@media (prefers-color-scheme:dark){:root{
  --bg:#fff;--fg:#1c1d1e;--muted:#8a8f98;--line:#e4e4e8;--accent:#10b981;--link:#0b5cad;--code:#f4f5f7;}}
body.print{display:block;background:#fff;color:var(--fg);
  /* WebKitGTK renders Inter's `->` / `--` / `-->` ligatures as arrow/dash glyphs
     that look garbled in the export (the editor disables ligatures for the same
     reason). Keep the literal characters in the PDF. */
  font-variant-ligatures:none;font-feature-settings:"liga" 0,"calt" 0;
  /* Only ever use the REAL embedded Inter faces (normal/italic/bold above) — never
     a synthesized oblique/bold, which WebKitGTK's PDF backend renders garbled. */
  font-synthesis:none;}
body.print main{max-width:none;margin:0;padding:0 4mm 8mm}
body.print h1.page{margin-top:0}
/* No bullet guide-rails on paper: the connecting lines are a screen-navigation
   affordance and misalign against the bullet dots when printed — dots alone read
   cleaner. */
body.print ul.outline ul{border-left:none}
.print-asset-omitted{display:inline-block;color:#777;font-style:italic;margin:.3rem 0}
@media print{
  body.print main{padding:0}
  a.ref,a.tag,a.block-ref{color:inherit;text-decoration:none}
  li,pre,table,.video-embed,img{break-inside:avoid}
  h1,h2,h3,h4,h5,h6,.heading-text{break-after:avoid}
  /* Print the accent colors (task-checkbox fills, callout tints) instead of
     dropping them to grey. */
  *{-webkit-print-color-adjust:exact;print-color-adjust:exact;}
}
"#;

/// Render ONE page to a self-contained HTML document for print-to-PDF. `name` is
/// the page's display name (as shown in the app / `PageEntry.name`). Returns
/// `Ok(None)` if no such page file exists. Block references resolve within this
/// page (in-page `((ref))` → an in-document anchor); a ref to a block on another
/// page prints that block's text unlinked (there's no second file to link to).
pub fn page_print_html(
    graph: &RenderGraph<'_>,
    name: &str,
    opts: PrintOpts,
) -> io::Result<Option<String>> {
    let Some(entry) = graph.list_pages().into_iter().find(|e| e.name == name) else {
        return Ok(None);
    };
    let parsed = entry.document.as_ref();
    let slug = slug(&entry.name);
    let mut refs = RefIndex::new();
    collect_block_refs(&parsed.roots, &slug, &mut refs);
    let print_asset_budget = RefCell::new(PrintAssetBudget::standard());
    let ctx = Ctx {
        current_page: Some(name),
        refs: &refs,
        reverse_refs: None,
        graph: Some(graph),
        published: None,
        inline_assets: true,
        print_asset_budget: Some(&print_asset_budget),
        query_cache: None,
        pages: None,
        files: None,
    };
    let mut blocks: Vec<serde_json::Value> = Vec::new();
    let mut body = String::new();
    body.push_str("<ul class=\"outline\">");
    let anchors = PageAnchors::of(&parsed.roots);
    for (i, (b, ord)) in parsed
        .roots
        .iter()
        .zip(facets::siblings(&parsed.roots, 0))
        .enumerate()
    {
        render_block(
            b,
            &mut body,
            &ctx,
            &slug,
            &entry.name,
            &anchors,
            &mut blocks,
            opts,
            ord,
            0,
            &SheetPath::root(i),
            false,
        );
    }
    body.push_str("</ul>");
    let heading = format!("<h1 class=\"page\">{}</h1>", esc(&entry.name));
    Ok(Some(print_shell(
        &entry.name,
        &format!("{heading}{body}"),
        opts,
    )))
}

// KaTeX (from CDN) typesets the `\(..\)` / `\[..\]` math the decorator emits from
// lsdoc's `data-tex` hook, client-side in the published pages. mhchem (\ce{…}) must
// register before auto-render runs; `defer` preserves script order, so auto-render's
// onload fires only after katex.min.js and mhchem have executed. Math therefore
// typesets when the page is viewed online; an offline viewer shows the raw TeX.
const KATEX_HEAD: &str = r#"<link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/katex@0.16.47/dist/katex.min.css"><script defer src="https://cdn.jsdelivr.net/npm/katex@0.16.47/dist/katex.min.js"></script><script defer src="https://cdn.jsdelivr.net/npm/katex@0.16.47/dist/contrib/mhchem.min.js"></script><script defer src="https://cdn.jsdelivr.net/npm/katex@0.16.47/dist/contrib/auto-render.min.js"></script>"#;

// highlight.js (from CDN) syntax-highlights the `<pre class="code-block"><code
// class="hljs language-X">` blocks lsdoc emits (the export's `data-lang` → `language-X`).
// `highlightAll()` reads the `language-X` class; `defer` + onload runs it after the body
// parses. Offline / no network → plain (already-escaped) code, never broken.
const HLJS_HEAD: &str = r#"<link rel="stylesheet" href="https://cdn.jsdelivr.net/gh/highlightjs/cdn-release@11.11.1/build/styles/github.min.css"><script defer src="https://cdn.jsdelivr.net/gh/highlightjs/cdn-release@11.11.1/build/highlight.min.js"></script>"#;

const ENHANCE_JS: &str = r#"(function () {
  'use strict';
  if (window.renderMathInElement) {
    window.renderMathInElement(document.body, {
      delimiters: [
        {left: '\\[', right: '\\]', display: true},
        {left: '\\(', right: '\\)', display: false}
      ],
      throwOnError: false
    });
  }
  if (window.hljs) window.hljs.highlightAll();
})();
"#;

const STYLE: &str = concat!(
    include_str!("render_style.css"),
    include_str!("render_sheets.css")
);

// Sidebar + search behaviour for the published site. Vanilla JS, no build step; the
// only dependency is the vendored Fuse.js (loaded separately). Reads the embedded
// `window.__tinePages` / `__tineBlocks` globals (never `fetch`ed) so it works offline
// and over `file://`. Fuse is configured to mirror OG's published block search
// (threshold 0.35, block-level content). Search hits deep-link to `slug.html#anchor`.
const APP_JS: &str = r#"(function () {
  'use strict';
  var pages = window.__tinePages || [];
  var blocks = window.__tineBlocks || [];

  function esc(s) {
    return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  }
  function basename(p) {
    var parts = String(p).split('/');
    return decodeURIComponent(parts[parts.length - 1] || '');
  }
  var here = basename(location.pathname);

  var input = document.getElementById('tine-search');
  var results = document.getElementById('tine-results');
  var nav = document.getElementById('tine-pages');

  // ---- sidebar page list ----
  function section(title, items) {
    if (!items.length) return '';
    var lis = items.map(function (p) {
      var file = p.slug + '.html';
      var cls = basename(file) === here ? ' class="active"' : '';
      return '<li><a href="' + file + '" data-ref="' + esc(p.ref) + '"' + cls + '>' + esc(p.title) + '</a></li>';
    }).join('');
    return '<div class="sec"><h3>' + esc(title) + '</h3><ul>' + lis + '</ul></div>';
  }
  function compareSidebarTitles(a, b) { return comparePageListNames(a.title, b.title); }
  function renderPages() {
    if (!nav) return;
    var favs = pages.filter(function (p) { return p.favorite; });
    var journals = pages.filter(function (p) { return p.journal; }).sort(function (a, b) {
      return (b.day ?? -Infinity) - (a.day ?? -Infinity) || compareSidebarTitles(b, a);
    });
    var plain = pages.filter(function (p) { return !p.journal; }).sort(compareSidebarTitles);
    nav.innerHTML = section('Favorites', favs) + section('Journals', journals) + section('Pages', plain);
  }

  // ---- fuzzy search (Fuse, OG params) ----
  var fuse = window.Fuse ? new window.Fuse(blocks, {
    keys: ['text', 'title'],
    threshold: 0.35,
    ignoreLocation: true,
    minMatchCharLength: 1,
    includeMatches: true
  }) : null;

  function snippet(entry, matches) {
    var text = entry.text || '';
    var at = -1, len = 0;
    if (matches) {
      for (var i = 0; i < matches.length; i++) {
        var m = matches[i];
        if (m.key === 'text' && m.indices && m.indices.length) {
          at = m.indices[0][0];
          len = m.indices[0][1] - at + 1;
          break;
        }
      }
    }
    if (at < 0) {
      return esc(text.slice(0, 100)) + (text.length > 100 ? '…' : '');
    }
    var start = Math.max(0, at - 28);
    var pre = (start > 0 ? '…' : '') + text.slice(start, at);
    var hit = text.slice(at, at + len);
    var rest = at + len;
    var post = text.slice(rest, rest + 52) + (text.length > rest + 52 ? '…' : '');
    return esc(pre) + '<mark>' + esc(hit) + '</mark>' + esc(post);
  }

  function showList() {
    if (results) { results.hidden = true; results.innerHTML = ''; }
    if (nav) nav.hidden = false;
  }
  function run(q) {
    q = (q || '').trim();
    if (!fuse || !q) { showList(); return; }
    var hits = fuse.search(q, { limit: 20 });
    if (!results) return;
    if (!hits.length) {
      results.innerHTML = '<div class="empty">No matches</div>';
    } else {
      results.innerHTML = hits.map(function (h) {
        var e = h.item;
        var href = e.slug + '.html#' + encodeURIComponent(String(e.anchor));
        return '<a class="res" href="' + href + '">' +
          '<span class="res-title">' + esc(e.title) + '</span>' +
          '<span class="res-snip">' + snippet(e, h.matches) + '</span></a>';
      }).join('');
    }
    results.hidden = false;
    if (nav) nav.hidden = true;
  }

  if (input) {
    input.addEventListener('input', function () { run(input.value); });
    input.addEventListener('keydown', function (ev) {
      if (ev.key === 'Escape') { input.value = ''; showList(); input.blur(); }
      else if (ev.key === 'Enter') {
        var first = results && results.querySelector('a.res');
        if (first) { ev.preventDefault(); location.href = first.getAttribute('href'); }
      }
    });
  }

  // ---- narrow screens: the page list folds behind a toggle (style.css) ----
  var sidebar = nav && nav.parentNode;
  var toggle = sidebar && sidebar.querySelector('.pages-toggle');
  if (toggle) {
    toggle.addEventListener('click', function () {
      var open = sidebar.classList.toggle('pages-open');
      toggle.setAttribute('aria-expanded', open ? 'true' : 'false');
    });
  }

  renderPages();
})();
"#;

/// Which pages one publication includes. OG `publishing/db.cljs`: only
/// `public:: true` pages, or with all pages public every page except one marked
/// `public:: false` (`clean-export!` drops its blocks too, so no embed, query or
/// ref reaches them). `Preselected`: the caller already chose the page set.
#[derive(Clone, Copy)]
pub(crate) enum PageSelection {
    Marked,
    AllButOptedOut,
    Preselected,
}

impl PageSelection {
    pub(crate) fn every_page(all: bool) -> Self {
        if all {
            Self::AllButOptedOut
        } else {
            Self::Marked
        }
    }

    pub(crate) fn includes(self, page: &CorpusPage) -> bool {
        if page_is_exports_page(page) && !matches!(self, Self::Preselected) {
            return false;
        }
        match (self, page_public_flag(page)) {
            (Self::Preselected, _) => true,
            (_, Some(flag)) => flag,
            (selection, None) => matches!(selection, Self::AllButOptedOut),
        }
    }
}

/// Why a query or share omits a selected page. The live site's selection
/// applies the same two rules through `PageSelection::includes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum LeftOut {
    /// `public:: false`: privacy settings apply on every export run (vision §4.3).
    Private,
    /// The exports page (`tine.exports:: true`) holds export definitions and is
    /// never exported, even when a query selects it.
    ExportsPage,
}

pub fn export_left_out(page: &CorpusPage) -> Option<LeftOut> {
    if page_is_exports_page(page) {
        Some(LeftOut::ExportsPage)
    } else if page_public_flag(page) == Some(false) {
        Some(LeftOut::Private)
    } else {
        None
    }
}

/// The exports page's marker, `tine.exports:: true` (Org `#+tine.exports:
/// true`; the stable `tine/exports` spelling through the one alias table),
/// read from the parser's page properties like `public`.
pub(crate) fn page_is_exports_page(page: &CorpusPage) -> bool {
    let org = Format::from_path(page.id.as_str().as_ref()) == Format::Org;
    let Some(pre) = page.document.pre_block.as_deref() else {
        return false;
    };
    let regions = tine_text::block_regions::parse_document(pre, org);
    let found = regions.page_properties().any(|property| {
        tine_text::tine_keys::canonical_key(&property.key) == tine_text::tine_keys::EXPORTS_MARKER
            && property.value == "true"
    });
    found
}

/// A page's `public` property: Markdown `public:: v` or Org `#+public: v` / head
/// `:public:` drawer entry, with OG's exact `true`/`false` values (`text.cljs`
/// parse-non-string-property-value). An explicit `false` wins over any other
/// entry. The entries are the parser's page properties (`block_regions`), so a
/// fenced or drawer-body example is never a flag (I-12).
pub(crate) fn page_public_flag(page: &CorpusPage) -> Option<bool> {
    let org = Format::from_path(page.id.as_str().as_ref()) == Format::Org;
    let pre = page.document.pre_block.as_deref()?;
    let regions = tine_text::block_regions::parse_document(pre, org);
    let mut flag = None;
    for property in regions.page_properties() {
        if tine_base::property_key::fold_property_key(&property.key) != "public" {
            continue;
        }
        match property.value.as_str() {
            "false" => return Some(false),
            "true" => flag = Some(true),
            _ => {}
        }
    }
    flag
}
/// Physical source ambiguity for publication admission. The old corpus kept
/// every ordinary file and one file per journal day; preserve that safety
/// boundary while semantic rendering/query inputs use the active projection.
pub(crate) fn ambiguous_source_keys(whole: &WholeGraph) -> HashSet<String> {
    let inventory = whole.inventory(tine_names::inventory::InventoryScope::ConflictingFiles(
        None,
    ));
    let mut buckets = std::collections::HashMap::<String, (usize, HashSet<i64>)>::new();
    for entry in &inventory.0 {
        let (count, days) = buckets
            .entry(tine_names::page_key(&entry.name).into_string())
            .or_default();
        if !entry.is_journal || entry.day.is_none_or(|day| days.insert(day.ordinal())) {
            *count += 1;
        }
    }
    buckets
        .into_iter()
        .filter_map(|(key, (count, _))| (count > 1).then_some(key))
        .collect()
}

/// Emit the complete site's files and return the public page count.
pub(crate) fn publish_graph(
    graph: &RenderGraph<'_>,
    selection: PageSelection,
    emit: &mut dyn FnMut(&str, &[u8]) -> io::Result<()>,
) -> io::Result<usize> {
    emit("style.css", STYLE.as_bytes())?;
    // Sidebar + fuzzy search are JS-driven: Fuse (vendored, OG's version) + our tiny
    // app.js, both loaded as `<script src>` so they work offline / over file://.
    emit(
        "fuse.min.js",
        include_str!("../assets/fuse.min.js").as_bytes(),
    )?;
    let order = include_str!("../assets/page-list-names.mjs").trim_start_matches("export ");
    emit("app.js", ["{\n", order, APP_JS, "}\n"].concat().as_bytes())?;
    emit("enhance.js", ENHANCE_JS.as_bytes())?;

    let pages = graph.list_pages();
    // Query/reference DTOs currently identify their source by logical page name.
    // If two physical files claim that identity, a name-only authorization check
    // cannot prove which file produced a result. Fail closed for that identity:
    // publish neither twin rather than let a private twin borrow the public
    // capability. Ordinary unique pages retain the exact one-file capability.
    let mut source_identity_counts: HashMap<String, usize> = HashMap::new();
    for page in &pages {
        *source_identity_counts
            .entry(tine_names::page_key(&page.name).into_string())
            .or_default() += 1;
    }
    // Rendering reads active documents; the existing publication admission
    // check still inspects physical ordinary/cross-kind twins. Masking a
    // private file must not erase the ambiguity this guard refuses.
    for key in ambiguous_source_keys(graph.whole) {
        source_identity_counts.insert(key, 2);
    }
    let mut entries: Vec<_> = pages.iter().collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));

    // Project authorized pages from the caller's corpus. `entries` is sorted by
    // name, so slug assignment is deterministic. Query hydration stays within
    // this public projection.
    let mut public: Vec<(&str, PageKind, doc::Document, &PageId)> = Vec::new();
    for e in entries {
        if !selection.includes(e) {
            continue;
        }
        let mut parsed = e.document.as_ref().clone();
        tine_index::projection::assign_doc_runtime_ids(&mut parsed.roots, e.id.as_str());
        if source_identity_counts
            .get(tine_names::page_key(&e.name).as_str())
            .copied()
            .unwrap_or(0)
            != 1
        {
            tine_base::diag_line::diagnostic_line(
                "tine export: refusing ambiguous public page identity",
            );
            continue;
        }
        public.push((e.name.as_str(), e.kind, parsed, &e.id));
    }

    // Assign unique filenames to physical exported pages; a link asks the
    // owner which file it opens and goes to that file's page when public.
    let names: Vec<&str> = public.iter().map(|(n, _, _, _)| *n).collect();
    let (slugs, collisions) = build_slug_map(&names);
    for _ in &collisions {
        tine_base::diag_line::diagnostic_line("tine export: page slug collision resolved");
    }
    let slug_of = |name: &str| -> String {
        slugs
            .get(tine_names::page_key(name).as_str())
            .cloned()
            .unwrap_or_else(|| slug(name))
    };
    let (welcome_slug, favorite_keys) =
        crate::publication_snapshot::HomePage::static_site(&slugs, &graph.favorites, graph.whole);
    let home_file = welcome_slug
        .as_ref()
        .map(|slug| format!("{slug}.html"))
        .unwrap_or_else(|| "index.html".to_string());

    // Build the block-ref index from the public pages, keyed to their final slugs
    // (a `((ref))` only resolves to a block that's actually exported).
    let mut refs = RefIndex::new();
    for (name, _, parsed, _) in &public {
        collect_block_refs(&parsed.roots, &slug_of(name), &mut refs);
    }

    let published =
        PublishedSet::from_allowed(public.iter().map(|(name, _, _, file)| {
            (tine_names::page_key(name), (*file).clone(), slug_of(name))
        }));
    let public_files: HashMap<&str, String> = (public.iter())
        .map(|(name, _, _, file)| (file.as_str(), slug_of(name)))
        .collect();
    let page_docs: HashMap<&str, &doc::Document> = public
        .iter()
        .map(|(_, _, parsed, file)| (file.as_str(), parsed))
        .collect();
    let mut reverse_refs = ReverseRefIndex::new();
    for (name, _, parsed, _) in &public {
        collect_reverse_refs(
            &parsed.roots,
            &slug_of(name),
            name,
            &PageAnchors::of(&parsed.roots),
            &refs,
            &mut reverse_refs,
        );
    }
    let query_cache: SharedQueryCache = RefCell::new(QueryCache::default());

    // Pass 2: render each public page (collecting the per-block search index along
    // the way), accumulate the sidebar page index (`__tinePages`) and the static
    // no-JS all-pages list shown in the index page's <main>.
    let mut index_list = String::new();
    let mut all_blocks: Vec<serde_json::Value> = Vec::new();
    let mut sidebar_pages: Vec<serde_json::Value> = Vec::new();
    let mut welcome_html: Option<String> = None;
    // Every rendered surface uses this export's selected documents and slugs.
    let ctx = Ctx {
        current_page: None,
        refs: &refs,
        reverse_refs: Some(&reverse_refs),
        graph: Some(graph),
        published: Some(&published),
        inline_assets: false,
        print_asset_budget: None,
        query_cache: Some(&query_cache),
        pages: Some(&page_docs),
        files: Some(&public_files),
    };
    for (name, kind, parsed, id) in &public {
        let key = tine_names::page_key(name);
        let slug = slug_of(name);
        let file = format!("{slug}.html");
        let ctx = Ctx {
            current_page: Some(name),
            ..ctx
        };
        let html = page_html(
            name,
            &slug,
            parsed,
            *kind,
            &ctx,
            &mut all_blocks,
            &home_file,
        );
        if welcome_slug == Some(&slug) {
            welcome_html = Some(html.clone());
        }
        emit(&file, html.as_bytes())?;
        let journal = *kind == PageKind::Journal;
        let tag = if journal {
            "<span class=\"k\">journal</span>"
        } else {
            ""
        };
        index_list.push_str(&format!(
            "<li><a class=\"ref\" href=\"{}\" data-ref=\"{}\">{}</a>{}</li>",
            file,
            esc_attr(key.as_str()),
            esc(name),
            tag
        ));
        let favorite = favorite_keys.contains(key.as_str());
        let mut record = json!({
            "title": *name,
            "ref": key,
            "slug": slug,
            "journal": journal,
            "favorite": favorite,
        });
        if journal {
            record["day"] = graph.whole.file_day(id).into();
        }
        sidebar_pages.push(record);
    }

    // Embedded search data, read by app.js as `<script>` globals (never fetched, so
    // the site works offline / over file://). External .js ⇒ serde escaping +
    // no `</script>`-in-content break.
    let data = format!(
        // `var` first: a snippet's `id="exports"` must not look like a module loader.
        "var exports, module;\nwindow.__tinePages={};\nwindow.__tineBlocks={};\n",
        serde_json::to_string(&sidebar_pages).unwrap_or_else(|_| "[]".into()),
        serde_json::to_string(&all_blocks).unwrap_or_else(|_| "[]".into()),
    );
    emit("search-index.js", data.as_bytes())?;

    // Keep the byte-ordered directory discoverable as the script-free fallback.
    // When the public set contains Welcome to Tine, index.html is that rendered
    // page and every persistent Home link targets its slug. Without it, use the
    // page-list index.
    let main = format!(
        "<h1 class=\"page\">Pages</h1><ul class=\"outline index-list\">{}</ul>\
<footer>Published with Tine</footer>",
        index_list
    );
    let pages_html = shell("Pages", &main, &home_file);
    emit("pages.html", pages_html.as_bytes())?;
    let entry_html = welcome_html.unwrap_or(pages_html);
    emit("index.html", entry_html.as_bytes())?;
    Ok(sidebar_pages.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsdoc::ast::Inline;

    #[test]
    fn native_destination_uses_shared_link_owner() {
        let flatten = |url: Url, full: &str| {
            let mut out = String::new();
            push_written_destination(&url, full, &mut out);
            out
        };
        assert_eq!(
            flatten(
                Url::Complex {
                    protocol: Some("C".into()),
                    link: Some("docs/note.txt".into()),
                },
                "<C:docs/note.txt>",
            ),
            "C:docs/note.txt"
        );
        assert_eq!(
            flatten(
                Url::Complex {
                    protocol: None,
                    link: Some("x".into()),
                },
                "",
            ),
            "x"
        );
        assert_eq!(
            flatten(
                Url::Complex {
                    protocol: Some("file".into()),
                    link: Some("/tmp/a.pdf".into()),
                },
                "",
            ),
            "file:///tmp/a.pdf"
        );
        // Ambiguous drive links in Org (both bare PageRef and Complex with leading slash)
        // must never emit clickable anchors in static export HTML.
        let ctx = Ctx {
            current_page: None,
            refs: &no_refs(),
            reverse_refs: None,
            graph: None,
            published: None,
            inline_assets: false,
            print_asset_budget: None,
            query_cache: None,
            pages: None,
            files: None,
        };
        let parsed = parsed_body("[[/C:docs/note.txt][x]]", true);
        assert_eq!(
            render_body_html(parsed.tree(), true, &ctx, 0),
            "<span class=\"unsafe-link\">x</span>"
        );
        let bare = parsed_body("[[C:docs/note.txt]]", true);
        assert_eq!(
            render_body_html(bare.tree(), true, &ctx, 0),
            "C:docs/note.txt"
        );
    }

    fn no_refs() -> RefIndex {
        RefIndex::new()
    }

    #[test]
    fn static_references_expose_normalized_css_names() {
        let h = render_body(
            "#AI-Note [[Parent/Elias]] [writer]([[Other/Page]])",
            &no_refs(),
        );
        assert!(h.contains("data-ref=\"ai-note\""), "{h}");
        assert!(h.contains("data-ref=\"parent/elias\""), "{h}");
        assert!(h.contains("data-ref=\"other/page\""), "{h}");
        assert!(!h.contains("data-ref=\"writer\""), "{h}");
    }

    #[test]
    fn slugify() {
        assert_eq!(slug("Foo Bar"), "foo-bar");
        assert_eq!(slug("n-fold IP"), "n-fold-ip");
    }

    /// Render a block body the way `render_block` does: one lsdoc parse → canonical
    /// skeleton (`render_html`) → export decoration. The unit the decorator tests drive.
    fn render_body(raw: &str, refs: &RefIndex) -> String {
        render_body_as(raw, false, refs)
    }

    fn render_body_as(raw: &str, org: bool, refs: &RefIndex) -> String {
        // Graph-less context: the inline decorator under test; macros drop (no graph).
        let ctx = Ctx {
            current_page: None,
            refs,
            reverse_refs: None,
            graph: None,
            published: None,
            inline_assets: false,
            print_asset_budget: None,
            query_cache: None,
            pages: None,
            files: None,
        };
        render_body_html(&body_blocks(raw, org), org, &ctx, 0)
    }
    fn search_text(raw: &str) -> String {
        ast_plain_text(&body_blocks(raw, false))
    }

    /// GH #721 follow-up F2: Logseq Android writes `collapsed:: true` after a block's
    /// final quote, where mldoc folds it into the quote. The editor hides the row, so
    /// the native renderer (publish, print, export HTML) and the search text must
    /// not show it as quote text either; quoted and ordinary rows stay content.
    #[test]
    fn a_swallowed_collapsed_row_is_not_rendered_or_indexed() {
        for raw in [
            "Outside\n> Something\ncollapsed:: true",
            "Outside\n> Something\ncollapsed:: true\ncollapsed:: true",
            "> Something\nlogseq.order-list-type:: number",
        ] {
            let h = render_body(raw, &no_refs());
            assert!(h.contains("Something"), "{raw:?}: {h}");
            assert!(!h.contains("::"), "{raw:?}: {h}");
            let t = search_text(raw);
            assert!(t.contains("Something") && !t.contains("::"), "{raw:?}: {t}");
        }
        for raw in ["> Something\n> collapsed:: true", "> Something\nfoo:: bar"] {
            assert!(render_body(raw, &no_refs()).contains("::"), "{raw:?}");
            assert!(search_text(raw).contains("::"), "{raw:?}");
        }
    }

    #[test]
    fn inline_html() {
        let h = render_body("see [[Foo Bar]] and **bold** and `x` and #tag", &no_refs());
        // page ref → `.html` link, brackets dropped (the decorator); #tag → page link.
        assert!(
            h.contains("<a class=\"ref\" href=\"foo-bar.html\" data-ref=\"foo bar\">Foo Bar</a>"),
            "{h}"
        );
        assert!(h.contains("<strong>bold</strong>"), "{h}");
        assert!(h.contains("class=\"inline-code\">x</code>"), "{h}");
        assert!(
            h.contains("<a class=\"tag\" href=\"tag.html\" data-ref=\"tag\">#tag</a>"),
            "{h}"
        );
    }

    #[test]
    fn escapes_html() {
        // lsdoc owns text escaping; the decorator never un-escapes body text.
        assert!(render_body("a < b & c", &no_refs()).contains("a &lt; b &amp; c"));
    }

    #[test]
    fn raw_html_is_sanitized_live() {
        // Raw inline/block HTML now renders LIVE in the export, through the shared
        // sanitizer — allowlisted tags survive, handlers/scripts are stripped.
        let ok = render_body("press <kbd>Ctrl</kbd> and <ins>added</ins>", &no_refs());
        assert!(ok.contains("<kbd>Ctrl</kbd>"), "{ok}");
        assert!(ok.contains("<ins>added</ins>"), "{ok}");
        // NB: mldoc only classifies a SELF-CLOSED `<img/>` as raw HTML; a bare
        // `<img>` is Plain in mldoc/OG too (parity, stays literal). Sanitizer strips
        // the handler, keeps the src.
        let bad = render_body(
            r#"<img src="https://e.com/a.png" onerror="steal()"/>"#,
            &no_refs(),
        );
        assert!(bad.contains("https://e.com/a.png"), "{bad}");
        assert!(!bad.contains("onerror"), "{bad}");
        // A paired <script> IS raw HTML to mldoc; the sanitizer drops it.
        assert!(!render_body("<script>steal()</script>", &no_refs()).contains("steal()"));
    }

    /// The shared fixture cases that carry a Hiccup vector, with the equivalent
    /// HTML and the case's `mustContain` needles.
    pub(crate) fn hiccup_sanitize_cases() -> Vec<(String, String, String, Vec<String>)> {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/html-sanitize-cases.json"))
                .expect("fixtures parse");
        let cases: Vec<_> = cases["cases"]
            .as_array()
            .expect("cases")
            .iter()
            .filter_map(|c| {
                Some((
                    c["name"].as_str()?.to_owned(),
                    c["hiccup"].as_str()?.to_owned(),
                    c["input"].as_str()?.to_owned(),
                    c["mustContain"]
                        .as_array()?
                        .iter()
                        .filter_map(|n| Some(n.as_str()?.to_owned()))
                        .collect(),
                ))
            })
            .collect();
        assert!(!cases.is_empty(), "no Hiccup fixture case");
        cases
    }

    /// Hiccup reaches a published page through the same sanitizer as typed HTML:
    /// positioning, handlers and forms go, colour declarations stay (as in the app).
    #[test]
    fn hiccup_export_equals_the_shared_sanitizer() {
        for (name, hiccup, html, must_contain) in hiccup_sanitize_cases() {
            let want = tine_names::html_sanitize::sanitize(&html, false);
            for needle in &must_contain {
                assert!(
                    want.contains(needle.as_str()),
                    "[{name}] {needle:?}: {want}"
                );
            }
            assert_eq!(render_body(&hiccup, &no_refs()), want, "[{name}]");
            let inline = render_body(&format!("before {hiccup} after"), &no_refs());
            assert!(inline.contains(&want), "[{name}] inline: {inline}");
            assert!(!inline.contains("position:"), "[{name}] inline: {inline}");
        }
        // A vector lsdoc refuses keeps its escaped literal; nested vectors and
        // attribute names cannot fake a decorate hook.
        let refused = render_body("[:div [:script \"steal()\"]]", &no_refs());
        assert!(!refused.contains("<script"), "{refused}");
        assert!(
            refused.contains("&lt;") || refused.contains("[:div"),
            "{refused}"
        );
        let faked = render_body(
            "[:a {:xhref \"https://ok\" :href \"file:///etc/passwd\"} \"x\"]",
            &no_refs(),
        );
        assert!(!faked.contains("file:"), "{faked}");
        let page = render_body(
            "[:span.raw-html {:data-raw \"&lt;b onclick=x&gt;\"} \"y\"]",
            &no_refs(),
        );
        assert!(
            !page.contains("onclick") && !page.contains("data-raw"),
            "{page}"
        );
        // The export's link rule still holds for Hiccup links.
        for link in [
            "[:a {:href \"//evil.example/x\"} \"x\"]",
            "[:a {:href \"javascript:steal()\"} \"x\"]",
            "[:a {:href \"file:///etc/passwd\"} \"x\"]",
        ] {
            let out = render_body(link, &no_refs());
            assert!(!out.contains("href="), "{link}: {out}");
        }
        let ok = render_body("[:a {:href \"https://ok.example\"} \"x\"]", &no_refs());
        assert!(ok.contains("href=\"https://ok.example\""), "{ok}");
    }

    /// One link rule in export: a destination is navigable through a Markdown
    /// link, a raw-HTML anchor and a Hiccup anchor exactly when
    /// the table says so, and an inert link keeps its text.
    #[test]
    fn every_note_link_obeys_the_export_link_rule() {
        let destinations = [
            ("", false),
            ("\t", false),
            ("/\t/evil.example", false),
            ("/\n/evil.example", false),
            ("/\r/evil.example", false),
            ("//evil.example/x", false),
            (" //evil.example", false),
            ("\\\\evil.example", false),
            ("/\\evil.example", false),
            ("docs\\a.pdf", false),
            ("javascript:steal()", false),
            ("JaVaScRiPt:steal()", false),
            ("file:///etc/passwd", false),
            ("data:text/html,x", false),
            ("https://ok.example/a?b=1", true),
            ("mailto:someone@example.com", true),
            ("../assets/a.pdf", true),
            ("#b1", true),
        ];
        let mut wrong = Vec::new();
        for (dest, want) in destinations {
            let html_attr: String = dest
                .chars()
                .map(|c| match c {
                    '\t' | '\n' | '\r' => format!("&#{};", c as u32),
                    '"' => "&quot;".into(),
                    c => c.to_string(),
                })
                .collect();
            let edn: String = dest
                .chars()
                .map(|c| match c {
                    '\t' => "\\t".into(),
                    '\n' => "\\n".into(),
                    '\r' => "\\r".into(),
                    '\\' => "\\\\".into(),
                    c => c.to_string(),
                })
                .collect();
            let surfaces = [
                ("markdown", format!("see [linktext]({dest}) end")),
                (
                    "raw-html",
                    format!("see <a href=\"{html_attr}\">linktext</a> end"),
                ),
                (
                    "hiccup",
                    format!("see [:a {{:href \"{edn}\"}} \"linktext\"] end"),
                ),
            ];
            for (surface, raw) in surfaces {
                let out = render_body(&raw, &no_refs());
                if out.contains("href=") != want || !out.contains("linktext") {
                    wrong.push(format!("{dest:?} via {surface} (want {want}): {out}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The export's column of the shared link table: the URL a reader's browser
    /// gets, or why the label stands alone.
    #[test]
    fn local_target_table_static_pages() {
        let table: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/local-target-cases.json"))
                .unwrap();
        let mut wrong = Vec::new();
        let mut checked = 0;
        for row in table["rows"].as_array().unwrap() {
            let Some(want) = row["static"].as_str() else {
                continue;
            };
            checked += 1;
            let source = row["source"].as_str().unwrap();
            let html = render_body_as(source, row["format"] == "org", &no_refs());
            let attr = |name: &str| {
                let (_, rest) = html.split_once(&format!("{name}=\""))?;
                rest.split('"').next().map(str::to_owned)
            };
            let got = if let Some(src) = attr("src") {
                format!("src:{src}")
            } else if let Some(href) = attr("href") {
                format!("href:{href}")
            } else if html.contains("on the author’s computer") {
                "outside".into()
            } else if html.contains("not included here") {
                "not-copied".into()
            } else {
                "text".into()
            };
            if got != want {
                wrong.push(format!("{}: {got} != {want}: {html}", row["id"]));
            }
        }
        assert!(checked >= 20, "{checked} rows");
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn math_decorates_katex_delimiters() {
        // The decorator turns lsdoc's `data-tex` hook into KaTeX `\(..\)` / `\[..\]`.
        let h = render_body(r"Euler $e^{i\pi}+1=0$ and $$\int_0^1 x\,dx$$", &no_refs());
        assert!(
            h.contains(r#"<span class="math">\(e^{i\pi}+1=0\)</span>"#),
            "{h}"
        );
        assert!(
            h.contains(r#"<span class="math math-display">\[\int_0^1 x\,dx\]</span>"#),
            "{h}"
        );
        // Underscores inside math must NOT become italics.
        assert!(!render_body(r"$a_1 + b_2$", &no_refs()).contains("<em>"));
    }

    #[test]
    fn block_refs_resolve_via_decoration() {
        let mut refs = RefIndex::new();
        refs.insert(
            "5cfb2cc4-2f18-4b6e-b4c0-dcf657179204".into(),
            RefTarget {
                slug: "related-work".into(),
                text: "Related Work section".into(),
            },
        );
        // Labeled block ref → a link to the target block's anchor, showing the label.
        let h = render_body(
            "see [Related Work](((5cfb2cc4-2f18-4b6e-b4c0-dcf657179204)))",
            &refs,
        );
        assert!(
            h.contains(r#"<a class="ref block-ref" href="related-work.html#5cfb2cc4-2f18-4b6e-b4c0-dcf657179204">Related Work</a>"#),
            "{h}"
        );
        // Bare block ref → the target's text, linked.
        let b = render_body("((5cfb2cc4-2f18-4b6e-b4c0-dcf657179204))", &refs);
        assert!(
            b.contains("related-work.html#5cfb2cc4-2f18-4b6e-b4c0-dcf657179204"),
            "{b}"
        );
        assert!(b.contains("Related Work section"), "{b}");
        // Unresolved ref → muted text, no broken link / no stray `))`.
        let u = render_body("[X](((deadbeef-0000-0000-0000-000000000000)))", &refs);
        assert!(u.contains(r#"<span class="block-ref">X</span>"#), "{u}");
        assert!(!u.contains("((deadbeef"), "{u}");
        // Unresolved bare ref -> its source text in full, as OG shows it, not
        // lsdoc's eight-character placeholder (GH #589, master 34272cf6b).
        let bare = render_body("((deadbeef-0000-0000-0000-000000000000))", &refs);
        assert!(
            bare.contains(
                r#"<span class="block-ref">((deadbeef-0000-0000-0000-000000000000))</span>"#
            ),
            "{bare}"
        );
        // `(((uuid)))` parses (mldoc and lsdoc alike) as the id `(uuid` plus `)`.
        let wrapped = render_body("(((deadbeef-0000-0000-0000-000000000000)))", &refs);
        assert!(
            wrapped.contains("(((deadbeef-0000-0000-0000-000000000000))</span>)"),
            "{wrapped}"
        );
        // A real URL with parentheses is captured whole (no truncation at first ')').
        let w = render_body(
            "[wiki](https://en.wikipedia.org/wiki/Foo_(bar))",
            &no_refs(),
        );
        assert!(
            w.contains(r#"href="https://en.wikipedia.org/wiki/Foo_(bar)""#),
            "{w}"
        );
    }

    #[test]
    fn ordinary_links_and_video_macros_use_the_closed_url_policy() {
        let js = render_body("[click](javascript:alert(1))", &no_refs());
        assert!(!js.contains("href="), "{js}");
        assert!(js.contains("unsafe-link"), "{js}");
        let data = render_body("[click](data:text/html,boom)", &no_refs());
        assert!(!data.contains("href="), "{data}");
        let web = render_body("[safe](https://example.com/x)", &no_refs());
        assert!(web.contains("href=\"https://example.com/x\""), "{web}");
        let local = render_body("[safe](../assets/report.pdf)", &no_refs());
        assert!(local.contains("href=\"../assets/report.pdf\""), "{local}");
        assert!(render_video("javascript:alert(1)").contains("unsafe-link"));
        assert!(!render_video("javascript:alert(1)").contains("href="));
    }

    #[test]
    fn user_block_ids_are_contextualized_for_attributes_and_fragments() {
        let id = "bad\" onmouseover=\"alert(1) #/%";
        let mut refs = RefIndex::new();
        refs.insert(
            id.into(),
            RefTarget {
                slug: "safe".into(),
                text: "target".into(),
            },
        );
        let link = render_body_html(
            &[Block::Paragraph {
                inline: vec![Inline::Link {
                    url: Url::BlockRef { v: id.into() },
                    label: vec![Inline::Plain {
                        text: "label".into(),
                        span: None,
                        span_map: None,
                    }],
                    image: false,
                    metadata: String::new(),
                    full: String::new(),
                    title: None,
                    dest_span: None,
                    span: None,
                }],
                span: None,
            }],
            false,
            &Ctx {
                current_page: None,
                refs: &refs,
                reverse_refs: None,
                graph: None,
                published: None,
                inline_assets: false,
                print_asset_budget: None,
                query_cache: None,
                pages: None,
                files: None,
            },
            0,
        );
        assert!(
            link.contains("#bad%22%20onmouseover%3D%22alert%281%29%20%23%2F%25"),
            "{link}"
        );
        assert!(!link.contains(" onmouseover="), "{link}");
    }

    #[test]
    fn block_ref_explicit_label_matching_short_id_stays_literal() {
        let id = "6512f0a2-1111-4111-8111-111111111111";
        let mut refs = RefIndex::new();
        refs.insert(
            id.into(),
            RefTarget {
                slug: "note".into(),
                text: "Target block text".into(),
            },
        );
        // Unlabelled block ref still shows the resolved target text.
        let bare = render_body(&format!("(({id}))"), &refs);
        assert!(bare.contains(">Target block text</a>"), "{bare}");
        // Explicit label equal to the 8-char auto short id stays literal (listed BEHAVIOUR fix).
        let labelled = render_body(&format!("[((6512f0a2))]((({id})))"), &refs);
        assert!(labelled.contains(">((6512f0a2))</a>"), "{labelled}");
        assert!(!labelled.contains("Target block text"), "{labelled}");
        // Unresolved explicit label also stays literal rather than expanding to full ((uuid)).
        let missing = render_body(&format!("[((6512f0a2))]((({id})))"), &no_refs());
        assert_eq!(missing, "<span class=\"block-ref\">((6512f0a2))</span>");
    }

    #[test]
    fn decorates_image_and_code_block() {
        // image: `data-asset` → src; the inline-image skeleton survives.
        let h = render_body("![cat](../assets/cat.png)", &no_refs());
        assert!(
            h.contains(r#"<img class="inline-image" src="../assets/cat.png" alt="cat">"#),
            "{h}"
        );
        // fenced code: data-lang → highlight.js `language-X` class, body escaped (not the
        // old per-line `<div class="b">` that leaked the ``` fences).
        let c = render_body("```rust\nlet x = 1 < 2;\n```", &no_refs());
        assert!(
            c.contains(r#"<pre class="code-block"><code class="hljs language-rust">"#),
            "{c}"
        );
        assert!(c.contains("1 &lt; 2"), "code body escaped: {c}");
        assert!(!c.contains("```"), "no raw fence in output: {c}");
    }

    #[test]
    fn search_text_off_the_ast() {
        // headings, emphasis/code, [[wiki]], [label](url), ![alt](url) → readable text.
        assert_eq!(
            search_text("## Heading **bold** _it_ `c`"),
            "Heading bold it c"
        );
        assert_eq!(
            search_text("see [[Foo Bar]] and [lbl](http://x)"),
            "see Foo Bar and lbl"
        );
        assert_eq!(search_text("img ![cat](cat.png) end"), "img cat end");
        // a bare block ref → dropped from the index (an opaque uuid reads as noise).
        assert_eq!(
            search_text("ref ((5cfb2cc4-2f18-4b6e-b4c0-dcf657179204)) gone"),
            "ref gone"
        );
    }

    #[test]
    fn search_text_drops_props_and_scheduling() {
        // Property / SCHEDULED / DEADLINE lines are chrome, not searchable content.
        let raw = "task **important** [[Page]]\nSCHEDULED: <2026-01-01 Thu>\nid:: 1111\nkey:: val\ncontinued bit";
        assert_eq!(search_text(raw), "task important Page continued bit");
        // structural-only block → empty (won't be indexed)
        assert_eq!(search_text("id:: abc\ncollapsed:: true"), "");
    }
}
