//! Store-private restore capability fenced to `tine-pagehost` (`HostStore`).
//!
//! Holds the store writer lock (`Writing`, CN4), graph/asset directory bounds,
//! recorded graph-text scope, and restore publication baseline while keeping
//! `WriteTarget::below`, `model::atomic_write_new` (CN5), and parse/config
//! admission rules private to `tine-store`.

use std::io;
use std::path::Path;

use crate::host_seam::HostStore;
use crate::model::WriteTarget;
use crate::root_binding::BoundDirectory;
use crate::store::writing::Writing;
use crate::store::{Area, GraphRev, Store};

/// Bounded restore write session holding the store writer lock (CN4).
pub struct RestoreSession<'a> {
    store: &'a Store,
    _writing: Writing<'a>,
    initial_rev: GraphRev,
    graph_bound: BoundDirectory,
    assets_bound: BoundDirectory,
    scope: Option<tine_config::Config>,
    baseline: Option<crate::watch::RestoreBaseline>,
}

impl<'a> HostStore<'a> {
    /// Open one bounded restore session under the store writer lock, with the
    /// graph revision it starts from (also given with a refusal).
    pub fn begin_restore(
        &self,
        graph_text: Option<(&[String], bool)>,
    ) -> Result<(RestoreSession<'a>, GraphRev), (GraphRev, io::Error)> {
        let writing = self.0.writing();
        let initial_rev = self.0.changes.rev();
        if self.0.is_closed() {
            return Err((
                initial_rev,
                io::Error::new(io::ErrorKind::BrokenPipe, "store closed"),
            ));
        }
        let graph_bound = self.0.graph.bound_directory();
        let assets_bound = self.0.graph.assets_bound();
        if let Err(error) = graph_bound.check() {
            return Err((initial_rev, error));
        }
        // The recorded scope decides what a whole-graph restore may write and
        // retire, so a later `:hidden` edit cannot retire text it never saw.
        let scope = graph_text.map(|(hidden, failed_closed)| {
            self.0
                .graph
                .current_config()
                .with_recorded_hidden(hidden, failed_closed)
        });
        let session = RestoreSession {
            store: self.0,
            _writing: writing,
            initial_rev,
            graph_bound,
            assets_bound,
            scope,
            baseline: None,
        };
        Ok((session, initial_rev))
    }
}

impl RestoreSession<'_> {
    /// Admit one caller-supplied restore file before mutating disk.
    pub fn admit_file(&self, area: Area, rel: &str, bytes: &[u8]) -> io::Result<()> {
        let allowed = match area {
            Area::Pages | Area::Journals => {
                self.scope.is_none() && tine_names::file_kind::is_graph_text_path(Path::new(rel))
            }
            Area::Graph => self
                .scope
                .as_ref()
                .is_some_and(|scope| crate::model::graph_text_relative_eligible(rel, scope)),
            Area::Assets => {
                tine_names::file_kind::is_asset_sidecar_path(Path::new(rel))
                    && !tine_files::asset_watch::in_restore_recovery(Path::new(rel))
            }
            Area::Meta => rel == "config.edn",
            Area::Trash => false,
        };
        if !allowed || (area != Area::Graph && self.store.file_id(area, rel).is_err()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsafe restore file",
            ));
        }
        if area == Area::Meta {
            if bytes.len() as u64 > crate::model::PARSE_INPUT_MAX_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "config input too large",
                ));
            }
            crate::model::validate_parse_bytes_for_path(bytes, Path::new("config.edn"))?;
            let text = std::str::from_utf8(bytes)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            let config = tine_config::Config::parse(text);
            self.store.graph.require_configured_layout(&config)?;
            let current = self.store.graph.current_config();
            if config.pages_dir != current.pages_dir || config.journals_dir != current.journals_dir
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "restore config changes managed directories",
                ));
            }
        }
        Ok(())
    }

    /// Capture the pre-restore baseline and verify live managed paths and external assets.
    pub fn check_live(&mut self) -> Result<(), (&'static str, io::Error)> {
        self.baseline = Some(self.store.watch.restore_baseline());
        let root_path = &self.store.graph.root;
        let current = self.store.graph.current_config();
        for (label, path) in [
            (
                "unsafe live journals path",
                root_path.join(&current.journals_dir),
            ),
            ("unsafe live pages path", root_path.join(&current.pages_dir)),
            (
                "unsafe live config path",
                root_path.join("logseq/config.edn"),
            ),
        ] {
            if let Err(error) = self.graph_bound.write_target(&path) {
                return Err((label, error));
            }
        }
        let assets_path = self.store.graph.assets_path();
        if tine_files::path_identity::canonical_existing_path(&root_path.join("assets"))
            .ok()
            .as_ref()
            != Some(&assets_path)
        {
            return Err((
                "unsafe live assets path",
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "external assets directory changed",
                ),
            ));
        }
        Ok(())
    }

    /// Borrow the graph/assets directory bounds and whether assets live outside the graph root.
    pub fn bounds(&self) -> (&BoundDirectory, &BoundDirectory, bool) {
        (
            &self.graph_bound,
            &self.assets_bound,
            self.store.graph.assets_external(),
        )
    }

    /// Current configured `(pages_dir, journals_dir, trash_rel, asset_recovery_rel)` strings.
    pub fn layout(&self) -> (String, String, &'static str, &'static str) {
        let current = self.store.graph.current_config();
        (
            current.pages_dir.clone(),
            current.journals_dir.clone(),
            crate::model::TRASH_REL,
            tine_files::asset_watch::ASSET_RECOVERY,
        )
    }

    /// Whether `rel` (directory or file) falls in `area`'s retirement scope
    /// (recorded whole-graph scope for `Area::Graph`, excluding asset recovery
    /// roots for `Area::Assets`).
    pub fn in_scope(&self, area: Area, rel: &str, dir: bool) -> bool {
        let child = Path::new(rel);
        match area {
            Area::Assets => !tine_files::asset_watch::in_restore_recovery(child),
            Area::Graph => self.scope.as_ref().is_some_and(|scope| {
                if dir {
                    crate::model::graph_text_directory_scannable(Path::new(""), child, scope)
                } else {
                    crate::model::graph_text_eligible(Path::new(""), child, scope)
                }
            }),
            _ => true,
        }
    }

    /// Publish one new file under a bound root target with no-replace creation (CN5).
    pub fn write_new(&self, root_target: &WriteTarget, rel: &str, bytes: &[u8]) -> io::Result<()> {
        let target = root_target.below(rel);
        crate::model::atomic_write_new(&target, bytes)
    }

    /// Publish the restore's disk changes and revision under the held writer lock.
    pub fn finish(self, changed: bool, publish_unchanged: bool) -> GraphRev {
        if changed {
            self.store.graph.invalidate_cache();
        }
        if changed || publish_unchanged {
            if let Some(baseline) = &self.baseline {
                return self.store.watch.publish_restore(baseline);
            }
        }
        self.initial_rev
    }
}
