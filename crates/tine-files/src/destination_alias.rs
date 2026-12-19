//! Destination filename-aliasing preflight shared by restore and git clone
//! (F2b `DEST-ALIAS`). Answers whether a set of destination entries would alias
//! to the same file or directory on the target volume, before any recovery area
//! is reserved or work-tree file is checked out.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

/// How a destination directory compares child entry names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamePolicy {
    /// Raw OS-string identity (case-sensitive non-normalizing volumes).
    Exact,
    /// Case-sensitive with Unicode NFC equivalence (case-sensitive Apple APFS/HFS+).
    NormalizeUnicode,
    /// Full Unicode case-fold + NFC without trimming whitespace (any case-folding
    /// volume or an empty/unprobable directory).
    FoldCaseAndUnicode,
}

fn current_os() -> &'static str {
    #[cfg(any(test, feature = "test-faults"))]
    if let Some(os) = TARGET_OS.with(std::cell::Cell::get) {
        return os;
    }
    if cfg!(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "windows"
    )) {
        std::env::consts::OS
    } else {
        "other"
    }
}

impl NamePolicy {
    /// Read-only probe of `dir`'s equivalence policy across all five shipped
    /// targets. Empty or unreadable directories refuse conservatively.
    pub fn probe(dir: &Path) -> Self {
        let non_folding = match current_os() {
            "macos" | "ios" => Self::NormalizeUnicode,
            "linux" | "android" | "windows" => Self::Exact,
            _ => return Self::FoldCaseAndUnicode,
        };
        if directory_folds_case(dir) {
            Self::FoldCaseAndUnicode
        } else {
            non_folding
        }
    }

    /// Clone destination equivalence policy across all five shipped targets.
    /// Android, iOS, and macOS always fold regardless of the volume probe
    /// (Android shared storage can fold names even when a probe misses it);
    /// Linux and Windows follow the read-only volume probe.
    pub fn probe_for_clone(dir: &Path) -> Self {
        match current_os() {
            "android" | "ios" | "macos" => Self::FoldCaseAndUnicode,
            "linux" | "windows" => Self::probe(dir),
            _ => Self::FoldCaseAndUnicode,
        }
    }

    fn key(self, name: &OsStr) -> OsString {
        match self {
            Self::Exact => name.to_os_string(),
            Self::NormalizeUnicode => tine_base::search_fold::exact_text(&name.to_string_lossy())
                .into_owned()
                .into(),
            Self::FoldCaseAndUnicode => {
                tine_base::key_fold::fold_case_full(&name.to_string_lossy()).into()
            }
        }
    }
}

/// Two destination entries would alias under the volume's [`NamePolicy`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DestinationCollision;

/// Tree tracking destination entries under one root directory's [`NamePolicy`].
/// Catches leaf-vs-leaf, file-vs-directory, and differing-spelling directory-prefix
/// collisions while admitting shared directories with identical raw spelling.
pub struct DestinationTree {
    policy: NamePolicy,
    dirs: Vec<HashMap<OsString, (OsString, Option<usize>)>>,
}

impl DestinationTree {
    pub fn new(policy: NamePolicy) -> Self {
        Self {
            policy,
            dirs: vec![HashMap::new()],
        }
    }

    /// Insert a relative path (leading components are directories; the final
    /// component is a directory when `is_dir`, else a file).
    pub fn insert(&mut self, relative: &Path, is_dir: bool) -> Result<(), DestinationCollision> {
        let (mut dir, mut parts) = (0, relative.components().peekable());
        while let Some(part) = parts.next() {
            let name = part.as_os_str();
            let entry_is_dir = parts.peek().is_some() || is_dir;
            let key = self.policy.key(name);
            if let Some((raw, existing)) = self.dirs[dir].get(&key) {
                match existing {
                    Some(child) if entry_is_dir && raw.as_os_str() == name => dir = *child,
                    _ => return Err(DestinationCollision),
                }
                continue;
            }
            let child = entry_is_dir.then(|| {
                self.dirs.push(HashMap::new());
                self.dirs.len() - 1
            });
            self.dirs[dir].insert(key, (name.to_os_string(), child));
            if let Some(next) = child {
                dir = next;
            }
        }
        Ok(())
    }
}

/// Check a batch of full destination paths (potentially spanning multiple volumes).
/// Resolves each path's deepest existing ancestor by `same_file::Handle`, probes
/// its [`NamePolicy`] without writing, and validates all descendants through
/// [`DestinationTree`].
pub fn check_destinations(destinations: impl IntoIterator<Item = PathBuf>) -> io::Result<()> {
    let mut existing: HashMap<PathBuf, Option<usize>> = HashMap::new();
    let mut identities: HashMap<same_file::Handle, usize> = HashMap::new();
    let mut trees: Vec<DestinationTree> = Vec::new();
    for destination in destinations {
        let found = destination.ancestors().skip(1).find_map(|dir| {
            let index = match existing.get(dir) {
                Some(index) => *index,
                None => {
                    let index = std::fs::metadata(dir)
                        .ok()
                        .filter(std::fs::Metadata::is_dir)
                        .and_then(|_| same_file::Handle::from_path(dir).ok())
                        .map(|handle| {
                            *identities.entry(handle).or_insert_with(|| {
                                trees.push(DestinationTree::new(NamePolicy::probe(dir)));
                                trees.len() - 1
                            })
                        });
                    existing.insert(dir.to_path_buf(), index);
                    index
                }
            };
            index.map(|i| (dir, i))
        });
        let (dir, index) = found.ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "no existing restore destination")
        })?;
        let rel = destination
            .strip_prefix(dir)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "unsafe restore file"))?;
        trees[index].insert(rel, false).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "two snapshot names are one file at their destination (letter case or Unicode \
                 form); restore it by hand",
            )
        })?;
    }
    Ok(())
}

#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    static CASE_PROBE: std::cell::Cell<Option<fn(&Path) -> bool>> = const { std::cell::Cell::new(None) };
    static TARGET_OS: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

#[cfg(any(test, feature = "test-faults"))]
fn with_local<T: Copy + 'static, R>(
    slot: &'static std::thread::LocalKey<std::cell::Cell<Option<T>>>,
    value: T,
    run: impl FnOnce() -> R,
) -> R {
    struct Reset<T: Copy + 'static>(
        &'static std::thread::LocalKey<std::cell::Cell<Option<T>>>,
        Option<T>,
    );
    impl<T: Copy + 'static> Drop for Reset<T> {
        fn drop(&mut self) {
            self.0.with(|c| c.set(self.1));
        }
    }
    let _reset = Reset(slot, slot.with(|c| c.replace(Some(value))));
    run()
}

/// Test-only seam to simulate case-folding directories (e.g. a folding external
/// assets mount beside a case-sensitive graph root).
#[cfg(any(test, feature = "test-faults"))]
pub fn with_case_probe<R>(probe: fn(&Path) -> bool, run: impl FnOnce() -> R) -> R {
    with_local(&CASE_PROBE, probe, run)
}

/// Test-only seam to simulate a target platform in destination-policy probes.
#[cfg(any(test, feature = "test-faults"))]
pub fn with_target_os<R>(os: &'static str, run: impl FnOnce() -> R) -> R {
    with_local(&TARGET_OS, os, run)
}

/// Whether `dir` folds ASCII letter case, probed read-only without creating files
/// (REVIEW-backup-zip D8). Empty or unreadable directories return `true`.
fn directory_folds_case(dir: &Path) -> bool {
    #[cfg(any(test, feature = "test-faults"))]
    if let Some(probe) = CASE_PROBE.with(std::cell::Cell::get) {
        return probe(dir);
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return true;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let flipped: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_lowercase() {
                    c.to_ascii_uppercase()
                } else {
                    c.to_ascii_lowercase()
                }
            })
            .collect();
        if flipped == name || entry.file_type().map_or(true, |kind| kind.is_symlink()) {
            continue;
        }
        let variant = dir.join(&flipped);
        return match std::fs::symlink_metadata(&variant) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Ok(_) => same_file::is_same_file(entry.path(), &variant).unwrap_or(true),
            Err(_) => true,
        };
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn policies_compare_case_unicode_and_whitespace() {
        let exact = NamePolicy::Exact;
        let norm = NamePolicy::NormalizeUnicode;
        let fold = NamePolicy::FoldCaseAndUnicode;

        assert_ne!(exact.key(OsStr::new("A.md")), exact.key(OsStr::new("a.md")));
        assert_eq!(fold.key(OsStr::new("A.md")), fold.key(OsStr::new("a.md")));
        assert_eq!(fold.key(OsStr::new("Č.md")), fold.key(OsStr::new("č.md")));
        assert_eq!(
            fold.key(OsStr::new("straße.md")),
            fold.key(OsStr::new("STRASSE.md"))
        );
        let (nfc, nfd) = ("caf\u{00E9}.md", "cafe\u{0301}.md");
        assert_ne!(exact.key(OsStr::new(nfc)), exact.key(OsStr::new(nfd)));
        assert_eq!(norm.key(OsStr::new(nfc)), norm.key(OsStr::new(nfd)));
        assert_eq!(fold.key(OsStr::new(nfc)), fold.key(OsStr::new(nfd)));
        assert_eq!(
            fold.key(OsStr::new("CAFE\u{0301}.md")),
            fold.key(OsStr::new(nfc))
        );
        assert_ne!(
            fold.key(OsStr::new(" a.md")),
            fold.key(OsStr::new("a.md")),
            "leading whitespace must be preserved"
        );
    }

    #[test]
    fn destination_tree_catches_prefix_file_vs_dir_and_leaf_collisions() {
        let mut ok = DestinationTree::new(NamePolicy::FoldCaseAndUnicode);
        ok.insert(Path::new("Folder/a.md"), false).unwrap();
        ok.insert(Path::new("Folder/b.md"), false).unwrap();

        let mut prefix = DestinationTree::new(NamePolicy::FoldCaseAndUnicode);
        prefix.insert(Path::new("Folder/a.md"), false).unwrap();
        assert_eq!(
            prefix.insert(Path::new("folder/b.md"), false),
            Err(DestinationCollision)
        );

        let mut fvd1 = DestinationTree::new(NamePolicy::FoldCaseAndUnicode);
        fvd1.insert(Path::new("Folder.md"), false).unwrap();
        assert_eq!(
            fvd1.insert(Path::new("folder.md/b.md"), false),
            Err(DestinationCollision)
        );

        let mut fvd2 = DestinationTree::new(NamePolicy::FoldCaseAndUnicode);
        fvd2.insert(Path::new("folder.md/b.md"), false).unwrap();
        assert_eq!(
            fvd2.insert(Path::new("Folder.md"), false),
            Err(DestinationCollision)
        );
    }

    #[test]
    fn probe_measures_directory_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            NamePolicy::probe(dir.path()),
            NamePolicy::FoldCaseAndUnicode
        );
        fs::create_dir(dir.path().join("pages")).unwrap();
        let probed = NamePolicy::probe(dir.path());
        if cfg!(target_os = "linux") {
            assert_eq!(probed, NamePolicy::Exact);
        }
        let entries: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, ["pages"]);
    }

    #[test]
    fn probe_and_probe_for_clone_cover_all_shipped_targets() {
        let dir = tempfile::tempdir().unwrap();
        let cases = [
            ("android", NamePolicy::Exact, NamePolicy::FoldCaseAndUnicode),
            (
                "ios",
                NamePolicy::NormalizeUnicode,
                NamePolicy::FoldCaseAndUnicode,
            ),
            (
                "macos",
                NamePolicy::NormalizeUnicode,
                NamePolicy::FoldCaseAndUnicode,
            ),
            ("linux", NamePolicy::Exact, NamePolicy::Exact),
            ("windows", NamePolicy::Exact, NamePolicy::Exact),
            (
                "other",
                NamePolicy::FoldCaseAndUnicode,
                NamePolicy::FoldCaseAndUnicode,
            ),
        ];
        for (os, restore_non_folding, clone_non_folding) in cases {
            with_target_os(os, || {
                with_case_probe(
                    |_| false,
                    || {
                        assert_eq!(NamePolicy::probe(dir.path()), restore_non_folding, "{os}");
                        assert_eq!(
                            NamePolicy::probe_for_clone(dir.path()),
                            clone_non_folding,
                            "{os}"
                        );
                    },
                );
                with_case_probe(
                    |_| true,
                    || {
                        assert_eq!(
                            NamePolicy::probe(dir.path()),
                            NamePolicy::FoldCaseAndUnicode,
                            "{os} folding restore"
                        );
                        assert_eq!(
                            NamePolicy::probe_for_clone(dir.path()),
                            NamePolicy::FoldCaseAndUnicode,
                            "{os} folding clone"
                        );
                    },
                );
            });
        }
    }
}
