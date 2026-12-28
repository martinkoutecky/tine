//! The one graph-file exception of autocommit (ADR 0078 §2): the
//! `.gitignore` lines it adds once per device and graph, `.syncthing.*`
//! (D-20261026-GI) and `logseq/.tine-*` (D-20261029-GT), through Store's
//! guarded non-page transaction.

use std::path::Path;
use std::sync::Mutex;
use tine_engine::WriteEngine;

use crate::git_autocommit::{open_checked, prefix_of, GitEnvironment};
use crate::register::GraphKey;

/// The `.gitignore` lines autocommit adds once per device and graph: the
/// device-local notice key that remembers the attempt, the line, and the
/// graph-relative names git's rules are asked about (D-20261026-GI,
/// D-20261029-GT). A line counts as present only when git ignores every
/// name: a representative one and a real trash file, so a narrower rule or
/// a negation such as `!logseq/.tine-trash/**` still gets the line (the
/// appended line comes last, so it wins; staging excludes these files
/// regardless, so the negation could never have made them tracked).
const IGNORE_LINES: [(&str, &str, &[&str]); 3] = [
    (
        "git-syncthing-ignore-checked",
        ".syncthing.*",
        &[".syncthing.tine-ignore-check.tmp"],
    ),
    (
        "git-tine-own-ignore-checked",
        "logseq/.tine-*",
        &[
            "logseq/.tine-ignore-check",
            "logseq/.tine-trash/pages/tine-ignore-check.md",
        ],
    ),
    (
        "git-recycle-ignore-checked",
        "logseq/.recycle",
        &["logseq/.recycle/tine-ignore-check.md"],
    ),
];
static IGNORE_SETUP_LOCK: Mutex<()> = Mutex::new(());

/// The ignore lines [`prepare_git_ignore`] added, or with the error those it
/// was attempting.
pub(crate) type IgnoreSetup = Result<Vec<&'static str>, (Vec<&'static str>, String)>;

/// One durable attempt per line and device/graph, before any graph write;
/// every line still due goes into one write. Marking first favours respecting
/// a later removal over retrying after a crash or I/O error. A broader/parent
/// git rule counts; staging remains the unconditional backstop.
pub fn prepare_git_ignore(
    store: &tine_store::Store,
    root: &Path,
    graph: &GraphKey,
    app_data: Option<&Path>,
    git: &'static GitEnvironment,
) -> IgnoreSetup {
    let Some(app_data) = app_data else {
        let lines = IGNORE_LINES.iter().map(|(_, line, _)| *line).collect();
        return Err((
            lines,
            "no app-data directory for remembering the attempt".into(),
        ));
    };
    let _setup = IGNORE_SETUP_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let due: Vec<_> = IGNORE_LINES
        .iter()
        .filter(|(key, _, _)| !(git.notice_dismissed)(app_data, graph, key))
        .collect();
    let lines: Vec<&'static str> = due.iter().map(|(_, line, _)| *line).collect();
    if due.is_empty() {
        return Ok(Vec::new());
    }
    let fail = |error: String| (lines.clone(), error);
    let repo = open_checked(root, git).map_err(|e| fail(e.message()))?;
    let mut missing = Vec::new();
    for (_, line, probes) in &due {
        for probe in *probes {
            let path = match prefix_of(&repo) {
                prefix if prefix.is_empty() => (*probe).to_owned(),
                prefix => format!("{prefix}/{probe}"),
            };
            let ignored = git_ignores(&repo.repo, &path).map_err(|e| fail(e.to_string()))?;
            if !ignored {
                missing.push(*line);
                break;
            }
        }
    }
    for (key, _, _) in &due {
        (git.set_notice)(app_data, graph, key, true).map_err(fail)?;
    }
    if !missing.is_empty() {
        append_git_ignore(store, &missing, git).map_err(|e| (missing.clone(), e))?;
    }
    Ok(missing)
}

/// Whether git ignores the work-tree `path` (slash-separated). Like git, and
/// unlike libgit2's single-path query, a path below an ignored folder is
/// ignored whatever a later negation for the path itself says; each folder
/// is asked with a trailing slash so folder-only rules apply.
pub(crate) fn git_ignores(repo: &git2::Repository, path: &str) -> Result<bool, git2::Error> {
    for (at, _) in path.match_indices('/') {
        if repo.status_should_ignore(Path::new(&path[..=at]))? {
            return Ok(true);
        }
    }
    repo.status_should_ignore(Path::new(path))
}

/// Fixed non-page target; read exact bytes once, then create without replacing
/// an occupied path or replace against that byte revision under Store's lock.
fn append_git_ignore(
    store: &tine_store::Store,
    lines: &[&str],
    git: &'static GitEnvironment,
) -> Result<(), String> {
    use tine_engine::{Content, TxOutcome};
    use tine_names::FileId;
    use tine_store::StoreError;
    let id = FileId::from(".gitignore".to_owned());
    let (mut bytes, base) = match store.read(&id, Some(tine_store::PARSE_INPUT_MAX_BYTES)) {
        Ok((bytes, rev)) => (bytes, Some(rev)),
        Err(StoreError::NotFound(_)) => (Vec::new(), None),
        Err(error) => return Err(format!("{error:?}")),
    };
    // Use the first existing newline's style, preserving every original byte.
    let newline: &[u8] = match bytes.iter().position(|b| *b == b'\n') {
        Some(at) if at > 0 && bytes[at - 1] == b'\r' => b"\r\n",
        _ => b"\n",
    };
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.extend_from_slice(newline);
    }
    for line in lines {
        bytes.extend_from_slice(line.as_bytes());
        bytes.extend_from_slice(newline);
    }
    let tx = store.transaction(None);
    let tx = match base {
        Some(base) => tx.replace(&id, base, bytes),
        None => tx.create(&id, Content::Bytes(bytes)),
    };
    match tx.commit() {
        TxOutcome::Committed { .. } => Ok(()),
        other => {
            (git.log)("git-ignore-write-failed", format!("{other:?}"));
            Err("the file changed or could not be safely written".into())
        }
    }
}
