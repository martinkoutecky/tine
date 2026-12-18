//! Delete at the binding boundary, retaining conflicted input until admission.
use super::*;

impl PageHost {
    /// `page_delete` (§7): the host's delete operation, for the current
    /// window `session` only (S2). Ordinary unsaved input refuses; a conflicted
    /// draft is copied recoverably before deleting the checked disk bytes.
    /// Waiting means the page is busy (retry when clean). `checked` is the
    /// file's bytes the caller's identity check read (GH #620,
    /// `pages::delete_page_expected`); the operation answers `Stale` when the
    /// page's bytes differ (Q-P2b-5), and nothing is deleted. An admitted deletion is waited for, at most
    /// `OPERATION_WAIT` (Finding B): `Applied` once its own save
    /// published it; `Refused` when its draft failed (nothing changed);
    /// `Pending` when the page cannot publish without the user (a conflict
    /// or a persistent save error; it completes once it can); `Superseded`
    /// or `Uncertain` otherwise. `checked: None` means the caller's check
    /// found the file absent: see [`Self::delete_absent`].
    /// Owner-side callers pass `None` to capture the current binding session
    /// at entry, after their flush/read. A reload after capture and before
    /// admission refuses; a reload before the call does not by itself refuse.
    /// No window request id is used.
    /// A window passes its explicit session as before.
    pub fn delete(
        &self,
        session: impl Into<Option<u64>>,
        page: &PageId,
        checked: Option<&[u8]>,
    ) -> PageOperation {
        let session = match session.into() {
            Some(session) => session,
            None => match self.driver.shared.read(|state| state.book.session) {
                Ok(session) => session,
                Err(_) => return PageOperation::Refused,
            },
        };
        let Some(checked) = checked else {
            return self.delete_absent(session, page);
        };
        // A host that ended deletes nothing.
        let Some((key, spelling, ..)) = self.try_identify(page) else {
            return PageOperation::Refused;
        };
        // `open`'s invalid-target refusal (docs/storage-contract.md
        // `page_host::delete`): a path that is not a page file of this graph
        // (outside the root, not a graph text file) deletes nothing. In-scope
        // scenario: web content, a plugin or a frontend defect passing a path.
        if self.store.as_page(&spelling.file()).is_none() {
            return PageOperation::Refused;
        }
        let path = Path::new(spelling.as_str());
        if crate::WholeGraph::page_bytes_read_only(&self.store.config(), path, checked) {
            return PageOperation::ReadOnly;
        }
        if self.launch.drafts == DraftOwnership::Unowned {
            return PageOperation::NoOwnerLock;
        }
        if self.try_register(&key, &spelling).is_none() {
            return PageOperation::Refused;
        }
        let deadline = tine_base::clock::Instant::now() + retained::OPERATION_WAIT;
        let staged = match self.stage_delete_input(session, &key, &spelling.file()) {
            Ok(staged) => staged,
            Err(outcome) => return outcome,
        };
        let (shared, checked) = (Arc::downgrade(&self.driver.shared), checked.to_vec());
        let delete = move |state: &mut State<ProductionIo, SystemClock>| {
            if state.book.session != session {
                return (Disposition::Refused, None);
            }
            let (disposition, reply) = state.progress.with_host(|host| {
                let resolved = match prepare_delete(host, &key, &checked, &staged) {
                    Ok(resolved) => resolved,
                    Err(refusal) => return (refusal, None),
                };
                let disposition = host.delete_checked(&key, &checked, resolved);
                let pending = disposition == Disposition::Pending;
                (
                    disposition,
                    pending.then(|| host.register_reply()).flatten(),
                )
            });
            // OG-RULES Rule 8 (A-K1): the operation's write is a deletion.
            if disposition == Disposition::Pending {
                state.book.took([key.clone()], EditKind::DeletePage);
            }
            let slot = reply.map(|id| retained::ReplySlot::new(shared.clone(), id));
            (disposition, slot)
        };
        let deleted = (self.driver.shared).locked_step(Deadline::At(deadline), delete);
        match deleted {
            Ok((Disposition::Pending, Some(slot))) => {
                match self.settle(&slot, Some(session), deadline) {
                    retained::Settled::Applied => PageOperation::Applied,
                    retained::Settled::DraftFailed => PageOperation::Refused,
                    retained::Settled::Unwritten(_) => PageOperation::Pending,
                    retained::Settled::Superseded(_) => PageOperation::Superseded,
                    retained::Settled::Uncertain => PageOperation::Uncertain,
                }
            }
            // Not admitted in time: the page stayed busy (a path lock held).
            Ok((Disposition::Waiting, _)) | Err(Unanswered::Withdrawn) => PageOperation::Waiting,
            Err(Unanswered::Late) => PageOperation::Uncertain,
            Ok((Disposition::Stale, _)) => PageOperation::Stale,
            _ => PageOperation::Refused,
        }
    }
}

impl PageHost {
    // Read through the driver, stage with no driver/path lock held, then compare
    // the exact buffer again at admission. A crash or refusal leaves the copy;
    // changing the input requires another attempt with that input's own copy.
    fn stage_delete_input(
        &self,
        session: u64,
        key: &str,
        file: &FileId,
    ) -> Result<Option<Text>, PageOperation> {
        let key = key.to_owned();
        let staged = self
            .driver
            .shared
            .read(move |state| {
                (state.book.session == session).then(|| {
                    let input = state.progress.host.holding(&key).conflicted_input();
                    input.map(|(buf, _)| buf)
                })
            })
            .ok()
            .flatten()
            .ok_or(PageOperation::Refused)?;
        if let Some(Some(input)) = &staged {
            self.store
                .stage_marker_copy(file, input)
                .map_err(|_| PageOperation::Refused)?;
        }
        Ok(staged)
    }

    /// `page_delete` of a page whose file is already gone (an external
    /// delete while the page was conflicted): there is nothing to delete, but
    /// a conflicted draft is copied recoverably before admission, so
    /// the window's discard after `Applied` loses nothing (L9 review R1).
    /// `Applied` when no conflicted input is held or its copy is durable;
    /// `Stale` when a held conflicted page's file reappeared (only then is the
    /// file reread), `Refused` when the copy or the read
    /// failed (input kept either way); `Waiting` while the page is busy.
    fn delete_absent(&self, session: u64, page: &PageId) -> PageOperation {
        let Some((key, spelling, ..)) = self.try_identify(page) else {
            return PageOperation::Refused;
        };
        if self.store.as_page(&spelling.file()).is_none() {
            return PageOperation::Refused;
        }
        if self.try_register(&key, &spelling).is_none() {
            return PageOperation::Refused;
        }
        let deadline = tine_base::clock::Instant::now() + retained::OPERATION_WAIT;
        let staged = match self.stage_delete_input(session, &key, &spelling.file()) {
            Ok(staged) => staged,
            Err(outcome) => return outcome,
        };
        let stage = move |state: &mut State<ProductionIo, SystemClock>| {
            if state.book.session != session {
                return Disposition::Refused;
            }
            state.progress.with_host(|host| {
                let input = host.holding(&key).conflicted_input().map(|(buf, _)| buf);
                if input != staged {
                    return Disposition::Waiting;
                }
                if input.is_none() {
                    return Disposition::Applied;
                }
                let keys = BTreeSet::from([key.clone()]);
                if host.worker.is_some() || host.busy(&key) || host.lacks_locks(&keys) {
                    return Disposition::Waiting;
                }
                // Still absent under the page lock, or this is not that case.
                match host.fs.read_page(&key) {
                    Ok(None) => Disposition::Applied,
                    Ok(Some(_)) => Disposition::Stale,
                    Err(_) => Disposition::Refused,
                }
            })
        };
        match (self.driver.shared).locked_step(Deadline::At(deadline), stage) {
            Ok(Disposition::Applied) => PageOperation::Applied,
            Ok(Disposition::Waiting) | Err(Unanswered::Withdrawn) => PageOperation::Waiting,
            Err(Unanswered::Late) => PageOperation::Uncertain,
            Ok(Disposition::Stale) => PageOperation::Stale,
            _ => PageOperation::Refused,
        }
    }
}

fn prepare_delete(
    host: &mut Host<ProductionIo>,
    key: &str,
    checked: &[u8],
    staged: &Option<Text>,
) -> Result<Option<Page>, Disposition> {
    let original = host.holding(key).conflicted_input();
    if original.as_ref().map(|(buf, _)| buf) != staged.as_ref() {
        return Err(Disposition::Waiting);
    }
    let Some((_, version)) = original else {
        return Ok(None);
    };
    let keys = BTreeSet::from([key.to_owned()]);
    if host.worker.is_some()
        || host.busy(key)
        || host.allocator_busy()
        || host.order.touches(&keys)
        || host.lacks_locks(&keys)
    {
        return Err(Disposition::Waiting);
    }
    // The identity check must still name the disk file, under the page lock.
    match host.fs.read_page(key) {
        Ok(now) if now.as_deref() == Some(checked) => {}
        Ok(_) => return Err(Disposition::Stale),
        Err(_) => return Err(Disposition::Refused),
    }
    // Supply a read-only plan against disk. The live host page remains intact
    // until the operation's durable draft applies; there is no temporary discard.
    let disk = Host::<ProductionIo>::initial_page(Some(Arc::from(checked)), version);
    Ok(Some(disk))
}
