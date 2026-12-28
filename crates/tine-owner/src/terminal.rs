//! The command line's read and write commands (`tine page show`, `tine query`, …):
//! reach the graph's owner, send one request, print the answer. The answer
//! is the typed `ok` payload (schema `tine.cli/1`); `--json` prints it
//! as is, the default renders it as a compact outline (spec A3). One schema,
//! no second result type: the human text is derived from the same payload and
//! says whatever the payload discloses (truncation, ignored clauses, hints,
//! refusal reasons). `docs/contracts/cli-output.md` is the contract and
//! `output_tests` pins it to this code.

use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tine_text::page_header;

use serde_json::Value;

use crate::client::{self, Failure};
use crate::serve::ServeFailure;
use crate::verbs::{Verb, PREVIEW_NODES};
use crate::wire::{CurrentPage, ErrorBody, NoCurrentPage, ReplyKind, SCHEMA};
use crate::write::IN_THIS_GRAPH;

/// How long a read keeps asking through a handover or a restart.
const RETRY_FOR: Duration = Duration::from_secs(30);
/// The exit code of a usage error found before any request (no graph).
const EXIT_USAGE: i32 = 2;

/// English shell catalog lookup supplied by the app binary.
pub(crate) type ShellText = fn(&'static str) -> &'static str;

/// Which graph a command reads, and how it prints.
pub struct Target {
    pub graph: Option<PathBuf>,
    pub json: bool,
    pub shell_text: ShellText,
}

/// Run one wire verb; the process exit code (PROTOCOL §2.3). Reads retry
/// `busy` and lost connections; writes retry only `busy` and report a lost
/// connection as `uncertain`, never resending an admitted write.
pub fn run_verb(target: Target, verb: Verb, mut args: Value) -> i32 {
    let write = verb.is_write();
    // Carry the client's environment to an already-running owner. Keep explicit
    // values intact so the owner reports a refusal through its normal path.
    if write && args.get("author").is_some_and(Value::is_null) {
        args["author"] =
            serde_json::json!(crate::write::author_name(None).expect("default author"));
    }
    let Some(root) = graph_root(target.graph.clone()) else {
        return EXIT_USAGE;
    };
    let deadline = Instant::now() + RETRY_FOR;
    loop {
        // A focused-page query has no reason to load a closed graph or start
        // a headless owner. Ordinary graph commands retain automatic startup.
        let connection = if verb == Verb::PageCurrent {
            match client::connect_existing(&root) {
                Ok(None) => {
                    let page = CurrentPage::NoCurrentPage {
                        reason: NoCurrentPage::NoOwnerEndpoint,
                    };
                    print(&page.payload(), target.json, target.shell_text);
                    return 3;
                }
                other => other.map(Option::unwrap),
            }
        } else {
            client::connect(&root)
        };
        let result = connection
            .map_err(Failure::Reach)
            .and_then(|mut conn| conn.call(verb.name(), args.clone()));
        let retry = match &result {
            Err(Failure::Owner(body)) => body.code == "busy",
            Err(Failure::Lost(_)) => !write,
            _ => false,
        };
        if retry && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        return match result {
            Ok(ok) => {
                print(&ok, target.json, target.shell_text);
                let absent = !write && ok["kind"] == ReplyKind::NoCurrentPage.as_str();
                if absent {
                    3
                } else {
                    0
                }
            }
            Err(failure) => report_failure(
                name_graph(failure, target.graph.as_deref()),
                target.json,
                if write { "uncertain" } else { "owner-start" },
            ),
        };
    }
}

/// A refused rename names the graph as `--graph` did, a word the owner does
/// not know; without it the message keeps "this graph".
fn name_graph(mut failure: Failure, named: Option<&Path>) -> Failure {
    if let (Failure::Owner(body), Some(graph)) = (&mut failure, named) {
        let detail = body.detail.as_ref();
        let renames = detail.is_some_and(|d| d["reason"] == "renames-page");
        // The last one: a page's name, which may hold the words, is before it.
        let split = body.message.rsplit_once(IN_THIS_GRAPH);
        if let Some((before, after)) = split.filter(|_| renames) {
            body.message = format!("{before} in the graph {}{after}", graph.display());
        }
    }
    failure
}

/// Print a failed call the one way and return its exit code.
/// `lost_as` names a lost connection: `owner-start` for a read (it was
/// asked again until the deadline), `uncertain` for a request that may have
/// been admitted.
fn report_failure(failure: Failure, json: bool, lost_as: &str) -> i32 {
    let body = match failure {
        Failure::Owner(body) => body,
        Failure::Reach(error) => ErrorBody {
            code: error.code().into(),
            message: error.to_string(),
            detail: None,
        },
        Failure::Lost(message) => ErrorBody {
            code: lost_as.into(),
            message: format!("the owner stopped answering ({message})"),
            detail: None,
        },
    };
    eprintln!(
        "{}",
        if json {
            error_json(&body)
        } else {
            error_text(&body)
        }
    );
    exit_code(&body.code)
}

/// `tine serve GRAPH` runs the owner; `--stop` asks it to finish and exit.
pub fn serve(
    graph: &Path,
    stop: bool,
    run_serve: impl FnOnce(&Path) -> Result<(), ServeFailure>,
) -> i32 {
    if !stop {
        return serve_exit(run_serve(graph));
    }
    let Some(root) = graph_root(Some(graph.to_owned())) else {
        return EXIT_USAGE;
    };
    match client::connect_existing(&root) {
        Ok(None) => {
            println!("No command-line owner is running for {}", root.display());
            0
        }
        Ok(Some(mut conn)) => match conn.call(Verb::OwnerYield.name(), Value::Null) {
            Ok(_) => {
                println!("The command-line owner of {} has stopped", root.display());
                0
            }
            Err(failure) => report_failure(failure, false, "uncertain"),
        },
        Err(error) => report_failure(Failure::Reach(error), false, "owner-start"),
    }
}

/// `--graph`, else `$TINE_GRAPH`, else the graph around the working
/// directory (`graph_around`). Prints the usage error on stderr when absent.
fn graph_root(explicit: Option<PathBuf>) -> Option<PathBuf> {
    let chosen = explicit
        .or_else(|| {
            std::env::var_os("TINE_GRAPH")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        })
        .or_else(|| graph_around(&std::env::current_dir().ok()?));
    let Some(dir) = chosen else {
        eprintln!("tine: no graph: pass --graph, set TINE_GRAPH, or run inside a graph folder");
        return None;
    };
    tine_store::Store::canonical_root(&dir)
        .map_err(|e| eprintln!("tine: {e}"))
        .ok()
}

fn print(ok: &Value, json: bool, shell_text: ShellText) {
    let mut out = String::new();
    if json {
        let _ = writeln!(out, "{}", serde_json::to_string(ok).unwrap_or_default());
    } else {
        render(ok, &mut out, shell_text);
    }
    let _ = std::io::stdout().lock().write_all(out.as_bytes());
}

/// The one exit mapping (PROTOCOL §2.3): every code a command line can
/// report, from an owner's reply or from reaching/becoming an owner, and the
/// process exit code it maps to. `0` is success; `2` also covers a usage
/// error before any request; an unlisted code (a newer owner's) exits
/// 1, as `internal` does. The contract's table is pinned to this one.
pub const EXIT_CODES: &[(&str, i32)] = &[
    ("not-found", 3),
    ("ambiguous", 3),
    ("busy", 4),
    ("unknown-verb", 2),
    ("bad-args", 2),
    ("frame-too-large", 2),
    ("malformed", 2),
    ("too-large", 2),
    ("protocol", 5),
    ("owner-mismatch", 5),
    ("owner-start", 5),
    ("owner-unsafe", 5),
    ("owner-lock", 5),
    ("unsupported", 5),
    ("stale", 6),
    ("refused", 6),
    ("draft-failed", 7),
    ("unwritten", 8),
    ("superseded", 8),
    ("uncertain", 8),
    ("internal", 1),
];

/// Stable exit code per error code (PROTOCOL §2.3); unlisted codes exit 1.
pub fn exit_code(code: &str) -> i32 {
    EXIT_CODES
        .iter()
        .find(|(known, _)| *known == code)
        .map_or(1, |(_, exit)| *exit)
}

/// The exit code of a finished `tine serve` (0 when it stopped cleanly).
pub fn serve_exit(result: Result<(), ServeFailure>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(failure) => {
            eprintln!("tine serve: {failure}");
            exit_code(match &failure {
                ServeFailure::Claim(error) => error.code(),
                ServeFailure::Other(_) => "internal",
            })
        }
    }
}

/// The nearest ancestor of `dir` (itself included) holding `logseq/config.edn`,
/// the file Logseq writes into every graph. A bare `logseq/` folder is not
/// enough (GH #908): run from `~` with the graph at `~/logseq`, that rule
/// took `~` for the graph, so `logseq/logseq/bak` escaped the backup
/// exclusions and journals lost their journal identity.
pub fn graph_around(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|dir| dir.join("logseq").join("config.edn").is_file())
        .map(Path::to_path_buf)
}

/// The error on stderr: one line with the stable discriminator
/// (`tine: <code>: <message>`, spec A3), and for a refusal the reason joins
/// the code (`tine: refused:<reason>: <message>`). What the JSON error
/// carries in `detail` that a human needs follows as indented lines:
/// ambiguity candidates and query diagnostics.
pub fn error_text(body: &ErrorBody) -> String {
    let detail = body.detail.as_ref();
    let reason = (body.code == "refused")
        .then(|| detail.and_then(|d| d.get("reason")).and_then(Value::as_str))
        .flatten();
    let mut out = match reason {
        Some(reason) => format!("tine: refused:{reason}: {}", body.message),
        None => format!("tine: {}: {}", body.code, body.message),
    };
    if let Some(detail) = detail {
        let candidates = detail.get("candidates").and_then(Value::as_array);
        if let Some(candidates) = candidates.filter(|c| !c.is_empty()) {
            let names: Vec<&str> = candidates.iter().filter_map(Value::as_str).collect();
            let _ = write!(out, "\n  candidates: {}", names.join(", "));
        }
        for diagnostic in detail
            .get("diagnostics")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
        {
            let _ = write!(out, "\n  diagnostic: {}", text(diagnostic, "message"));
        }
    }
    out
}

/// The `--json` error: one line, the envelope
/// `{"schema":"tine.cli/1","error":{code,message,detail?}}`.
pub fn error_json(body: &ErrorBody) -> String {
    serde_json::to_string(&serde_json::json!({ "schema": SCHEMA, "error": body }))
        .unwrap_or_default()
}

/// The compact outline (spec A3): each block line starts with its address
/// (and its `[tine.author:: NAME]` when it has one), `1.2` = the second child of
/// the first top-level block; continuation and property lines are indented
/// under it. Everything the payload discloses is said here too (`cli-output.md`
/// "Disclosure fields"): the human text never reads more complete than the
/// JSON.
pub fn render(ok: &Value, out: &mut String, shell_text: ShellText) {
    match ReplyKind::parse(text(ok, "kind")) {
        Some(ReplyKind::CurrentPage) => {
            let _ = writeln!(out, "{}\n{}", text(ok, "name"), text(ok, "url"));
            if let Some(url) = ok["block_url"].as_str() {
                let _ = writeln!(out, "{url}");
            }
        }
        Some(ReplyKind::NoCurrentPage) => {
            let _ = writeln!(out, "No current page: {}", text(ok, "reason"));
        }
        Some(ReplyKind::Page | ReplyKind::Journal) => {
            let page = &ok["page"];
            let _ = writeln!(out, "# {}", text(page, "name"));
            let _ = writeln!(out, "id {} rev {}", text(ok, "id"), text(ok, "rev"));
            if let Some(reason) = ok["read_only"].as_str() {
                let _ = writeln!(out, "(read-only: {reason})");
            }
            if let Some(pre) = page.get("pre_block").and_then(Value::as_str) {
                for line in pre.lines() {
                    let _ = writeln!(out, "{line}");
                }
            }
            outline(list(page, "blocks"), "", 0, out);
        }
        Some(ReplyKind::Block) => {
            let group = &ok["block"]["group"];
            let _ = writeln!(out, "# {}", text(group, "page"));
            outline(list(group, "blocks"), "", 0, out);
            let omitted = count(&ok["block"], "truncated");
            if omitted > 0 {
                let s = if omitted == 1 { "" } else { "s" };
                let _ = writeln!(
                    out,
                    "... {omitted} node{s} omitted (the preview is bounded at {PREVIEW_NODES} nodes and a byte cap)"
                );
            }
        }
        Some(ReplyKind::Written) => {
            let _ = writeln!(out, "written {} rev {}", text(ok, "name"), text(ok, "rev"));
            for handle in list(ok, "blocks") {
                let _ = writeln!(out, "{}", handle.as_str().unwrap_or(""));
            }
            let more = count(ok, "more");
            if more > 0 {
                let _ = writeln!(out, "... and {more} more blocks");
            }
            git_line(ok, out);
        }
        Some(ReplyKind::Ref | ReplyKind::Embed) => {
            let _ = writeln!(out, "{}", text(ok, "text"));
            git_line(ok, out);
        }
        Some(ReplyKind::PageDeleted) => {
            let _ = writeln!(
                out,
                "deleted page {} (breaks {} references)",
                text(ok, "name"),
                count(ok, "broken_refs")
            );
            git_line(ok, out);
        }
        Some(ReplyKind::PageRenamed) => {
            let _ = writeln!(
                out,
                "{} {} -> {}",
                text(&ok["report"], "outcome"),
                text(ok, "old"),
                text(ok, "name")
            );
            for path in list(&ok["report"], "skipped_conflicted_referrers") {
                let _ = writeln!(
                    out,
                    "skipped conflicted referrer: {}",
                    path.as_str().unwrap_or("")
                );
            }
            for site in list(&ok["report"], "site_exceptions") {
                let what = match site["disposition"].as_str() {
                    Some("normalizedKey") => "property key respelled in key spelling",
                    _ => "left unchanged, cannot spell the new name",
                };
                let _ = writeln!(
                    out,
                    "{what}: {} {} at bytes {}..{}",
                    text(site, "path"),
                    text(site, "kind"),
                    count(site, "start"),
                    count(site, "end")
                );
            }
            if let Some(reason) = ok["report"]["config_skipped"].as_str() {
                let _ = writeln!(
                    out,
                    "config.edn left unchanged ({reason}): its home page and favorites may still name the old page"
                );
            }
        }
        Some(ReplyKind::RunCommits) => {
            for commit in list(ok, "commits") {
                let who = if commit["agent"].as_bool() == Some(true) {
                    "agent"
                } else {
                    "yours"
                };
                let _ = writeln!(
                    out,
                    "{} {who:5} {}",
                    short(text(commit, "commit")),
                    text(commit, "subject")
                );
            }
        }
        Some(ReplyKind::Run) => {
            let _ = writeln!(out, "{}", text(ok, "run"));
        }
        Some(ReplyKind::RunEnd) => match ok["squashed"].as_str() {
            Some(commit) => {
                let _ = writeln!(
                    out,
                    "squashed {} commits into {}",
                    count(ok, "commits"),
                    short(commit)
                );
            }
            None => {
                let _ = writeln!(
                    out,
                    "kept {} commits as they are: {}",
                    count(ok, "commits"),
                    text(ok, "kept_because")
                );
            }
        },
        Some(ReplyKind::RunRevert) => {
            for page in list(ok, "pages") {
                if let Some(error) = page["error"].as_str() {
                    let _ = writeln!(
                        out,
                        "not reverted {} ({error}): {}",
                        text(page, "page"),
                        text(page, "message")
                    );
                    continue;
                }
                let verb = if page["reverted"].as_bool() == Some(true) {
                    "reverted"
                } else {
                    "unchanged"
                };
                let _ = writeln!(out, "{verb} {}", text(page, "page"));
                for kept in list(page, "kept") {
                    let what = if text(kept, "reason") == "unclear" {
                        "not brought back (unclear whether you removed it)"
                    } else {
                        "kept your text"
                    };
                    let _ = writeln!(
                        out,
                        "  {what} ({}): {}",
                        text(kept, "reason"),
                        first_line(text(kept, "text"))
                    );
                }
                git_line(page, out);
            }
            if let Some(again) = ok["revert_run"].as_str() {
                let _ = writeln!(
                    out,
                    "undo this revert: {} run revert {again}",
                    crate::command_name()
                );
            }
        }
        Some(ReplyKind::Deleted) => {
            let broken = count(ok, "broken_refs");
            let _ = writeln!(
                out,
                "deleted {} (breaks {broken} reference{})",
                text(ok, "deleted"),
                if broken == 1 { "" } else { "s" }
            );
            let _ = writeln!(out, "{} rev {}", text(ok, "name"), text(ok, "rev"));
            git_line(ok, out);
            let _ = writeln!(out, "{}", shell_text("shell-cli-delete-removed"));
            let removed = text(ok, "removed_text");
            out.push_str(removed);
            if !removed.ends_with('\n') {
                out.push('\n');
            }
            let omitted = count(ok, "removed_text_omitted_bytes");
            if omitted > 0 {
                let _ = writeln!(
                    out,
                    "{} {omitted}",
                    shell_text("shell-cli-delete-truncated")
                );
            }
        }
        Some(ReplyKind::Refs) => groups(list(ok, "groups"), out),
        Some(ReplyKind::Search) => {
            for diagnostic in list(ok, "diagnostics") {
                let _ = writeln!(
                    out,
                    "diagnostic {}: {}",
                    text(diagnostic, "code"),
                    text(diagnostic, "message")
                );
            }
            if ok["cancelled"].as_bool() == Some(true) {
                let _ = writeln!(out, "(the search was cancelled; no results)");
            }
            for hit in list(ok, "hits") {
                match text(hit, "entity") {
                    "page" => {
                        let _ = writeln!(out, "page  {}", text(hit, "display_text"));
                    }
                    _ => {
                        let _ = writeln!(
                            out,
                            "block {} | {}",
                            text(hit, "page"),
                            first_line(text(hit, "display_text"))
                        );
                    }
                }
            }
            let more = &ok["has_more"];
            if more["pages"].as_bool() == Some(true) {
                let _ = writeln!(out, "(more page results; raise --pages)");
            }
            if more["blocks"].as_bool() == Some(true) {
                let _ = writeln!(out, "(more block results; raise --blocks)");
            }
        }
        Some(ReplyKind::Query) => {
            og_hint(&ok["og_hint"], out);
            if ok["report"]["supported"].as_bool() == Some(false) {
                let _ = writeln!(
                    out,
                    "warning: this advanced query is not fully supported by Tine; its results may differ from Logseq's"
                );
            }
            for ignored in list(&ok["report"], "ignored") {
                let _ = writeln!(out, "warning: ignored: {}", ignored.as_str().unwrap_or(""));
            }
            for diagnostic in list(ok, "diagnostics") {
                let disabled = if diagnostic["disabled"].as_bool() == Some(true) {
                    " (disabled clause)"
                } else {
                    ""
                };
                let _ = writeln!(out, "diagnostic{disabled}: {}", text(diagnostic, "message"));
            }
            if ok.get("groups").is_some() {
                groups(list(ok, "groups"), out);
            } else {
                for page in list(ok, "pages") {
                    let _ = writeln!(out, "{}", text(page, "name"));
                }
            }
            if ok["exceeded"].as_bool() == Some(true) {
                let _ = writeln!(
                    out,
                    "(truncated: the query hit its result limit; {} matches counted, the list is incomplete)",
                    count(ok, "total")
                );
            }
        }
        Some(ReplyKind::Pages) => {
            for page in list(ok, "pages") {
                let _ = writeln!(out, "{}", text(page, "name"));
            }
        }
        Some(ReplyKind::Status) => {
            let _ = writeln!(
                out,
                "{} owns {} (pid {}, {}, Tine {})",
                text(ok, "owner"),
                text(ok, "graph"),
                ok["pid"],
                text(ok, "state"),
                text(ok, "version")
            );
        }
        Some(ReplyKind::Yield) | None => {
            let _ = writeln!(
                out,
                "{}",
                serde_json::to_string_pretty(ok).unwrap_or_default()
            );
        }
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// The count under `key`, 0 when absent.
fn count(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// A run write's commit, or why it has none (CLI slice 3).
fn git_line(ok: &Value, out: &mut String) {
    let git = &ok["git"];
    if !git.is_object() {
        return;
    }
    if git["committed"].as_bool() == Some(true) {
        let snapshot = git["snapshot"]
            .as_str()
            .map(|s| format!(" (your edits first: {})", short(s)))
            .unwrap_or_default();
        let _ = writeln!(out, "committed {}{snapshot}", short(text(git, "commit")));
        match git["index"].as_str() {
            Some("staged-kept") => {
                let _ = writeln!(
                    out,
                    "note: you had other changes to this file staged; they stay staged"
                );
            }
            Some("busy") => {
                let _ = writeln!(
                    out,
                    "warning: the git index was busy; `git status` may show the file changed"
                );
            }
            _ => {}
        }
    } else {
        let _ = writeln!(
            out,
            "warning: saved but not committed ({}): {}",
            text(git, "error"),
            text(git, "message")
        );
    }
}

fn short(commit: &str) -> &str {
    commit.get(..10).unwrap_or(commit)
}

/// D-18's on-query cue (`query.og_hint`): which bare heads add no condition,
/// whether nothing is left, and the explicit forms to write instead.
fn og_hint(hint: &Value, out: &mut String) {
    if !hint.is_object() {
        return;
    }
    let bare: Vec<String> = list(hint, "bare")
        .iter()
        .filter_map(Value::as_str)
        .map(|head| format!("({head})"))
        .collect();
    if !bare.is_empty() {
        let _ = writeln!(
            out,
            "hint: bare {} adds no condition in Logseq; Tine evaluates it the same way",
            bare.join(" and ")
        );
    }
    if hint["no_conditions"].as_bool() == Some(true) {
        let _ = writeln!(
            out,
            "hint: no condition is left, so the query shows nothing"
        );
    }
    for rewrite in list(hint, "rewrites") {
        match rewrite.get("text").and_then(Value::as_str) {
            Some(query) => {
                let _ = writeln!(
                    out,
                    "hint: explicit form ({}): {query}",
                    text(rewrite, "rewrite")
                );
            }
            None => {
                let _ = writeln!(
                    out,
                    "hint: an explicit form ({}) exists but has no Logseq spelling",
                    text(rewrite, "rewrite")
                );
            }
        }
    }
}

fn groups(groups: &[Value], out: &mut String) {
    for group in groups {
        let _ = writeln!(out, "## {}", text(group, "page"));
        outline(list(group, "blocks"), "", 0, out);
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

/// The block's `(key, value)` properties as the payload carries them
/// (`BlockDto.properties`, the DocBlock projection's answer).
fn block_properties(block: &Value) -> Vec<(String, String)> {
    list(block, "properties")
        .iter()
        .filter_map(|pair| {
            Some((
                pair.get(0)?.as_str()?.to_string(),
                pair.get(1)?.as_str()?.to_string(),
            ))
        })
        .collect()
}

fn is_author_key(key: &str) -> bool {
    tine_base::property_key::normalized_property_key_eq(key, tine_text::tine_keys::AUTHOR)
}

/// What the DocBlock projection says a block body's properties are, for
/// Markdown or Org syntax.
fn projected_properties(raw: &str, org: bool) -> Vec<(String, String)> {
    let mut block = tine_text::doc::DocBlock::new(raw);
    block.set_org(org);
    block.properties()
}

/// A block's `tine.author::` and its other lines. Whether the block has an author
/// is the projection's answer (`properties` in the payload, which treats a
/// `key::` line inside a code fence as content), never a scan of the lines.
/// The line shown beside the address is not repeated below it: it is the
/// candidate author line whose removal leaves exactly the projection's other
/// properties, so a literal `tine.author::` line (in a fence, or a look-alike with
/// the same value) stays.
fn split_author<'a>(
    raw: &'a str,
    properties: &[(String, String)],
) -> (Option<String>, Vec<&'a str>) {
    let lines: Vec<&str> = raw.lines().collect();
    let Some(first) = properties.iter().position(|(key, _)| is_author_key(key)) else {
        return (None, lines);
    };
    let author = properties[first].1.trim().to_string();
    // The payload was projected with the page's own syntax; find which.
    let Some(org) = [false, true]
        .into_iter()
        .find(|org| projected_properties(raw, *org) == properties)
    else {
        return (None, lines);
    };
    let mut others = properties.to_vec();
    others.remove(first);
    let without = |at: usize| -> Vec<&'a str> {
        lines
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at)
            .map(|(_, line)| *line)
            .collect()
    };
    for at in 1..lines.len() {
        if author_value(lines[at]).map(str::trim) != Some(author.as_str()) {
            continue;
        }
        let rest = without(at);
        if projected_properties(&rest.join("\n"), org) == others {
            return (Some(author), rest);
        }
    }
    (Some(author), lines)
}

fn author_value(line: &str) -> Option<&str> {
    if let Some((key, value)) = page_header::markdown_property_line(line) {
        return is_author_key(key).then_some(value);
    }
    // Org drawer: `:tine.author: value`.
    let rest = line.trim().strip_prefix(':')?;
    let (key, value) = rest.split_once(':')?;
    (is_author_key(key) && value.starts_with(' ')).then(|| value.trim())
}

fn outline(blocks: &[Value], prefix: &str, depth: usize, out: &mut String) {
    for (index, block) in blocks.iter().enumerate() {
        // A page read carries each block's handle (`pos~fp`); other
        // outlines (previews, result groups) print positions only.
        let address = match block.get("handle").and_then(Value::as_str) {
            Some(handle) => handle.to_string(),
            None => format!("{prefix}{}", index + 1),
        };
        let indent = "  ".repeat(depth);
        let (author, lines) = split_author(text(block, "raw"), &block_properties(block));
        let mut lines = lines.into_iter();
        let head = lines.next().unwrap_or("");
        match author {
            Some(author) => {
                let _ = writeln!(out, "{indent}{address} [tine.author:: {author}] {head}");
            }
            None => {
                let _ = writeln!(out, "{indent}{address} {head}");
            }
        }
        let pad = " ".repeat(address.len() + 1);
        for line in lines {
            let _ = writeln!(out, "{indent}{pad}{line}");
        }
        outline(
            list(block, "children"),
            &format!("{prefix}{}.", index + 1),
            depth + 1,
            out,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A refused rename names the graph the request named, never in place of
    /// the same words in a page's name; no other failure is touched.
    #[test]
    fn a_refused_rename_names_the_graph_the_request_named() {
        let page = tine_names::PageId::from("pages/a.md");
        let refused = |reason: &str, named: Option<&str>| {
            let message = format!("\"Fun in this graph\" to \"B\"{IN_THIS_GRAPH}; nothing");
            let body = crate::write::refused(reason, Some(&page), message);
            match name_graph(Failure::Owner(body), named.map(Path::new)) {
                Failure::Owner(body) => body.message,
                other => panic!("{other}"),
            }
        };
        assert_eq!(
            refused("renames-page", Some("../B")),
            "\"Fun in this graph\" to \"B\" in the graph ../B; nothing"
        );
        let unnamed = "\"Fun in this graph\" to \"B\" in this graph; nothing";
        assert_eq!(refused("renames-page", None), unnamed);
        assert_eq!(refused("store", Some("../B")), unnamed);
    }
}
