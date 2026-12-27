//! Final disk observation and cache publication after apply/undo.
//! Plan and undo records are indexed once; each file inspects only its records.
use super::*;
use crate::write_door::{read_back, read_parse_bytes_observed, Landing, Written};
use crate::Origin;
use std::collections::HashMap;
use tine_base::io_error::IoError;
use tine_files::storage_diag::UncertainProof;

pub(super) struct FilePublication {
    pub(super) spelling_moves: HashSet<FileId>,
    pub(super) publication_errors: Vec<(FileId, IoError)>,
    /// The written file that holds another program's version, and its revision.
    pub(super) overtaken: Option<(FileId, Option<FileRev>)>,
}

impl Undo {
    /// What this step put at `id`, if it wrote there.
    fn wrote(&self, id: &FileId, page: bool) -> Option<Written<'_>> {
        if self.dst.as_ref().unwrap_or(&self.src) != id {
            return None;
        }
        match self.new.as_ref()? {
            Expected::Bytes(bytes) if page => Some(Written::Page(bytes)),
            Expected::Bytes(bytes) => Some(Written::File(bytes)),
            Expected::File(_) => self.new_rev.as_ref().map(Written::Streamed),
        }
    }
}

impl PagePlan<'_> {
    /// Observe and publish each file's final bytes after a non-page commit.
    /// The one place that says whether an applied step's file is written: only
    /// when the read back holds what the step wrote (`write_door::read_back`).
    /// Another program's version there is left as it is and published as its own.
    /// Also the page host's unheld spelling and launch recovery publication
    /// (`publish_move`, temporary-entry completion), so page indexing stays.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn publish_final_files(
        &self,
        plans: &[Prepared],
        done: &[Undo],
        before: &BTreeMap<String, Option<Vec<u8>>>,
        failed: bool,
        rollback: &mut Rollback,
        kept_old: &[FileId],
        landing: &mut Landing<'_>,
    ) -> FilePublication {
        let spelling_moves: HashSet<FileId> = plans
            .iter()
            .filter(|plan| Self::spelling_move(plan))
            .flat_map(|plan| [plan.src.clone(), plan.dst.as_ref().unwrap().clone()])
            .collect();
        // Index each record once, preserving first-plan and ordered undo matching.
        let mut file_undos: HashMap<&FileId, Vec<&Undo>> = HashMap::new();
        for record in done {
            #[cfg(feature = "test-faults")]
            tine_base::cost_counters::transaction_record_probe();
            file_undos.entry(&record.src).or_default().push(record);
            if let Some(dst) = &record.dst {
                if dst != &record.src {
                    file_undos.entry(dst).or_default().push(record);
                }
            }
        }
        let mut publication_errors = Vec::new();
        let mut overtaken = None;
        for (name, baseline) in before {
            let id = FileId::from(name.clone());
            let spelling_move = spelling_moves.contains(&id);
            let mut path = match if spelling_move {
                self.spelled_path(&id)
            } else {
                self.path(&id).map(WriteTarget::into_path)
            } {
                Ok(path) => path,
                Err(error) => {
                    publication_errors.push((id.clone(), publication_path_error(&error)));
                    landing.forget_index();
                    continue;
                }
            };
            let missing_spelling = if spelling_move {
                match self.listed_path(&path) {
                    Ok(Some(actual)) => {
                        path = actual;
                        false
                    }
                    Ok(None) => true,
                    Err(error) => {
                        publication_errors.push((id.clone(), error.into()));
                        landing.forget_index();
                        continue;
                    }
                }
            } else {
                false
            };
            // A page's metadata comes from the read's own handle, before its
            // bytes, so the own-write stamp can later prove these bytes
            // unchanged without another open or re-hash (GH #623). Handle
            // metadata follows a symlink where the watcher's does not; the
            // stamp is reused only when a later `symlink_metadata` of a
            // regular file matches it, so a symlinked page takes the full
            // stamp as before.
            let mut stamped = None;
            let page = self.page(&id);
            let wrote = (file_undos.get(&id).into_iter().flatten())
                .filter(|_| !failed)
                .find_map(|record| record.wrote(&id, page));
            let mut holds_ours = true;
            let now = match if fault!(self.store, PublicationReadIo) {
                Err(io::Error::other("injected publication read error"))
            } else if missing_spelling {
                Err(io::Error::from(io::ErrorKind::NotFound))
            } else if let Some(wrote) = wrote {
                read_back(&path, wrote).and_then(|mut read| {
                    stamped = read.before.take();
                    match read.written {
                        Ok(_) => {}
                        Err(UncertainProof::PublicationDiffers) => holds_ours = false,
                        Err(_) => {
                            return Err(io::Error::other(
                                "the file kept changing as it was read back",
                            ))
                        }
                    }
                    Ok(read.into_bytes())
                })
            } else if page {
                read_parse_bytes_observed(&path).map(|(bytes, metadata)| {
                    stamped = tine_store::host_seam::Stamp::from_metadata(&metadata)
                        .map(|stamp| stamp.with_rev(Some(FileRev::from_bytes(&bytes))));
                    Ok(bytes)
                })
            } else {
                fs::read(&path).map(Ok)
            } {
                Ok(found) => Some(found),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => {
                    publication_errors.push((id.clone(), error.into()));
                    landing.forget_index();
                    continue;
                }
            };
            if let Some(stamp) = stamped {
                landing.stamped(&id, stamp);
            }
            let is_overtaken = wrote.is_some() && (now.is_none() || !holds_ours);
            if is_overtaken {
                let disk = now.as_ref().map(|now| match now {
                    Ok(bytes) => FileRev::from_bytes(bytes),
                    Err(rev) => rev.clone(),
                });
                overtaken = Some((id.clone(), disk));
            }
            let origin = |external| match external {
                true => Origin::External,
                false => Origin::Own,
            };
            let now = match now {
                Some(Err(rev)) => {
                    landing.observed(
                        &id,
                        &path,
                        page,
                        None,
                        Some(Err(&rev)),
                        origin(is_overtaken),
                    );
                    continue;
                }
                Some(Ok(bytes)) => Some(bytes),
                None => None,
            };
            let own_final = file_undos.get(&id).into_iter().flatten().any(|record| {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::transaction_record_probe();
                if record.src != id && record.dst.as_ref() != Some(&id) {
                    return false;
                }
                match (&record.new, &now) {
                    (Some(Expected::Bytes(written)), Some(bytes)) => written == bytes,
                    (Some(Expected::File(stage)), Some(bytes)) => {
                        let now_rev = FileRev::from_bytes(bytes);
                        record.new_rev.as_ref().is_some_and(|rev| *rev == now_rev)
                            || (record.new_rev.is_none()
                                && FileRev::from_file(stage).is_ok_and(|rev| rev == now_rev))
                    }
                    (_, None) => record.moved,
                    _ => false,
                }
            });
            let changed_after_failure = failed && now.as_ref() != baseline.as_ref();
            if changed_after_failure {
                if now.is_some()
                    && !own_final
                    && !rollback.kept_external.iter().any(|(kept, _)| *kept == id)
                {
                    rollback.kept_external.push((id.clone(), None));
                }
                if let Some(old) = baseline {
                    if !kept_old.contains(&id) {
                        self.preserve_old(&id, old, rollback);
                    }
                }
            }
            let external_after_undo = changed_after_failure
                && (!own_final
                    || rollback
                        .kept_external
                        .iter()
                        .any(|(kept, recovery)| kept == &id && recovery.is_none()));
            landing.observed(
                &id,
                &path,
                page,
                baseline.as_deref(),
                now.as_deref().map(Ok),
                origin(is_overtaken || external_after_undo),
            );
        }
        FilePublication {
            spelling_moves,
            publication_errors,
            overtaken,
        }
    }
}
