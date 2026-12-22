//! CLI verbs shared by both owners. Page text comes from the page host,
//! including unsaved edits in a held page's buffer.

use serde::Deserialize;
use serde_json::{json, Value};
use tine_base::format::Format;
use tine_interface::query_error_wire::{query_error, reference_error};
use tine_names::inventory::InventoryScope;
use tine_names::{Day, PageId, PageKind};
use tine_ops::pages::RenameReport;
use tine_pagehost::{HostRead, HostReadError};
use tine_query::wire_parse::QueryTextDialect;
use tine_store::{StoreError, WholeGraph};

use crate::endpoint::busy;
use crate::git_run;
use crate::handles::{annotate_handles, block_at, fingerprint, position, resolve_on, Handle};
use crate::wire::{ok, ErrorBody, ReplyKind, Request};

/// Sends the event to stderr and its private detail to the opt-in debug log.
pub type Log = fn(&'static str, &str);

/// What the verbs ask of the binding that holds the graph now.
pub trait Binding {
    fn store(&self) -> &std::sync::Arc<tine_store::Store>;
    /// Device services consulted only by Git operations.
    fn git_environment(&self) -> &'static crate::git_autocommit::GitEnvironment;
    /// The view a read takes: after the launch diff, never the launch checkpoint.
    fn view(&self) -> Result<tine_store::WholeGraph, tine_store::LoadError>;
    /// The page host's read of `page`. Returns `None` when no host runs.
    fn host_read(&self, page: &PageId) -> Option<Result<HostRead, HostReadError>> {
        self.with_host(|host| host.read(page)).ok()
    }
    /// Canonical graph root used to key the write queue.
    fn root_key(&self) -> &std::path::Path;
    /// How long a write may wait for its turn.
    fn turn_wait(&self) -> std::time::Duration;
    /// Run `work` on the bound host, with a CLI error if the host is missing or revoked.
    fn with_host<T>(
        &self,
        work: impl FnOnce(&tine_pagehost::PageHost) -> T,
    ) -> Result<T, ErrorBody>;
    /// Ask the window to save typed text for one page or all pages. Returns `None` without a window.
    fn flush_window(&self, page: Option<&str>) -> Option<crate::write::Flushed>;
    /// An English shell catalog entry.
    fn shell_text(&self, id: &'static str) -> &'static str;
    fn search_lanes(&self) -> &tine_store::search::SearchLanes;
    /// `work` under a fresh cancellation flag registered on the binding.
    fn query_run<T>(&self, work: impl FnOnce(&tine_store::Cancel) -> T) -> T;
    /// `page.current`'s answer.
    fn current_page(&self) -> Result<Value, ErrorBody>;
    fn log(&self) -> Log;
    /// Tell the bound window, if any, that a page was renamed.
    fn renamed(
        &self,
        old: &str,
        new: &str,
        path: Option<&str>,
        kind: PageKind,
        report: &RenameReport,
    );
    /// The window's built files a query export publishes.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn export_bundle(&self) -> Vec<(String, Vec<u8>)>;
}

/// The most nodes a `block.show` preview carries; `max_nodes` clamps to it.
/// The human output names it when it reports omitted nodes.
pub const PREVIEW_NODES: usize = 2000;

/// The named diagnostic ids of an `internal` error (PROTOCOL §2.3: "message
/// names the diag id"). The set is closed: `internal` takes one of these, so a
/// bare-prose internal error cannot be written, and the output contract
/// (`docs/contracts/cli-output.md`) lists exactly `Diag::ALL`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Diag {
    /// The graph's load failed or the Store closed under a read.
    GraphLoad,
    /// A reply payload could not be encoded as JSON.
    Encode,
    /// A graph read (references, preview, search) failed.
    ReadFailed,
    /// A parsed query failed to run.
    QueryFailed,
    /// The Store failed on a page read in a way no code names.
    StoreFailed,
    /// A write's plan failed on an I/O error, or planned no bytes.
    WriteFailed,
}

impl Diag {
    #[cfg(any(test, feature = "test-hooks"))]
    pub const ALL: [Diag; 6] = [
        Diag::GraphLoad,
        Diag::Encode,
        Diag::ReadFailed,
        Diag::QueryFailed,
        Diag::StoreFailed,
        Diag::WriteFailed,
    ];

    /// The id in the error message, the owner's log and the contract.
    pub fn id(self) -> &'static str {
        match self {
            Self::GraphLoad => "cli-graph-load",
            Self::Encode => "cli-reply-encode",
            Self::ReadFailed => "cli-read-failed",
            Self::QueryFailed => "cli-query-failed",
            Self::StoreFailed => "cli-store-failed",
            Self::WriteFailed => "cli-write-failed",
        }
    }
}

macro_rules! owner_verbs {
    ($(($write:literal, $text:literal) => $($variant:ident: $name:literal),+;)+) => {
        /// Every wire verb in the owner protocol: one typed table for
        /// framing, dispatch, terminal retry policy, and CLI routing.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Verb { $($($variant),+),+ }

        impl Verb {
            pub fn name(self) -> &'static str {
                match self { $($(Self::$variant => $name,)+)+ }
            }

            pub(crate) fn parse(name: &str) -> Option<Self> {
                match name { $($($name => Some(Self::$variant),)+)+ _ => None }
            }

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            pub(crate) fn is_write(self) -> bool {
                match self { $($(Self::$variant)|+ => $write,)+ }
            }

            pub(crate) fn carries_text(self) -> bool {
                match self { $($(Self::$variant)|+ => $text,)+ }
            }
        }
    };
}

owner_verbs! {
    (true, true) => BlockEdit: "block.edit", BlockAdd: "block.add", BlockProp: "block.prop", PageProp: "page.prop";
    (true, false) =>
        OwnerYield: "owner.yield", QueryExport: "query.export",
        BlockMove: "block.move", BlockDelete: "block.delete", Ref: "ref", Embed: "embed",
        PageCreate: "page.create", PageRename: "page.rename", PageDelete: "page.delete",
        RunBegin: "run.begin", RunEnd: "run.end", RunRevert: "run.revert";
    (false, false) =>
        OwnerStatus: "owner.status", PageCurrent: "page.current", PageShow: "page.show",
        Journal: "journal", BlockShow: "block.show", Refs: "refs", Search: "search",
        Query: "query", Pages: "pages", RunShow: "run.show";
}

fn unknown_verb(other: &str) -> ErrorBody {
    ErrorBody::new(
        "unknown-verb",
        format!("this owner does not know `{other}`; it may be an older Tine"),
        false,
    )
}

/// Answer a request against the binding's graph and page host.
pub fn answer_owner_verb(b: &impl Binding, request: &Request) -> Result<Value, ErrorBody> {
    let args = &request.args;
    let Some(verb) = Verb::parse(&request.verb) else {
        return Err(unknown_verb(&request.verb));
    };
    let write =
        |subject, op: fn(&_, &Value) -> _| git_run::write_in_run(b, args, subject, || op(b, args));
    match verb {
        Verb::OwnerStatus | Verb::OwnerYield => Err(unknown_verb(&request.verb)),
        Verb::PageCurrent => b.current_page(),
        Verb::PageShow => {
            let PageArgs { name } = parse(args)?;
            let graph = whole_graph(b)?;
            let id = resolve_read_page(&graph, &name)?;
            let names = graph.inventory(InventoryScope::File(&id));
            let name = names.0.first().map(|entry| entry.name.as_str());
            page_answer(b, id, ReplyKind::Page, name)
        }
        Verb::Journal => {
            let JournalArgs { date } = parse(args)?;
            let day = parse_journal_day(b, date.as_deref())?;
            let id = b.store().day_file_or_proposal(day);
            page_answer(b, id, ReplyKind::Journal, None)
        }
        Verb::BlockShow => {
            let BlockArgs { uuid, max_nodes } = parse(args)?;
            parse_uuid_arg(&uuid)?;
            let graph = whole_graph(b)?;
            let max_nodes = max_nodes.unwrap_or(PREVIEW_NODES).clamp(1, PREVIEW_NODES);
            let operand = tine_text::authored::IdOperand::exact(&uuid);
            match graph.preview_block(&operand, max_nodes) {
                Ok(Some(mut preview)) => {
                    let page = resolve_read_page(&graph, &preview.group.page)?;
                    // One host read gives the content, positions and
                    // fingerprints together. The store preview is
                    // the fallback, positions only, when the page is busy.
                    let block = match host_preview(b, &page, &preview.group, &uuid, max_nodes)? {
                        Some(block) => block,
                        None => {
                            preview.group.format = None;
                            to_value(b.log(), &preview)?
                        }
                    };
                    Ok(ok(ReplyKind::Block, json!({ "block": block })))
                }
                Ok(None) => Err(not_found(format!("no block has id:: {uuid}"))),
                Err(error) => Err(ref_read_failed(b.log(), error)),
            }
        }
        Verb::Refs => {
            let RefsArgs { target, block } = parse(args)?;
            let graph = whole_graph(b)?;
            let groups = if block {
                parse_uuid_arg(&target)?;
                graph.block_referrers(&target)
            } else {
                graph.backlinks(&target)
            }
            .map_err(|e| ref_read_failed(b.log(), e))?;
            let mut payload = json!({ "target": target, "block": block, "groups": &*groups });
            omit_result_formats(&mut payload);
            Ok(ok(ReplyKind::Refs, payload))
        }
        Verb::Search => {
            let SearchArgs {
                text,
                pages,
                blocks,
            } = parse(args)?;
            let view = whole_graph(b)?;
            let execution = tine_store::search::run_graph_search_sequenced(
                &view,
                b.search_lanes(),
                text,
                pages.unwrap_or(20).min(500),
                blocks.unwrap_or(50).min(5000),
                None,
                None,
                false,
                None,
                None,
                None,
                None,
                false,
            )
            .map_err(|e| read_failed(b.log(), Diag::ReadFailed, query_error(e)))?;
            Ok(ok(
                ReplyKind::Search,
                to_value(b.log(), &execution.into_answer())?,
            ))
        }
        Verb::Query => {
            let QueryArgs { text, tql } = parse(args)?;
            let graph = whole_graph(b)?;
            // `MacroQuery` is what a `{{query …}}` holds: OG simple or
            // advanced, decided by the one Rust discriminator.
            let dialect = if tql {
                QueryTextDialect::MacroTql
            } else {
                QueryTextDialect::MacroQuery
            };
            let parsed = tine_interface::query_wire::parse(&graph, &text, dialect, &[])
                .map_err(|e| ErrorBody::new("bad-args", e, false))?;
            // An advanced (datalog) form carries a provisional parse-time
            // diagnostic that execution-time resolution replaces by its own
            // report (`resolve_for_execution`): it runs, and the
            // answer's `report` and `diagnostics` say what ran and what was
            // ignored. Any other invalid query does not run.
            let advanced = matches!(parsed.query.source, tine_query::ir::Source::Advanced { .. });
            if parsed.query.is_invalid() && !advanced {
                let mut body = ErrorBody::new("bad-args", "the query does not parse", false);
                body.detail = Some(json!({
                    "admitted": false,
                    "diagnostics": parsed.query.diagnostics,
                }));
                return Err(body);
            }
            let result = b
                .query_run(|cancel| {
                    tine_interface::query_wire::run(
                        &graph,
                        &parsed.query,
                        &parsed.view,
                        &tine_query::ir::ExecutionContext::none(),
                        cancel,
                    )
                })
                .map_err(|e| read_failed(b.log(), Diag::QueryFailed, e))?;
            let mut payload = to_value(b.log(), &result)?;
            omit_result_formats(&mut payload);
            // The cue for a Logseq form that adds no condition travels
            // with the answer, in both outputs.
            if let (Some(hint), Some(fields)) = (&parsed.og_hint, payload.as_object_mut()) {
                let format = graph.config().journal_format();
                let hint = og_hint_payload(b.log(), hint, &parsed.view, &format)?;
                fields.insert("og_hint".into(), hint);
            }
            Ok(ok(ReplyKind::Query, payload))
        }
        Verb::Pages => {
            let PagesArgs { namespace } = parse(args)?;
            let graph = whole_graph(b)?;
            let key = namespace.as_deref().map(tine_names::page_key);
            let scope = match &key {
                Some(key) => InventoryScope::FilesAtOrUnder(key.as_str()),
                None => InventoryScope::All,
            };
            let inventory = graph.inventory(scope);
            let pages: Vec<Value> = inventory
                .0
                .iter()
                .filter_map(|entry| {
                    let id = entry.target.claimant()?;
                    Some(json!({
                        "name": entry.name,
                        "id": id.as_str(),
                        "journal": entry.is_journal,
                    }))
                })
                .collect();
            Ok(ok(
                ReplyKind::Pages,
                json!({ "namespace": namespace, "pages": pages }),
            ))
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        Verb::QueryExport => {
            let args: crate::query_export::Args = parse(args)?;
            let receipt = crate::query_export::publish(b.store(), args, &b.export_bundle())
                .map_err(|message| ErrorBody::new("refused", message, true))?;
            to_value(b.log(), &receipt)
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        Verb::QueryExport => Err(unknown_verb(&request.verb)),
        Verb::BlockEdit => write("tine edit", crate::write::edit_block),
        Verb::BlockProp => write("tine prop", crate::properties::prop_block),
        Verb::PageProp => write("tine prop --page", crate::properties::prop_page),
        Verb::BlockMove => write("tine move", crate::write::move_block),
        Verb::BlockDelete => write("tine delete", crate::write::delete_block),
        Verb::BlockAdd => write("tine add", crate::add::add_block),
        Verb::PageCreate => write("tine page create", crate::pages::create_named_page),
        Verb::PageRename => crate::pages::rename_named_page(b, args),
        Verb::PageDelete => write("tine page delete", crate::pages::remove_named_page),
        Verb::Ref | Verb::Embed => git_run::write_in_run(b, args, "tine block id", || {
            crate::pages::block_reference(b, args, matches!(verb, Verb::Embed))
        }),
        Verb::RunBegin => git_run::run_begin(b),
        Verb::RunShow => git_run::run_show(b, args),
        Verb::RunEnd => git_run::serialized(|| git_run::run_end(b, args)),
        Verb::RunRevert => git_run::serialized(|| git_run::run_revert(b, args)),
    }
}

#[derive(Deserialize)]
struct PageArgs {
    name: String,
}

#[derive(Deserialize)]
struct JournalArgs {
    #[serde(default)]
    date: Option<String>,
}

#[derive(Deserialize)]
struct BlockArgs {
    uuid: String,
    #[serde(default)]
    max_nodes: Option<usize>,
}

#[derive(Deserialize)]
struct RefsArgs {
    target: String,
    #[serde(default)]
    block: bool,
}

#[derive(Deserialize)]
struct SearchArgs {
    text: String,
    #[serde(default)]
    pages: Option<usize>,
    #[serde(default)]
    blocks: Option<usize>,
}

#[derive(Deserialize)]
struct QueryArgs {
    text: String,
    #[serde(default)]
    tql: bool,
}

#[derive(Deserialize)]
struct PagesArgs {
    #[serde(default)]
    namespace: Option<String>,
}

pub(crate) fn parse<T: serde::de::DeserializeOwned>(args: &Value) -> Result<T, ErrorBody> {
    crate::wire::read_object(args.clone()).map_err(|e| ErrorBody::new("bad-args", e, false))
}

pub(crate) fn to_value(log: Log, value: &impl serde::Serialize) -> Result<Value, ErrorBody> {
    serde_json::to_value(value).map_err(|e| internal(log, Diag::Encode, e.to_string()))
}

// Keep desktop rendering metadata out of the CLI's existing result payloads.
fn omit_result_formats(payload: &mut Value) {
    if let Some(groups) = payload.get_mut("groups").and_then(Value::as_array_mut) {
        for group in groups.iter_mut().filter_map(Value::as_object_mut) {
            group.remove("format");
        }
    }
}

/// `ParsedQuery.og_hint` as the payload carries it: the DTO verbatim, plus
/// each rewrite's `text`, the explicit OG form the existing printer writes
/// for it (`null` when the OG syntax cannot say it). The command line prints
/// rather than re-derives; nothing here decides what a form means.
fn og_hint_payload(
    log: Log,
    hint: &tine_query::wire_parse::OgQueryHint,
    view: &tine_query::ir::ViewSettings,
    format: &tine_config::date::JournalFormat,
) -> Result<Value, ErrorBody> {
    use tine_query::print::{og_expressible, query_print, PrintDialect};
    use tine_text::bound::parse_inline_bounded as inline;
    let mut value = to_value(log, hint)?;
    if let Some(rewrites) = value.get_mut("rewrites").and_then(Value::as_array_mut) {
        let print = |q| query_print(q, view, PrintDialect::Og, false, format, inline).ok();
        for (slot, rewrite) in rewrites.iter_mut().zip(&hint.rewrites) {
            let text = og_expressible(&rewrite.query, view, format)
                .then(|| print(&rewrite.query))
                .flatten();
            if let Some(slot) = slot.as_object_mut() {
                slot.insert("text".into(), json!(text));
            }
        }
    }
    Ok(value)
}

pub(crate) fn not_found(message: impl Into<String>) -> ErrorBody {
    ErrorBody::new("not-found", message, true)
}

/// An owner bug or an unnamed failure: the message leads with the diag id
/// (which the owner also logs; the detail may hold graph content, so only
/// the id goes to stderr), and `detail.diag` repeats it for scripts.
pub fn internal(log: Log, diag: Diag, message: impl Into<String>) -> ErrorBody {
    let message = message.into();
    log(diag.id(), &message);
    let mut body = ErrorBody::new("internal", format!("{}: {message}", diag.id()), true);
    body.detail = Some(json!({ "admitted": true, "diag": diag.id() }));
    body
}

fn ref_read_failed(log: Log, error: tine_store::QueryError) -> ErrorBody {
    let message = reference_error(error, |detail| log("reference-load-failed", detail));
    read_failed(log, Diag::ReadFailed, message)
}

/// A read's failure: an answer over a result budget is `too-large`.
fn read_failed(log: Log, diag: Diag, message: String) -> ErrorBody {
    if message.starts_with("result-too-large") {
        ErrorBody::new("too-large", message, true)
    } else {
        internal(log, diag, message)
    }
}

/// The graph view, taken after the launch diff, never from the launch checkpoint.
pub(crate) fn whole_graph(b: &impl Binding) -> Result<WholeGraph, ErrorBody> {
    crate::op_counts::count(b.root_key(), crate::op_counts::Op::View);
    b.view().map_err(|e| graph_load_failed(b.log(), e))
}

pub(crate) fn graph_load_failed(log: Log, e: tine_store::LoadError) -> ErrorBody {
    internal(log, Diag::GraphLoad, format!("graph load failed: {e:?}"))
}

/// Validate a persisted `id::` UUID argument through `tine_text::authored`.
/// Runtime block ids change every open.
pub(crate) fn parse_uuid_arg<'a>(
    uuid: &'a str,
) -> Result<tine_text::authored::AuthoredId<'a>, ErrorBody> {
    tine_text::authored::AuthoredId::parse(uuid).ok_or_else(|| {
        ErrorBody::new(
            "bad-args",
            format!("`{uuid}` is not a block's id:: UUID"),
            false,
        )
    })
}

/// The page a name names: a file claimant (the claimant order's winner, as the
/// app opens it), else a journal title. An alias-only name resolves only when
/// one page declares it. Aliases with several owners return `ambiguous`.
/// Writes use `resolve_write_page`, which also rejects conflicting file claimants.
pub(crate) fn resolve_read_page(graph: &WholeGraph, name: &str) -> Result<PageId, ErrorBody> {
    match graph
        .names()
        .destination(&tine_names::Operation::CliRead { name })
    {
        Ok(dest) => dest
            .file()
            .cloned()
            .ok_or_else(|| not_found(format!("no page is named `{name}`"))),
        Err(tine_names::Refusal::AmbiguousAliases(owners)) => {
            let mut body = ErrorBody::new(
                "ambiguous",
                format!("`{name}` is an alias of {} pages", owners.len()),
                true,
            );
            body.detail = Some(json!({
                "admitted": true,
                "candidates": owners.iter().map(PageId::as_str).collect::<Vec<_>>(),
            }));
            Err(body)
        }
        Err(tine_names::Refusal::NotFound) => Err(not_found(format!("no page is named `{name}`"))),
        Err(other) => Err(ErrorBody::new("bad-args", other.to_string(), false)),
    }
}

/// The journal day `date` names: today when absent, else parsed by `tine-names`.
pub(crate) fn parse_journal_day(b: &impl Binding, date: Option<&str>) -> Result<Day, ErrorBody> {
    tine_names::read_journal_argument(date, &b.store().config().journal_format(), Day::today())
        .map_err(|e| ErrorBody::new("bad-args", e.to_string(), false))
}

/// The byte bound of a preview, as the store's (`PREVIEW_MAX_BYTES`).
const PREVIEW_BYTES: usize = (32 << 20) - 4 * 1024;

/// `block show` from the host's read of the block's page: the subtree as the
/// host holds it, bounded like the store's preview (`max_nodes`, then the
/// byte bound, in outline order), with the handles a page read prints:
/// page-absolute positions and fingerprints of that same text, so
/// a handle it prints resolves to the block it shows or is `stale`. The page
/// is named as `indexed` names it, the name that resolved to `page`, never the
/// name the bytes now declare: a `title::` changed since indexing would route
/// a printed handle to another file. `None` when the host cannot
/// read the page now or no longer holds the id there.
fn host_preview(
    b: &impl Binding,
    page: &PageId,
    indexed: &tine_index::model::RefGroup,
    uuid: &str,
    max_nodes: usize,
) -> Result<Option<Value>, ErrorBody> {
    let Some(Ok(read)) = b.host_read(page) else {
        return Ok(None);
    };
    let Some(parsed) = read
        .bytes
        .and_then(|bytes| b.store().page_of(&read.page, &bytes).ok())
    else {
        return Ok(None);
    };
    let handle = Handle::Uuid(uuid.to_ascii_lowercase());
    let Ok(path) = resolve_on(&parsed.doc, page, &handle, uuid, false) else {
        return Ok(None);
    };
    let Some(root) = block_at(&parsed.doc.blocks, &path) else {
        return Ok(None);
    };
    let total = node_count(root);
    let mut nodes = max_nodes;
    let mut bytes = PREVIEW_BYTES;
    let blocks: Vec<_> = bounded(root, &mut nodes, &mut bytes).into_iter().collect();
    let emitted = max_nodes - nodes;
    let preview = tine_index::model::BlockPreview {
        group: tine_index::model::RefGroup {
            page: indexed.page.clone(),
            kind: indexed.kind,
            format: None,
            stamp: None,
            blocks,
            evidence: Vec::new(),
        },
        truncated: total - emitted,
    };
    let mut value = to_value(b.log(), &preview)?;
    let org = parsed.doc.format == Format::Org;
    let at = position(&path);
    if let Some(root) = value["group"]["blocks"]
        .get_mut(0)
        .and_then(Value::as_object_mut)
    {
        let fp = fingerprint(root.get("raw").and_then(Value::as_str).unwrap_or(""), org);
        root.insert("handle".into(), json!(format!("{at}~{fp}")));
        if let Some(children) = root.get_mut("children") {
            annotate_handles(children, org, &format!("{at}."));
        }
    }
    Ok(Some(value))
}

fn node_count(block: &tine_index::model::BlockDto) -> usize {
    1 + block.children.iter().map(node_count).sum::<usize>()
}

/// `block` and its descendants in outline order until a bound is reached,
/// each node charged as the store's projector charges it (id, text,
/// properties, tags, breadcrumb, overhead).
fn bounded(
    block: &tine_index::model::BlockDto,
    nodes: &mut usize,
    bytes: &mut usize,
) -> Option<tine_index::model::BlockDto> {
    if *nodes == 0 || block.raw.len().saturating_add(block.id.len()) > *bytes {
        return None;
    }
    let mut kept = tine_index::model::BlockDto {
        children: Vec::new(),
        ..block.clone()
    };
    let cost = tine_index::model::block_dto_estimated_bytes(&kept);
    if cost > *bytes {
        return None;
    }
    *nodes -= 1;
    *bytes -= cost;
    for child in &block.children {
        match bounded(child, nodes, bytes) {
            Some(child) => kept.children.push(child),
            None => break,
        }
    }
    Some(kept)
}

/// Page `id` as the page host sees it: a held page's buffer, else its file.
fn page_answer(
    b: &impl Binding,
    id: PageId,
    kind: ReplyKind,
    indexed_name: Option<&str>,
) -> Result<Value, ErrorBody> {
    let read = b
        .host_read(&id)
        .ok_or_else(busy)?
        .map_err(|error| match error {
            HostReadError::Ended => busy(),
            HostReadError::Store(error) => store_failed(b.log(), error),
        })?;
    let Some(bytes) = read.bytes else {
        return Err(not_found(format!("{} does not exist", id.as_str())));
    };
    let parsed = b
        .store()
        .page_of(&read.page, &bytes)
        .map_err(|e| store_failed(b.log(), e))?;
    let revision = read
        .revision
        .map(|(incarnation, version)| json!({ "incarnation": incarnation, "version": version }));
    let mut blocks = to_value(b.log(), &parsed.doc.blocks)?;
    annotate_handles(&mut blocks, parsed.doc.format == Format::Org, "");
    let mut doc = to_value(b.log(), &parsed.doc)?;
    if let Some(fields) = doc.as_object_mut() {
        fields.insert("blocks".into(), blocks);
        // Handles must use the name that resolved to this file, even when
        // current title bytes already claim another file's indexed name.
        if let Some(name) = indexed_name {
            fields.insert("name".into(), json!(name));
        }
    }
    Ok(ok(
        kind,
        json!({
            "id": parsed.id.as_str(),
            "rev": String::from(parsed.rev),
            "revision": revision,
            "read_only": parsed.read_only,
            "text": String::from_utf8_lossy(&bytes),
            "page": doc,
        }),
    ))
}

fn store_failed(log: Log, error: StoreError) -> ErrorBody {
    match error {
        StoreError::TooLarge { limit, len } => ErrorBody::new(
            "too-large",
            format!("the page is {len} bytes, over the {limit}-byte parse limit"),
            true,
        ),
        StoreError::NotFound(_) => not_found("the page does not exist"),
        StoreError::Closed => busy(),
        other => internal(log, Diag::StoreFailed, format!("{other:?}")),
    }
}
