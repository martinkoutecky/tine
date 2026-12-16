//! File classes and spelling candidates shared by graph clients.

use std::collections::BTreeMap;
use std::path::Path;

use tine_names::FileId;

/// GS1's Unicode collision filter, also used before checking out a new clone.
pub fn fold_entry_name(name: &str) -> String {
    crate::model::entry_identity::fold_leaf(std::ffi::OsStr::new(name))
}

/// Whether two file identities are candidates for a case-only entry move: the same
/// parent and different leaves equal under the store's Unicode fold.
/// This proves neither alias identity nor destination absence. Publication
/// must still check those and use the guarded no-replace move recipe.
pub fn case_only(src: &FileId, dst: &FileId) -> bool {
    case_only_paths(Path::new(src.as_str()), Path::new(dst.as_str()))
}

pub(crate) fn case_only_paths(src: &Path, dst: &Path) -> bool {
    src != dst
        && src.parent() == dst.parent()
        && src
            .file_name()
            .zip(dst.file_name())
            .is_some_and(|(from, to)| {
                crate::model::entry_identity::fold_leaf(from)
                    == crate::model::entry_identity::fold_leaf(to)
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
pub fn journal_files_sharing_days(
    files: &[crate::FileEntry],
) -> BTreeMap<tine_names::Day, Vec<&crate::FileEntry>> {
    let mut days: BTreeMap<tine_names::Day, Vec<&crate::FileEntry>> = BTreeMap::new();
    for entry in files {
        if let Some(day) = entry.day.filter(|_| is_graph_text(&entry.id)) {
            days.entry(day).or_default().push(entry);
        }
    }
    days.retain(|_, entries| entries.len() > 1);
    days
}

/// The graph-text extensions, as Tine writes them.
pub(crate) const GRAPH_TEXT_EXTENSIONS: [&str; 3] = ["md", "markdown", "org"];

/// Whether a path has a supported graph-text extension; does not inspect its area.
pub(crate) fn is_graph_text_path(path: &Path) -> bool {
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
pub(crate) fn is_asset_sidecar_path(path: &Path) -> bool {
    path.extension().and_then(|part| part.to_str()) == Some("edn")
}

#[cfg(test)]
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
