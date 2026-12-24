//! Full and path-hinted graph-text reconciliation, ordered with store publication.
use super::*;

/// An ephemeral directory observation, never a cache or persisted record.
struct PreparedWalk {
    began: Instant,
    observed: SystemTime,
    files: HashMap<PathBuf, Stamp>,
    errors: HashMap<PathBuf, String>,
    times: CollectTimes,
}

fn retain_unreadable_stamps<'a>(
    previous: impl Iterator<Item = (&'a PathBuf, &'a Stamp)>,
    now: &mut HashMap<PathBuf, Stamp>,
    errors: &HashMap<PathBuf, String>,
    incremental: bool,
) {
    if errors.is_empty() {
        return;
    }
    for (path, value) in previous {
        if path
            .ancestors()
            // An incremental self-error must not restore an exact removal.
            .skip(usize::from(incremental))
            .any(|ancestor| errors.contains_key(ancestor))
        {
            now.entry(path.clone()).or_insert_with(|| value.clone());
        }
    }
}

/// Storage spec §5.4 at Stamps depth, the one rule for "unchanged since its
/// last observation": `new` has `old`'s time and size and, outside a semantic
/// scan, its identity and change time, and `old` was not `racy` when observed
/// (a same-size write in its time granule could hide behind it). A retry
/// baseline (`retry_baseline`) never matches. The full diff decides by it, and
/// so does a read of a held page (`Store::page`, A-H1).
pub(crate) fn unchanged(old: &Stamp, new: &Stamp, racy: bool, scan_semantics: bool) -> bool {
    !racy
        && old.modified == new.modified
        && old.len == new.len
        && (scan_semantics || (old.identity == new.identity && old.changed == new.changed))
}

#[test]
fn empty_errors_do_not_visit_prior_stamps() {
    for size in [100, 1000] {
        let visits = std::cell::Cell::new(0);
        let path = PathBuf::from("pages/Page.md");
        let stamp = Stamp {
            modified: None,
            len: 0,
            identity: 0,
            changed: 0,
            rev: None,
        };
        let previous = (0..size).map(|_| {
            visits.set(visits.get() + 1);
            (&path, &stamp)
        });
        retain_unreadable_stamps(previous, &mut HashMap::new(), &HashMap::new(), true);
        assert_eq!(visits.get(), 0, "prior stamp visits at N={size}");
    }
}

impl Core {
    pub(crate) fn reconcile(
        &self,
        paths: Option<&HashSet<PathBuf>>,
        include_config: bool,
        scan_semantics: bool,
        trigger: DiffTrigger,
    ) -> Result<(), LoadError> {
        if paths.is_none() {
            return self.reconcile_full(include_config, scan_semantics, None, trigger, None);
        }
        let _writer = self.writer.lock().unwrap();
        self.reconcile_locked(paths, include_config, scan_semantics, trigger)
    }

    /// One watcher cycle; its publication carries `batch` for latency receipts.
    pub(super) fn reconcile_batch(
        &self,
        paths: Option<&HashSet<PathBuf>>,
        include_config: bool,
        batch: WatchBatch,
    ) -> Result<(), LoadError> {
        let trigger = if batch.poll {
            DiffTrigger::Poll
        } else {
            DiffTrigger::WatchEvent
        };
        if paths.is_none() {
            return self.reconcile_full(include_config, false, Some(batch), trigger, None);
        }
        let _writer = self.writer.lock().unwrap();
        self.reconcile_inner(paths, include_config, false, Some(batch), trigger)
    }

    /// Enumerate unchanged-config metadata outside the page/save writer. Config
    /// changes retain full enumeration and reparse under the writer; failed-load
    /// recovery uses the separate writer-ordered reconciliation entry point. A
    /// publication or cache change while collecting invalidates the observation:
    /// retry rather than replacing a newer own-write baseline with older metadata.
    pub(super) fn reconcile_full(
        &self,
        include_config: bool,
        scan_semantics: bool,
        batch: Option<WatchBatch>,
        trigger: DiffTrigger,
        completion: Option<&mut Observations>,
    ) -> Result<(), LoadError> {
        if include_config {
            let _writer = self.writer.lock().unwrap();
            #[cfg(any(test, feature = "test-faults"))]
            let locked_at = Instant::now();
            // An actual config change retains its existing full reparse protocol.
            // Otherwise this bounded check visits no page paths.
            self.reconcile_inner(Some(&HashSet::new()), true, scan_semantics, batch, trigger)?;
            #[cfg(any(test, feature = "test-faults"))]
            if matches!(trigger, DiffTrigger::Rebuild) {
                super::REBUILD_WRITER_TIME.with(|time| time.set(time.get() + locked_at.elapsed()));
            }
        }
        loop {
            if self.closed.load(Ordering::Acquire) {
                return Err(LoadError::Closed);
            }
            let generation = self.graph.cache_generation();
            let revision = self.changes.rev();
            let config = self.graph.current_config();
            let began = Instant::now();
            let observed = tine_base::clock::system_now();
            let (files, errors, times) = self.collect_full(&config);
            let prepared = PreparedWalk {
                began,
                observed,
                files,
                errors,
                times,
            };
            let _writer = self.writer.lock().unwrap();
            #[cfg(any(test, feature = "test-faults"))]
            let locked_at = Instant::now();
            if generation != self.graph.cache_generation() || revision != self.changes.rev() {
                continue;
            }
            let result = self.reconcile_prepared(
                None,
                false,
                scan_semantics,
                batch,
                trigger,
                None,
                Some(prepared),
                completion,
            );
            #[cfg(any(test, feature = "test-faults"))]
            if matches!(trigger, DiffTrigger::Rebuild) {
                super::REBUILD_WRITER_TIME.with(|time| time.set(time.get() + locked_at.elapsed()));
            }
            return result;
        }
    }

    // Caller holds writer through reconciliation and any recovery publication.
    pub(super) fn reconcile_locked(
        &self,
        paths: Option<&HashSet<PathBuf>>,
        include_config: bool,
        scan_semantics: bool,
        trigger: DiffTrigger,
    ) -> Result<(), LoadError> {
        self.reconcile_inner(paths, include_config, scan_semantics, None, trigger)
    }

    /// Times the cycle and records it when it was a full stat diff (a config
    /// change widens a path-scoped cycle into one, so that is known only
    /// after the body ran). Instants only: nothing is allocated per file.
    fn reconcile_inner(
        &self,
        paths: Option<&HashSet<PathBuf>>,
        include_config: bool,
        scan_semantics: bool,
        batch: Option<WatchBatch>,
        trigger: DiffTrigger,
    ) -> Result<(), LoadError> {
        self.reconcile_timed(
            paths,
            include_config,
            scan_semantics,
            batch,
            trigger,
            None,
            None,
        )
    }

    pub(super) fn reconcile_timed(
        &self,
        paths: Option<&HashSet<PathBuf>>,
        include_config: bool,
        scan_semantics: bool,
        batch: Option<WatchBatch>,
        trigger: DiffTrigger,
        deferred: Option<&mut Deferred>,
        completion: Option<&mut Observations>,
    ) -> Result<(), LoadError> {
        self.reconcile_prepared(
            paths,
            include_config,
            scan_semantics,
            batch,
            trigger,
            deferred,
            None,
            completion,
        )
    }

    fn reconcile_prepared(
        &self,
        paths: Option<&HashSet<PathBuf>>,
        include_config: bool,
        scan_semantics: bool,
        batch: Option<WatchBatch>,
        trigger: DiffTrigger,
        deferred: Option<&mut Deferred>,
        prepared: Option<PreparedWalk>,
        completion: Option<&mut Observations>,
    ) -> Result<(), LoadError> {
        let began = prepared
            .as_ref()
            .map_or_else(Instant::now, |walk| walk.began);
        let mut walk = CollectTimes::default();
        // A rebuild or a bytes refresh ignores the stamp shortcut: every
        // file is hashed.
        let force = matches!(trigger, DiffTrigger::Rebuild | DiffTrigger::Bytes);
        #[cfg(feature = "test-faults")]
        let _cycle = tine_base::cost_counters::watcher_cycle(trigger.token(), paths.is_none());
        let result = self.reconcile_walk(
            paths,
            include_config,
            scan_semantics,
            batch,
            force,
            &mut walk,
            deferred,
            prepared,
            completion,
        );
        if walk.full {
            self.graph
                .diag
                .diff(DiffStats::new(trigger, began.elapsed(), &walk));
        }
        result
    }

    fn reconcile_walk(
        &self,
        paths: Option<&HashSet<PathBuf>>,
        include_config: bool,
        scan_semantics: bool,
        batch: Option<WatchBatch>,
        force: bool,
        walk: &mut CollectTimes,
        deferred: Option<&mut Deferred>,
        prepared: Option<PreparedWalk>,
        completion: Option<&mut Observations>,
    ) -> Result<(), LoadError> {
        // §5.4: observation time of this cycle's stamps, taken before any is.
        let observed = prepared
            .as_ref()
            .map_or_else(tine_base::clock::system_now, |walk| walk.observed);
        if self.closed.load(Ordering::Acquire) {
            return Err(LoadError::Closed);
        }
        if !self.graph.root.is_dir() {
            return Err(LoadError::Failed {
                reason: "graph root is unavailable".into(),
            });
        }
        let change = if include_config {
            self.check_config(scan_semantics)?
        } else {
            None
        };
        let config_changed = change.is_some();
        let build_changed = change.as_ref().is_some_and(|c| c.build_changed);
        // A changed build key can change which files are graph text
        // (`:hidden`, page and journal directories), so it takes a full scan.
        let paths = if build_changed { None } else { paths };
        let mut snapshot = self.snapshot.lock().unwrap();
        let (mut now, mut unreadable) = if let Some(paths) = paths {
            (
                paths
                    .iter()
                    .filter(|path| {
                        if path.starts_with(self.graph.assets_path()) {
                            self.graph.ensure_asset_write_target(path).is_ok()
                        } else {
                            self.graph.ensure_write_target(path).is_ok()
                        }
                    })
                    .filter_map(|path| Stamp::of_path(path).map(|value| (path.clone(), value)))
                    .collect(),
                Some(self.unreadable_dirs.lock().unwrap().clone()),
            )
        } else {
            let (files, errors, times) = match prepared {
                Some(walk) => (walk.files, walk.errors, walk.times),
                None => self.collect_full(&self.graph.current_config()),
            };
            *walk = times;
            walk.full = true;
            (files, Some(errors))
        };
        #[cfg(test)]
        if snapshot.keys().any(|path| !now.contains_key(path)) {
            crate::store::pause_at_hook(&self.after_collect_pause);
        }
        if let Some(errors) = unreadable.as_ref() {
            retain_unreadable_stamps(snapshot.iter(), &mut now, errors, paths.is_some());
        }
        let mut racy = self.racy.lock().unwrap();
        let mut refusals = self.read_refusals.lock().unwrap();
        // A full listing reports directory errors afresh; unchanged file
        // refusals must survive it without being read or published again.
        for (path, refusal) in &*refusals {
            unreadable
                .as_mut()
                .unwrap()
                .insert(path.clone(), refusal.reason.clone());
        }
        // Stable paths need neither union allocation nor graph-wide sorting.
        // Copy their known revisions and sort only the paths requiring work.
        let names: HashSet<PathBuf> = if let Some(paths) = paths {
            paths.clone()
        } else {
            let mut names: HashSet<_> = now
                .iter_mut()
                .filter_map(|(path, new)| {
                    let old = snapshot.get(path);
                    let same = !force
                        && old.is_some_and(|old| {
                            unchanged(old, new, racy.contains(path), scan_semantics)
                        });
                    let refusal_moved = refusals
                        .get(path)
                        .is_some_and(|refusal| !refusal.stamp.same_metadata(new));
                    if same && !refusal_moved {
                        new.rev = old.unwrap().rev.clone();
                        None
                    } else {
                        Some(path.clone())
                    }
                })
                .collect();
            names.extend(
                snapshot
                    .keys()
                    .filter(|path| !now.contains_key(*path))
                    .cloned(),
            );
            // A new in-flux file has no committed baseline yet. A later full
            // scan must also clear its uncertainty if it disappears.
            names.extend(self.graph.unsettled_read_paths());
            // Failed first reads can have neither a page entry nor a committed
            // stamp. Their disappearance is still a change to the notice.
            names.extend(
                self.graph
                    .reported_unreadable_pages()
                    .iter()
                    .map(|(id, _)| self.graph.root.join(id.as_str()))
                    .chain(unreadable.as_ref().unwrap().keys().cloned())
                    .filter(|path| !now.contains_key(path)),
            );
            names
        };
        let mut names: Vec<_> = names.into_iter().collect();
        names.sort();
        let mut files = Vec::new();
        files.extend(change.map(|c| c.file));
        // A recovery hold can retire a row without changing the file. Its
        // owner's first publication is owed even on an unchanged disk stamp.
        let mut forwarded = if paths.is_none() {
            self.graph.unindexed_held_keys()
        } else {
            Vec::new()
        };
        let mut retired_errors = false;
        // One identity pass for the cycle (REVIEW-3a4 #6).
        let mut identities = crate::model::entry_identity::Memo::default();
        for path in names {
            let before = snapshot.get(&path);
            if before.is_some() && !now.contains_key(&path) {
                if let Some(value) = Stamp::of_path(&path) {
                    now.insert(path.clone(), value);
                }
            }
            if before.is_none() && !now.contains_key(&path) {
                self.graph.note_unsettled_read(&path, None);
                // Do not mistake an inaccessible ancestor for deletion. This
                // also rechecks a replacement arriving after the listing.
                if matches!(fs::symlink_metadata(&path), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
                {
                    retired_errors |= self.graph.forget_unreadable(&path);
                    unreadable.as_mut().unwrap().remove(&path);
                    refusals.remove(&path);
                    racy.remove(&path);
                }
                continue;
            }
            if !force
                && !build_changed
                && refusals.get(&path).is_some_and(|refusal| {
                    now.get(&path)
                        .is_some_and(|new| refusal.stamp.same_metadata(new))
                })
            {
                if let Some(new) = now.get_mut(&path) {
                    new.rev = refusals[&path].stamp.rev.clone();
                }
                continue;
            }
            let refused = refusals.remove(&path).is_some();
            if refused {
                unreadable.as_mut().unwrap().remove(&path);
            }
            let mut hash_error = None;
            if paths.is_none() {
                if let (Some(old), Some(new)) = (before, now.get_mut(&path)) {
                    let same = !force && unchanged(old, new, false, scan_semantics);
                    if same && !racy.contains(&path) && !refused {
                        new.rev = old.rev.clone();
                        continue;
                    }
                    let hashed = {
                        #[cfg(feature = "test-faults")]
                        let _cause = tine_base::cost_counters::watcher_read_cause(
                            if same && racy.contains(&path) {
                                tine_base::cost_counters::WatcherReadCause::RacyRehash
                            } else {
                                tine_base::cost_counters::WatcherReadCause::InitialHash
                            },
                        );
                        racy::hash_settled(&path, new)
                    };
                    if same && matches!(hashed, Ok(false)) && !refused {
                        // §5.4: a racy stamp cannot vouch for the bytes, so
                        // they were reread; it stops being racy once observed
                        // outside the window.
                        if !new.racy_at(observed) {
                            racy.remove(&path);
                        }
                        // A baseline entry recorded without a revision (a
                        // file the load pass did not read) only learns it.
                        if old.rev.is_none() || old.rev == new.rev {
                            if old.rev.is_none() && new.rev.is_none() {
                                racy.insert(path.clone());
                            }
                            continue;
                        }
                    }
                    hash_error = hashed.err();
                } else if let Some(new) = now.get_mut(&path) {
                    #[cfg(feature = "test-faults")]
                    let _cause = tine_base::cost_counters::watcher_read_cause(
                        tine_base::cost_counters::WatcherReadCause::InitialHash,
                    );
                    hash_error = racy::hash_settled(&path, new).err();
                }
            } else if let Some(new) = now.get_mut(&path) {
                #[cfg(feature = "test-faults")]
                let _cause = tine_base::cost_counters::watcher_read_cause(
                    tine_base::cost_counters::WatcherReadCause::InitialHash,
                );
                // Keep exact notifications on their existing one-stamp path:
                // sync_file_internal compares this hash with the bounded read.
                // Only a failed read needs the extra metadata observation below.
                match racy::hash_revision(&path) {
                    Ok(rev) => new.rev = Some(rev),
                    Err(error) => hash_error = Some(error),
                }
            }
            match now.get(&path) {
                Some(value) if value.rev.is_some() && value.racy_at(observed) => {
                    racy.insert(path.clone());
                }
                Some(value) if value.rev.is_some() => {
                    racy.remove(&path);
                }
                Some(_) => {}
                None => {
                    racy.remove(&path);
                }
            }
            let after = now.get(&path);
            let kind = match (before, after) {
                (None, Some(_)) => Some(ChangeKind::Created),
                (Some(_), None) => Some(ChangeKind::Removed),
                (Some(_), Some(_)) if refused || hash_error.is_some() => Some(ChangeKind::Modified),
                (Some(a), Some(b)) if a.rev != b.rev => Some(ChangeKind::Modified),
                (Some(a), Some(b)) if a.modified != b.modified => Some(ChangeKind::Touched),
                _ => None,
            };
            let Some(kind) = kind else {
                continue;
            };
            let Some(id) = self.file_id(&path) else {
                continue;
            };
            // STEP3 §5: the owner observes, indexes and publishes this read.
            // B1: a path of unknown identity against the held keys is never
            // installed from disk; each candidate's owner observes its page.
            let owners = match self.graph.held_identity_in(&mut identities, &path) {
                crate::model::entry_identity::Identity::Key(key) => vec![key],
                crate::model::entry_identity::Identity::Unknown { candidates, .. } => {
                    // Reread from disk when they release it (REVIEW-3a4 #3).
                    self.graph.note_withheld(&candidates, &path);
                    candidates
                }
                _ => Vec::new(),
            };
            if !owners.is_empty() {
                self.graph.note_unsettled_read(&path, None);
                forwarded.extend(owners);
                retry_baseline(&mut now, &path, before);
                continue;
            }
            if tine_names::file_kind::path_is_sync_conflict(&path) {
                // Conflict copies are in the file feed so the window adapter can
                // refresh the conflicts panel, but never enter the page cache.
            } else if matches!(kind, ChangeKind::Removed) {
                self.graph.note_unsettled_read(&path, None);
                unreadable.as_mut().unwrap().remove(&path);
                self.graph.forget_file_internal(&path);
            } else if matches!(kind, ChangeKind::Touched) {
                self.graph.note_unsettled_read(&path, None);
                unreadable.as_mut().unwrap().remove(&path);
                self.graph
                    .observe_page_mtime(&path, after.and_then(|value| value.modified));
            } else {
                let observed_rev = after.and_then(|value| value.rev.clone());
                #[cfg(test)]
                let observed_rev = if self.force_mismatched_rev_once.swap(false, Ordering::AcqRel) {
                    Some(FileRev::from_bytes(b"injected mismatched hash"))
                } else {
                    observed_rev
                };
                let result = match observed_rev.as_ref() {
                    Some(expected) => self.graph.sync_file_internal(&path, Some(expected)),
                    None => SyncFileResult::ReadFailed(
                        hash_error.unwrap_or_else(|| std::io::Error::other("file hash failed")),
                    ),
                };
                match result {
                    SyncFileResult::Reconciled(rev, ..) => {
                        self.graph.note_unsettled_read(&path, None);
                        debug_assert_eq!(Some(&rev), observed_rev.as_ref());
                        unreadable.as_mut().unwrap().remove(&path);
                    }
                    SyncFileResult::ChangedDuringRead => {
                        self.graph
                            .note_unsettled_read(&path, Some("file changed during read".into()));
                        unreadable.as_mut().unwrap().remove(&path);
                        self.retry_read_later();
                        retry_baseline(&mut now, &path, before);
                        continue;
                    }
                    SyncFileResult::ReadFailed(error) => {
                        let error = tine_base::io_error::IoError::from(error);
                        let value = after.unwrap();
                        // A delivered partial UTF-8 sequence or a permission
                        // change during the read is still in flux. Use §5.4's
                        // existing settling window, and re-stat before treating
                        // any error as belonging to this observation.
                        let settled = !value.racy_at(observed)
                            && Stamp::of_path(&path)
                                .is_some_and(|fresh| fresh.same_metadata(value));
                        // Access can recover without a stamp change (Windows
                        // ACLs, mobile scopes, minifilters). Retry its cheap
                        // failed open on the normal event/poll cadence.
                        let terminal = error.kind() == std::io::ErrorKind::InvalidData;
                        if settled {
                            self.graph.note_unsettled_read(&path, None);
                            if let Some(error) = crate::model::unreadable_error(
                                error.clone(),
                                "Tine unreadable file producer=watch-read",
                            ) {
                                unreadable
                                    .as_mut()
                                    .unwrap()
                                    .insert(path.clone(), error.to_string());
                            }
                        } else {
                            self.graph
                                .note_unsettled_read(&path, Some(error.to_string()));
                            unreadable.as_mut().unwrap().remove(&path);
                        }
                        if settled && terminal {
                            refusals.insert(
                                path.clone(),
                                ReadRefusal {
                                    stamp: value.clone(),
                                    reason: error.to_string(),
                                },
                            );
                            racy.remove(&path);
                        } else {
                            if !settled {
                                self.retry_read_later();
                            }
                            retry_baseline(&mut now, &path, before);
                        }
                        continue;
                    }
                    SyncFileResult::Excluded => {
                        self.graph.note_unsettled_read(&path, None);
                        unreadable.as_mut().unwrap().remove(&path);
                    }
                }
            }
            files.push((id, kind, after.and_then(|value| value.rev.clone())));
        }
        if paths.is_none() {
            racy.retain(|path| now.contains_key(path));
            *snapshot = now;
        } else {
            for path in paths.unwrap() {
                if let Some(value) = now.get(path) {
                    snapshot.insert(path.clone(), value.clone());
                } else {
                    snapshot.remove(path);
                }
            }
        }
        let unreadable_changed = if let Some(errors) = unreadable {
            let mut previous = self.unreadable_dirs.lock().unwrap();
            let changed = *previous != errors;
            if changed {
                self.graph
                    .replace_unreadable_walk_errors(&previous, &errors);
                *previous = errors;
            }
            changed
        } else {
            false
        };
        let unreadable_changed = unreadable_changed || retired_errors;
        drop(racy);
        drop(refusals);
        drop(snapshot);
        if !forwarded.is_empty() {
            if let Some(forward) = self.forward.lock().unwrap().as_ref() {
                let done = completion.map(|wait| {
                    wait.count += forwarded.len();
                    wait.done.clone()
                });
                forward(forwarded, done);
            }
        }
        walk.changed = files.len() as u64;
        if let Some(deferred) = deferred {
            // The launch diff: its findings ride the Ready publication.
            deferred.files.extend(files);
            deferred.config_changed |= config_changed;
        } else if !config_changed && self.changes.first_view_pending(&self.load) {
            // Before the first complete view (a hold released while the
            // graph loads), the observation waits for it as an own save does
            // (`store/first_view.rs`, card hB0p3s): capturing a view now
            // would build the whole graph here, under the writer. The page
            // already reads from its file; the launch pass takes the row in.
            if !files.is_empty() || unreadable_changed {
                self.changes
                    .defer_publication(Origin::External, files, HashSet::new(), None);
            }
        } else if !files.is_empty() || config_changed || unreadable_changed {
            self.changes
                .publish_watched(Origin::External, files, config_changed, || {}, batch);
        }
        Ok(())
    }

    /// Notify mode retries in-flux reads without waiting for another OS event.
    /// Settled I/O failures use the normal event/poll cadence. Keep the
    /// existing racy follow-up deadline when one is pending.
    fn retry_read_later(&self) {
        self.follow_up
            .lock()
            .unwrap()
            .get_or_insert_with(|| Instant::now() + RACY_FOLLOW_UP);
    }

    fn collect_full(
        &self,
        config: &tine_config::Config,
    ) -> (
        HashMap<PathBuf, Stamp>,
        HashMap<PathBuf, String>,
        CollectTimes,
    ) {
        let found = collect_with_errors(&self.graph.root, config);
        #[cfg(any(test, feature = "test-faults"))]
        crate::store::pause_at_hook(&self.full_walk_pause);
        #[cfg(test)]
        if self.writer.try_lock().is_err() {
            self.full_walk_locked_files
                .fetch_add(found.0.len(), Ordering::Relaxed);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tine_names::PageKind;

    #[cfg(unix)]
    fn unreadable_without_a_page_entry(exact_notification: bool, repair: bool) {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        fs::create_dir(dir.path().join("journals")).unwrap();
        let path = dir.path().join("journals/2026_10_26.md");
        fs::write(&path, "- day\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&path).is_ok() {
            eprintln!("permission probe skipped: process bypasses access controls");
            return;
        }
        let store = crate::Store::open(
            dir.path(),
            crate::OpenOptions {
                watch: crate::WatchMode::Poll,
                ..Default::default()
            },
        )
        .unwrap()
        .0;
        store.view(crate::Purpose::Lookup).unwrap();
        store.watch.stop_background_for_test();
        assert_eq!(store.whole_graph().unwrap().unreadable_files().len(), 1);
        if repair {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
        if exact_notification {
            store
                .watch
                .core_for_load()
                .reconcile(
                    Some(&HashSet::from([path])),
                    false,
                    false,
                    DiffTrigger::Test,
                )
                .unwrap();
        } else {
            store.refresh(crate::Depth::Stamps).unwrap();
        }
        let view = store.whole_graph().unwrap();
        assert!(
            view.unreadable_files().is_empty(),
            "{:?}",
            view.unreadable_files()
        );
        if repair {
            assert_eq!(
                store
                    .page(&PageId::from("journals/2026_10_26.md"))
                    .unwrap()
                    .doc
                    .blocks[0]
                    .raw,
                "day"
            );
        }
        store.close();
    }

    #[cfg(unix)]
    #[test]
    fn stamps_retires_a_deleted_unreadable_file_without_a_page_entry() {
        unreadable_without_a_page_entry(false, false);
    }

    #[cfg(unix)]
    #[test]
    fn notification_retires_a_deleted_unreadable_file_without_a_page_entry() {
        unreadable_without_a_page_entry(true, false);
    }

    #[cfg(unix)]
    #[test]
    fn stamps_clears_a_repaired_unreadable_file_without_a_page_entry() {
        unreadable_without_a_page_entry(false, true);
    }

    #[cfg(unix)]
    #[test]
    fn notification_clears_a_repaired_unreadable_file_without_a_page_entry() {
        unreadable_without_a_page_entry(true, true);
    }

    fn open() -> (tempfile::TempDir, Arc<crate::Store>) {
        // The store keys watcher state by its canonical root, as the watcher's
        // own events are. On a Windows runner the temp dir is an 8.3 spelling
        // (`C:\Users\RUNNER~1\...`) and the canonical root a `\\?\` long
        // name, so path lookups (snapshot, refusals, hints, injected faults)
        // must start from the canonical temp dir.
        let dir = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        fs::create_dir(dir.path().join("pages")).unwrap();
        fs::create_dir(dir.path().join("logseq")).unwrap();
        fs::write(dir.path().join("logseq/config.edn"), "{}\n").unwrap();
        for n in 0..20 {
            let path = dir.path().join(format!("pages/P{n}.md"));
            fs::write(&path, "- original\n").unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(tine_base::clock::system_now() - Duration::from_secs(3600))
                .unwrap();
        }
        let store = Arc::new(
            crate::Store::open(dir.path(), Default::default())
                .unwrap()
                .0,
        );
        store.whole_graph().unwrap();
        (dir, store)
    }

    fn read_failure_is_retained_until_repair(break_file: impl Fn(&Path), repair: impl Fn(&Path)) {
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/P0.md");
        let file = fs::File::options().write(true).open(&path).unwrap();
        break_file(&path);
        file.set_modified(tine_base::clock::system_now() - Duration::from_secs(3600))
            .unwrap();
        racy::HASH_ATTEMPTS.with(|count| count.set(0));
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert_eq!(racy::HASH_ATTEMPTS.with(|count| count.get()), 1);
        let view = store.whole_graph().unwrap();
        let errors = view.unreadable_files();
        assert!(
            errors
                .iter()
                .any(|(id, reason)| { id.as_str() == "pages/P0.md" && !reason.is_empty() }),
            "a settled refusal must name the file and reason: {errors:?}"
        );
        let generation = store.graph.cache_generation();
        let changes = store.subscribe();
        // Both a poll and a duplicate notification must preserve the refusal's
        // real stamp, rather than invalidate the baseline to force another read.
        for paths in [None, Some(HashSet::from([path.clone()])), None] {
            core.reconcile(paths.as_ref(), false, false, DiffTrigger::Test)
                .unwrap();
            assert!(
                core.snapshot.lock().unwrap()[&path].same_metadata(&Stamp::of_path(&path).unwrap()),
                "terminal failure was queued for another read"
            );
            assert_eq!(store.graph.cache_generation(), generation);
            assert!(changes.try_recv().unwrap().is_none());
            assert_eq!(
                racy::HASH_ATTEMPTS.with(|count| count.get()),
                1,
                "unchanged terminal file was read again"
            );
        }
        // A metadata-only touch must retry even if the bytes/revision still
        // match the previous refused observation (including denied opens).
        file.set_modified(tine_base::clock::system_now() - Duration::from_secs(7200))
            .unwrap();
        core.reconcile(None, false, true, DiffTrigger::Test)
            .unwrap();
        assert_eq!(racy::HASH_ATTEMPTS.with(|count| count.get()), 2);
        repair(&path);
        fs::write(&path, "- repaired\n").unwrap();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(!store
            .whole_graph()
            .unwrap()
            .unreadable_files()
            .iter()
            .any(|(id, _)| id.as_str() == "pages/P0.md"));
        assert_eq!(
            store.page(&PageId::from("pages/P0.md")).unwrap().doc.blocks[0].raw,
            "repaired"
        );
        store.close();
    }

    #[test]
    fn gh543_r1_settled_io_failure_does_not_renew_full_walks() {
        for kind in [
            std::io::ErrorKind::Other,
            std::io::ErrorKind::UnexpectedEof,
            std::io::ErrorKind::Interrupted,
        ] {
            let (dir, store) = open();
            store.watch.stop_background_for_test();
            let core = store.watch.core_for_load();
            *core.follow_up.lock().unwrap() = None;
            let path = dir.path().join("pages/P0.md");
            fs::write(&path, "- unavailable cloud delivery\n").unwrap();
            age(&path);
            let _fault = OpenFailure::new(&path, kind);
            let walks = store.graph.diag.snapshot("ready")["fullDiffs"]["total"]
                .as_u64()
                .unwrap();
            core.reconcile(None, false, false, DiffTrigger::Test)
                .unwrap();
            let generation = store.graph.cache_generation();
            let changes = store.subscribe();
            // Advance pending deadlines without sleeping: the real watcher entry
            // point must perform no follow-up walks for this settled failure.
            for _ in 0..3 {
                if let Some(at) = core.follow_up.lock().unwrap().as_mut() {
                    *at = Instant::now();
                }
                core.follow_up_if_due();
            }
            assert_eq!(
                store.graph.diag.snapshot("ready")["fullDiffs"]["total"]
                    .as_u64()
                    .unwrap()
                    - walks,
                1,
                "a settled failure must not self-renew full directory walks"
            );
            assert!(core.follow_up.lock().unwrap().is_none());
            assert_eq!(store.graph.cache_generation(), generation);
            assert!(changes.try_recv().unwrap().is_none());
            // A normal later poll still retries and retains the refusal quietly.
            racy::HASH_ATTEMPTS.with(|count| count.set(0));
            core.reconcile(None, false, false, DiffTrigger::Test)
                .unwrap();
            assert_eq!(racy::HASH_ATTEMPTS.with(|count| count.get()), 1);
            assert_eq!(store.graph.cache_generation(), generation);
            assert!(changes.try_recv().unwrap().is_none());
            store.close();
        }
    }

    struct OpenFailure;

    impl OpenFailure {
        fn new(path: &Path, kind: std::io::ErrorKind) -> Self {
            racy::HASH_OPEN_ERROR.with(|fault| *fault.borrow_mut() = Some((path.into(), kind)));
            Self
        }
    }

    impl Drop for OpenFailure {
        fn drop(&mut self) {
            racy::HASH_OPEN_ERROR.with(|fault| *fault.borrow_mut() = None);
        }
    }

    fn age(path: &Path) {
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(tine_base::clock::system_now() - Duration::from_secs(3600))
            .unwrap();
    }

    /// GH #1033: on a WSL folder the stamp a save takes before its read-back
    /// differs from every later one. The watcher reads the saved page once
    /// more, then trusts it: no change is reported and no cycle rereads it.
    #[cfg(unix)]
    #[test]
    fn a_save_whose_first_stamp_is_never_seen_again_is_reread_once() {
        tine_files::stamp::windows_stamps::enable(true);
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/P0.md");
        let cycle = || {
            let before = racy::HASH_ATTEMPTS.with(|count| count.get());
            core.reconcile(None, false, false, DiffTrigger::Test)
                .unwrap();
            racy::HASH_ATTEMPTS.with(|count| count.get()) - before
        };
        cycle();
        let temp = dir.path().join("pages/.P0.tmp");
        fs::write(&temp, "- saved\n").unwrap();
        age(&temp);
        fs::rename(&temp, &path).unwrap();
        let rev = Some(FileRev::from_bytes(b"- saved\n"));
        let handle = fs::File::open(&path).unwrap();
        let first = Stamp::from_metadata(&handle.metadata().unwrap())
            .unwrap()
            .with_rev(rev.clone());
        assert!(!Stamp::of_path(&path).unwrap().same_metadata(&first));
        let id = core.file_id(&path).unwrap();
        let hashes = crate::watch::STAMP_HASHES.with(|count| count.get());
        let raced = core.note_own(&[(id.clone(), rev)], &HashMap::from([(id, first)]));
        assert!(raced.is_empty());
        assert_eq!(
            crate::watch::STAMP_HASHES.with(|count| count.get()) - hashes,
            1
        );
        assert_eq!([cycle(), cycle(), cycle()], [0; 3]);
        store.close();
    }

    #[test]
    fn stamps_retries_an_unchanged_denied_open_but_not_invalid_content() {
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/P0.md");
        let original = Stamp::of_path(&path).unwrap();
        let paths = HashSet::from([path.clone()]);
        let fault = OpenFailure::new(&path, std::io::ErrorKind::PermissionDenied);
        core.reconcile(Some(&paths), false, false, DiffTrigger::Test)
            .unwrap();
        assert!(!store.whole_graph().unwrap().unreadable_files().is_empty());
        drop(fault);
        assert!(Stamp::of_path(&path).unwrap().same_metadata(&original));
        store.refresh(crate::Depth::Stamps).unwrap();
        assert!(
            store.whole_graph().unwrap().unreadable_files().is_empty(),
            "stamps skipped an access repair"
        );
        fs::write(&path, b"\xff").unwrap();
        age(&path);
        store.refresh(crate::Depth::Stamps).unwrap();
        racy::HASH_ATTEMPTS.with(|count| count.set(0));
        for _ in 0..3 {
            store.refresh(crate::Depth::Stamps).unwrap();
        }
        assert_eq!(
            racy::HASH_ATTEMPTS.with(|count| count.get()),
            0,
            "stamps reread invalid content"
        );
        store.close();
    }

    #[test]
    fn a_panicking_promoted_journal_leaves_other_pages_usable() {
        // The watcher hints below must name the store's canonical paths, as its
        // own events do: see `open`.
        let dir = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        fs::create_dir(dir.path().join("pages")).unwrap();
        fs::write(dir.path().join("pages/P1.md"), "- original\n").unwrap();
        fs::create_dir(dir.path().join("journals")).unwrap();
        let winner = dir.path().join("journals/2026-10-02.md");
        let loser = dir.path().join("journals/2026_10_02.md");
        fs::write(&winner, "- winning journal [[P1]]\n").unwrap();
        fs::write(
            &loser,
            format!(
                "- {}\n",
                crate::model::TEST_EXTERNAL_SYNC_PARSE_PANIC_SENTINEL
            ),
        )
        .unwrap();
        let store = crate::Store::open(dir.path(), Default::default())
            .unwrap()
            .0;
        store.view(crate::Purpose::Lookup).unwrap();
        store.watch.stop_background_for_test();
        // Losing files are parsed for physical safety now. Their parse errors
        // remain isolated when the file later becomes the opening claimant.
        assert_eq!(store.whole_graph().unwrap().unreadable_files().len(), 1);
        fs::remove_file(&winner).unwrap();
        store.refresh(crate::Depth::Bytes).unwrap();
        let view = store.whole_graph().unwrap();
        let unreadable: Vec<_> = view
            .unreadable_files()
            .iter()
            .map(|(id, _)| id.clone())
            .collect();
        assert_eq!(
            unreadable,
            [tine_names::FileId::from(
                "journals/2026_10_02.md".to_owned()
            )]
        );
        assert!(view.explicit_referrers(&["P1".into()]).is_empty());
        assert_eq!(
            store.page(&PageId::from("pages/P1.md")).unwrap().doc.blocks[0].raw,
            "original"
        );
        // The next writer operation must remain usable, too.
        fs::write(dir.path().join("pages/P1.md"), "- unrelated repair\n").unwrap();
        store.refresh(crate::Depth::Bytes).unwrap();
        assert_eq!(
            store.page(&PageId::from("pages/P1.md")).unwrap().doc.blocks[0].raw,
            "unrelated repair"
        );
        let fresh = crate::Store::open(dir.path(), Default::default())
            .unwrap()
            .0;
        let cold = fresh.view(crate::Purpose::Lookup).unwrap();
        let cold_unreadable: Vec<_> = cold
            .unreadable_files()
            .iter()
            .map(|(id, _)| id.clone())
            .collect();
        assert_eq!(unreadable, cold_unreadable);
        assert!(cold.explicit_referrers(&["P1".into()]).is_empty());
        fresh.close();
        // Deleting the failed journal retires its record, as a fresh start has none.
        // Both the watcher's path-hinted reconcile and a full refresh.
        fs::remove_file(&loser).unwrap();
        let core = store.watch.core_for_load();
        core.reconcile(
            Some(&HashSet::from([loser.clone()])),
            false,
            false,
            DiffTrigger::Test,
        )
        .unwrap();
        let view = store.whole_graph().unwrap();
        assert!(
            view.unreadable_files().is_empty(),
            "{:?}",
            view.unreadable_files()
        );
        assert!(store.referenced_assets().is_ok());
        store.refresh(crate::Depth::Bytes).unwrap();
        assert!(store.whole_graph().unwrap().unreadable_files().is_empty());
        store.close();
    }

    #[test]
    fn gh543_r1_permission_only_repair_with_identical_stamp_recovers() {
        // Models Windows ACL/minifilter and mobile security-scope repairs:
        // availability changes while every metadata field stays identical.
        for hinted in [false, true] {
            let (dir, store) = open();
            store.watch.stop_background_for_test();
            let core = store.watch.core_for_load();
            let path = dir.path().join("pages/P0.md");
            fs::write(&path, "- delivered before access was denied\n").unwrap();
            age(&path);
            let original = Stamp::of_path(&path).unwrap();
            let fault = OpenFailure::new(&path, std::io::ErrorKind::PermissionDenied);
            core.reconcile(None, false, false, DiffTrigger::Test)
                .unwrap();
            let generation = store.graph.cache_generation();
            let changes = store.subscribe();
            racy::HASH_ATTEMPTS.with(|count| count.set(0));
            let paths = hinted.then(|| HashSet::from([path.clone()]));
            core.reconcile(paths.as_ref(), false, false, DiffTrigger::Test)
                .unwrap();
            assert_eq!(
                racy::HASH_ATTEMPTS.with(|count| count.get()),
                1,
                "an unchanged access failure must retry its open on the next cycle"
            );
            assert_eq!(store.graph.cache_generation(), generation);
            assert!(changes.try_recv().unwrap().is_none());
            drop(fault);
            assert!(Stamp::of_path(&path).unwrap().same_metadata(&original));
            core.reconcile(paths.as_ref(), false, false, DiffTrigger::Test)
                .unwrap();
            assert!(store.whole_graph().unwrap().unreadable_files().is_empty());
            assert_eq!(
                store.page(&PageId::from("pages/P0.md")).unwrap().doc.blocks[0].raw,
                "delivered before access was denied"
            );
            store.close();
        }
    }

    #[test]
    fn gh543_r1_full_walk_file_error_keeps_the_last_good_page() {
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/P0.md");
        let (mut files, mut errors, times) = core.collect_full(&store.graph.current_config());
        files.remove(&path);
        errors.insert(path.clone(), "injected file_type/lstat failure".into());
        // Make the fallback path stat unavailable as it is for EACCES/ESTALE;
        // the prepared walk's explicit file error must retain its baseline.
        fs::rename(&path, dir.path().join("inaccessible.md")).unwrap();
        {
            let _writer = core.writer.lock().unwrap();
            core.reconcile_prepared(
                None,
                false,
                false,
                None,
                DiffTrigger::Test,
                None,
                Some(PreparedWalk {
                    began: Instant::now(),
                    observed: tine_base::clock::system_now(),
                    files,
                    errors,
                    times,
                }),
                None,
            )
            .unwrap();
        }
        let view = store.whole_graph().unwrap();
        assert!(
            (view.resolve(&tine_names::persisted("P0", PageKind::Page))).is_existing(),
            "a failed file observation must retain its last good page"
        );
        assert!(view
            .unreadable_files()
            .iter()
            .any(|(id, _)| id.as_str() == "pages/P0.md"));
        assert!(core.snapshot.lock().unwrap().contains_key(&path));
        store.close();
    }

    #[test]
    fn gh543_a_short_read_during_delivery_is_quiet_and_recovered() {
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/P0.md");
        fs::write(&path, "- a settled file replaced during its read\n").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(tine_base::clock::system_now() - Duration::from_secs(3600))
            .unwrap();
        let delivering = path.clone();
        crate::model::READ_PARSE_BYTES_HOOK.with(|hook| {
            *hook.borrow_mut() = Some(Box::new(move || {
                fs::write(delivering, b"- partial \xf0").unwrap()
            }));
        });
        let changes = store.subscribe();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(store.whole_graph().unwrap().unreadable_files().is_empty());
        assert!(changes.try_recv().unwrap().is_none());
        fs::write(&path, "- finished delivery\n").unwrap();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert_eq!(
            store.page(&PageId::from("pages/P0.md")).unwrap().doc.blocks[0].raw,
            "finished delivery"
        );
        store.close();
    }

    #[test]
    fn gh543_revision_changed_during_read_is_already_quiet_and_retried() {
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/P0.md");
        fs::write(&path, "- changed between hash and read\n").unwrap();
        core.force_mismatched_rev_once
            .store(true, Ordering::Release);
        let changes = store.subscribe();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(store.whole_graph().unwrap().unreadable_files().is_empty());
        assert!(changes.try_recv().unwrap().is_none());
        assert!(
            core.follow_up.lock().unwrap().is_some(),
            "notify mode needs a retry without another event"
        );
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert_eq!(
            store.page(&PageId::from("pages/P0.md")).unwrap().doc.blocks[0].raw,
            "changed between hash and read"
        );
        store.close();
    }

    #[test]
    fn gh543_partial_utf8_retries_quietly_then_reports_when_settled() {
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/P0.md");
        fs::write(&path, b"- partial \xf0\x9f").unwrap();
        core.reconcile(
            Some(&HashSet::from([path.clone()])),
            false,
            false,
            DiffTrigger::Test,
        )
        .unwrap();
        assert!(store.whole_graph().unwrap().unreadable_files().is_empty());
        assert!(core.follow_up.lock().unwrap().is_some());
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(tine_base::clock::system_now() - Duration::from_secs(3600))
            .unwrap();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(store
            .whole_graph()
            .unwrap()
            .unreadable_files()
            .iter()
            .any(|(id, reason)| id.as_str() == "pages/P0.md" && reason.contains("UTF-8")));
        fs::write(&path, "- complete 🐈\n").unwrap();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(store.whole_graph().unwrap().unreadable_files().is_empty());
        store.close();
    }

    #[test]
    fn gh543_quiet_uncertainty_still_guards_asset_trash_and_clears_after_removal() {
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/New.md");
        fs::write(&path, b"- ![](../assets/kept.png) \xf0").unwrap();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(store.whole_graph().unwrap().unreadable_files().is_empty());
        assert!(store
            .graph
            .unreadable_pages()
            .iter()
            .any(|(id, _)| id.as_str() == "pages/New.md"));
        assert!(
            store.referenced_assets().is_err(),
            "a quiet retry must not authorize orphan trash"
        );
        fs::remove_file(&path).unwrap();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(store.graph.unreadable_pages().is_empty());
        assert!(store.referenced_assets().is_ok());
        store.close();
    }

    #[test]
    fn gh543_oversize_read_stops_until_the_file_changes() {
        read_failure_is_retained_until_repair(
            |path| {
                fs::File::options()
                    .write(true)
                    .open(path)
                    .unwrap()
                    .set_len(crate::model::PARSE_INPUT_MAX_BYTES + 1)
                    .unwrap();
            },
            |_| {},
        );
    }

    #[test]
    fn gh543_invalid_utf8_read_stops_until_the_file_changes() {
        read_failure_is_retained_until_repair(
            |path| {
                fs::write(path, b"\xff\xfe").unwrap();
            },
            |_| {},
        );
    }

    #[test]
    fn gh543_removing_a_refused_file_clears_its_notice_incrementally() {
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/P0.md");
        fs::write(&path, b"\xff").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(tine_base::clock::system_now() - Duration::from_secs(3600))
            .unwrap();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(!store.whole_graph().unwrap().unreadable_files().is_empty());
        fs::remove_file(&path).unwrap();
        core.reconcile(
            Some(&HashSet::from([path.clone()])),
            false,
            false,
            DiffTrigger::Test,
        )
        .unwrap();
        assert!(store.whole_graph().unwrap().unreadable_files().is_empty());
        assert!(!core.read_refusals.lock().unwrap().contains_key(&path));
        assert!(!core.snapshot.lock().unwrap().contains_key(&path));
        store.close();
    }

    #[test]
    fn gh543_explicit_byte_refresh_retries_an_unchanged_refusal() {
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/P0.md");
        fs::write(&path, b"\xff").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(tine_base::clock::system_now() - Duration::from_secs(3600))
            .unwrap();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        racy::HASH_ATTEMPTS.with(|count| count.set(0));
        core.reconcile(
            Some(&HashSet::from([path.clone()])),
            false,
            false,
            DiffTrigger::Bytes,
        )
        .unwrap();
        assert_eq!(racy::HASH_ATTEMPTS.with(|count| count.get()), 1);
        assert!(!store.whole_graph().unwrap().unreadable_files().is_empty());
        store.close();
    }

    #[cfg(unix)]
    #[test]
    fn gh543_permission_denied_retries_quietly_and_recovers_after_chmod_only() {
        use std::os::unix::fs::PermissionsExt;
        let probe = tempfile::NamedTempFile::new().unwrap();
        fs::set_permissions(probe.path(), fs::Permissions::from_mode(0o000)).unwrap();
        let denied = fs::File::open(probe.path()).is_err();
        fs::set_permissions(probe.path(), fs::Permissions::from_mode(0o600)).unwrap();
        if !denied {
            eprintln!("permission probe skipped: process bypasses access controls");
            return;
        }
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/P0.md");
        fs::write(&path, "- delivered before chmod\n").unwrap();
        age(&path);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(!store.whole_graph().unwrap().unreadable_files().is_empty());
        let generation = store.graph.cache_generation();
        let changes = store.subscribe();
        racy::HASH_ATTEMPTS.with(|count| count.set(0));
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert_eq!(racy::HASH_ATTEMPTS.with(|count| count.get()), 1);
        assert_eq!(store.graph.cache_generation(), generation);
        assert!(changes.try_recv().unwrap().is_none());
        // No rewrite or mtime touch accompanies this access repair.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(store.whole_graph().unwrap().unreadable_files().is_empty());
        assert_eq!(
            store.page(&PageId::from("pages/P0.md")).unwrap().doc.blocks[0].raw,
            "delivered before chmod"
        );
        store.close();
    }

    #[test]
    fn gh543_in_flux_read_retries_without_an_unreadable_notice() {
        let (dir, store) = open();
        store.watch.stop_background_for_test();
        let core = store.watch.core_for_load();
        let path = dir.path().join("pages/P0.md");
        fs::write(&path, "- external delivery\n").unwrap();
        store
            .graph
            .fail_sync_read_once
            .store(true, Ordering::Release);
        let changes = store.subscribe();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(
            store.whole_graph().unwrap().unreadable_files().is_empty(),
            "an unsettled read was announced as unreadable"
        );
        assert!(changes.try_recv().unwrap().is_none());
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert_eq!(
            store.page(&PageId::from("pages/P0.md")).unwrap().doc.blocks[0].raw,
            "external delivery"
        );
        fs::write(&path, "- another unfinished delivery\n").unwrap();
        store
            .graph
            .fail_sync_read_once
            .store(true, Ordering::Release);
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(!store.graph.unreadable_pages().is_empty());
        // Restoring the last good bytes takes the Touched path, which must
        // also clear internal uncertainty rather than leave storage blocked.
        fs::write(&path, "- external delivery\n").unwrap();
        core.reconcile(None, false, false, DiffTrigger::Test)
            .unwrap();
        assert!(store.graph.unreadable_pages().is_empty());
        assert!(store.referenced_assets().is_ok());
        store.close();
    }

    #[test]
    fn focus_full_walk_inspects_no_files_under_the_page_save_writer() {
        let (_dir, store) = open();
        let core = store.watch.core_for_load();
        // REG-LOAD-FLAKY-FOCUS-WRITER: the background watcher's own full
        // walks (its install diff, the launch's racy follow-up) and its
        // writer-held cycles share this core's counter and writer; under load
        // they overlapped the measured refresh and were billed to it.
        store.watch.stop_background_for_test();
        core.full_walk_locked_files.store(0, Ordering::Relaxed);
        store.refresh(crate::Depth::Stamps).unwrap();
        let files = core.full_walk_locked_files.load(Ordering::Relaxed);
        store.close();
        assert_eq!(files, 0,
            "I-13/I-25: focus metadata enumeration must not block page reads/saves; exemplar watch/reconcile.rs");
    }

    #[test]
    fn focus_still_observes_external_content_and_header_config_changes() {
        let (dir, store) = open();
        fs::write(dir.path().join("pages/P0.md"), "- delivered content\n").unwrap();
        fs::write(
            dir.path().join("logseq/config.edn"),
            "{:hidden [\"pages/P2.md\"]}\n",
        )
        .unwrap();
        store.refresh(crate::Depth::Stamps).unwrap();
        assert_eq!(
            store.page(&PageId::from("pages/P0.md")).unwrap().doc.blocks[0].raw,
            "delivered content"
        );
        assert!((store
            .whole_graph()
            .unwrap()
            .resolve(&tine_names::persisted("P2", PageKind::Page)))
        .is_absent());
        store.close();
    }
}
