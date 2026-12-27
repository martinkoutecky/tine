//! CLI block writes. Each write is one page-host operation planned from the
//! host's read of the page
//! (what the window shows, after its typed text is saved), through the
//! store's own serializer, and refused before admission when the planned
//! bytes would not parse back to what the command meant.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tine_engine::WriteEngine;
use tine_outline::outline;
use tine_text::page_header;

use serde::Deserialize;
use serde_json::{json, Value};
use tine_base::format::Format;
use tine_engine::{HostExpected, Input};
use tine_index::model::{BlockDto, PageDto};
use tine_names::{PageId, Target};
use tine_pagehost::{ApplyRefusal, HostReadError};
use tine_store::{
    feature_refusal::FeatureRefusal, EditKind, Refusal, SaveBase, StoreError, WholeGraph, Why,
};
use tine_text::doc::DocBlock;
use tine_text::editor_text::{set_text_with_policy, HidePolicy};

use crate::claimants::{plan_view, resolve_write_or_create, resolve_write_page};
use crate::endpoint::busy;
use crate::handles::{
    block_at, block_at_mut, handle, handle_of, is_org, resolve_on, stale, walk, Handle,
};
use crate::op_counts::{count, Op};
use crate::verbs::{internal, parse, whole_graph, Binding, Diag, Log};
use crate::wire::{ok, ErrorBody, ReplyKind};

/// What the window answered to a flush request.
#[derive(Debug, PartialEq, Eq)]
pub enum Flushed {
    /// The typed text on that page is saved (or there was none).
    Saved,
    /// The window could not save it (a conflict, a save error).
    Unsaved,
    /// No answer within `FLUSH_WAIT`, or the window is gone.
    NoAnswer,
}

/// Ask the window to publish its input. True means its answer was saved.
/// The wire page is present for block writes, and absent for page verbs.
pub(crate) fn flush_window(
    slot: &impl Binding,
    name: Option<&str>,
    page: Option<&PageId>,
) -> Result<bool, ErrorBody> {
    match slot.flush_window(name) {
        None => Ok(false),
        Some(Flushed::Saved) => Ok(true),
        Some(Flushed::Unsaved) => Err(refused(
            "unsaved",
            page,
            FeatureRefusal::unsaved_in_app(name),
        )),
        Some(Flushed::NoAnswer) => Err(refused(
            "page-busy",
            page,
            if page.is_some() {
                "the window holding the page did not save its typed text in time; try again"
            } else {
                "the window did not save its typed text in time; check the pending edits and try again"
            },
        )),
    }
}

/// The most handles a write reply lists; `more` counts the rest, so a reply
/// is bounded before admission (PROTOCOL §2.1).
pub const REPLY_HANDLES: usize = 200;

/// The name a CLI write stamps on blocks or commits: explicit name, then
/// TINE_AUTHOR, then `agent`. Explicit blanks refuse; blank environment values
/// count as unset. O(name bytes), with no graph reads, writes, stats or IPC.
pub(crate) fn author_name(explicit: Option<&str>) -> Result<String, String> {
    if let Some(name) = explicit {
        let name = name.trim();
        if name.is_empty() {
            return Err(format!(
                "--author needs a name; `{} prop remove BLOCK tine.author` removes one",
                crate::command_name()
            ));
        }
        return Ok(name.into());
    }
    Ok(std::env::var("TINE_AUTHOR")
        .ok()
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("agent")
        .into())
}

/// The page-properties refusal, naming the command the user can run. The
/// catalog text is a literal that says `tine`.
pub fn page_properties_refusal(slot: &impl Binding, command: &str) -> String {
    slot.shell_text("shell-cli-page-properties-refusal")
        .replacen("tine prop set", &format!("{command} prop set"), 1)
}

pub fn refused(reason: &str, page: Option<&PageId>, message: impl Into<String>) -> ErrorBody {
    let mut body = ErrorBody::new("refused", message, false);
    body.detail = Some(json!({
        "admitted": false,
        "reason": reason,
        "page": page.map(PageId::as_str),
    }));
    body
}

fn plan_failed(log: Log, error: tine_base::io_error::IoError, page: &PageId) -> ErrorBody {
    if error.kind == std::io::ErrorKind::WouldBlock {
        refused("page-busy", Some(page), error.message)
    } else {
        internal(log, Diag::WriteFailed, format!("{error:?}"))
    }
}

/// The page a handle writes in this publication: its own page, or the page
/// holding the `id::`. A `target` (the other end of a move) must resolve to
/// the same page. Both resolve on one index view (`whole_graph`):
/// handles are minted from it (`page.show`, `block.show`), so a handle names
/// the page it was read on, also during a title change the index has not
/// published yet (`page_show_uses_the_indexed_name_during_a_title_change`).
/// The write then reads that page's file and re-resolves the handle in it.
/// A page name several files claim refuses (`claimants::resolve_write_page`,
/// CLI-DUPNAME), also when an `id::` names a block on such a page.
pub(crate) fn handle_page(
    slot: &impl Binding,
    handle: &Handle,
    target: Option<&Handle>,
) -> Result<PageId, ErrorBody> {
    whole_graph(slot).and_then(|graph| {
        let resolve = |handle: &Handle| match handle {
            Handle::At { page, .. } => resolve_write_page(slot, &graph, page),
            // Graph-wide: an id on two pages is `ambiguous`, never the first match
            // (ambiguous block id).
            Handle::Uuid(uuid) => match graph
                .authored_id_pages(&tine_text::authored::IdOperand::handle(uuid))
                .as_slice()
            {
                [page] => resolve_write_page(slot, &graph, page),
                [] => Err(ErrorBody::new(
                    "not-found",
                    format!("no block has id:: {uuid}"),
                    true,
                )),
                pages => {
                    let mut body = ErrorBody::new(
                        "ambiguous",
                        format!("blocks on several pages have id:: {uuid}; fix the duplicate id first"),
                        false,
                    );
                    body.detail =
                        Some(json!({ "admitted": false, "handle": uuid, "candidates": pages }));
                    Err(body)
                }
            },
        };
        let page = resolve(handle)?;
        match target {
            Some(target) if resolve(target)? != page => Err(refused(
                "cross-page",
                Some(&page),
                "moving a block to another page is not supported yet; both blocks must be on one page",
            )),
            _ => Ok(page),
        }
    })
}

/// What a computation hands the write path: the page as the command means
/// it, and the paths of the blocks it changed (for the reply's handles).
pub enum Planned {
    Write {
        doc: PageDto,
        changed: Vec<Vec<usize>>,
    },
    Unchanged(Option<String>),
}

/// A host refusal as the protocol's code.
pub fn apply_refused(refusal: ApplyRefusal, page: &PageId) -> ErrorBody {
    let with_page = |code: &str, message: &str, admitted: Value| {
        let mut body = ErrorBody::new(code, message, false);
        body.detail = Some(json!({ "admitted": admitted, "page": page.as_str() }));
        body
    };
    match refusal {
        ApplyRefusal::Changed => stale(page, "the page changed while the command ran; read it again", json!({})),
        ApplyRefusal::Unsaved { spelling: blocked, .. } => refused(
            "unsaved",
            Some(page),
            FeatureRefusal::unsaved_in_app(Some(blocked.as_str())),
        ),
        ApplyRefusal::Busy => refused("page-busy", Some(page), FeatureRefusal::busy(None).to_string()),
        ApplyRefusal::Refused => refused("host", Some(page), "the page host refused the write; nothing changed"),
        ApplyRefusal::DraftFailed => with_page(
            "draft-failed",
            "the write's draft could not be saved (disk full or an app-data error); nothing changed",
            json!(true),
        ),
        ApplyRefusal::Unwritten(_) => with_page(
            "unwritten",
            "the write was accepted but the file could not be written yet; Tine keeps trying",
            json!(true),
        ),
        ApplyRefusal::Superseded(_) => with_page(
            "superseded",
            "the write applied, then a later edit replaced it before it was saved",
            json!(true),
        ),
        ApplyRefusal::SpellingIncomplete | ApplyRefusal::Uncertain => with_page(
            "uncertain",
            tine_pagehost::host_write::spelling_incomplete(&refusal).unwrap_or(
                "no answer from the page host in time; the write may still complete. Read the page before retrying",
            ),
            Value::Null,
        ),
    }
}

pub(crate) fn outline_refused(reason: outline::Reason, page: &PageId, verb: &str) -> ErrorBody {
    let name = serde_json::to_value(reason)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    refused(
        &format!("kernel:{name}"),
        Some(page),
        format!("the outline refused the {verb}: {reason:?}"),
    )
}

/// Compare the tree the command meant with the tree its bytes parse to:
/// shape, and each block's raw up to trailing whitespace.
fn same_tree(meant: &[BlockDto], parsed: &[DocBlock]) -> bool {
    meant.len() == parsed.len()
        && meant.iter().zip(parsed).all(|(a, b)| {
            a.raw.trim_end() == b.raw().trim_end() && same_tree(&a.children, &b.children)
        })
}

/// How long a write waits in line before it refuses, untouched. In-scope
/// scenario: concurrent honest writers behind one wedged or very slow write (a
/// window that does not answer, a stalled disk). Below the client's reply wait
/// (`client::REPLY_WAIT`, pinned below), so a write that spends its wait only here
/// reaches its caller as this refusal. Time spent elsewhere is not bounded by it:
/// a `--run` write first waits for `RUN_LOCK`, and a write that gets its turn late
/// may still outlast the client, which then says `uncertain`.
pub const TURN_WAIT: Duration = Duration::from_secs(45);

// A write that spends its wait in line reaches its caller as `page-busy`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const _: () = assert!(TURN_WAIT.as_secs() < crate::client::REPLY_WAIT.as_secs());

/// What a write verb reaches: one page, or (`page rename`, which rewrites every
/// referrer) any page of the graph.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TurnScope {
    Page(PageId),
    Graph,
}

impl TurnScope {
    fn overlaps(&self, other: &TurnScope) -> bool {
        match (self, other) {
            (TurnScope::Page(a), TurnScope::Page(b)) => a == b,
            _ => true,
        }
    }
}

/// The owner's writers per graph, in arrival order (GH #842). Each write plans
/// against the bytes it read, so writers that overlap on a page would all plan
/// from one base and all but one would lose: taking turns means commands never
/// race each other, and what still moves a page under a write (typing, an
/// editor, Syncthing) meets the host's guard as before. A writer goes once no
/// earlier one overlaps it. A line rather than a mutex, whose wakeups favour no
/// one, so a writer in it cannot be starved by later ones. Keyed by graph, so slots of
/// one graph share it across a host adoption, as `RUN_LOCK`
/// is shared.
///
/// Lock order: `RUN_LOCK`, then a turn, then the page host. Nothing holding a
/// turn takes `RUN_LOCK`, and a verb holds one turn at a time. So a `--run` write
/// joins the line only once it holds `RUN_LOCK`, whose own order is unfair, and
/// other `RUN_LOCK` users (autocommit, sync, app page operations) wait while it
/// stands in line.
struct PageTurns {
    lines: Mutex<HashMap<PathBuf, VecDeque<(u64, TurnScope)>>>,
    moved: Condvar,
    next: AtomicU64,
}

static PAGE_TURNS: LazyLock<PageTurns> = LazyLock::new(PageTurns::new);

/// A verb's turn; dropping it, panics included, passes the turn on.
pub struct PageTurn<'a> {
    turns: &'a PageTurns,
    graph: PathBuf,
    ticket: u64,
}

impl PageTurns {
    fn new() -> Self {
        Self {
            lines: Mutex::new(HashMap::new()),
            moved: Condvar::new(),
            next: AtomicU64::new(0),
        }
    }

    /// Wait until no earlier writer overlaps `scope`; `None` past `wait`, out
    /// of the line.
    fn wait_turn(&self, graph: PathBuf, scope: TurnScope, wait: Duration) -> Option<PageTurn<'_>> {
        count(&graph, Op::Turn);
        let ticket = self.next.fetch_add(1, Ordering::Relaxed);
        let deadline = Instant::now() + wait;
        let mut lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        lines
            .entry(graph.clone())
            .or_default()
            .push_back((ticket, scope.clone()));
        while lines[&graph]
            .iter()
            .take_while(|(earlier, _)| *earlier != ticket)
            .any(|(_, earlier)| earlier.overlaps(&scope))
        {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.leave_line(&mut lines, &graph, ticket);
                return None;
            }
            lines = self
                .moved
                .wait_timeout(lines, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        Some(PageTurn {
            turns: self,
            graph,
            ticket,
        })
    }

    fn leave_line(
        &self,
        lines: &mut HashMap<PathBuf, VecDeque<(u64, TurnScope)>>,
        graph: &PathBuf,
        ticket: u64,
    ) {
        if let Some(line) = lines.get_mut(graph) {
            line.retain(|(t, _)| *t != ticket);
            if line.is_empty() {
                lines.remove(graph);
            }
        }
        self.moved.notify_all();
    }
}

impl Drop for PageTurn<'_> {
    fn drop(&mut self) {
        let mut lines = self.turns.lines.lock().unwrap_or_else(|e| e.into_inner());
        self.turns.leave_line(&mut lines, &self.graph, self.ticket);
    }
}

/// How many verbs stand in `slot`'s graph's line, the holders included.
#[cfg(any(test, feature = "test-hooks"))]
pub fn tests_line_len(slot: &impl Binding) -> usize {
    PAGE_TURNS
        .lines
        .lock()
        .unwrap()
        .get(slot.root_key())
        .map_or(0, VecDeque::len)
}

/// `page`'s turn for one write verb, held across its read, save and commit.
pub fn page_turn(slot: &impl Binding, page: &PageId) -> Result<PageTurn<'static>, ErrorBody> {
    PAGE_TURNS
        .wait_turn(
            slot.root_key().to_path_buf(),
            TurnScope::Page(page.clone()),
            slot.turn_wait(),
        )
        .ok_or_else(|| {
            refused(
                "page-busy",
                Some(page),
                "other commands writing to this page took too long; nothing changed, try again",
            )
        })
}

/// The whole graph's turn. `page rename` rewrites referrers it finds as it goes,
/// so a command writing one must not race it. It and `page delete` resolve their
/// name under this turn, so an earlier command's new page is seen; a page's turn
/// could only be taken after the name it needs is resolved.
pub fn graph_turn(slot: &impl Binding) -> Result<PageTurn<'static>, ErrorBody> {
    PAGE_TURNS
        .wait_turn(
            slot.root_key().to_path_buf(),
            TurnScope::Graph,
            slot.turn_wait(),
        )
        .ok_or_else(|| {
            refused(
                "page-busy",
                None,
                "other commands writing to this graph took too long; nothing changed, try again",
            )
        })
}

/// The turn for a command that writes to the page `name` names and creates it
/// when nothing claims it (`add --page`, `page create`), with what the name
/// names in that turn. A name something claims in the caller's view `graph`
/// comes back at once with no turn: the caller takes that page's own. Else the
/// command takes the whole graph's turn and resolves the name again in a fresh
/// publication, so a command ahead in line that created the page
/// (`Foo`) is seen by the one behind it (`foo`): one page, not two ids on two
/// page turns (a page's turn can only be taken once its name is resolved). The
/// one behind writes to that page in the graph's turn it holds, which covers
/// every page. Cost (`owner_tests::write_cost`): a claimed name, one lookup; a
/// new name, or one created ahead in line, one turn, one more view, two lookups.
pub(crate) fn creation_turn(
    slot: &impl Binding,
    graph: &WholeGraph,
    name: &str,
) -> Result<
    (
        Result<Target, tine_names::Refusal>,
        Option<PageTurn<'static>>,
    ),
    ErrorBody,
> {
    let named = resolve_write_or_create(slot, graph, name);
    if !named.as_ref().is_ok_and(Target::is_absent) {
        return Ok((named, None));
    }
    let turn = graph_turn(slot)?;
    Ok((
        resolve_write_or_create(slot, &*plan_view(slot)?, name),
        Some(turn),
    ))
}

/// One write: wait for the page's turn, flush, read through the host, compute,
/// plan through the store's serializer, reparse, apply. Another
/// command cannot move the page meanwhile; a page that an outside writer changed
/// between the read and the operation is read and resolved once more, and a
/// second change is `stale`.
pub fn write_page(
    slot: &impl Binding,
    page: &PageId,
    kind: EditKind,
    rev: Option<&str>,
    mut compute: impl FnMut(&PageDto, &PageId) -> Result<Planned, ErrorBody>,
) -> Result<Value, ErrorBody> {
    write_page_from_bytes(slot, page, kind, rev, false, |doc, page, _| {
        compute(doc, page)
    })
}

/// A write whose `compute` also sees the page's current
/// bytes (empty for a page being created).
pub fn write_page_from_bytes(
    slot: &impl Binding,
    page: &PageId,
    kind: EditKind,
    rev: Option<&str>,
    create: bool,
    mut compute: impl FnMut(&PageDto, &PageId, &[u8]) -> Result<Planned, ErrorBody>,
) -> Result<Value, ErrorBody> {
    write_page_from_source(slot, page, kind, rev, create, |doc, page, bytes, _| {
        compute(doc, page, bytes)
    })
}

/// Like `write_page_from_bytes`, exposing atomic creation status to imports.
fn write_page_from_source(
    slot: &impl Binding,
    page: &PageId,
    kind: EditKind,
    rev: Option<&str>,
    create: bool,
    compute: impl FnMut(&PageDto, &PageId, &[u8], bool) -> Result<Planned, ErrorBody>,
) -> Result<Value, ErrorBody> {
    let turn = page_turn(slot, page)?;
    write_page_in_turn(slot, turn, page, kind, rev, create, compute)
}

/// A write for a caller that already holds the turn: `page`'s
/// own, or the whole graph's ([`creation_turn`]). The turn is held until the
/// write has landed or failed.
pub(crate) fn write_page_in_turn(
    slot: &impl Binding,
    _turn: PageTurn<'static>,
    page: &PageId,
    kind: EditKind,
    rev: Option<&str>,
    create: bool,
    mut compute: impl FnMut(&PageDto, &PageId, &[u8], bool) -> Result<Planned, ErrorBody>,
) -> Result<Value, ErrorBody> {
    crate::git_run::before_write(slot, page)?;
    let flush = || {
        count(slot.root_key(), Op::Flush);
        slot.with_host(|host| host.flush_input(std::slice::from_ref(page)))?
            .map_err(|refusal| apply_refused(refusal, page))
    };
    flush()?;
    // A window bound to the graph holds typed text the host has not seen
    // (it debounces typing): it saves that first, then the page is read
    // again. Once per write.
    let mut window_pending = true;
    let mut attempts = 0;
    while attempts < 2 {
        count(slot.root_key(), Op::Read);
        let read = slot
            .with_host(|host| host.read(page))?
            .map_err(|error| match error {
                HostReadError::Ended => busy(),
                HostReadError::Store(error) => store_refused(slot.log(), error, page),
            })?;
        if read.bytes.is_none() && !create {
            return Err(ErrorBody::new(
                "not-found",
                format!("{} does not exist", page.as_str()),
                false,
            ));
        }
        let absent = read.bytes.is_none();
        if !absent && kind == EditKind::CreatePage {
            return Err(refused(
                "page-exists",
                Some(page),
                "a file already owns this page; nothing changed",
            ));
        }
        let bytes = read.bytes.unwrap_or_else(|| std::sync::Arc::from(&b""[..]));
        let current = slot
            .store()
            .page_of(&read.page, &bytes)
            .map_err(|error| store_refused(slot.log(), error, page))?;
        if std::mem::take(&mut window_pending)
            && flush_window(slot, Some(&current.doc.name), Some(&read.page))?
        {
            flush()?;
            continue;
        }
        attempts += 1;
        if current.read_only.is_some() || current.doc.read_only || current.doc.guide {
            return Err(refused(
                "read-only",
                Some(&read.page),
                format!(
                    "{} is read-only in Tine: {}",
                    read.page.as_str(),
                    current
                        .read_only
                        .as_deref()
                        .unwrap_or("it cannot round-trip safely")
                ),
            ));
        }
        if let Some(rev) = rev {
            if absent || String::from(current.rev.clone()) != rev {
                return Err(stale(
                    &read.page,
                    format!("the page is no longer at rev {rev}; read it again"),
                    json!({ "rev": String::from(current.rev.clone()) }),
                ));
            }
        }
        let (doc, changed) = match compute(&current.doc, &read.page, &bytes, absent)? {
            Planned::Write { doc, changed } => (doc, changed),
            Planned::Unchanged(block) => {
                let name = &current.doc.name;
                let handles = block.into_iter().map(|h| format!("{name}/{h}")).collect();
                return Ok(written(&read.page, name, &current.rev, handles, 0));
            }
        };
        let mut tx = slot.store().page_plan(Some(kind));
        tx.save_page(
            &[kind],
            &read.page,
            if absent {
                SaveBase::CreateNew
            } else {
                SaveBase::Existing(current.rev.clone())
            },
            &doc,
        );
        let mut op = match tx.plan() {
            Ok(op) => op,
            Err(Why::Conflict { .. }) => continue,
            // An unreadable config.edn stays the write failure the CLI has
            // always reported; only the window words it (CLI codes are API).
            Err(Why::Failed(error) | Why::Refused(Refusal::ConfigUnreadable(error))) => {
                return Err(plan_failed(slot.log(), error, &read.page))
            }
            Err(Why::Refused(refusal)) => {
                return Err(refused("store", Some(&read.page), format!("{refusal:?}")))
            }
        };
        // The store planned from its own read; the host's must be the same
        // bytes, or the page moved in between (PROTOCOL §5).
        let planned_from_host = op.pages.iter().all(|(_, _, expected)| match expected {
            HostExpected::Absent => absent,
            HostExpected::Bytes(old) => !absent && **old == *bytes,
        });
        if !planned_from_host {
            continue;
        }
        let Some(new_bytes) = op.pages.iter().find_map(|(_, effect, _)| match effect {
            tine_engine::HostEffect::Write(new) => Some(new.clone()),
            tine_engine::HostEffect::Delete => None,
        }) else {
            return Err(internal(
                slot.log(),
                Diag::WriteFailed,
                "a page write planned no bytes",
            ));
        };
        // What the bytes mean, from the serializer's own parse of them and
        // named as a read of them would be: not parsed a second time.
        let Some((_, saved)) = std::mem::take(&mut op.saved).into_iter().next() else {
            return Err(internal(
                slot.log(),
                Diag::WriteFailed,
                "a page write planned no parse",
            ));
        };
        let reparsed = &saved.document;
        // A page's name changes by the rename, which its links follow, never by
        // a write of its title line. An undone run puts a file back as it was.
        let old = &current.doc.name;
        let renames = !absent
            && current.doc.kind == tine_names::PageKind::Page
            && !tine_names::refs::same_page(old, &saved.name);
        if renames && kind != EditKind::ReplacePage {
            let new = &saved.name;
            let fix = rename_command(crate::command_name(), old, new, cfg!(windows));
            return Err(refused(
                "renames-page",
                Some(&read.page),
                format!("this would rename the page {old} to {new}, and its links would not follow; use {fix}; nothing changed"),
            ));
        }
        if !same_tree(&doc.blocks, &reparsed.roots)
            || doc.pre_block.as_deref().map(str::trim_end)
                != reparsed.pre_block.as_deref().map(str::trim_end)
        {
            let d = &doc;
            let first = d
                .blocks
                .first()
                .map(|b| (b.raw.as_str(), !b.children.is_empty()));
            if page_header::promotable_first_root(d.pre_block.as_deref(), first, is_org(d))
                && reparsed.pre_block.is_some()
            {
                return Err(refused(
                    "page-properties",
                    Some(&read.page),
                    page_properties_refusal(slot, crate::command_name()),
                ));
            }
            return Err(refused(
                "does-not-round-trip",
                Some(&read.page),
                "the text would not read back as written (an unclosed fence, or a line that becomes a new block); nothing changed",
            ));
        }
        op.policy = Input::Flush;
        count(slot.root_key(), Op::Write);
        match slot.with_host(|host| host.apply(op))? {
            Ok(()) => {
                let rev = tine_store::FileRev::from_bytes(&new_bytes);
                let handles = changed
                    .iter()
                    .take(REPLY_HANDLES)
                    .filter_map(|path| {
                        let (first, rest) = path.split_first()?;
                        let block = rest
                            .iter()
                            .try_fold(reparsed.roots.get(*first)?, |b, i| b.children.get(*i))?;
                        Some(handle(path, block.raw(), is_org(&doc)))
                    })
                    .map(|h| format!("{}/{h}", saved.name))
                    .collect();
                let mut reply = written(
                    &read.page,
                    &saved.name,
                    &rev,
                    handles,
                    changed.len().saturating_sub(REPLY_HANDLES),
                );
                // An undone run that changed the page's name moves home and
                // favorites, as a file changed by another program does; the
                // page write stands whatever the config step does.
                if renames && saved.kind == tine_names::PageKind::Page {
                    let _ = tine_ops::pages::follow_page_identity(
                        slot.store(),
                        read.page.as_str(),
                        &current.doc.name,
                    );
                }
                crate::git_run::commit_if_in_run(
                    slot,
                    &read.page,
                    (!absent).then_some(&bytes[..]),
                    Some(&new_bytes),
                    &mut reply,
                );
                return Ok(reply);
            }
            Err(ApplyRefusal::Changed) => continue,
            Err(refusal) => return Err(apply_refused(refusal, &read.page)),
        }
    }
    Err(stale(
        page,
        "the page kept changing while the command ran; read it again",
        json!({}),
    ))
}

/// The rename as a command line that is safe to paste. Between double quotes a
/// name without these characters reads as itself in every shell. With one, a
/// POSIX shell has single quotes; PowerShell and cmd share no quoting, and
/// which of them runs is unknown, so there the user quotes the two names.
fn rename_command(command: &str, old: &str, new: &str, windows: bool) -> String {
    let special = ['"', '“', '”', '„', '$', '`', '\\', '!', '%'];
    let plain = |name: &str| !name.contains(special);
    if windows && !(plain(old) && plain(new)) {
        return format!("`{command} page rename OLD NEW` with these two names, each quoted as your shell needs it");
    }
    let argument = |name: &str| match plain(name) {
        true => format!("\"{name}\""),
        false => format!("'{}'", name.replace('\'', "'\\''")),
    };
    format!(
        "`{command} page rename {} {}`",
        argument(old),
        argument(new)
    )
}

fn written(
    page: &PageId,
    name: &str,
    rev: &tine_store::FileRev,
    handles: Vec<String>,
    more: usize,
) -> Value {
    ok(
        ReplyKind::Written,
        json!({
            "page": page.as_str(),
            "name": name,
            "rev": String::from(rev.clone()),
            "blocks": handles,
            "more": more,
        }),
    )
}

pub(crate) fn missing_page(page: &PageId) -> ErrorBody {
    ErrorBody::new(
        "not-found",
        format!("{} does not exist", page.as_str()),
        false,
    )
}

pub(crate) fn store_refused(log: Log, error: StoreError, page: &PageId) -> ErrorBody {
    match error {
        StoreError::TooLarge { limit, len } => ErrorBody::new(
            "too-large",
            format!("the page is {len} bytes, over the {limit}-byte parse limit"),
            false,
        ),
        StoreError::NotFound(_) => missing_page(page),
        StoreError::Closed => busy(),
        other => internal(log, Diag::StoreFailed, format!("{other:?}")),
    }
}

#[derive(Deserialize)]
struct EditArgs {
    handle: String,
    text: String,
    #[serde(default)]
    rev: Option<String>,
    /// An explicit `--author` on `tine edit`. The `author` argument every write
    /// carries also takes `TINE_AUTHOR` and names only the run's commits.
    #[serde(default)]
    author_property: Option<String>,
}

#[derive(Deserialize)]
struct MoveArgs {
    handle: String,
    /// The block the moved one lands relative to.
    to: String,
    /// `under` (last child), `after` or `before`.
    at: String,
    #[serde(default)]
    rev: Option<String>,
}

/// The local time as the logbook writes it.
fn now_parts() -> tine_text::logbook::TimestampParts {
    use chrono::{Datelike, Timelike};
    let now = chrono::Local::now();
    tine_text::logbook::TimestampParts {
        year: now.year(),
        month: now.month(),
        day: now.day(),
        weekday: now.weekday().num_days_from_sunday(),
        hour: now.hour(),
        minute: now.minute(),
        second: now.second(),
    }
}

fn kernel_refused(page: &PageId, message: String) -> ErrorBody {
    refused("kernel", Some(page), message)
}

/// `block.edit`: the text replaces the block's text and every accepted property
/// not named in it stays (children kept), then the marker transition the
/// window's `setRaw` runs. Intentional difference from OG and from the app's
/// editor, whose buffer owns visible properties (#840): Logseq has
/// no command line, and a caller naming new text has not asked to drop `src::`.
pub(crate) fn edit_block(slot: &impl Binding, args: &Value) -> Result<Value, ErrorBody> {
    let EditArgs {
        handle: text,
        text: new_text,
        rev,
        author_property,
    } = parse(args)?;
    let handle = Handle::parse(&text)?;
    let page = handle_page(slot, &handle, None)?;
    // Clock-only changes leave a visible-text fingerprint unchanged. A
    // full-buffer replacement must therefore carry the read's file revision.
    // Check before flushing drafts or entering the guarded save path, using
    // parser-owned drawers so literal examples remain ordinary editor text.
    if rev.is_none()
        && tine_text::block_regions::may_have_logbook(&new_text)
        && tine_text::block_regions::parse(
            &new_text,
            Format::from_path(std::path::Path::new(page.as_str())) == Format::Org,
        )
        .drawers
        .iter()
        .any(|drawer| drawer.name.eq_ignore_ascii_case("LOGBOOK"))
    {
        return Err(refused(
            "revision-required",
            Some(&page),
            "block.edit with a supplied LOGBOOK requires the read's revision; reread the page and pass --rev",
        ));
    }
    let config = slot.store().config();
    write_page(
        slot,
        &page,
        EditKind::SaveBlock,
        rev.as_deref(),
        |doc, page| {
            let path = resolve_on(doc, page, &handle, &text, rev.is_some())?;
            let org = is_org(doc);
            let mut next = doc.clone();
            let block = block_at_mut(&mut next.blocks, &path).expect("resolved path");
            let old = block.raw.clone();
            // Raw CLI reads may be sent back verbatim. A copied buffer from
            // another block must not silently replace this block's identity.
            // Use accepted properties so fenced examples remain plain text.
            let current = tine_text::block_regions::parse(&old, org);
            // A parser failure leaves no way to tell retained properties from
            // text, so replacing it could lose them. `block.prop` refuses too.
            if current.quarantined {
                return Err(kernel_refused(
                    page,
                    "block.edit refuses a block its parser could not read".into(),
                ));
            }
            // Every accepted property and the LOGBOOK are outside the replaced
            // text; a key the text names replaces its retained row in the join.
            let joined = set_text_with_policy(&old, org, &new_text, &HidePolicy::All)
                .map_err(|e| kernel_refused(page, e))?;
            let transitioned = tine_text::logbook::apply_edit_transition_at(
                &old,
                &joined,
                if org {
                    tine_text::logbook::LogbookFormat::Org
                } else {
                    tine_text::logbook::LogbookFormat::Markdown
                },
                config.enable_timetracking,
                config.logbook.with_second_support,
                now_parts(),
            );
            block.raw = match author_property.as_deref() {
                None => transitioned,
                Some(name) => tine_text::block_regions::edit(
                    &transitioned,
                    org,
                    tine_text::block_regions::Edit::Property {
                        key: tine_text::tine_keys::AUTHOR.into(),
                        value: Some(author_name(Some(name)).map_err(|e| kernel_refused(page, e))?),
                        exact: false,
                    },
                )
                .map_err(|e| kernel_refused(page, e))?,
            };
            if let Some((id, supplied)) = current.id_change(&old, &block.raw, org) {
                let msg = format!(
                    "block.edit refuses to replace existing id {id} with supplied id {supplied}"
                );
                return Err(refused("identity-change", Some(page), msg));
            }
            Ok(Planned::Write {
                doc: next,
                changed: vec![path],
            })
        },
    )
}

/// `block.move`: the kernel's `MoveTo` (the window's drag and drop), with
/// its subtree. Both blocks on one page; a move across pages is refused
/// until it is one operation over both pages.
pub(crate) fn move_block(slot: &impl Binding, args: &Value) -> Result<Value, ErrorBody> {
    let MoveArgs {
        handle: text,
        to: to_text,
        at,
        rev,
    } = parse(args)?;
    let handle = Handle::parse(&text)?;
    let target = Handle::parse(&to_text)?;
    let page = handle_page(slot, &handle, Some(&target))?;
    if !matches!(at.as_str(), "under" | "after" | "before") {
        return Err(ErrorBody::new(
            "bad-args",
            format!("`{at}` is not a place (use under, after or before)"),
            false,
        ));
    }
    write_page(
        slot,
        &page,
        EditKind::MoveBlocks,
        rev.as_deref(),
        |doc, page| {
            let from = resolve_on(doc, page, &handle, &text, rev.is_some())?;
            let to = resolve_on(doc, page, &target, &to_text, rev.is_some())?;
            let arena = crate::arena::Arena::of(doc);
            let key = arena.key_at(&from).expect("resolved path");
            let target = arena.key_at(&to).expect("resolved path");
            let place = match at.as_str() {
                "under" => outline::Place::LastChild {
                    key: target.clone(),
                },
                "after" => outline::Place::After {
                    key: target.clone(),
                },
                _ => outline::Place::Before {
                    key: target.clone(),
                },
            };
            let verb = outline::Verb::MoveTo {
                keys: vec![key.clone()],
                to: place,
                inherit_from: Some(target),
            };
            let change = outline::apply(
                std::slice::from_ref(&arena.page),
                &verb,
                &Default::default(),
            )
            .map_err(|reason| outline_refused(reason, page, "move"))?;
            let (next, changed) = arena.apply(doc, &change, &[key]);
            Ok(Planned::Write { doc: next, changed })
        },
    )
}

#[derive(Deserialize)]
struct DeleteArgs {
    handle: String,
    #[serde(default)]
    rev: Option<String>,
    #[serde(default)]
    yes: bool,
}

/// Maximum UTF-8 bytes of recovery text in a delete reply. Disclose any
/// omitted suffix; calculate this before admitting the guarded save.
const REMOVED_TEXT_BYTES: usize = 65_536;

fn removed_fragment(root: &BlockDto, org: bool) -> (String, usize) {
    fn block(dto: &BlockDto) -> tine_text::DocBlock {
        let mut out = tine_text::DocBlock::new(dto.raw.clone());
        out.children = dto.children.iter().map(block).collect();
        out
    }
    let doc = tine_text::Document {
        pre_block: None,
        roots: vec![block(root)],
        org,
    };
    // Reuse the graph serializers so properties, multiline bodies and child
    // structure can be pasted back as a standalone fragment of the same format.
    let mut text = if org {
        tine_text::org::serialize_org(&doc)
    } else {
        tine_text::doc::serialize(&doc)
    };
    let total = text.len();
    let mut end = total.min(REMOVED_TEXT_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    (text, total - end)
}

/// `delete <handle>`: the block and its subtree, with the number of
/// references the deletion leaves broken (the app's notice rule). Incoming
/// references require explicit confirmation; every success carries recovery text.
pub(crate) fn delete_block(slot: &impl Binding, args: &Value) -> Result<Value, ErrorBody> {
    let DeleteArgs {
        handle: text,
        rev,
        yes,
    } = parse(args)?;
    let handle = Handle::parse(&text)?;
    let page = handle_page(slot, &handle, None)?;
    let mut deleted = (String::new(), 0usize);
    let mut removed = (String::new(), 0usize);
    let mut format = Format::Md;
    let mut reply = write_page(
        slot,
        &page,
        EditKind::DeleteBlocks,
        rev.as_deref(),
        |doc, page| {
            let path = resolve_on(doc, page, &handle, &text, rev.is_some())?;
            let org = is_org(doc);
            let root = block_at(&doc.blocks, &path).expect("resolved path");
            let mut raws: Vec<String> = Vec::new();
            walk(
                std::slice::from_ref(root),
                &mut Vec::new(),
                &mut |_, block| raws.push(block.raw.clone()),
            );
            let removed_raws: Vec<(&str, bool)> =
                raws.iter().map(|raw| (raw.as_str(), org)).collect();
            // Read the graph counts after the write path has flushed window
            // input, and again if a changed page makes it retry the plan.
            let counts = plan_view(slot)?.block_ref_counts();
            let broken = outline::removal_refs::refs_broken_by_removing(&counts, &removed_raws);
            if broken > 0 && !yes {
                let mut error = refused(
                    "confirmation",
                    Some(page),
                    format!(
                        "{} {broken}; {}",
                        slot.shell_text("shell-cli-delete-broken-count"),
                        slot.shell_text("shell-cli-delete-confirmation"),
                    ),
                );
                error.detail.as_mut().expect("refusal detail")["broken_refs"] = json!(broken);
                return Err(error);
            }
            removed = removed_fragment(root, org);
            format = doc.format;
            deleted = (
                format!(
                    "{}/{}",
                    doc.name,
                    handle_of(doc, &path).expect("resolved path")
                ),
                broken,
            );
            let arena = crate::arena::Arena::of(doc);
            let key = arena.key_at(&path).expect("resolved path");
            let change = outline::apply(
                std::slice::from_ref(&arena.page),
                &outline::Verb::Delete {
                    keys: vec![key.clone()],
                },
                &Default::default(),
            )
            .map_err(|reason| outline_refused(reason, page, "delete"))?;
            let (next, changed) = arena.apply(doc, &change, &[key]);
            Ok(Planned::Write { doc: next, changed })
        },
    )?;
    reply["kind"] = json!(ReplyKind::Deleted.as_str());
    reply["deleted"] = json!(deleted.0);
    reply["broken_refs"] = json!(deleted.1);
    reply["removed_text"] = json!(removed.0);
    reply["removed_text_omitted_bytes"] = json!(removed.1);
    reply["format"] = json!(format);
    Ok(reply)
}

#[cfg(test)]
mod tests {
    mod page_refusal_tests;

    #[test]
    fn planning_busy_is_a_refusal_before_admission() {
        let message =
            "Tine is still finishing another change to these pages. Try again in a moment.";
        let body = super::plan_failed(
            |_, _| {},
            tine_base::io_error::IoError {
                kind: std::io::ErrorKind::WouldBlock,
                message: message.into(),
            },
            &tine_names::PageId::from("pages/a.md"),
        );
        assert_eq!(body.code, "refused");
        assert_eq!(body.message, message);
        let detail = body.detail.unwrap();
        assert_eq!(detail["reason"], "page-busy");
        assert_eq!(detail["admitted"], false);
        assert_eq!(detail["page"], "pages/a.md");
    }

    use super::*;

    /// A pasted command never renames to another name than the one refused.
    #[test]
    fn the_rename_command_is_printed_only_where_a_paste_keeps_both_names() {
        let line = |new: &str, windows| rename_command("tine", "Plain", new, windows);
        for windows in [false, true] {
            assert_eq!(
                line("It's 5 & up", windows),
                "`tine page rename \"Plain\" \"It's 5 & up\"`"
            );
        }
        for name in [
            "Cost $500",
            "Say \"hi\"",
            "Say “hi”",
            "a`b",
            "$(date)",
            "%PATH%",
            "end\\",
        ] {
            let quoted = format!("`tine page rename \"Plain\" '{name}'`");
            assert_eq!(line(name, false), quoted);
            for hint in [line(name, true), rename_command("tine", name, "New", true)] {
                assert!(hint.starts_with("`tine page rename OLD NEW`"), "{hint}");
                assert!(!hint.contains(name), "{hint}");
            }
        }
        assert_eq!(
            line("It's $5", false),
            "`tine page rename \"Plain\" 'It'\\''s $5'`"
        );
    }

    fn on(name: &str) -> TurnScope {
        TurnScope::Page(PageId::from(name))
    }

    fn graph() -> PathBuf {
        PathBuf::from("/graph")
    }

    /// Writers take a page in arrival order, whoever wakes first.
    #[test]
    fn page_turns_are_first_come_first_served() {
        let turns = PageTurns::new();
        let first = turns.wait_turn(graph(), on("p"), TURN_WAIT).unwrap();
        let order = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for i in 0..8 {
                let (turns, order) = (&turns, &order);
                scope.spawn(move || {
                    let _turn = turns.wait_turn(graph(), on("p"), TURN_WAIT).unwrap();
                    order.lock().unwrap().push(i);
                });
                // Each is in the line before the next one starts.
                while turns.lines.lock().unwrap()[&graph()].len() < i + 2 {
                    std::thread::yield_now();
                }
            }
            drop(first);
        });
        assert_eq!(*order.lock().unwrap(), (0..8).collect::<Vec<_>>());
        assert!(
            turns.lines.lock().unwrap().is_empty(),
            "no entry outlives its line"
        );
    }

    #[test]
    fn a_turn_is_per_page_and_per_graph() {
        let turns = PageTurns::new();
        let _held = turns.wait_turn(graph(), on("p"), TURN_WAIT).unwrap();
        let now = Duration::ZERO;
        assert!(turns.wait_turn(graph(), on("q"), now).is_some());
        assert!(turns
            .wait_turn(PathBuf::from("/other"), on("p"), now)
            .is_some());
        assert!(turns.wait_turn(graph(), on("p"), now).is_none());
    }

    /// A rename waits for every earlier writer and every later one waits for it,
    /// so it can be neither raced nor starved.
    #[test]
    fn a_graph_turn_excludes_every_page_in_arrival_order() {
        let turns = PageTurns::new();
        let now = Duration::ZERO;
        let page = turns.wait_turn(graph(), on("p"), TURN_WAIT).unwrap();
        assert!(turns.wait_turn(graph(), TurnScope::Graph, now).is_none());
        drop(page);
        let whole = turns.wait_turn(graph(), TurnScope::Graph, now).unwrap();
        assert!(turns.wait_turn(graph(), on("q"), now).is_none());
        drop(whole);
        std::thread::scope(|scope| {
            let held = turns.wait_turn(graph(), on("p"), TURN_WAIT).unwrap();
            let waiting = scope.spawn(|| {
                turns
                    .wait_turn(graph(), TurnScope::Graph, TURN_WAIT)
                    .map(|_| ())
                    .unwrap()
            });
            while turns.lines.lock().unwrap()[&graph()].len() < 2 {
                std::thread::yield_now();
            }
            assert!(
                turns.wait_turn(graph(), on("q"), now).is_none(),
                "a later writer to another page does not pass the waiting rename"
            );
            drop(held);
            waiting.join().unwrap();
        });
    }

    /// A writer that gives up leaves the line, and those behind it still get theirs.
    #[test]
    fn a_turn_that_timed_out_leaves_the_line() {
        let turns = PageTurns::new();
        let held = turns.wait_turn(graph(), on("p"), TURN_WAIT).unwrap();
        assert!(turns
            .wait_turn(graph(), on("p"), Duration::from_millis(20))
            .is_none());
        assert_eq!(turns.lines.lock().unwrap()[&graph()].len(), 1);
        drop(held);
        assert!(turns.wait_turn(graph(), on("p"), Duration::ZERO).is_some());
    }

    /// A write that panics passes its turn on instead of wedging the page.
    #[test]
    fn a_panicking_writer_passes_its_turn_on() {
        let turns = PageTurns::new();
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _turn = turns.wait_turn(graph(), on("p"), TURN_WAIT).unwrap();
            panic!("a write failed");
        }));
        assert!(panicked.is_err());
        assert!(turns.wait_turn(graph(), on("p"), Duration::ZERO).is_some());
    }
}
