//! Resolve an existing filesystem path for graph identity and containment.
//! Prefer the filesystem's canonical answer; when a volume cannot provide it,
//! return an absolute spelling only after proving the entry exists and the
//! fallback path contains no symlink or Windows reparse point. Cost is O(path
//! components) on fallback. A missing or unsafe fallback returns the original
//! canonicalization error. Distinct spellings may identify one physical root.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub fn canonical_existing_path(path: &Path) -> io::Result<PathBuf> {
    #[cfg(any(test, feature = "test-faults"))]
    CANONICALIZATIONS.with(|count| count.set(count.get() + 1));
    canonical_existing_path_with(path, |path| fs::canonicalize(path))
}

#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    /// `canonical_existing_path` calls on this thread: per-operation probe
    /// counts (PRINCIPLES 3) for the identity resolvers.
    pub static CANONICALIZATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn canonical_existing_path_with(
    path: &Path,
    canonicalize: impl FnOnce(&Path) -> io::Result<PathBuf>,
) -> io::Result<PathBuf> {
    match canonicalize(path) {
        Ok(resolved) => Ok(resolved),
        Err(original) => {
            let Ok(absolute) = std::path::absolute(path) else {
                return Err(original);
            };
            if fs::metadata(&absolute).is_err() || has_link_component(&absolute) {
                return Err(original);
            }
            Ok(absolute)
        }
    }
}

fn has_link_component(path: &Path) -> bool {
    path.ancestors().any(|ancestor| {
        let Ok(metadata) = fs::symlink_metadata(ancestor) else {
            return true;
        };
        if metadata.file_type().is_symlink() {
            return true;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return true;
            }
        }
        false
    })
}

/// How much of `path` exists: the deepest of `path` and its ancestors, at
/// most `names` names up, that `probe` finds, as how many names up it is and
/// `probe`'s answer there. The ancestor `names` up is the floor: taken to
/// exist, never probed, and answered as `None`. The one existing-prefix walk:
/// callers choose the probe (`symlink_metadata`, with their own counters) and
/// the floor (their graph root), not the search. A prefix
/// of an existing path exists, so after `path` and its parent are not found,
/// a binary search between the parent and the floor settles the rest. Any
/// answer but found or `NotFound` is the walk's answer. Cost: one probe when
/// `path` exists, two when only its leaf is missing, at most
/// 2 + ⌈log₂ names⌉; each probe a borrowed ancestor; no allocation.
pub fn deepest_existing<T>(
    path: &Path,
    names: usize,
    mut probe: impl FnMut(&Path) -> io::Result<T>,
) -> io::Result<(usize, Option<T>)> {
    let mut ask =
        |up: usize| match probe((path.ancestors().nth(up)).expect("an ancestor below the floor")) {
            Ok(found) => Ok(Some(found)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        };
    // `missing` names up is not found; `floor` names up exists (`found`).
    let (mut missing, mut floor, mut found) = (0, names, None);
    for up in 0..names.min(2) {
        match ask(up)? {
            Some(at) => return Ok((up, Some(at))),
            None => missing = up,
        }
    }
    while floor - missing > 1 {
        let up = missing + (floor - missing) / 2;
        match ask(up)? {
            Some(at) => (floor, found) = (up, Some(at)),
            None => missing = up,
        }
    }
    Ok((floor, found))
}

/// Whether `parent` (or its resolved existing target) lies inside Windows
/// WSL1's backing rootfs, where Windows-created files bypass Linux metadata
/// and can corrupt it. Inspecting the resolved parent prevents a directory
/// junction from bypassing the refusal. Always `Ok(false)` off Windows.
pub fn is_windows_wsl_rootfs_parent(parent: &Path) -> io::Result<bool> {
    #[cfg(windows)]
    {
        let resolved = canonical_existing_path(parent)?;
        if tine_base::graph_paths::is_windows_wsl_rootfs(&parent.to_string_lossy())
            || tine_base::graph_paths::is_windows_wsl_rootfs(&resolved.to_string_lossy())
        {
            return Ok(true);
        }
    }
    let _ = parent;
    Ok(false)
}

#[cfg(test)]
mod deepest_existing_tests {
    use super::*;
    use std::cell::RefCell;

    /// Every depth up to 64 and every existing prefix: the walk finds the
    /// deepest that exists, never probes the floor, and stays within one
    /// probe for an existing path, two for a missing leaf, and
    /// 2 + ⌈log₂ names⌉ in all (`--nocapture` prints the worst per depth).
    #[test]
    fn the_walk_finds_the_deepest_existing_prefix_in_logarithmic_probes() {
        for names in 0..=64usize {
            let path: PathBuf = (0..names).map(|i| format!("n{i}")).collect();
            let path = Path::new("/floor").join(path);
            let bound = 2 + names.next_power_of_two().trailing_zeros() as usize;
            let mut worst = 0;
            for existing in 0..=names {
                let probed = RefCell::new(Vec::new());
                let found = deepest_existing(&path, names, |at| {
                    let up = path.components().count() - at.components().count();
                    assert!(up < names, "the floor is never probed");
                    probed.borrow_mut().push(up);
                    if names - up <= existing {
                        Ok(up)
                    } else {
                        Err(io::ErrorKind::NotFound.into())
                    }
                })
                .unwrap();
                let at = names - existing;
                assert_eq!(
                    found,
                    (at, (at < names).then_some(at)),
                    "{names} {existing}"
                );
                let probes = probed.into_inner().len();
                let most = match names - existing {
                    0 => 1,
                    1 => 2,
                    _ => bound,
                };
                assert!(probes <= most.min(names), "{names} {existing}: {probes}");
                worst = worst.max(probes);
            }
            eprintln!("names {names}: at most {worst} probes");
        }
    }

    /// An answer other than found or not found ends the walk as its answer,
    /// whether it comes from the path itself or from an ancestor.
    #[test]
    fn another_answer_is_the_walks_answer() {
        let path = Path::new("/r/a/b/c/d");
        for denied in ["/r/a/b/c/d", "/r/a/b/c", "/r/a/b", "/r/a"] {
            let answer = deepest_existing(path, 4, |at| match at.to_str().unwrap() {
                at if at == denied => Err(io::ErrorKind::PermissionDenied.into()),
                _ => Err::<(), _>(io::ErrorKind::NotFound.into()),
            });
            let error = answer.expect_err(denied);
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{denied}");
        }
    }
}

#[cfg(test)]
mod canonical_root_fallback_tests {
    use super::*;
    use std::path::PathBuf;

    fn test_root(name: &str) -> PathBuf {
        let root = crate::test_support::fresh_dir(&format!("tine-root-{name}-"));
        fs::create_dir_all(&root).unwrap();
        // The fallback deliberately refuses links in every ancestor. macOS's
        // temporary directory commonly starts with the /var -> /private/var
        // alias, which must not become part of this link-free fixture.
        fs::canonicalize(root).unwrap()
    }

    #[test]
    fn existing_root_uses_absolute_spelling_when_canonicalization_fails() {
        let root = test_root("fallback");
        let spelling = root.join(".");
        let fallback = canonical_existing_path_with(&spelling, |_| {
            Err(std::io::Error::from_raw_os_error(1005))
        })
        .unwrap();
        assert!(fallback.is_absolute());
        assert!(fallback.is_dir());
        assert!(!fallback.components().any(|part| part.as_os_str() == "."));
        assert_eq!(fallback, std::path::absolute(&spelling).unwrap());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_root_keeps_the_original_canonicalization_error() {
        let root = test_root("missing");
        let missing = root.join("missing");
        let error = canonical_existing_path_with(&missing, |_| {
            Err(std::io::Error::from_raw_os_error(1005))
        })
        .unwrap_err();
        assert_eq!(error.raw_os_error(), Some(1005));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fallback_applies_to_other_canonicalization_errors_but_not_links() {
        let root = test_root("other-errors");
        let fallback = canonical_existing_path_with(&root, |_| {
            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
        })
        .unwrap();
        assert_eq!(fallback, std::path::absolute(&root).unwrap());
        #[cfg(unix)]
        {
            let link = root.with_extension("link");
            std::os::unix::fs::symlink(&root, &link).unwrap();
            assert!(canonical_existing_path_with(&link, |_| {
                Err(std::io::Error::from_raw_os_error(1005))
            })
            .is_err());
            fs::remove_file(link).unwrap();
        }
        fs::remove_dir_all(root).unwrap();
    }
}
