//! The driver's sink (STEP3 §5, §3.3): each delivery's edit kinds go to the
//! kinds sink (OG-RULES Rule 8), its claims, publications and evictions apply
//! to the index under the store writer, then its page mail goes to the window.
use super::*;

/// The driver's sink: the publication consumer (§5), then page mail to the
/// window (§3.3).
pub(super) struct Bridge {
    pub(super) store: Arc<Store>,
    pub(super) mail: MailSink,
    pub(super) kinds: KindsSink,
    #[cfg(test)]
    pub(super) index_faults: Arc<std::sync::atomic::AtomicU32>,
}

impl Sink for Bridge {
    /// Under the writer, which orders this against every other index writer
    /// and excludes a running reconcile: claimed keys leave the watcher,
    /// publications apply in host order, and evicted keys the
    /// consumer still does not own return to the watcher.
    fn deliver(
        &mut self,
        mut delivery: Delivery,
        owner: &dyn Fn(&str) -> Owner,
        wait: bool,
    ) -> Result<Vec<(Publication, Indexing)>, Delivery> {
        let store = &*self.store;
        let mut results = Vec::new();
        // Before the writer, as the window's own callbacks may take it
        // (`Store::page`), and taken out: a delivery that comes back below
        // reports its kinds once.
        for (key, kinds) in std::mem::take(&mut delivery.kinds) {
            (self.kinds.lock().unwrap())(&key, &kinds);
        }
        let indexes = !delivery.claimed.is_empty()
            || !delivery.publications.is_empty()
            || !delivery.evicted.is_empty()
            || !delivery.confirmed.is_empty();
        #[cfg(test)]
        if !delivery.publications.is_empty() {
            super::recovery_tests::pause_publication(store);
        }
        // All or nothing: a delivery whose writer is held comes back whole.
        let seam = store.host_seam();
        let writing = match indexes {
            false => None,
            true if wait => Some(seam.writing(false)),
            true => match seam.try_writing() {
                Ok(writing) => Some(writing),
                Err(no) => {
                    no.panic_if_poisoned();
                    return Err(delivery);
                }
            },
        };
        if let Some(writing) = writing {
            writing.contain(|writing| {
                for (key, _, observed) in delivery.claimed {
                    writing.hold_observed(key, observed);
                }
                for publication in delivery.publications {
                    #[cfg(feature = "test-faults")]
                    tine_base::cost_counters::host_publication_probes(1);
                    let started =
                        tine_base::bench_events::enabled().then(tine_base::clock::Instant::now);
                    #[cfg(test)]
                    let fault = self.fault();
                    #[cfg(not(test))]
                    let fault = false;
                    let indexing = match fault {
                        true => Indexing::Failed,
                        false => index(writing, &publication),
                    };
                    if let Some(started) = started {
                        tine_base::bench_events::mark(
                            "index_us",
                            started.elapsed().as_micros() as u64,
                        );
                    }
                    results.push((publication, indexing));
                }
                for (key, _) in delivery.evicted {
                    if owner(&key) == Owner::Watcher {
                        writing.release(Some(&key));
                    }
                }
                // After the publications: a confirmed read aligns the stamp
                // of the bytes they indexed (A-H1).
                for (spelling, stamp) in delivery.confirmed {
                    writing.confirm_held(FileId::from(spelling), stamp);
                }
            });
        }
        for (key, mail, facts) in delivery.mail {
            let mail = page_mail(store, key, mail, facts);
            (self.mail.lock().unwrap())(mail);
        }
        Ok(results)
    }
}

#[cfg(test)]
impl Bridge {
    fn fault(&self) -> bool {
        use std::sync::atomic::Ordering;
        self.index_faults
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1))
            .is_ok()
    }
}

/// Which blocks an own text holds, when the host knows.
fn own_text(document: Option<&Document>, rewritten: bool) -> Option<Own<'_>> {
    document
        .map(Own::Saved)
        .or(rewritten.then_some(Own::Rewritten))
}

/// Index the holder's publication in the caller's write section.
pub(super) fn index(
    writing: &tine_store::host_seam::Writing<'_>,
    publication: &Publication,
) -> Indexing {
    let own = publication
        .own
        .as_ref()
        .map(|(_, document)| own_text(document.as_deref(), publication.rewritten));
    match writing.land_held(
        &publication.key,
        FileId::from(publication.spelling.clone()),
        publication.bytes.clone(),
        own,
        publication.stamp.clone(),
        publication.writer_session,
    ) {
        Ok(rev) => Indexing::Indexed(rev),
        Err(()) => Indexing::Failed,
    }
}

fn page_mail(store: &Store, key: PageKey, mail: Mail, facts: MailFacts) -> PageMail {
    let seam = store.host_seam();
    let own = own_text(facts.submitted.as_deref(), facts.rewritten);
    let page = mail.page.map(|page| MailPage {
        version: page.version,
        conflict: page.conflict,
        risk: page.risk,
        disk: page.obs.as_ref().map(DiskToken::of),
        text: match &page.buf {
            _ if !facts.content => MailText::Unchanged {
                rev: page.buf.as_deref().map(FileRev::from_bytes),
            },
            None => MailText::NoFile,
            Some(bytes) => match tine_base::bench_events::mail_parse(&facts.spelling, || {
                seam.page_dto_for_bytes(&PageId::from(facts.spelling.as_str()), bytes, own)
            }) {
                Ok(Some(dto)) => MailText::Page { dto: Box::new(dto) },
                Ok(None) => MailText::Unreadable {
                    message: "not a page path".into(),
                },
                Err(error) => MailText::Unreadable {
                    message: error.to_string(),
                },
            },
        },
    });
    let answer = mail.answer.map(|answer| MailAnswer {
        id: answer.id,
        version: answer.version,
        took: answer.took,
        outcome: match facts.refused {
            Some(reason) => AnswerOutcome::Refused { reason },
            None => AnswerOutcome::Applied,
        },
    });
    PageMail {
        session: facts.session,
        key,
        path: facts.spelling,
        page,
        answer,
        notice: MailNotice {
            failures: facts.notice.failures,
            save_error: facts.notice.save_error,
            operation: facts.notice.operation,
            os_error: facts.notice.os_error,
            draft_error: facts.notice.draft_error,
            dropped: facts.notice.dropped,
            conflict_reported: facts.notice.conflict_reported,
            custody_error: !facts.notice.custody_error.is_empty(),
            index_error: facts.binding.index_error,
            observe_error: facts.binding.observe_error,
            twin: facts.binding.twin,
        },
    }
}
