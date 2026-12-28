//! Store page identity and validated OS path handoff.

use super::*;
use crate::model::WriteTarget;
use std::io;

/// The graph root's `.gitignore` or a conflict copy of it.
fn root_gitignore(path: &str) -> bool {
    tine_names::file_kind::sync_conflict_base(path).unwrap_or(path) == ".gitignore"
}

impl Store {
    /// Whether the page file `file` may carry a VCS anchor line (`<<<<<<< ` or
    /// `>>>>>>> ` at column 0), from state the store already holds (the launch
    /// pass reads every file once and the launch checkpoint carries the
    /// answer; saves and external changes refresh it with the revision they
    /// record). `false` means reading the file cannot find an anchor line in
    /// the bytes last observed; `true` means it may, or that the store cannot
    /// tell (the page is still loading or never cached: shadow journals, sync
    /// copies, unreadable or oversized files; or the store is closed), so the
    /// caller reads and scans. Touches no file. Cost O(1).
    pub fn may_carry_vcs_markers(&self, file: &FileId) -> bool {
        self.vcs_anchor_flag(file) != Some(false)
    }

    /// Test oracle: the tri-state behind [`Store::may_carry_vcs_markers`].
    /// `None` = not in the page cache (or closed), so only a read can tell.
    #[cfg(any(test, feature = "test-faults"))]
    pub fn vcs_anchor_state(&self, file: &FileId) -> Option<bool> {
        self.vcs_anchor_flag(file)
    }

    fn vcs_anchor_flag(&self, file: &FileId) -> Option<bool> {
        if self.is_closed() {
            return None;
        }
        self.graph
            .vcs_anchor_state(&self.graph.root.join(file.as_str()))
    }

    /// On a case-insensitive volume, an old route may reach a file through
    /// another case or normalization spelling. Canonicalization reveals the
    /// disk spelling; accept it only under the shared Unicode fold and as an
    /// eligible graph text file. The normal page path guard runs afterward.
    /// A spelling resolver only (for a read and a new host key): which page a
    /// path names is [`crate::model::Graph::identify`]'s (B1).
    /// Cost: two canonicalizations, no read.
    pub(crate) fn disk_spelling(&self, id: &PageId) -> Option<PageId> {
        let root = canonical_existing_path(&self.graph.root).ok()?;
        let actual = canonical_existing_path(&root.join(id.as_str())).ok()?;
        let spelling = tine_files::GraphPath::relative(&root, &actual)?.to_str()?;
        if spelling == id.as_str()
            || crate::model::entry_identity::fold_leaf(std::ffi::OsStr::new(spelling.as_ref()))
                != crate::model::entry_identity::fold_leaf(std::ffi::OsStr::new(id.as_str()))
            || !crate::model::graph_text_eligible(&root, &actual, &self.graph.current_config())
        {
            return None;
        }
        Some(PageId::from(spelling.into_owned()))
    }

    /// The one answer to "which entry occupies this move destination", for
    /// the rename planner and the transaction's no-replace move guard alike:
    /// `None` when no directory entry answers to `to`; otherwise the listed
    /// spelling of that entry. `to` is first checked the way the move guard
    /// checks it ([`Self::path_for_os_handoff`] and the write-target check),
    /// so an absolute, parent-relative or out-of-graph id, or one under an
    /// ancestor linked outside the graph, is refused before anything is
    /// probed. Then [`Self::occupant_at`] answers.
    /// Cost O(path components); see [`Self::occupant_at`] for the probe.
    pub fn move_occupant(&self, to: &FileId) -> Result<Option<FileId>, StoreError> {
        let path = self.path_for_os_handoff(to, false)?;
        self.write_target(to, &path).map_err(StoreError::from_io)?;
        let spelled = self.spelled_destination(to).map_err(StoreError::from_io)?;
        self.occupant_at(to, &spelled).map_err(StoreError::from_io)
    }

    /// [`Self::move_occupant`]'s probe of an already checked destination,
    /// `spelled` being [`Self::spelled_destination`] of `to`. A final symlink
    /// is its own entry and is never followed (discovery skips it; the guard
    /// treats it as occupied at the requested spelling). Only a regular entry
    /// may resolve to another listed spelling: on a case-folding volume
    /// `pages/B.md` reaches the listed `pages/b.md` ([`Self::disk_spelling`]).
    /// Cost: one `lstat`; two canonicalizations when a regular entry answers.
    pub(crate) fn occupant_at(
        &self,
        to: &FileId,
        spelled: &Path,
    ) -> std::io::Result<Option<FileId>> {
        match fs::symlink_metadata(spelled) {
            Err(error) if tine_files::atomic_file::names_nothing(&error) => Ok(None),
            Err(error) => Err(error),
            Ok(meta) if meta.file_type().is_symlink() => Ok(Some(to.clone())),
            Ok(_) => Ok(Some(
                self.as_page(to)
                    .and_then(|page| self.disk_spelling(&page))
                    .map_or_else(|| to.clone(), |page| page.file()),
            )),
        }
    }

    /// Check a file or a related path with [`Graph::write_target`].
    pub(crate) fn write_target(&self, file: &FileId, path: &Path) -> io::Result<WriteTarget> {
        self.graph.write_target(file, path)
    }

    /// `file`'s OS path with its parent resolved and its requested leaf kept,
    /// never a final symlink's target: a separately listed destination must
    /// remain occupied at its requested location. The caller has checked
    /// `file` ([`Self::path_for_os_handoff`]).
    pub(crate) fn spelled_destination(&self, file: &FileId) -> std::io::Result<PathBuf> {
        #[cfg(any(test, feature = "test-faults"))]
        crate::test_host_probes::resolving_destination();
        let candidate = self.graph.root.join(file.as_str());
        let parent = candidate.parent().unwrap();
        let (existing, resolved) =
            crate::model::canonical_existing_ancestor(&self.graph.root, parent)?;
        Ok(resolved
            .join(parent.strip_prefix(existing).unwrap())
            .join(candidate.file_name().unwrap()))
    }

    /// Type an eligible graph `.md`, `.markdown`, or `.org` file as a page id
    /// (case-insensitive extensions), including files
    /// outside the configured page and journal directories.
    /// Syncthing `.sync-conflict-` and Dropbox `(conflicted copy)` names,
    /// and invalid ids, return `None`; `page()` also refuses such ids. Use
    /// `read()` with their `FileId` to inspect raw conflict-copy bytes.
    /// No disk read or wait; cost O(path components).
    pub fn as_page(&self, file: &FileId) -> Option<PageId> {
        let config = self.graph.current_config();
        self.validate_file_with_config(file, &config).ok()?;
        let path = file.as_str();
        if !crate::model::graph_text_relative_eligible(path, &config) {
            return None;
        }
        Some(PageId::from(path))
    }

    /// The page `file` is by its path alone: its kind, and its day or folded
    /// name. Two paths with one answer are two files of one page, in whatever
    /// folder, letter case, format or spelling of the day. `None`: not a page
    /// file. A `title::` inside is not asked. No disk read; O(path).
    pub fn page_by_path(
        &self,
        file: &FileId,
    ) -> Option<(tine_names::PageKind, tine_names::identity::Identity)> {
        self.as_page(file)?;
        let entry = (self.graph).page_entry_by_path(&self.graph.root.join(file.as_str()))?;
        let format = self.graph.current_journal_format();
        let page = tine_names::identity::read(&tine_names::identity::subject(&entry), &format);
        Some((entry.kind, page.ok()?))
    }

    /// `file_id(Area::Graph, rel)`: an eligible graph-text file anywhere in
    /// the graph, named by its graph-relative path.
    pub(super) fn graph_text_file_id(&self, rel: &str) -> Result<FileId, StoreError> {
        if !crate::model::graph_text_relative_eligible(rel, &self.graph.current_config()) {
            return Err(StoreError::InvalidTarget(rel.into()));
        }
        let id = FileId::from(rel.to_owned());
        self.validate_file(&id)?;
        Ok(id)
    }

    /// Whether an `Area::Graph` scan lists (or descends into) `rel`: the same
    /// scope graph discovery reads, so a backup copies exactly the graph text.
    pub(super) fn graph_text_listed(&self, rel: &str, is_dir: bool) -> bool {
        let config = self.graph.current_config();
        if is_dir {
            crate::model::graph_text_directory_scannable(Path::new(""), Path::new(rel), &config)
        } else {
            crate::model::graph_text_relative_eligible(rel, &config)
        }
    }

    pub(crate) fn validate_file(&self, file: &FileId) -> Result<(), StoreError> {
        self.validate_file_with_config(file, &self.graph.current_config())
    }

    pub(super) fn validate_file_with_config(
        &self,
        file: &FileId,
        config: &tine_config::Config,
    ) -> Result<(), StoreError> {
        let path = file.as_str();
        if path.is_empty()
            || path.starts_with('/')
            || path.contains('\\')
            || path
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(StoreError::InvalidTarget(path.to_owned()));
        }
        // Raw file ids under pages/journals must not bypass the same configured
        // graph-text exclusion used by discovery and direct page reads.
        if tine_names::file_kind::is_graph_text_path(std::path::Path::new(path))
            && !crate::model::is_trash_rel(path)
            && crate::model::configured_hidden(path, config)
        {
            return Err(StoreError::InvalidTarget(path.to_owned()));
        }
        // D-20261026-GI: only this fixed graph-root non-page file, and its
        // conflict copies, join the existing areas, for autocommit's guarded
        // ignore-rule append and the git way out (ADR 0078 §4).
        if tine_config::layout::file_id_parts(&config.pages_dir, &config.journals_dir, path)
            .is_none()
            && !path.starts_with("assets/")
            && !path.starts_with("logseq/")
            && !crate::model::graph_text_relative_eligible(path, config)
            && !root_gitignore(path)
        {
            return Err(StoreError::InvalidTarget(path.to_owned()));
        }
        Ok(())
    }

    pub(super) fn area_root(&self, file: &FileId) -> Result<PathBuf, StoreError> {
        let path = file.as_str();
        let config = self.graph.current_config();
        self.validate_file_with_config(file, &config)?;
        let area = if let Some((journal, _)) =
            tine_config::layout::file_id_parts(&config.pages_dir, &config.journals_dir, path)
        {
            if journal {
                &config.journals_dir
            } else {
                &config.pages_dir
            }
        } else if root_gitignore(path) || crate::model::graph_text_relative_eligible(path, &config)
        {
            return Ok(self.graph.root.clone());
        } else {
            path.split('/').next().unwrap_or_default()
        };
        Ok(self.graph.root.join(area))
    }

    /// A validated OS path. `existing_regular_file` requires a live file in
    /// the graph-text scope or assets for an opener; it refuses meta, trash, and
    /// conflict-copy paths even if their files exist. A page source may follow
    /// an older graph layout's in-graph link between pages and journals.
    /// Otherwise a missing final file is allowed, with ancestors inside its area.
    /// Cost O(path components), independent of graph size. Refuses an escaped
    /// target; missing or unreadable existing files return their I/O error.
    pub fn path_for_os_handoff(
        &self,
        file: &FileId,
        existing_regular_file: bool,
    ) -> Result<PathBuf, StoreError> {
        if self.is_closed() {
            return Err(StoreError::Closed);
        }
        let area = self.area_root(file)?;
        let (area, candidate) = if let Some(rel) = file.as_str().strip_prefix("assets/") {
            let approved = self.graph.assets_path();
            let lexical = self.graph.root.join("assets");
            let live = match canonical_existing_path(&lexical) {
                Ok(path) => path,
                Err(error)
                    if error.kind() == std::io::ErrorKind::NotFound && approved == lexical =>
                {
                    lexical
                }
                Err(error) => return Err(StoreError::from_io(error)),
            };
            if live != approved {
                return Err(StoreError::InvalidTarget(file.as_str().to_owned()));
            }
            (approved.clone(), approved.join(rel))
        } else {
            (area, self.graph.root.join(file.as_str()))
        };
        if existing_regular_file {
            let target = canonical_existing_path(&candidate).map_err(StoreError::from_io)?;
            if !target.is_file() {
                return Err(if file.as_str().starts_with("assets/") {
                    StoreError::InvalidTarget(file.as_str().to_owned())
                } else {
                    StoreError::PageSource("page source is not a file".into())
                });
            }
            if file.as_str().starts_with("assets/") {
                let assets = canonical_existing_path(&self.graph.assets_path())
                    .map_err(StoreError::from_io)?;
                if !target.starts_with(&assets) {
                    return Err(StoreError::InvalidTarget(file.as_str().to_owned()));
                }
            } else {
                if self.as_page(file).is_none() {
                    return Err(StoreError::InvalidTarget(file.as_str().to_owned()));
                }
                let root =
                    canonical_existing_path(&self.graph.root).map_err(StoreError::from_io)?;
                if !target.starts_with(&root)
                    || !crate::model::graph_text_eligible(
                        &root,
                        &target,
                        &self.graph.current_config(),
                    )
                {
                    return Err(StoreError::PageSource(
                        "page source escapes graph text scope".into(),
                    ));
                }
            }
            return Ok(target);
        }
        let (area_canonical, area_missing) = match canonical_existing_path(&area) {
            Ok(path) => (path, false),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let root =
                    canonical_existing_path(&self.graph.root).map_err(StoreError::from_io)?;
                (
                    root.join(
                        area.strip_prefix(&self.graph.root)
                            .map_err(|_| StoreError::InvalidTarget(file.as_str().to_owned()))?,
                    ),
                    true,
                )
            }
            Err(error) => return Err(StoreError::from_io(error)),
        };
        let (existing, resolved) =
            crate::model::canonical_existing_ancestor(&self.graph.root, &candidate)
                .map_err(StoreError::from_io)?;
        if !candidate.starts_with(&area)
            || (!resolved.starts_with(&area_canonical)
                && !(area_missing && area_canonical.starts_with(&resolved)))
            || (self.as_page(file).is_some()
                && resolved.is_file()
                && !crate::model::graph_text_eligible(
                    &self.graph.root,
                    &resolved,
                    &self.graph.current_config(),
                ))
        {
            return Err(StoreError::InvalidTarget(file.as_str().to_owned()));
        }
        let suffix = candidate
            .strip_prefix(existing)
            .expect("candidate ancestor");
        if suffix.as_os_str().is_empty() {
            Ok(resolved)
        } else {
            Ok(resolved.join(suffix))
        }
    }
}
