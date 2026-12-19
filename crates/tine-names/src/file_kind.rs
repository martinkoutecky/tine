//! File classes, spelling-collision candidates, and sync-conflict stem rules
//! shared across graph clients.

use std::collections::BTreeMap;
use std::path::Path;

use crate::identity::{Day, FileId};

/// Whether two file identities are candidates for a case-only entry move: the same
/// parent and different leaves equal under the crate's Unicode fold.
/// This proves neither alias identity nor destination absence. Publication
/// must still check those and use the guarded no-replace move recipe.
pub fn case_only(src: &FileId, dst: &FileId) -> bool {
    case_only_paths(Path::new(src.as_str()), Path::new(dst.as_str()))
}

/// [`case_only`] over filesystem paths.
pub fn case_only_paths(src: &Path, dst: &Path) -> bool {
    src != dst
        && src.parent() == dst.parent()
        && src
            .file_name()
            .zip(dst.file_name())
            .is_some_and(|(from, to)| {
                crate::fold_file_name(&from.to_string_lossy())
                    == crate::fold_file_name(&to.to_string_lossy())
            })
}

/// Whether a page or journal file identity names Logseq graph text.
pub fn is_graph_text(file: &FileId) -> bool {
    is_graph_text_path(Path::new(file.as_str()))
}

/// A graph-text file's stem: its last path component without the extension;
/// `None` for any other file. Pure path arithmetic.
pub fn graph_text_file_stem(file: &FileId) -> Option<&str> {
    if !is_graph_text(file) {
        return None;
    }
    let name = file.as_str().rsplit('/').next()?;
    name.rsplit_once('.').map(|(stem, _)| stem)
}

/// The journal files that share a day: a journals listing's graph-text
/// entries with a day, grouped by it, keeping only days with two or more.
/// Cost O(J log J), no I/O.
pub fn journal_files_sharing_days<'a, T>(
    files: &'a [T],
    entry: impl Fn(&'a T) -> (&'a FileId, Option<Day>),
) -> BTreeMap<Day, Vec<&'a T>> {
    let mut days: BTreeMap<Day, Vec<&'a T>> = BTreeMap::new();
    for item in files {
        let (id, day) = entry(item);
        if let Some(day) = day.filter(|_| is_graph_text(id)) {
            days.entry(day).or_default().push(item);
        }
    }
    days.retain(|_, entries| entries.len() > 1);
    days
}

/// The graph-text extensions, as Tine writes them.
pub const GRAPH_TEXT_EXTENSIONS: [&str; 3] = ["md", "markdown", "org"];

/// Whether a path has a supported graph-text extension; does not inspect its area.
pub fn is_graph_text_path(path: &Path) -> bool {
    path.extension()
        .and_then(|part| part.to_str())
        .is_some_and(|extension| {
            GRAPH_TEXT_EXTENSIONS
                .iter()
                .any(|supported| extension.eq_ignore_ascii_case(supported))
        })
}

/// Whether an asset file identity names a Logseq EDN sidecar.
pub fn is_asset_sidecar(file: &FileId) -> bool {
    is_asset_sidecar_path(Path::new(file.as_str()))
}

/// Whether a path has the EDN sidecar extension; does not inspect its area.
pub fn is_asset_sidecar_path(path: &Path) -> bool {
    path.extension().and_then(|part| part.to_str()) == Some("edn")
}

/// If `stem` is a sync tool's conflict copy of another file, return the base file
/// stem it shadows. Recognises the GENERATED shapes only (a page whose name
/// merely resembles one stays a real page):
///
/// - Syncthing: `name.sync-conflict-YYYYMMDD-HHMMSS-DEVICEID`
///   (`conflictName` in syncthing `lib/model/folder_sendrecv.go`; the device id
///   is the modifying device's short id — up to 7 base32 chars `[A-Z2-7]`,
///   empty when unknown — and pre-1.1.0 versions omitted `-DEVICEID`).
/// - Seafile: `name (SFConflict [modifier ]YYYY-MM-DD-HH-MM-SS)`
///   (`gen_conflict_path` in seafile `common/vc-common.c`; the modifier is the
///   editing user's id when known).
/// - Dropbox: `name (conflicted copy …)` / `name (<user>'s conflicted copy …)`.
///
/// Deliberately NOT recognized (too ambiguous to distinguish from a real page
/// name, so treating them as conflict copies would deindex real pages):
/// OneDrive's `name-COMPUTERNAME.ext` and Google Drive's `name (1).ext`.
///
/// A conflict copy is NOT a real page — it must be kept out of the page list and
/// the `(kind,name)` cache (otherwise it shows as a garbage page and its shared
/// `id::` values churn the id space), yet remain loadable by path for the
/// conflict-merge UI. So this is threaded through the *listing* sites, never
/// through `is_page_file`/`entry_for_path`/`resolve_rel` (which the merge UI's
/// path-addressed load relies on).
pub fn sync_conflict_base(stem: &str) -> Option<&str> {
    const SYNCTHING_TAG: &str = ".sync-conflict-";
    let mut search = 0;
    while let Some(found) = stem[search..].find(SYNCTHING_TAG) {
        let i = search + found;
        if syncthing_conflict_tail(&stem[i + SYNCTHING_TAG.len()..]) {
            return Some(&stem[..i]);
        }
        search = i + SYNCTHING_TAG.len();
    }
    if let Some(inner) = stem.strip_suffix(')') {
        const SEAFILE_TAG: &str = " (SFConflict ";
        if let Some(i) = inner.rfind(SEAFILE_TAG) {
            let args = &inner[i + SEAFILE_TAG.len()..];
            let timestamp = args.rsplit(' ').next().unwrap_or(args);
            if seafile_conflict_timestamp(timestamp) && !args.contains(')') {
                return Some(&stem[..i]);
            }
        }
        // Dropbox: "<base> (conflicted copy …)" or "<base> (<user>'s conflicted copy …)".
        // Parsed from the END, like Seafile: the base may itself hold parentheses
        // (`Meeting (draft) (X's conflicted copy …)` shadows `Meeting (draft)`, never
        // `Meeting`; C3 L01), and a name that merely contains the words stays a page.
        if let Some(i) = inner.rfind(" (") {
            let args = &inner[i + 2..];
            if args.contains("conflicted copy") && !args.contains(['(', ')']) {
                return Some(&stem[..i]);
            }
        }
    }
    None
}

/// Whether the text after `.sync-conflict-` matches Syncthing's generated
/// `YYYYMMDD-HHMMSS[-DEVICEID]` tail exactly to the end of the stem.
fn syncthing_conflict_tail(tail: &str) -> bool {
    let bytes = tail.as_bytes();
    if bytes.len() < 15
        || !bytes[..8].iter().all(u8::is_ascii_digit)
        || bytes[8] != b'-'
        || !bytes[9..15].iter().all(u8::is_ascii_digit)
    {
        return false;
    }
    match &bytes[15..] {
        // Pre-1.1.0 Syncthing: no `-DEVICEID` suffix at all.
        [] => true,
        // The short device id: up to 7 chars of RFC 4648 base32 (`[A-Z2-7]`),
        // empty when the modifying device is unknown (zero ShortID).
        [b'-', device @ ..] => {
            device.len() <= 7
                && device
                    .iter()
                    .all(|&b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b))
        }
        _ => false,
    }
}

/// Whether `text` is Seafile's `%Y-%m-%d-%H-%M-%S` conflict timestamp
/// (`gen_conflict_path` in seafile `common/vc-common.c`).
fn seafile_conflict_timestamp(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 19
        && bytes.iter().enumerate().all(|(i, &b)| {
            if matches!(i, 4 | 7 | 10 | 13 | 16) {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// Whether `stem` names a sync-tool conflict copy (see [`sync_conflict_base`]).
pub fn is_sync_conflict(stem: &str) -> bool {
    sync_conflict_base(stem).is_some()
}

/// Whether `path`'s file stem names a sync-tool conflict copy — the `Path`-level
/// convenience used by the watcher (which works in paths, not stems).
pub fn path_is_sync_conflict(path: &Path) -> bool {
    path.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(is_sync_conflict)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_text_and_sidecar_classes_remain_distinct() {
        assert!(is_graph_text_path(Path::new("pages/Note.md")));
        assert!(is_graph_text_path(Path::new("journals/Note.org")));
        assert!(is_graph_text_path(Path::new("pages/Note.MD")));
        assert!(is_graph_text_path(Path::new("archive/Note.MARKDOWN")));
        assert!(is_graph_text_path(Path::new("archive/Note.ORG")));
        assert!(!is_graph_text_path(Path::new("assets/Note.edn")));
        assert!(is_asset_sidecar_path(Path::new("assets/Note.edn")));
        assert!(!is_asset_sidecar_path(Path::new("assets/Note.EDN")));
        assert!(!is_asset_sidecar_path(Path::new("pages/Note.md")));
    }
}
