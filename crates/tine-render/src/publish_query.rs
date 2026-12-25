//! Reviewed query and live publication. Selection and query answers come from
//! one `WholeGraph` view. Query output goes to Store-owned published-queries
//! leaves; whole-graph live/CLI exports remain create-only outside the graph. Store stages,
//! syncs, preserves replaced output and installs without clobbering a winner.
//! This module never writes source pages or runs a second query evaluator.
//!
//! `plan_query` costs O(P + selected page bytes + query evaluation) and returns
//! a fingerprint over the reviewed membership and held source documents. `publish_query`
//! repeats that work and refuses a changed plan. Every output projects those
//! held documents, so later external edits cannot mix unreviewed content in. `publish_live` costs O(P + B)
//! and exports public pages, or all pages on explicit request. Query exports
//! suppress nested-query counts of outside results. Observable
//! failures are parser/selection refusal, output budget, stale plan and I/O;
//! callers show them. Every export here shares one attachment limit
//! ([`AssetBudgetExceeded`]) and streams attachments from disk into the output,
//! so their size does not add to memory. Query exports report missing assets as visible
//! warnings, and replacement reports retained output.

use crate::publication_snapshot::{self, HomePage, Snapshot};
use crate::render::{self, RenderGraph, SheetExport, SheetIndex};
use crate::PUBLISHED_META_NAME;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use tine_index::query::{QueryResult, QueryRows};
use tine_names::{link::AssetName, page_key, FileId, PageKind};
use tine_query::ir::ExecutionContext;
use tine_query::wire_parse::{
    anchored_view, bind_current_page, parse_query_pair, QueryTextDialect,
};
use tine_query::{macro_text::format_query_macro, FormFamily};
use tine_store::{IrAnswer, IrRequest, PlanView, Purpose, Store, StoreError, WholeGraph};

const MAX_PAGES: usize = 20_000;
const MAX_EXPORT_BYTES: usize = 128 * 1024 * 1024;

/// The export clock in seconds: `SOURCE_DATE_EPOCH` when set (reproducible
/// builds), otherwise now. A CLI caller reads it in its own process and
/// passes it to [`publish_query_at`], so a running owner never substitutes
/// its own environment.
pub fn export_epoch() -> io::Result<i64> {
    match std::env::var("SOURCE_DATE_EPOCH") {
        Ok(raw) => raw
            .parse::<i64>()
            .map_err(|_| refusal("invalid SOURCE_DATE_EPOCH")),
        Err(_) => Ok(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_secs() as i64),
    }
}

fn export_time(epoch: i64) -> io::Result<String> {
    time::OffsetDateTime::from_unix_timestamp(epoch)
        .map_err(io::Error::other)?
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(io::Error::other)
}

pub use crate::publication_options::QueryExportRequest;

mod source;
#[cfg(test)]
#[path = "publish_query_writer_tests.rs"]
mod writer_tests;
pub use source::{query_request_by_uuid, query_request_inline, query_request_on_page};

pub use crate::publication_options::{ExportPage, ExportReceipt, LeftOutPage, QueryExportPlan};

/// How many bytes of attachments one export may copy unless its caller says
/// otherwise (the app passes the device's setting, the command line its flag).
const DEFAULT_ASSET_BUDGET_BYTES: u64 = 1024 * 1024 * 1024;

/// Typed refusal: `file` did not fit the export's attachment limit. No output
/// was committed.
#[derive(Debug)]
pub struct AssetBudgetExceeded {
    pub file: String,
    pub len: u64,
    pub limit: u64,
    /// Bytes the attachments copied before `file` already took.
    pub used: u64,
}
impl std::fmt::Display for AssetBudgetExceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mib = |bytes: u64| bytes as f64 / 1048576.0;
        write!(f, "Export stopped: {} ({:.1} MiB) does not fit. One export may copy {:.0} MiB of attachments, and other files already take {:.1} MiB. Raise \"Export attachment size limit\" in Settings → Graph (on the command line: --attachment-limit-mib <MiB>), or remove the file from the exported pages.", self.file, mib(self.len), mib(self.limit), mib(self.used))
    }
}
impl std::error::Error for AssetBudgetExceeded {}

pub(crate) fn refusal(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 64 {
            break;
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "export".into()
    } else {
        trimmed.into()
    }
}

fn ir_registry(graph: &WholeGraph) -> io::Result<std::sync::Arc<tine_query::registry::Registry>> {
    match graph
        .query_ir(IrRequest::Registry, &tine_store::Cancel::default())
        .map(|answer| answer.expect("never cancelled"))
        .map_err(|e| io::Error::other(e.to_string()))?
    {
        IrAnswer::Registry(registry) => Ok(registry),
        _ => Err(io::Error::other("query registry returned another answer")),
    }
}

fn query_within_limit(source: &str) -> bool {
    tine_query::query_source_within_limit(source) && tine_query::query_nesting_within_limit(source)
}

fn parse_and_run(
    graph: &WholeGraph,
    request: &QueryExportRequest,
) -> io::Result<(QueryResult, bool)> {
    let argument = &request.argument;
    if !query_within_limit(argument) {
        return Err(refusal("query exceeds the export parser limit"));
    }
    let registry = ir_registry(graph)?;
    let parse =
        |source: &str| parse_query_pair(source, request.dialect, &request.properties, &*registry);
    let mut parsed = parse(argument);
    let uses_current_page = parsed.uses_current_page();
    if let Some(page) = request
        .textual_current_page
        .as_deref()
        .filter(|_| !parsed.current_page_tokens.is_empty())
    {
        let execution = bind_current_page(argument, page);
        if !query_within_limit(&execution) {
            return Err(refusal("query exceeds the export parser limit"));
        }
        parsed = parse(&execution);
    }
    let anchor = parsed.query.anchor;
    let view = anchored_view(&parsed, anchor);
    let result = match graph
        .query_ir(
            IrRequest::Run {
                query: &parsed.query,
                view: &view,
                context: &ExecutionContext {
                    current_page: request.current_page.clone(),
                    day: None,
                },
            },
            &tine_store::Cancel::default(),
        )
        .map(|answer| answer.expect("never cancelled"))
        .map_err(|e| io::Error::other(e.to_string()))?
    {
        IrAnswer::Result(result) => *result,
        _ => return Err(io::Error::other("query run returned another answer")),
    };
    if result.exceeded || result.total > MAX_PAGES * 32 {
        return Err(refusal("query export exceeds the bounded result limit"));
    }
    if !result.report.supported || result.diagnostics.iter().any(|d| !d.disabled) {
        return Err(refusal("this query is not fully supported for export"));
    }
    Ok((result, uses_current_page))
}

pub(crate) struct Planned<'a> {
    pub(crate) home_title: &'a str,
    pub(crate) plan: QueryExportPlan,
    pub(crate) selected: tine_index::Corpus,
}

pub(crate) fn resolve_plan<'a>(
    store: &Store,
    graph: &WholeGraph,
    request: &'a QueryExportRequest,
) -> io::Result<Planned<'a>> {
    resolve_plan_review(store, graph, request, None)
}

fn resolve_plan_review<'a>(
    store: &Store,
    graph: &WholeGraph,
    request: &'a QueryExportRequest,
    snapshot_byte_limit: Option<u64>,
) -> io::Result<Planned<'a>> {
    let home_title = request.name.trim();
    if home_title.is_empty() {
        return Err(refusal("give the export a name"));
    }
    if request.name.len() > 256
        || request.properties.len() > 128
        || request
            .current_page
            .as_ref()
            .into_iter()
            .chain(request.textual_current_page.as_ref())
            .any(|page| page.len() > 512)
        || request
            .host_block_id
            .as_ref()
            .is_some_and(|id| id.len() > 128)
    {
        return Err(refusal("query export metadata exceeds its limit"));
    }
    let (mut result, uses_current_page) = parse_and_run(graph, request)?;
    if let (Some(host), QueryRows::Block { groups }) = (&request.host_block_id, &mut result.rows) {
        for group in groups.iter_mut() {
            group.blocks.retain(|block| &block.id != host);
        }
        groups.retain(|group| !group.blocks.is_empty());
        result.total = groups.iter().map(|group| group.blocks.len()).sum();
    }
    let corpus = graph.corpus(None, true);
    // Owner files by (kind, page_key), built once rather than per group. Page
    // identity is `page_key` everywhere here (census Q1), as in the reader
    // (`publishedBackend.ts pageByName`): two files claiming one key are an
    // ambiguous owner for every name, not only an ASCII one.
    let ambiguous = render::ambiguous_source_keys(&graph);
    let mut owners: HashMap<_, Vec<&str>> = HashMap::new();
    for page in &corpus.pages {
        (owners
            .entry((page.kind, page_key(&page.name).into_string()))
            .or_default())
        .push(page.id.as_str());
    }
    let mut paths = HashSet::new();
    let anchor = match &result.rows {
        QueryRows::Page { pages } => {
            for page in pages {
                paths.insert(page.path.clone());
            }
            "page"
        }
        QueryRows::Block { groups } => {
            for group in groups {
                let key = page_key(&group.page).into_string();
                match owners.get(&(group.kind, key.clone())) {
                    Some(files) if files.len() == 1 && !ambiguous.contains(&key) => {
                        paths.insert(files[0].to_owned())
                    }
                    _ => return Err(refusal("query result has an ambiguous page owner")),
                };
            }
            "block"
        }
    };
    if paths.len() > MAX_PAGES {
        return Err(refusal("query selects too many pages"));
    }
    let mut chosen: Vec<_> = corpus
        .pages
        .into_iter()
        .filter(|page| paths.contains(page.id.as_str()))
        .collect();
    if chosen.len() != paths.len() {
        return Err(refusal("query result owner is missing"));
    }
    chosen.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
    // WYSIWYG selection minus the two rules every export applies
    // (SHARE-DIALOG §1–2): private pages and the exports page stay out, and the
    // plan names them so the review shows what was left out.
    let mut left_out = Vec::new();
    chosen.retain(|page| match render::export_left_out(page) {
        Some(reason) => {
            left_out.push(LeftOutPage {
                name: page.name.clone(),
                path: page.id.as_str().into(),
                reason,
            });
            false
        }
        None => true,
    });
    let include_comments =
        crate::output_comments::included(request.include_comments, &request.properties);
    crate::output_comments::project(&mut chosen, include_comments);
    if chosen.is_empty() && !left_out.is_empty() {
        return Err(refusal(
            "every page this query selects is private or the exports page",
        ));
    }
    let selects_host_page = request.current_page.as_deref().is_some_and(|host| {
        chosen
            .iter()
            .any(|page| page_key(&page.name) == page_key(host))
    });
    let selected = tine_index::Corpus { pages: chosen };
    let pages: Vec<ExportPage> = selected
        .pages
        .iter()
        .map(|p| ExportPage {
            name: p.name.clone(),
            path: p.id.as_str().into(),
            journal: p.kind == PageKind::Journal,
        })
        .collect();
    let mut hasher = Sha256::new();
    // Selection/content fingerprint stays stable across an explicit destination
    // choice or device budget change; none can admit unreviewed source content.
    let mut reviewed = request.clone();
    reviewed.folder = None;
    reviewed.replace = false;
    reviewed.asset_budget_bytes = None;
    reviewed.include_comments = Some(include_comments);
    hasher.update(serde_json::to_vec(&reviewed).map_err(io::Error::other)?);
    hasher
        .update(serde_json::to_vec(&(result.total, anchor, &left_out)).map_err(io::Error::other)?);
    for page in &selected.pages {
        hasher.update(page.id.as_str().as_bytes());
        hasher.update(serde_json::to_vec(page.document.as_ref()).map_err(io::Error::other)?);
    }
    let fingerprint = format!("{:x}", hasher.finalize());
    let folder = request
        .folder
        .clone()
        .unwrap_or_else(|| slug(&request.name));
    let (path, exists, suggested_folder, previous_snapshot) =
        tine_store::publish::query_publication_destination(store, &folder, snapshot_byte_limit)?;
    Ok(Planned {
        home_title,
        plan: QueryExportPlan {
            include_comments,
            uses_current_page,
            anchor: anchor.into(),
            row_count: result.total,
            pages,
            left_out,
            selects_host_page,
            folder,
            path,
            exists,
            suggested_folder,
            fingerprint,
            previous_pages: previous_membership(previous_snapshot),
        },
        selected,
    })
}

/// Resolve one query through og's in-memory answerer and return the complete
/// owner-page set with a source-revision fingerprint. No output is written.
pub fn plan_query(
    store: &Store,
    graph: &PlanView,
    request: &QueryExportRequest,
) -> io::Result<QueryExportPlan> {
    // Match the existing export byte ceiling. Only the read-only review asks
    // for membership evidence; confirmation and quick-share preparation do not.
    Ok(resolve_plan_review(store, graph, request, Some(MAX_EXPORT_BYTES as u64))?.plan)
}

fn previous_membership(bytes: Option<Vec<u8>>) -> Option<Vec<String>> {
    #[derive(Deserialize)]
    struct MembershipPage {
        name: String,
        path: String,
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum MembershipSnapshot<'a> {
        Sources(#[serde(borrow)] Snapshot<'a>),
        Pages {
            schema: Option<u32>,
            pages: Vec<MembershipPage>,
        },
    }
    match serde_json::from_slice(&bytes?).ok()? {
        MembershipSnapshot::Sources(snapshot) => snapshot.query_membership().ok(),
        MembershipSnapshot::Pages {
            schema: None | Some(1),
            pages,
        } => Some(
            pages
                .into_iter()
                .filter(|page| !page.path.is_empty())
                .map(|page| page.name)
                .collect(),
        ),
        MembershipSnapshot::Pages { .. } => None,
    }
}

/// `favorites` come from the whole graph's view: the Favorites page itself
/// is rarely among the exported pages, so the build graph cannot answer them.
#[allow(clippy::too_many_arguments)]
fn collect_static(
    store: &Store,
    favorites: Vec<String>,
    graph: &WholeGraph,
    corpus: &tine_index::Corpus,
    sheets: &SheetIndex,
    query_export: bool,
    asset_budget: Option<u64>,
    warnings: &mut Vec<String>,
) -> io::Result<(Vec<(String, Vec<u8>)>, Attachments)> {
    let mut render_graph = RenderGraph::new(corpus, graph, store, Some(sheets));
    render_graph.query_export = query_export;
    render_graph.favorites = favorites;
    let mut files = Vec::new();
    let mut used = 0usize;
    render::publish_graph(
        &render_graph,
        render::PageSelection::Preselected,
        &mut |name, bytes| {
            used = used
                .checked_add(bytes.len())
                .ok_or_else(|| refusal("export byte budget exceeded"))?;
            if !query_export && used > MAX_EXPORT_BYTES {
                return Err(refusal("export byte budget exceeded"));
            }
            let bytes = if name.ends_with(".html") {
                String::from_utf8(bytes.to_vec())
                    .map_err(|_| refusal("rendered HTML is not UTF-8"))?
                    .replace("../assets/", "assets/")
                    .into_bytes()
            } else {
                bytes.to_vec()
            };
            files.push((name.to_owned(), bytes));
            Ok(())
        },
    )?;
    let attachments = Attachments::select(
        store,
        corpus,
        asset_budget.unwrap_or(DEFAULT_ASSET_BUDGET_BYTES),
        warnings,
    )?;
    Ok((files, attachments))
}

fn home_query(request: &QueryExportRequest) -> String {
    let family = match request.dialect {
        QueryTextDialect::MacroTql | QueryTextDialect::Tql => FormFamily::Tql,
        _ => FormFamily::Edn,
    };
    let argument = request.argument.trim().replace('\n', "\n  ");
    let mut raw = format_query_macro(&argument, family);
    for (key, value) in &request.properties {
        if HomePage::carries(key)
            && tine_text::property_keys::block_property_key_formats(key) & 1 != 0
            && !value.contains(['\n', '\r'])
        {
            raw.push_str(&format!("\n  {key}:: {}", value.trim()));
        }
    }
    raw
}

fn app_files(
    files: &mut Vec<(String, Vec<u8>)>,
    bundle: &[(String, Vec<u8>)],
    snapshot: Vec<u8>,
    name: &str,
) -> io::Result<()> {
    let index = bundle
        .iter()
        .find(|(path, _)| path == "index.html")
        .ok_or_else(|| refusal("this build does not embed the frontend"))?;
    let html = std::str::from_utf8(&index.1).map_err(|_| refusal("frontend shell is not UTF-8"))?;
    let at = html
        .find("<head>")
        .ok_or_else(|| refusal("frontend shell has no head"))?
        + 6;
    let mut app_index = html.to_owned();
    app_index.insert_str(
        at,
        &format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"worker-src 'self'\">\
             <meta name=\"{PUBLISHED_META_NAME}\" content=\"snapshot.json\">"
        ),
    );
    let title = name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    app_index = app_index.replacen("<title>Tine</title>", &format!("<title>{title}</title>"), 1);
    files.push(("app/index.html".into(), app_index.into_bytes()));
    files.push(("app/snapshot.json".into(), snapshot));
    for (path, bytes) in bundle {
        if path == "index.html" {
            continue;
        }
        if !path.starts_with("assets/") || path.contains("..") || path.contains('\\') {
            continue;
        }
        files.push((format!("app/{path}"), bytes.clone()));
    }
    if let Some((_, index)) = files.iter_mut().find(|(path, _)| path == "index.html") {
        let text =
            String::from_utf8(index.clone()).map_err(|_| refusal("static index is not UTF-8"))?;
        *index = text.replacen("<head>", "<head><script src=\"app-redirect.js\"></script>", 1)
            .replacen("<main>", "<main><p class=\"publish-app-note\">Serve this folder over HTTP to open it as an app (add <code>?static</code> to stay on this page).</p>", 1)
            .into_bytes();
    }
    files.push(("app-redirect.js".into(), b"(function () {\ntry {\nvar p = location.protocol;\nif ((p === \"http:\" || p === \"https:\") && !/[?&]static(=|&|$)/.test(location.search)) {\nlocation.replace(\"app/\" + location.hash);\n}\n} catch (_) {}\n})();\n".to_vec()));
    Ok(())
}

/// The attachments one export copies, and the limit they are held to. Their
/// bytes stay on disk until [`publish_site`] streams each into the output.
struct Attachments {
    files: Vec<(AssetName, FileId)>,
    budget: u64,
}

impl Attachments {
    /// The assets [`AssetName::export_list`] selects over
    /// `Corpus::asset_refs`, each checked through the store's validated path
    /// before any output exists. Missing files and non-files warn; a
    /// file over what is left of the caller's cumulative byte budget refuses
    /// with [`AssetBudgetExceeded`]. Cost O(selected text + assets), reading no
    /// asset content; no graph writes.
    fn select(
        store: &Store,
        corpus: &tine_index::Corpus,
        budget: u64,
        warnings: &mut Vec<String>,
    ) -> io::Result<Self> {
        let mut files = Vec::new();
        let mut remaining = budget;
        for asset in AssetName::export_list(corpus.asset_refs()) {
            let name = asset.as_str();
            // The scanner over-collects on purpose (orphan detection must not
            // miss a reference), so a candidate may be prose after `assets/`
            // rather than a file name. One that cannot name a file is simply
            // not an asset: skip it like a missing one instead of failing the
            // whole publication. A real read failure of an asset still fails.
            let Ok(id) = store.file_id(tine_store::Area::Assets, name) else {
                continue;
            };
            let len = store.path_for_os_handoff(&id, true).and_then(|path| {
                let meta = std::fs::metadata(path).map_err(|e| StoreError::Io(e.into()))?;
                Ok(meta.len())
            });
            match len {
                Ok(len) if len <= remaining => {
                    remaining -= len;
                    files.push((asset, id));
                }
                Ok(len) => {
                    let limit = remaining;
                    let error = StoreError::TooLarge { limit, len };
                    return Err(stopped_at(&asset, error, budget, remaining));
                }
                Err(StoreError::InvalidTarget(_)) => {
                    warnings.push(format!("Asset {name} was omitted: not a regular file."));
                }
                Err(StoreError::NotFound(_)) => {
                    warnings.push(format!("Asset {name} was omitted: file not found."));
                }
                Err(StoreError::Io(error))
                    if matches!(
                        error.kind(),
                        io::ErrorKind::InvalidFilename | io::ErrorKind::NotADirectory
                    ) => {}
                Err(error) => return Err(stopped_at(&asset, error, budget, remaining)),
            }
        }
        Ok(Self { files, budget })
    }
}

/// The refusal that names the attachment an export stopped at.
fn stopped_at(asset: &AssetName, error: StoreError, limit: u64, remaining: u64) -> io::Error {
    let file = asset.export_path();
    if let StoreError::TooLarge { len, .. } = error {
        return io::Error::new(
            io::ErrorKind::InvalidInput,
            AssetBudgetExceeded {
                file,
                len,
                limit,
                used: limit - remaining,
            },
        );
    }
    let cause = io::Error::from(error);
    io::Error::new(
        cause.kind(),
        format!("Export stopped: {file} could not be copied ({cause}). Nothing was exported."),
    )
}

/// Write one export through the store's staged door: the rendered `files`, then
/// each attachment streamed from disk in a fixed amount of memory. One that is
/// gone, unreadable, changing or now over the limit stops the export by name.
fn publish_site(
    store: &Store,
    dest: tine_store::PublishDest<'_>,
    files: &[(String, Vec<u8>)],
    attachments: &Attachments,
) -> io::Result<tine_store::PublishReceipt> {
    let mut stopped = None;
    store
        .publish(dest, &mut |writer| {
            for (path, bytes) in files {
                writer.write(path, bytes)?;
            }
            let mut remaining = attachments.budget;
            for (asset, id) in &attachments.files {
                match writer.copy(&asset.export_path(), id, remaining) {
                    Ok(len) => remaining = remaining.saturating_sub(len),
                    Err(error) => {
                        let error = stopped_at(asset, error, attachments.budget, remaining);
                        let cause = io::Error::new(error.kind(), error.to_string());
                        stopped = Some(error);
                        return Err(cause.into());
                    }
                }
            }
            Ok(())
        })
        .map_err(|failure| {
            if let Some(error) = stopped.take() {
                return error;
            }
            let recovery = failure
                .previous_kept
                .map(|p| format!(" Previous export kept at {}.", p.display()))
                .unwrap_or_default();
            io::Error::new(
                failure.cause.kind,
                format!("{}{recovery}", failure.cause.message),
            )
        })
}

fn commit(
    store: &Store,
    parent: &Path,
    leaf: &str,
    (files, attachments): (Vec<(String, Vec<u8>)>, Attachments),
    pages: usize,
) -> io::Result<ExportReceipt> {
    let total: usize = files.iter().map(|(_, data)| data.len()).sum();
    if total > MAX_EXPORT_BYTES {
        return Err(refusal("export byte budget exceeded"));
    }
    let receipt = publish_site(
        store,
        tine_store::PublishDest::External { parent, leaf },
        &files,
        &attachments,
    )?;
    Ok(ExportReceipt {
        path: receipt.site.display().to_string(),
        pages,
        files: receipt.files,
        retired: receipt.previous_kept.map(|p| p.display().to_string()),
        warnings: Vec::new(),
    })
}

/// The `page_key` of every page a query export would publish (its planned
/// selection on `graph`, the caller's view), for the sheet inputs' publication
/// boundary.
pub(crate) fn planned_page_keys(
    store: &Store,
    graph: &WholeGraph,
    request: &QueryExportRequest,
) -> io::Result<HashSet<String>> {
    let planned = resolve_plan(store, graph, request)?;
    Ok(planned
        .selected
        .pages
        .iter()
        .map(|page| tine_names::page_key(&page.name).into_string())
        .collect())
}

/// Commit a reviewed query to its in-graph leaf. Replace retains the old leaf
/// and reports recovery; create refuses a concurrent winner.
/// [`AssetBudgetExceeded`] is typed inside the io::Error. It re-runs the
/// plan and refuses changed membership or content before creating output.
/// The resulting folder contains static HTML and the read-only browser app.
pub fn publish_query(
    store: &Store,
    request: &QueryExportRequest,
    fingerprint: &str,
    bundle: &[(String, Vec<u8>)],
) -> io::Result<ExportReceipt> {
    publish_query_with_sheets(store, request, fingerprint, bundle, Vec::new())
}

/// `publish_query` with the app's computed sheets; a sheet block without one
/// keeps its plain outline.
pub fn publish_query_with_sheets(
    store: &Store,
    request: &QueryExportRequest,
    fingerprint: &str,
    bundle: &[(String, Vec<u8>)],
    sheets: Vec<SheetExport>,
) -> io::Result<ExportReceipt> {
    let epoch = export_epoch()?;
    publish_at(store, request, fingerprint, bundle, sheets, epoch)
}

/// `publish_query` stamped with a caller-supplied export clock
/// ([`export_epoch`] read in the caller's process).
pub fn publish_query_at(
    store: &Store,
    request: &QueryExportRequest,
    fingerprint: &str,
    bundle: &[(String, Vec<u8>)],
    epoch: i64,
) -> io::Result<ExportReceipt> {
    publish_at(store, request, fingerprint, bundle, Vec::new(), epoch)
}

fn publish_at(
    store: &Store,
    request: &QueryExportRequest,
    fingerprint: &str,
    bundle: &[(String, Vec<u8>)],
    sheets: Vec<SheetExport>,
    epoch: i64,
) -> io::Result<ExportReceipt> {
    let graph = store.plan_view()?;
    let planned = resolve_plan(store, &graph, request)?;
    if planned.plan.fingerprint != fingerprint {
        return Err(refusal("query export changed; review it again"));
    }
    if planned.selected.pages.is_empty() {
        return Err(refusal("query has no pages to export"));
    }
    let mut warnings = Vec::new();
    // Every emitted file (the static HTML fallback and the snapshot) is
    // rendered from the private build graph: an unexported page can change no
    // byte of it (closure, `docs/contracts/quick-share.md`). Asset bytes are
    // still read from the real store.
    let ((mut files, attachments), snap) = crate::build_graph::with_build_graph_text(
        &graph,
        &planned.selected.pages,
        BUILD_GRAPH_REFUSED,
        |build, corpus, sources| {
            let files = collect_static(
                store,
                HomePage::favorites(&graph),
                build,
                &corpus,
                &SheetIndex::new(sheets),
                true,
                request.asset_budget_bytes,
                &mut warnings,
            )?;
            let query = request.include_query_text.then(|| home_query(request));
            let (pages, title) = (&corpus.pages, planned.home_title);
            let (home, source) = HomePage::selection(build, pages, title, false, query.as_deref())?;
            let snap = publication_snapshot::snapshot(
                &graph,
                &corpus,
                sources,
                &request.name,
                &export_time(epoch)?,
                &home,
                source,
                false,
                &mut warnings,
            )?;
            Ok((files, snap))
        },
    )?;
    app_files(&mut files, bundle, snap, &request.name)?;
    let receipt = publish_site(
        store,
        tine_store::PublishDest::QueryLeaf {
            folder: &planned.plan.folder,
            replace: request.replace,
        },
        &files,
        &attachments,
    )?;
    Ok(ExportReceipt {
        path: receipt.site.display().to_string(),
        pages: planned.selected.pages.len(),
        files: receipt.files,
        retired: receipt.previous_kept.map(|p| p.display().to_string()),
        warnings,
    })
}

/// Publish a whole-graph read-only browser app, with the static site as a
/// fallback. The caller explicitly selects `all_pages`; otherwise only pages
/// with `public:: true` are included. Output is create-only outside the graph.
/// Attachments are held to the default limit.
pub fn publish_live(
    store: &Store,
    parent: &Path,
    name: &str,
    all_pages: bool,
    include_comments: bool,
    bundle: &[(String, Vec<u8>)],
) -> io::Result<ExportReceipt> {
    publish_live_home(
        store,
        parent,
        name,
        all_pages,
        include_comments,
        None,
        bundle,
        None,
    )
}

/// `publish_live` opening on `home` when given (it must be a selected page,
/// else the export is refused before anything is written), otherwise on the
/// graph's configured `:default-home` page when selected, "Welcome to Tine",
/// or the first page (port of master's `AppHome`; og I1f, #35).
pub fn publish_live_home(
    store: &Store,
    parent: &Path,
    name: &str,
    all_pages: bool,
    include_comments: bool,
    home: Option<&str>,
    bundle: &[(String, Vec<u8>)],
    asset_budget_bytes: Option<u64>,
) -> io::Result<ExportReceipt> {
    live(
        store,
        parent,
        name,
        all_pages,
        include_comments,
        home,
        bundle,
        None,
        asset_budget_bytes,
    )
}

/// `publish_live` with the app's computed sheets; a sheet block without one
/// keeps its plain outline. The sheets' inputs were read from a byte-fresh store
/// (`publish::sheet_export_inputs`, scope Live), so this reads the store as it now
/// is: a file rewritten since with its old length and time is missed.
pub fn publish_live_with_sheets(
    store: &Store,
    parent: &Path,
    name: &str,
    all_pages: bool,
    include_comments: bool,
    bundle: &[(String, Vec<u8>)],
    sheets: Vec<SheetExport>,
    asset_budget_bytes: Option<u64>,
) -> io::Result<ExportReceipt> {
    live(
        store,
        parent,
        name,
        all_pages,
        include_comments,
        None,
        bundle,
        Some(sheets),
        asset_budget_bytes,
    )
}

/// Refusal when an exported page set does not read back as itself in its
/// build graph (threat: malformed input or a parser round-trip defect;
/// `build_graph::with_build_graph`).
const BUILD_GRAPH_REFUSED: &str =
    "the exported pages did not read back as the same pages; nothing was exported";

#[allow(clippy::too_many_arguments)]
fn live(
    store: &Store,
    parent: &Path,
    name: &str,
    all_pages: bool,
    include_comments: bool,
    requested_home: Option<&str>,
    bundle: &[(String, Vec<u8>)],
    sheets: Option<Vec<SheetExport>>,
    asset_budget_bytes: Option<u64>,
) -> io::Result<ExportReceipt> {
    if name.trim().is_empty() || name.len() > 256 {
        return Err(refusal("live export name is invalid"));
    }
    let graph = match sheets {
        Some(_) => (*store.plan_view()?).clone(),
        None => store.view(Purpose::Export)?,
    };
    let mut corpus = graph.corpus(None, true);
    let selection = render::PageSelection::every_page(all_pages);
    corpus.pages.retain(|page| selection.includes(page));
    crate::output_comments::project(&mut corpus.pages, include_comments);
    if corpus.pages.len() > MAX_PAGES {
        return Err(refusal("live export selects too many pages"));
    }
    corpus.pages.sort_by(|a, b| a.name.cmp(&b.name));
    let home = HomePage::live(&graph, &corpus, requested_home)?;
    // The static fallback and the snapshot both come from the build graph
    // (see `publish_at`).
    let mut warnings = Vec::new();
    let ((mut files, attachments), snap) = crate::build_graph::with_build_graph_text(
        &graph,
        &corpus.pages,
        BUILD_GRAPH_REFUSED,
        |build, corpus, sources| {
            let files = collect_static(
                store,
                HomePage::favorites(&graph),
                build,
                &corpus,
                &SheetIndex::new(sheets.unwrap_or_default()),
                false,
                asset_budget_bytes,
                &mut Vec::new(),
            )?;
            Ok((
                files,
                publication_snapshot::snapshot(
                    &graph,
                    &corpus,
                    sources,
                    name,
                    &export_time(export_epoch()?)?,
                    &home,
                    None,
                    false,
                    &mut warnings,
                )?,
            ))
        },
    )?;
    app_files(&mut files, bundle, snap, name)?;
    let site = (files, attachments);
    let mut receipt = commit(store, parent, &slug(name), site, corpus.pages.len())?;
    receipt.warnings.extend(warnings);
    Ok(receipt)
}

/// Publish a create-only static HTML site to an external, user-selected
/// directory. Public markers select pages unless all pages are explicitly
/// requested; source graph files are never written.
pub fn publish_static(
    store: &Store,
    parent: &Path,
    name: &str,
    all_pages: bool,
    include_comments: bool,
    asset_budget_bytes: Option<u64>,
) -> io::Result<ExportReceipt> {
    if name.trim().is_empty() || name.len() > 256 {
        return Err(refusal("static export name is invalid"));
    }
    let graph = store.view(Purpose::Export)?;
    let mut corpus = graph.corpus(None, true);
    let selection = render::PageSelection::every_page(all_pages);
    corpus.pages.retain(|page| selection.includes(page));
    crate::output_comments::project(&mut corpus.pages, include_comments);
    if corpus.pages.len() > MAX_PAGES {
        return Err(refusal("static export selects too many pages"));
    }
    corpus.pages.sort_by(|a, b| a.name.cmp(&b.name));
    // No frontend computes sheets for a CLI export: every sheet block stays a
    // plain outline. Rendered from the private build graph (see
    // `publish_at`).
    let files = crate::build_graph::with_build_graph(
        &graph,
        &corpus.pages,
        BUILD_GRAPH_REFUSED,
        |build, _meta, corpus| {
            collect_static(
                store,
                HomePage::favorites(&graph),
                build,
                &corpus,
                &SheetIndex::default(),
                false,
                asset_budget_bytes,
                &mut Vec::new(),
            )
        },
    )?;
    commit(store, parent, &slug(name), files, corpus.pages.len())
}

#[cfg(test)]
mod snapshot_consistency_tests {
    use super::*;

    // The asset-reference scanner over-collects (orphan detection must not miss a
    // reference), so prose after `assets/` becomes a candidate name. A candidate
    // longer than a file name may be must be skipped like a missing asset, not
    // fail the whole publication (the Guide's own `assets/` sentence did).
    #[test]
    fn prose_after_assets_prefix_does_not_fail_publication_assets() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::create_dir_all(root.join("journals")).unwrap();
        std::fs::create_dir_all(root.join("assets")).unwrap();
        std::fs::write(root.join("assets/pic.png"), b"png").unwrap();
        let prose = "x".repeat(300);
        std::fs::write(
            root.join("pages/a.md"),
            format!("- Files in `assets/ {prose}` are watched.\n- ![p](../assets/pic.png)\n"),
        )
        .unwrap();
        let (store, _, _) = Store::open(root, Default::default()).unwrap();
        let corpus = store.whole_graph().unwrap().corpus(None, true);
        let assets =
            Attachments::select(&store, &corpus, DEFAULT_ASSET_BUDGET_BYTES, &mut Vec::new())
                .unwrap();
        let names: Vec<_> = (assets.files.iter())
            .map(|(asset, _)| asset.export_path())
            .collect();
        assert_eq!(names, ["assets/pic.png"]);
        store.close();
    }
    #[test]
    fn snapshot_uses_held_reviewed_sources_after_an_external_edit() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(temp.path().join("pages")).unwrap();
        std::fs::create_dir_all(temp.path().join("logseq")).unwrap();
        let config = temp.path().join("logseq/config.edn");
        std::fs::write(&config, "{:start-of-week 1 :favorites [\"Private\"]}").unwrap();
        std::fs::write(
            temp.path().join("pages/Public.md"),
            "public:: true\n- TODO reviewed\n",
        )
        .unwrap();
        let store = Store::open(temp.path(), Default::default()).unwrap().0;
        let request = QueryExportRequest {
            argument: "(task TODO)".into(),
            dialect: QueryTextDialect::MacroQuery,
            properties: vec![],
            current_page: None,
            textual_current_page: None,
            name: "Export".into(),
            host_block_id: None,
            folder: None,
            replace: false,
            asset_budget_bytes: None,
            include_query_text: false,
            include_comments: None,
        };
        let graph = store.whole_graph().unwrap();
        let reviewed = resolve_plan(&store, &graph, &request).unwrap();
        std::fs::write(
            temp.path().join("pages/Public.md"),
            "public:: true\n- TODO unreviewed\n",
        )
        .unwrap();
        std::fs::write(config, "{:start-of-week 4}").unwrap();
        store.refresh(tine_store::Depth::Stamps).unwrap();
        let bytes = crate::build_graph::with_build_graph_text(
            &graph,
            &reviewed.selected.pages,
            BUILD_GRAPH_REFUSED,
            |_, corpus, sources| {
                publication_snapshot::snapshot(
                    &graph,
                    &corpus,
                    sources,
                    "Export",
                    &export_time(0)?,
                    "Public",
                    None,
                    false,
                    &mut Vec::new(),
                )
            },
        )
        .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            value["files"][0]["text"], "public:: true\n\n- TODO reviewed\n",
            "I-20: publication uses held reviewed sources"
        );
        let reduced = value["files"][1]["text"].as_str().unwrap();
        assert_eq!(tine_config::Config::parse(reduced).start_of_week, 1);
        assert!(!reduced.contains("Private"));
        let repeated = resolve_plan(&store, &graph, &request).unwrap();
        assert_eq!(
            reviewed.plan.fingerprint, repeated.plan.fingerprint,
            "a held plan must fingerprint its held sources, not live disk bytes"
        );
    }
}

#[cfg(test)]
#[path = "publish_query_attachment_tests.rs"]
mod attachment_tests;

#[cfg(test)]
#[path = "publish_query_table_tests.rs"]
mod table_tests;
