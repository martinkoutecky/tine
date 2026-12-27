//! The host's save pipeline (STEP2 §3): starting a page save and
//! advancing its guarded phases.
use super::io::PagePublished;
use super::*;
use tine_base::bench_events::Ev;

#[cfg(test)]
#[path = "publish_tests.rs"]
mod publish_tests;

/// The one page save in progress and the phase it reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SaveJob {
    pub(super) page: PageKey,
    pub(super) phase: SavePhase,
    pub(super) bytes: Text,
    pub(super) base: Base,
    pub(super) version: u64,
    /// The model's ghost external-write epoch at the rename (tests only).
    #[cfg(test)]
    pub(super) epoch: u64,
    pub(super) removed: Text,
    /// A deletion's marker name and payload basename.
    pub(super) marker: Option<(String, String)>,
    pub(super) trash_durable: bool,
    /// Consecutive trash-move collisions on this job (K6).
    pub(super) collisions: u8,
    /// The bench events' key of this save (0: events off).
    pub(super) bench: u64,
}

/// Consecutive trash-move collisions one save job retries uncounted (K6).
const COLLISIONS_BEFORE_FAILURE: u8 = 3;

impl<F: HostIo> Host<F> {
    /// Apply a disk read of `key` to its page (SPEC read table); false when
    /// the page is unchanged, which is a confirmation of its last
    /// observation (`Event::Confirmed`). A read that changes the page publishes its
    /// bytes even when they equal the last observation: an own save may
    /// have moved the index past them since (V3, REVIEW-3a).
    pub(super) fn adopt_read(&mut self, key: &str, bytes: Text) -> bool {
        let mut page = self.pages[key].clone();
        // Any text but the one Tine saved there, and that one too once
        // another had taken its place: a program begins with it again.
        let own = page.base == Base::Known(bytes.clone()) && !page.unjoined && !page.conflict;
        if !own && page.obs.as_ref() != Some(&bytes) {
            self.events.push(Event::Outside(key.into()));
        }
        page.observe(bytes.clone(), self.next_version());
        if page == self.pages[key] {
            self.events.push(Event::Confirmed(key.into()));
            return false;
        }
        if page.version == self.next_version() {
            self.version = page.version;
        }
        let again = self.pages[key].obs.as_ref() == Some(&bytes);
        self.set_page(key, Some(page));
        if again {
            self.events.push(Event::Observed {
                page: key.into(),
                bytes,
            });
        }
        true
    }

    /// See what the file of the page `key` has now.
    pub(super) fn look(&mut self, key: &str) {
        if let Ok(bytes) = self.fs.read_page(key) {
            self.adopt_read(key, bytes);
        }
    }

    pub(super) fn start_save(&mut self, key: &str) -> Disposition {
        if !self.alive || self.job.is_some() {
            return Disposition::Disabled;
        }
        if self.holds_up(key) {
            return Disposition::Waiting;
        }
        let Some(page) = self.pages.get(key).cloned() else {
            return Disposition::Disabled;
        };
        if page.clean() || page.waits_for_user() {
            return Disposition::Disabled;
        }
        if page.unjoined {
            return self.join_outside(key);
        }
        // A running rename's order (option 2): its witness wakes the driver.
        if self.order.gated(key) {
            return Disposition::Waiting;
        }
        let first = page.first.map(|first| (first.text, first.version));
        let (bytes, version) = first.unwrap_or((page.buf, page.version));
        let bench = tine_base::bench_events::save_begin(version, || self.fs.spelling(key));
        self.job = Some(SaveJob {
            page: key.into(),
            phase: if self.custody.contains_key(key) {
                SavePhase::Custody
            } else {
                self.first_phase(key, &bytes)
            },
            bytes,
            base: page.base,
            version,
            #[cfg(test)]
            epoch: 0,
            removed: None,
            marker: None,
            trash_durable: true,
            collisions: 0,
            bench,
        });
        Disposition::Pending
    }

    /// The save of `key` is due and another program wrote its file: join the
    /// two texts. The save itself is the next step, unless the page asks.
    fn join_outside(&mut self, key: &str) -> Disposition {
        let keys = BTreeSet::from([key.into()]);
        if self.lacks_locks(&keys) {
            return Disposition::Waiting;
        }
        let mut page = self.pages[key].clone();
        let (Base::Known(before), Some(theirs)) = (page.base.clone(), page.obs.clone()) else {
            unreachable!("only a read of the file, over a known base, is joined");
        };
        let (from, buf) = (page.version, page.buf.clone());
        if buf == before {
            self.order.replaced(key, from, &buf);
        }
        let asks = self.fs.always_asks();
        page.join(self.documents.of(key), &before, &theirs, asks);
        if buf != before && page.clean() {
            // The file has all of it already: no save will say so.
            self.order.replaced(key, from, &page.buf);
        }
        if page.buf != buf {
            page.version = self.next_version();
            self.version = page.version;
            // The file's own text has the keys the index gave it.
            let document = self.documents.page(key, &page.buf);
            let document = document.filter(|_| page.buf != theirs).cloned();
            self.events.push(Event::Joined {
                page: key.into(),
                from,
                version: page.version,
                document,
            });
        }
        self.with_locks(&keys, |host| host.set_page(key, Some(page)));
        Disposition::Pending
    }

    /// A save that takes away the file of a moved page checks first.
    fn first_phase(&self, key: &str, bytes: &Text) -> SavePhase {
        if bytes.is_none() || self.order.carrier(key).is_some() {
            SavePhase::Check
        } else {
            SavePhase::Temp
        }
    }

    /// Advance the save job one phase.
    pub(super) fn advance_save(&mut self) -> Disposition {
        let Some(job) = &self.job else {
            return Disposition::Disabled;
        };
        if self.recording(&job.page) {
            return Disposition::Waiting;
        }
        let mut keys = BTreeSet::from([job.page.clone()]);
        // A moved page's save also reads its new page: both path locks.
        keys.extend(self.order.carrier(&job.page).map(|(r, _)| r.clone()));
        if self.lacks_locks(&keys) {
            return Disposition::Waiting;
        }
        self.with_locks(&keys, |host| host.advance_save_locked())
    }

    /// `key`'s file, and whether it may go: a moved page's may not once its new
    /// page's file no longer holds the text Tine published there.
    fn looks(&mut self, key: &str) -> Result<(Text, bool), IoFailure> {
        let bytes = self.fs.read_page(key)?;
        Ok(match self.order.carrier(key) {
            Some((receiver, Some(text))) => (bytes, self.fs.read_page(receiver)? == *text),
            _ => (bytes, true),
        })
    }

    /// A creation's twin check before the rename (STEP3 §3.2): a twin fails
    /// the save, as any failure before the rename. Scenario:
    /// Syncthing/Dropbox delivers `c.org` while the user creates `c.md`; two
    /// files would claim one page (contract rows `disk_twin::Twin` and
    /// `check_page_claim::Twin`).
    fn creation_guard(&mut self, job: &SaveJob, cause: &mut Option<IoFailure>) -> Option<Outcome> {
        match self.creation_twin(job) {
            Ok(None) => None,
            Ok(Some(existing)) => {
                self.events.push(Event::Twin {
                    page: job.page.clone(),
                    existing,
                    version: job.version,
                    saved: false,
                });
                Some(Outcome::Failed)
            }
            Err(e) => {
                *cause = Some(e);
                Some(Outcome::Failed)
            }
        }
    }

    /// `advance_save` with the model's ghost external-write epoch, which a
    /// rename records for the conformance promise (`Published.epoch`).
    #[cfg(test)]
    pub(super) fn advance_save_at(&mut self, epoch: u64) -> Disposition {
        self.test.epoch = epoch;
        let result = self.advance_save();
        self.test.epoch = 0;
        result
    }

    pub(super) fn advance_save_locked(&mut self) -> Disposition {
        let Some(mut job) = self.job.take() else {
            return Disposition::Disabled;
        };
        let key = job.page.clone();
        // The failed step's diagnosis for the page's notice (Q-P2b-3).
        let mut cause = None;
        let result = match job.phase {
            // A failure is saveFail (L442-445): nothing was renamed. After three
            // consecutive filesystem errors the save goes ahead, the error stays
            // visible and the marker is retried at the next launch (R-STORAGE-ERROR).
            // While the custody listing is unknown (REVIEW-2b-r2 V1) a save
            // with no known debt never enters this phase and proceeds: the
            // listing error is the filesystem's report, the sticky
            // custody-unknown notice keeps it visible, and A4 rule 4's barrier
            // covers known markers only. That is R-STORAGE-ERROR.
            SavePhase::Custody => {
                if self.settle(&key) {
                    job.phase = self.first_phase(&key, &job.bytes);
                    None
                } else {
                    let debt = self.custody.get_mut(&key).unwrap();
                    debt.failures += 1;
                    if debt.failures >= 3 {
                        self.custody_errors.extend(debt.markers.keys().cloned());
                        #[cfg(test)]
                        for payload in debt.markers.values() {
                            self.events.push(Event::CustodyError {
                                page: key.clone(),
                                payload: payload.clone(),
                            });
                        }
                        job.phase = self.first_phase(&key, &job.bytes);
                        None
                    } else {
                        Some(Outcome::Failed)
                    }
                }
            }
            SavePhase::Temp => {
                let records = self.records_of(&key);
                match self.fs.page_temp(&key, &job.bytes, &records) {
                    Ok(()) => {
                        job.phase = SavePhase::Publish;
                        None
                    }
                    Err(e) => {
                        cause = Some(e);
                        Some(Outcome::Failed)
                    }
                }
            }
            // An edit save's base comparison and its rename are one step
            // (`HostIo::page_publish`): no other work runs between them. A
            // known present base is compared there; an absent or unknown one
            // is read first, as is a page that changed under the comparison.
            // A second change in one step ends it; the next step starts over.
            SavePhase::Publish => 'publish: {
                let mut read = !matches!(job.base, Base::Known(Some(_)));
                for _ in 0..2 {
                    if read {
                        match self.fs.read_page(&key) {
                            Ok(bytes) if job.base == Base::Known(bytes.clone()) => {}
                            Ok(bytes) => return self.base_changed(job, bytes),
                            Err(e) => {
                                cause = Some(e);
                                break 'publish Some(Outcome::Failed);
                            }
                        }
                        if let Some(outcome) = self.creation_guard(&job, &mut cause) {
                            break 'publish Some(outcome);
                        }
                    }
                    let Base::Known(expected) = job.base.clone() else {
                        unreachable!("an edit save publishes over a known base")
                    };
                    match self.fs.page_publish(&key, expected.as_deref()) {
                        Ok(PagePublished::Changed) => read = true,
                        Ok(PagePublished::Done) => {
                            self.edit_renamed(&job);
                            // Again after the rename: a twin delivered meanwhile is a
                            // notice, never this save's outcome or an undo (Q9). A
                            // failed probe raises nothing; the watcher still sees it.
                            if let Ok(Some(existing)) = self.creation_twin(&job) {
                                self.events.push(Event::Twin {
                                    page: key.clone(),
                                    existing,
                                    version: job.version,
                                    saved: true,
                                });
                            }
                            job.phase = SavePhase::DirectorySync;
                            #[cfg(test)]
                            {
                                job.epoch = self.test.epoch;
                            }
                            break 'publish None;
                        }
                        Err(e) => {
                            let outcome = if e.completed {
                                self.edit_renamed(&job);
                                Outcome::Uncertain
                            } else {
                                Outcome::Failed
                            };
                            cause = Some(e);
                            break 'publish Some(outcome);
                        }
                    }
                }
                None
            }
            SavePhase::Check => match self.looks(&key) {
                Ok((bytes, _)) if job.base != Base::Known(bytes.clone()) => {
                    return self.base_changed(job, bytes)
                }
                Ok((_, true)) => {
                    let removes = job.bytes.is_none();
                    job.phase = [SavePhase::Temp, SavePhase::Marker][removes as usize];
                    None
                }
                Ok((bytes, false)) => {
                    if self.allocator_busy() {
                        self.job = Some(job);
                        return Disposition::Waiting;
                    }
                    self.order.discarded(&key, false);
                    let mut page = self.pages[&key].clone();
                    if job.bytes.is_none() {
                        self.take_disk(&key, page, bytes);
                    } else {
                        // Typed on it: the user decides over the old text.
                        page.base = Base::Unknown;
                        page.observe(bytes, self.version);
                        self.set_page(&key, Some(page));
                    }
                    self.fs.page_finish(&key);
                    return Disposition::Applied;
                }
                Err(e) => {
                    cause = Some(e);
                    Some(Outcome::Failed)
                }
            },
            SavePhase::Marker => {
                // One fresh identity names both the marker and its payload.
                let id = uuid::Uuid::new_v4().simple().to_string();
                let marker = drafts::Marker {
                    page: key.clone(),
                    payload: self.fs.trash_payload(&key, &id),
                };
                let name = format!("{id}.tcm");
                match self
                    .fs
                    .custody_write(&name, &drafts::encode_marker(&marker))
                {
                    Ok(()) => {
                        let debt = self.custody.entry(key.clone()).or_default();
                        debt.markers.insert(name.clone(), marker.payload.clone());
                        job.marker = Some((name, marker.payload));
                        job.phase = SavePhase::Rename;
                        None
                    }
                    Err(e) => {
                        cause = Some(e);
                        Some(Outcome::Failed)
                    }
                }
            }
            SavePhase::Rename => {
                let (marker, payload) = job.marker.clone().expect("deletion marker");
                let movement = self.fs.trash_move(&key, &payload);
                job.removed = movement.removed;
                #[cfg(test)]
                if job.removed.is_some() {
                    self.events.push(Event::Removed {
                        page: key.clone(),
                        bytes: job.removed.clone(),
                    });
                }
                match movement.result {
                    Ok(()) => {
                        self.edit_renamed(&job);
                        // A restored deletion moved nothing; its marker owes nothing.
                        job.phase = if job.removed.is_some() {
                            SavePhase::TrashSync
                        } else {
                            SavePhase::DirectorySync
                        };
                        #[cfg(test)]
                        {
                            job.epoch = self.test.epoch;
                        }
                        None
                    }
                    // The occupied target is never adopted: retire the unused
                    // marker (it owes no custody; a failed unlink is
                    // retire-only debt), then retry under a fresh one. The
                    // third consecutive collision fails the save, so the
                    // failure bound counts a persistent one (K6). Scenario:
                    // sync delivery or an external tool keeps the name taken.
                    Err(e) if e.kind == ErrorKind::Collision => {
                        self.retire_marker(&key, &marker, payload);
                        job.marker = None;
                        job.collisions += 1;
                        if job.collisions < COLLISIONS_BEFORE_FAILURE {
                            job.phase = SavePhase::Marker;
                            None
                        } else {
                            cause = Some(e);
                            Some(Outcome::Failed)
                        }
                    }
                    Err(e) if e.completed => {
                        self.order.renamed(&key, job.version, job.bytes.as_deref());
                        cause = Some(e);
                        #[cfg(test)]
                        self.events.push(Event::Renamed {
                            page: key.clone(),
                            bytes: job.bytes.clone(),
                            version: job.version,
                        });
                        Some(Outcome::Uncertain)
                    }
                    Err(e) => {
                        cause = Some(e);
                        Some(Outcome::Failed)
                    }
                }
            }
            SavePhase::TrashSync => {
                let (_, payload) = job.marker.as_ref().expect("deletion marker");
                match self.fs.trash_sync(&key, payload) {
                    Ok(witness) => {
                        job.trash_durable = witness == Witness::Durable;
                        job.phase = SavePhase::DirectorySync;
                        None
                    }
                    Err(e) => {
                        cause = Some(e);
                        Some(Outcome::Uncertain)
                    }
                }
            }
            SavePhase::DirectorySync => match self.fs.page_sync(&key) {
                Ok(witness) => {
                    if witness == Witness::Durable && job.trash_durable && job.bytes.is_none() {
                        tine_base::bench_events::emit(|| Ev::CustodyComplete {
                            path: self.fs.spelling(&key),
                        });
                        #[cfg(test)]
                        self.events.push(Event::DeleteDurable {
                            page: key.clone(),
                            bytes: job.removed.clone(),
                        });
                    }
                    Some(Outcome::Published)
                }
                Err(e) => {
                    cause = Some(e);
                    Some(Outcome::Uncertain)
                }
            },
        };
        if result.is_some() && job.phase == SavePhase::DirectorySync {
            // Rule 2.5: custody completed before this phase.
            if let Some((marker, payload)) = job.marker.clone() {
                self.retire_marker(&key, &marker, payload);
            }
        }
        if let Some(outcome) = result {
            let counter = match outcome {
                Outcome::Published => &self.storage_diag.published,
                Outcome::Uncertain => &self.storage_diag.uncertain,
                Outcome::Failed => &self.storage_diag.failed,
            };
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.fs.page_finish(&key);
            let mut page = self.pages[&key].clone();
            if outcome == Outcome::Published {
                page.published(job.bytes.clone());
                self.order.published(&key, job.version, &job.bytes);
                tine_base::bench_events::emit(|| Ev::Published {
                    key: job.bench,
                    version: job.version,
                    path: self.fs.spelling(&key),
                    text: job.bytes.clone(),
                });
                self.events.push(Event::Published {
                    page: key.clone(),
                    bytes: job.bytes,
                    version: job.version,
                    #[cfg(test)]
                    epoch: job.epoch,
                });
            } else {
                page.hold();
            }
            self.set_page(&key, Some(page));
            self.events.push(Event::SaveOutcome {
                page: key,
                outcome,
                cause,
            });
            Disposition::Applied
        } else {
            self.job = Some(job);
            Disposition::Pending
        }
    }

    /// The base check found another program's `bytes`: the save ends
    /// without a publication and the page adopts them (a held page with
    /// unsaved text conflicts), or it waits for the allocator.
    fn base_changed(&mut self, job: SaveJob, bytes: Text) -> Disposition {
        let key = job.page.clone();
        if self.allocator_busy() {
            self.job = Some(job);
            return Disposition::Waiting;
        }
        self.adopt_read(&key, bytes);
        // The base-revision guard ended this save without a
        // publication. Count the refusal, not each idle retry.
        self.storage_diag
            .failed
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.fs.page_finish(&key);
        Disposition::Applied
    }

    /// An edit save's rename landed (even if a later step of it failed).
    fn edit_renamed(&mut self, job: &SaveJob) {
        self.order
            .renamed(&job.page, job.version, job.bytes.as_deref());
        if let Base::Known(was) = &job.base {
            self.events.push(Event::Saved {
                page: job.page.clone(),
                was: was.clone(),
                now: job.bytes.clone(),
            });
        }
        let mut page = self.pages[&job.page].clone();
        page.renamed(&job.bytes);
        self.set_page(&job.page, Some(page));
        #[cfg(test)]
        self.events.push(Event::Renamed {
            page: job.page.clone(),
            bytes: job.bytes.clone(),
            version: job.version,
        });
    }

    /// A creating save's physical twin or logical/unreadable owner (audit
    /// L8-02). Replacements and deletions have no creation slot to check.
    pub(super) fn creation_twin(&mut self, job: &SaveJob) -> Result<Option<String>, IoFailure> {
        if job.base == Base::Known(None) && job.bytes.is_some() {
            if let Some(twin) = self.fs.page_twin(&job.page)? {
                return Ok(Some(twin));
            }
            let source = self
                .order
                .partner(&job.page)
                .map(|key| self.fs.spelling(key));
            self.fs.page_owner(&job.page, &job.bytes, source.as_deref())
        } else {
            Ok(None)
        }
    }
}
