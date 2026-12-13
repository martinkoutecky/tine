//! Bounded containment checks shared by transactions and actual host I/O.
use super::*;

#[cfg(test)]
thread_local! {
    static LAST_CHECKED_TARGET: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn clear_checked_target() {
    LAST_CHECKED_TARGET.with(|checked| *checked.borrow_mut() = None);
}

/// A directory capability keeps the scope checked when it was bound. Keep
/// that witness for delayed writes/cleanup even if another check intervenes.
/// This is test instrumentation only, never a production authority.
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct CheckedScope(PathBuf);

#[cfg(test)]
impl CheckedScope {
    pub(crate) fn capture(path: &Path) -> Self {
        assert_checked_target(path);
        Self(path.to_path_buf())
    }

    pub(crate) fn enter(&self) -> CheckedScopeGuard {
        CheckedScopeGuard(LAST_CHECKED_TARGET.with(|checked| checked.replace(Some(self.0.clone()))))
    }
}

#[cfg(test)]
pub(crate) struct CheckedScopeGuard(Option<PathBuf>);

#[cfg(test)]
impl Drop for CheckedScopeGuard {
    fn drop(&mut self) {
        LAST_CHECKED_TARGET.with(|checked| *checked.borrow_mut() = self.0.take());
    }
}

/// RG7: the path supplied by a handle-based writer must lie within the
/// containment scope recorded on this thread.
#[cfg(test)]
pub(crate) fn assert_checked_target(target: &Path) {
    LAST_CHECKED_TARGET.with(|checked| {
        assert!(
            checked
                .borrow()
                .as_ref()
                .is_some_and(|path| target.starts_with(path)),
            "RG7: graph mutation target {} has no matching containment check (last: {:?})",
            target.display(),
            checked.borrow(),
        );
    });
}

/// The destination accepted by the graph's path-based mutation wrappers.
/// [`checked_write_target`] records where the check found the path. Path
/// identity remains an assumption until the write. [`Self::below`] and
/// [`Self::folder`] derive paths in memory without the check's probes.
/// [`Unprobed`] names the two writers that supply their own guards.
#[derive(Clone, Debug)]
pub(crate) struct WriteTarget {
    path: PathBuf,
    /// How many components the bound has: [`Self::folder`] never rises above it.
    bound: usize,
}

/// The two writers whose own guard stands in for the containment check.
pub(crate) enum Unprobed {
    /// `Store::create_graph`: the folder it is about to create, named by
    /// `new_graph_root` under a parent the user chose.
    NewGraphRoot,
    /// `restore::copy_new`: the binding check and the link-free walk of
    /// `real_parent` ran on this path's folder.
    RestoreWalk,
}

impl WriteTarget {
    /// A target no containment check ran on: see [`Unprobed`] for the only
    /// two callers and the guard each has instead.
    pub(crate) fn unprobed(path: &Path, _guard: Unprobed) -> Self {
        Self {
            path: path.to_path_buf(),
            bound: path.components().count(),
        }
    }

    /// The entry `name` (ordinary name parts only) below this checked folder.
    pub(crate) fn below(&self, name: impl AsRef<Path>) -> Self {
        let name = name.as_ref();
        assert!(
            name.components()
                .all(|part| matches!(part, std::path::Component::Normal(_))),
            "a write target's descendant is named by ordinary parts: {}",
            name.display()
        );
        Self {
            path: self.path.join(name),
            bound: self.bound,
        }
    }

    /// The folder holding this target, while that is still inside the bound
    /// the check ran against.
    pub(crate) fn folder(&self) -> Option<Self> {
        let parent = self.path.parent()?;
        (parent.components().count() >= self.bound).then(|| Self {
            path: parent.to_path_buf(),
            bound: self.bound,
        })
    }

    /// The prefix of this path used as the bound for the containment check.
    pub(crate) fn bound(&self) -> &Path {
        let above = self.path.components().count() - self.bound;
        self.path.ancestors().nth(above).expect("bound")
    }

    pub(crate) fn into_path(self) -> PathBuf {
        self.path
    }

    /// A fixture's target: tests of the primitives themselves, which have no graph.
    #[cfg(test)]
    pub(crate) fn for_tests(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            bound: 0,
        }
    }
}

impl crate::store::Store {
    /// Check a file or a related path with [`Graph::write_target`].
    pub(crate) fn write_target(&self, file: &FileId, path: &Path) -> io::Result<WriteTarget> {
        self.graph.write_target(file, path)
    }

    /// Check internal folders and launch recovery paths against the graph root.
    pub(crate) fn own_target(&self, path: &Path) -> io::Result<WriteTarget> {
        self.graph.ensure_write_target(path)
    }

    /// [`Graph::create_folder_of`], for the write engine.
    pub(crate) fn create_folder_of(&self, target: &WriteTarget) -> io::Result<()> {
        self.graph.create_folder_of(target)
    }
}

impl std::ops::Deref for WriteTarget {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for WriteTarget {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

/// `Graph::ensure_write_target`'s answer for `root` (named `label`).
pub(crate) fn checked_write_target(
    root: &Path,
    target: &Path,
    label: &str,
    binding: Option<&tine_files::root_binding::RootBinding>,
) -> io::Result<WriteTarget> {
    #[cfg(test)]
    LAST_CHECKED_TARGET.with(|checked| *checked.borrow_mut() = None);
    if let Some(binding) = binding {
        binding.check()?;
    }
    match write_target_contained(root, target) {
        Ok(true) => {
            #[cfg(test)]
            LAST_CHECKED_TARGET.with(|checked| *checked.borrow_mut() = Some(target.to_path_buf()));
            Ok(WriteTarget {
                path: target.to_path_buf(),
                bound: root.components().count(),
            })
        }
        Ok(false) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("write target escapes {label}: {}", target.display()),
        )),
        Err(error) if error.kind() == io::ErrorKind::InvalidInput => Err(error),
        Err(error) => Err(io::Error::new(
            error.kind(),
            format!(
                "could not inspect write target {}: {error}",
                target.display()
            ),
        )),
    }
}

/// Pauses before re-probing a target that cannot be inspected (under 50 ms in
/// all): Windows refuses to open a page for a moment while a save replaces it
/// (REG-WIN-WRITE-TARGET-TRANSIENT).
const TARGET_PROBE_PAUSES: [std::time::Duration; 3] = [
    std::time::Duration::from_millis(2),
    std::time::Duration::from_millis(8),
    std::time::Duration::from_millis(32),
];

/// A write target's containment: `Ok(false)` when it resolves outside `root`,
/// through an alias of a managed directory (`path_uses_managed_alias`), or
/// through a link that does not resolve. One that cannot be inspected (after
/// `canonical_existing_ancestor`'s re-probes) is answered as that I/O error:
/// unverified, which the caller fails, rather than outside, which it refuses.
fn write_target_contained(root: &Path, target: &Path) -> io::Result<bool> {
    #[cfg(test)]
    TARGET_PROBES.with(|counts| {
        let (r, l, c) = counts.get();
        counts.set((r + 1, l, c));
    });
    // A graph write target never needs `.` or `..`. On Windows, joining `..`
    // onto a verbatim (`\\?\`) canonical root collapses it lexically, so
    // `root\..\x` would compare equal to its own resolution outside the root.
    let lexically_inside = target.strip_prefix(root).is_ok_and(|rest| {
        rest.components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
    });
    if !lexically_inside {
        return Ok(false);
    }
    let canonical_root = canonical_existing_path(root).unwrap_or_else(|_| root.to_path_buf());
    let (existing, resolved) = match reprobed_existing_ancestor(root, target) {
        Ok(found) => found,
        Err(Unresolved::Link(_)) => return Ok(false),
        Err(Unresolved::Io(error)) => return Err(error),
    };
    let Ok(relative) = existing.strip_prefix(root) else {
        return Ok(false);
    };
    Ok(resolved == canonical_root.join(relative))
}

/// Why the deepest existing ancestor did not resolve.
enum Unresolved {
    /// A link whose target does not resolve (dangling or looping): it is not
    /// at its own canonical location, and re-probing cannot change that.
    Link(io::Error),
    /// The entry could not be inspected.
    Io(io::Error),
}

/// Resolve the deepest existing ancestor without following a missing suffix.
/// An entry that cannot be inspected is re-probed after each pause, then
/// answered as that error. An existing entry that is not a link but cannot be
/// opened (Windows, while a save replaces it) resolves through its parent: a
/// link-free entry's canonical path is its parent's plus its name.
/// The walk is floored at `root` ([`deepest_existing_entry`]).
pub(crate) fn canonical_existing_ancestor<'a>(
    root: &Path,
    target: &'a Path,
) -> io::Result<(&'a Path, PathBuf)> {
    reprobed_existing_ancestor(root, target).map_err(|unresolved| match unresolved {
        Unresolved::Link(error) | Unresolved::Io(error) => error,
    })
}

fn reprobed_existing_ancestor<'a>(
    root: &Path,
    target: &'a Path,
) -> Result<(&'a Path, PathBuf), Unresolved> {
    let mut pauses = TARGET_PROBE_PAUSES.iter();
    loop {
        match existing_ancestor_once(root, target) {
            Err(Unresolved::Io(error)) if error.kind() != io::ErrorKind::InvalidInput => {
                match pauses.next() {
                    Some(pause) => std::thread::sleep(*pause),
                    None => return Err(Unresolved::Io(error)),
                }
            }
            answer => return answer,
        }
    }
}

/// [`deepest_existing_entry`], then its resolution.
fn existing_ancestor_once<'a>(
    root: &Path,
    target: &'a Path,
) -> Result<(&'a Path, PathBuf), Unresolved> {
    let (existing, metadata) = deepest_existing_entry(root, target).map_err(Unresolved::Io)?;
    let resolved = match probe_canonical(existing) {
        Ok(resolved) if metadata.file_type().is_symlink() => resolved,
        Ok(resolved) => in_own_folder(existing, resolved).map_err(Unresolved::Io)?,
        Err(error) if metadata.file_type().is_symlink() => return Err(Unresolved::Link(error)),
        Err(error) => match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                probe_canonical(parent).map_err(Unresolved::Io)?.join(name)
            }
            _ => return Err(Unresolved::Io(error)),
        },
    };
    Ok((existing, resolved))
}

/// The deepest of `target` and its ancestors that exists without following
/// a link there (a dangling link exists), and its `lstat`. The names below
/// `root` are searched by the one walk ([`deepest_existing`], floored at
/// `root`); only when none exists are `root` and then its ancestors probed,
/// nearest-first, so nothing above an existing root is asked (a sandbox may
/// deny it). A target outside `root` is walked nearest-first from itself.
/// An `lstat` answer other than not found is the answer; none existing is
/// `InvalidInput`.
fn deepest_existing_entry<'a>(
    root: &Path,
    target: &'a Path,
) -> io::Result<(&'a Path, fs::Metadata)> {
    let below = target.ancestors().position(|at| at == root).unwrap_or(0);
    let (up, found) = tine_files::path_identity::deepest_existing(target, below, probe_lstat)?;
    if let Some(metadata) = found {
        return Ok((target.ancestors().nth(up).expect("probed"), metadata));
    }
    for existing in target.ancestors().skip(up) {
        match probe_lstat(existing) {
            Ok(metadata) => return Ok((existing, metadata)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "target has no existing ancestor",
    ))
}

/// A link-free entry's resolution, checked against its folder. Windows can
/// resolve a page that a save's rename is replacing to where the replaced file
/// went (`\$Extend\$Deleted\…`) rather than where its name is
/// (REG-WIN-WRITE-TARGET-DISPLACED). An entry that resolves under another name
/// is answered as its folder's resolution plus its name, unless it is only a
/// case variant of that name in that same folder, whose resolution stands.
fn in_own_folder(existing: &Path, resolved: PathBuf) -> io::Result<PathBuf> {
    let (Some(parent), Some(name)) = (existing.parent(), existing.file_name()) else {
        return Ok(resolved);
    };
    if resolved.file_name() == Some(name) {
        return Ok(resolved);
    }
    let folder = probe_canonical(parent)?;
    let case_variant = resolved.parent() == Some(folder.as_path())
        && resolved
            .file_name()
            .and_then(|found| found.to_str().zip(name.to_str()))
            .is_some_and(|(found, asked)| found.to_lowercase() == asked.to_lowercase());
    Ok(if case_variant {
        resolved
    } else {
        folder.join(name)
    })
}

// Test faults for the write-target probes: `(path, step, failures)` makes the
// next `failures` probes of `path` at `step` fail as Windows does while a
// save replaces the file (`u32::MAX`: every probe).
#[cfg(test)]
thread_local! {
    /// Root resolutions, ancestor lstats, ancestor resolutions: metadata-only
    /// API calls, measured without counting the platform's internal syscalls.
    pub(crate) static TARGET_PROBES: std::cell::Cell<(u64, u64, u64)> = const { std::cell::Cell::new((0, 0, 0)) };
    static PROBE_FAULTS: std::cell::RefCell<Vec<(PathBuf, ProbeStep, u32)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// `(path, resolution)`: `path` resolves to `resolution`, as a page a
    /// rename is replacing can on Windows.
    static PROBE_DISPLACED: std::cell::RefCell<Vec<(PathBuf, PathBuf)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Every path `lstat`ed while `Some`.
    static PROBE_LOG: std::cell::RefCell<Option<Vec<PathBuf>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProbeStep {
    Lstat,
    Canonical,
}

#[cfg(test)]
fn probe_fault(path: &Path, step: ProbeStep) -> io::Result<()> {
    PROBE_FAULTS.with(|faults| {
        for (at, kind, left) in faults.borrow_mut().iter_mut() {
            if *at == path && *kind == step && *left > 0 {
                if *left != u32::MAX {
                    *left -= 1;
                }
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
        }
        Ok(())
    })
}

fn probe_lstat(path: &Path) -> io::Result<fs::Metadata> {
    #[cfg(test)]
    TARGET_PROBES.with(|counts| {
        let (r, l, c) = counts.get();
        counts.set((r, l + 1, c));
    });
    #[cfg(test)]
    PROBE_LOG.with(|log| {
        if let Some(log) = log.borrow_mut().as_mut() {
            log.push(path.to_path_buf());
        }
    });
    #[cfg(test)]
    probe_fault(path, ProbeStep::Lstat)?;
    #[cfg(test)]
    if let Some(source) = FOLDING_ALIAS.with(|alias| {
        alias
            .borrow()
            .as_ref()
            .and_then(|(asked, source)| (asked == path).then(|| source.clone()))
    }) {
        return fs::symlink_metadata(source);
    }
    fs::symlink_metadata(path)
}

fn probe_canonical(path: &Path) -> io::Result<PathBuf> {
    #[cfg(test)]
    TARGET_PROBES.with(|counts| {
        let (r, l, c) = counts.get();
        counts.set((r, l, c + 1));
    });
    #[cfg(test)]
    probe_fault(path, ProbeStep::Canonical)?;
    #[cfg(test)]
    if let Some(source) = FOLDING_ALIAS.with(|alias| {
        alias
            .borrow()
            .as_ref()
            .and_then(|(asked, source)| (asked == path).then(|| source.clone()))
    }) {
        return canonical_existing_path(&source);
    }
    #[cfg(test)]
    if let Some(resolution) = PROBE_DISPLACED.with(|displaced| {
        displaced
            .borrow()
            .iter()
            .find_map(|(at, to)| (at == path).then(|| to.clone()))
    }) {
        return Ok(resolution);
    }
    canonical_existing_path(path)
}

#[cfg(test)]
thread_local! {
    static FOLDING_ALIAS: std::cell::RefCell<Option<(PathBuf, PathBuf)>> = const { std::cell::RefCell::new(None) };
}

/// Supply the canonical answer of a folding volume without creating a second
/// directory entry on Linux. Always remove the seam, including on unwind.
#[cfg(test)]
pub(crate) fn with_folding_alias<T>(asked: &Path, source: &Path, run: impl FnOnce() -> T) -> T {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            FOLDING_ALIAS.with(|alias| *alias.borrow_mut() = None);
        }
    }
    FOLDING_ALIAS
        .with(|alias| *alias.borrow_mut() = Some((asked.to_path_buf(), source.to_path_buf())));
    let _clear = Clear;
    run()
}

/// Managed graph directories must retain their own identity, not merely land
/// somewhere under the graph after canonicalization. An in-graph symlink such as
/// `publish -> assets` passes a plain containment check but redirects generated
/// output onto user assets. Compare the deepest existing ancestor with its
/// expected canonical lexical location to reject any such alias.
pub(super) fn path_uses_managed_alias(root: &Path, target: &Path) -> bool {
    let canonical_root = canonical_existing_path(root).unwrap_or_else(|_| root.to_path_buf());
    let Ok((existing, _)) = deepest_existing_entry(root, target) else {
        return true;
    };
    let Ok(relative) = existing.strip_prefix(root) else {
        return true;
    };
    canonical_existing_path(existing)
        .map(|actual| actual != canonical_root.join(relative))
        .unwrap_or(true)
}

#[cfg(test)]
mod write_target_probe_tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_rule_takes_the_bound_from_the_file_id() {
        let base = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(base.path()).unwrap();
        let (root, ext) = (base.join("g"), base.join("ext"));
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::create_dir_all(&ext).unwrap();
        std::os::unix::fs::symlink(&ext, root.join("assets")).unwrap();
        let graph = Graph::open_checked_with_assets_inner(&root, Some(&ext))
            .unwrap_or_else(|_| panic!("the approved layout opens"));
        let page = FileId::from("pages/a.md".to_owned());
        let asset = FileId::from("assets/a.bin".to_owned());
        let (in_graph, in_assets) = (graph.root.join("pages/a.md"), ext.join("a.bin"));
        assert!(graph.write_target(&page, &in_graph).is_ok());
        assert!(graph.write_target(&asset, &in_assets).is_ok());
        let refused = |answer: io::Result<WriteTarget>| answer.unwrap_err().kind();
        assert_eq!(
            refused(graph.write_target(&page, &in_assets)),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            refused(graph.write_target(&asset, &in_graph)),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn a_derived_target_stays_inside_its_bound() {
        let root = tempfile::tempdir().unwrap();
        let bound = root.path().join("b");
        fs::create_dir(&bound).unwrap();
        // Doubled separators: equal to the bound by components, longer by bytes.
        let sep = std::path::MAIN_SEPARATOR;
        let mut spelled = root.path().as_os_str().to_os_string();
        spelled.push(format!("{sep}{sep}b"));
        let spelled = PathBuf::from(spelled);
        let target = checked_write_target(&bound, &spelled.join("c"), "fixture", None).unwrap();
        let probes = TARGET_PROBES.with(std::cell::Cell::get);
        let folder = target.folder().unwrap();
        assert_eq!(&*folder, bound.as_path());
        assert_eq!(target.bound(), bound.as_path());
        assert_eq!(folder.bound(), bound.as_path());
        assert!(
            folder.folder().is_none(),
            "the folder above the bound is not a target"
        );
        let nested = folder.below("d/e");
        assert_eq!(&*nested, bound.join("d/e").as_path());
        assert_eq!(nested.bound(), bound.as_path());
        assert!(std::panic::catch_unwind(|| folder.below("../x")).is_err());
        let dir = nested.folder().unwrap();
        let file = nested.below("entry");
        assert_eq!(TARGET_PROBES.with(std::cell::Cell::get), probes);

        create_graph_dir(&dir).unwrap();
        create_graph_dir_all(&nested).unwrap();
        atomic_write_new(&file, b"derived").unwrap();
        remove_graph_file(&file).unwrap();
        remove_graph_dir(&nested).unwrap();
        remove_graph_dir(&dir).unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn rg7_checked_target_and_descendant_can_be_written() {
        let root = tempfile::tempdir().unwrap();
        let folder = checked_write_target(root.path(), root.path(), "fixture", None).unwrap();
        let target = folder.below("checked.bin");
        atomic_write_new(&target, b"new").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        let target = checked_write_target(root.path(), &target, "fixture", None).unwrap();
        atomic_write(&target, b"updated").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"updated");
        assert!(
            checked_write_target(root.path(), &root.path().join("../escape"), "fixture", None)
                .is_err()
        );
        assert!(std::panic::catch_unwind(|| assert_checked_target(&target)).is_err());
    }

    fn graph(tag: &str) -> (PathBuf, Graph) {
        let dir = crate::test_support::fresh_dir(&format!("tine-probe-{tag}-"));
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(dir.join("pages/Page.md"), "- before\n").unwrap();
        let graph = Graph::open(&dir);
        (dir, graph)
    }

    fn fault(path: PathBuf, step: ProbeStep, failures: u32) {
        PROBE_FAULTS.with(|faults| faults.borrow_mut().push((path, step, failures)));
    }

    fn clear() {
        PROBE_FAULTS.with(|faults| faults.borrow_mut().clear());
    }

    /// REG-WIN-WRITE-TARGET-TRANSIENT: Windows briefly refuses to open a page
    /// a save is replacing. Its parent still proves where the write lands.
    #[test]
    fn a_page_that_cannot_be_opened_is_checked_through_its_folder() {
        let (dir, graph) = graph("unopenable");
        let page = graph.root.join("pages/Page.md");
        fault(page.clone(), ProbeStep::Canonical, u32::MAX);
        let checked = graph.ensure_write_target(&page);
        clear();
        assert!(
            checked.is_ok(),
            "an ordinary page is inside its graph: {checked:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// REG-WIN-WRITE-TARGET-TRANSIENT: a page that cannot even be inspected is
    /// retried, and then reported as the I/O error it is, never as outside.
    #[test]
    fn a_page_that_cannot_be_inspected_is_retried_then_fails_without_escaping() {
        let (dir, graph) = graph("uninspectable");
        let page = graph.root.join("pages/Page.md");
        fault(page.clone(), ProbeStep::Lstat, 2);
        let brief = graph.ensure_write_target(&page);
        clear();
        assert!(brief.is_ok(), "a brief failure is retried: {brief:?}");

        fault(page.clone(), ProbeStep::Lstat, u32::MAX);
        let lasting = graph.ensure_write_target(&page);
        clear();
        let error = lasting.expect_err("a lasting failure fails the write");
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{error}");
        assert!(!error.to_string().contains("escapes"), "{error}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// REG-WIN-WRITE-TARGET-TRANSIENT, the submit's first check: a page's OS
    /// path resolves through the same re-probes and folder fallback.
    #[test]
    fn an_unopenable_page_still_resolves_for_its_save() {
        let (dir, graph) = graph("handoff");
        let page = graph.root.join("pages/Page.md");
        let expected = canonical_existing_path(&graph.root.join("pages"))
            .unwrap()
            .join("Page.md");
        fault(page.clone(), ProbeStep::Canonical, u32::MAX);
        let unopenable =
            canonical_existing_ancestor(&graph.root, &page).map(|(_, resolved)| resolved);
        clear();
        assert_eq!(unopenable.unwrap(), expected);
        fault(page.clone(), ProbeStep::Lstat, 3);
        let brief = canonical_existing_ancestor(&graph.root, &page).map(|(_, resolved)| resolved);
        clear();
        assert_eq!(
            brief.unwrap(),
            expected,
            "three brief failures are re-probed"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// REG-WIN-WRITE-TARGET-DISPLACED: a page whose own resolution names where
    /// the file a rename replaced went is still checked where its name is, for
    /// the containment check and the submit's resolution alike; a case variant
    /// in its own folder keeps its resolution.
    #[test]
    fn a_page_resolving_to_its_replaced_file_is_checked_through_its_folder() {
        let (dir, graph) = graph("displaced");
        let page = graph.root.join("pages/Page.md");
        let folder = canonical_existing_path(&graph.root.join("pages")).unwrap();
        let displace = |to: PathBuf| {
            PROBE_DISPLACED.with(|displaced| *displaced.borrow_mut() = vec![(page.clone(), to)])
        };
        let undisplace = || PROBE_DISPLACED.with(|displaced| displaced.borrow_mut().clear());

        displace(
            dir.with_extension("volume")
                .join("$Extend/$Deleted/0100000000000A2B"),
        );
        let checked = graph.ensure_write_target(&page);
        let resolved =
            canonical_existing_ancestor(&graph.root, &page).map(|(_, resolved)| resolved);
        undisplace();
        assert!(checked.is_ok(), "the page is inside its graph: {checked:?}");
        assert_eq!(resolved.unwrap(), folder.join("Page.md"));

        displace(folder.join("PAGE.md"));
        let variant = canonical_existing_ancestor(&graph.root, &page).map(|(_, resolved)| resolved);
        undisplace();
        assert_eq!(variant.unwrap(), folder.join("PAGE.md"));

        displace(folder.join("Page.md~"));
        let renamed = canonical_existing_ancestor(&graph.root, &page).map(|(_, resolved)| resolved);
        undisplace();
        assert_eq!(
            renamed.unwrap(),
            folder.join("Page.md"),
            "another name is not a case variant"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// REG-WIN-WRITE-TARGET-DISPLACED keeps the link guards: a displaced page
    /// under a linked folder is still refused, and a linked page keeps its own
    /// resolution.
    #[cfg(unix)]
    #[test]
    fn a_displaced_page_keeps_the_link_guards() {
        let (dir, graph) = graph("displaced-links");
        let outside = dir.with_extension("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("Page.md"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, graph.root.join("linked")).unwrap();
        let under_link = graph.root.join("linked/Page.md");
        let link = graph.root.join("pages/escape.md");
        std::os::unix::fs::symlink(outside.join("Page.md"), &link).unwrap();
        PROBE_DISPLACED.with(|displaced| {
            *displaced.borrow_mut() = vec![
                (under_link.clone(), dir.join("$Extend/$Deleted/1")),
                (link.clone(), outside.join("Other.md")),
            ]
        });
        let folder_checked = graph.ensure_write_target(&under_link);
        let link_resolved =
            canonical_existing_ancestor(&graph.root, &link).map(|(_, resolved)| resolved);
        PROBE_DISPLACED.with(|displaced| displaced.borrow_mut().clear());
        assert!(folder_checked.is_err(), "a linked folder still escapes");
        assert_eq!(link_resolved.unwrap(), outside.join("Other.md"));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }

    /// A page `missing` names below the existing `pages/`: `pages/Page.md`
    /// (which exists) for none, `pages/New.md` for one, then one new folder
    /// per further name.
    fn page_missing(root: &Path, missing: usize) -> PathBuf {
        match missing {
            0 => root.join("pages/Page.md"),
            _ => (1..missing)
                .fold(root.join("pages"), |path, i| path.join(format!("n{i}")))
                .join("New.md"),
        }
    }

    /// A graph whose root lies several folders down, so a search that is not
    /// floored at the root would reach above it.
    fn deep_graph(tag: &str) -> (PathBuf, Graph) {
        let dir = crate::test_support::fresh_dir(&format!("tine-probe-{tag}-"));
        let root = dir.join("home/u/x/graph");
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::write(root.join("pages/Page.md"), "- before\n").unwrap();
        (dir, Graph::open(&root))
    }

    /// A save's write check, in `lstat`s: over an existing page 1, a new page
    /// in an existing folder 2, in one new folder 3, in three new folders 4,
    /// then logarithmic in the missing names (the walk from the leaf up took
    /// one per missing name and one more: 9 at 8, 33 at 32).
    #[test]
    fn a_missing_suffix_costs_logarithmic_lstats() {
        let (dir, graph) = deep_graph("suffix");
        let mut counts = Vec::new();
        for missing in [0usize, 1, 2, 4, 8, 32] {
            let target = page_missing(&graph.root, missing);
            let (_, before, _) = TARGET_PROBES.with(|counts| counts.get());
            graph.ensure_write_target(&target).unwrap();
            let (_, after, _) = TARGET_PROBES.with(|counts| counts.get());
            counts.push(after - before);
        }
        assert_eq!(counts, [1, 2, 3, 4, 5, 7]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A sandbox can deny `lstat` on folders above a graph (iOS, Android,
    /// SELinux). While the root exists the walks never ask them, so a save
    /// that creates up to two folders is accepted and its folders are not a
    /// managed alias.
    #[test]
    fn folders_above_the_root_are_never_probed() {
        let (dir, graph) = deep_graph("above-root");
        for above in graph.root.ancestors().skip(1) {
            fault(above.to_path_buf(), ProbeStep::Lstat, u32::MAX);
        }
        for missing in 0..=3 {
            let target = page_missing(&graph.root, missing);
            PROBE_LOG.with(|log| *log.borrow_mut() = Some(Vec::new()));
            let checked = graph.ensure_write_target(&target);
            let alias = path_uses_managed_alias(&graph.root, &target);
            let probed = PROBE_LOG.with(|log| log.borrow_mut().take()).unwrap();
            let above: Vec<_> = (probed.iter())
                .filter(|path| !path.starts_with(&graph.root))
                .collect();
            assert!(checked.is_ok(), "{missing} missing: {checked:?}");
            assert!(!alias, "{missing} missing");
            assert!(above.is_empty(), "{missing} missing: {above:?}");
        }
        clear();
        let _ = fs::remove_dir_all(&dir);
    }

    /// A missing root is walked past nearest-first, as the leaf-up walk did:
    /// the same probes, and the write is refused as outside the root.
    #[test]
    fn a_missing_root_is_walked_up_from_the_target() {
        let dir = crate::test_support::fresh_dir("tine-probe-missing-root-");
        let root = dir.join("graph");
        let target = root.join("pages/New.md");
        PROBE_LOG.with(|log| *log.borrow_mut() = Some(Vec::new()));
        let checked = checked_write_target(&root, &target, "fixture", None);
        let probed = PROBE_LOG.with(|log| log.borrow_mut().take()).unwrap();
        let error = checked.expect_err("the root does not exist");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{error}");
        let leaf_up: Vec<_> = target.ancestors().take(4).collect();
        assert_eq!(probed, leaf_up);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The parent fallback is for ordinary entries only: a link that cannot be
    /// resolved is still refused.
    #[cfg(unix)]
    #[test]
    fn an_unresolvable_link_is_still_refused() {
        let (dir, graph) = graph("unresolvable-link");
        let outside = dir.with_extension("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("foreign.md"), "x").unwrap();
        let link = graph.root.join("pages/escape.md");
        std::os::unix::fs::symlink(outside.join("foreign.md"), &link).unwrap();
        assert!(graph.ensure_write_target(&link).is_err());
        fault(link.clone(), ProbeStep::Canonical, u32::MAX);
        let checked = graph.ensure_write_target(&link);
        clear();
        let error = checked.expect_err("a link is never resolved through its folder");
        assert_eq!(
            error.kind(),
            io::ErrorKind::InvalidInput,
            "refused, not failed: {error}"
        );
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }
}
