//! Read-dependent safety checks at the Store writer boundary.
use super::*;
#[cfg(any(test, feature = "test-faults"))]
use crate::store::faults::inject_external_delete;
use crate::store::faults::{fault, FaultPoint};
use crate::PlanView;

/// The refusal of every page write while `config`'s read has a problem
/// (`ConfigUnreadable`): the graph's settings are unknown, so no write may
/// assume the defaults. The desktop transaction's admission and a memory
/// graph's submit ([`crate::WholeGraph::submit_page`]) both ask here.
pub(crate) fn config_write_failure(config: &crate::ConfigState) -> Option<Why> {
    (config.problem.clone()).map(|problem| Why::Refused(Refusal::ConfigUnreadable(problem)))
}

impl PagePlan<'_> {
    // Initial parsing can need the writer; wait before commit acquires it.
    pub(super) fn await_reference_publication(&self) {
        if self.steps.iter().any(|step| {
            matches!(
                step,
                Step::Trash {
                    orphan_of: Some(_),
                    ..
                }
            )
        }) {
            // Build the view's asset index before the writer is held, so
            // the check under it is a lookup (cost-model audit row 9a).
            self.store.warm_asset_refs();
        }
    }
    pub(super) fn config_write_failure(&self) -> Option<TxOutcome> {
        config_write_failure(&self.store.config()).map(|why| TxOutcome::NotCommitted {
            step: 0,
            why,
            rollback: Rollback::default(),
            publication_errors: Vec::new(),
            graph_rev: self.store.changes.rev(),
        })
    }
    /// The [`Transaction::expect_view`] precondition, under the writer: a
    /// publication or a config delivery since the plan's view is a conflict
    /// (in-scope scenario: an external editor or sync service changes a
    /// referrer or `config.edn` between plan and commit; the caller replans).
    pub(super) fn stale_view(&self) -> Option<TxOutcome> {
        if self.store.view_current(&self.view) {
            return None;
        }
        let current = self.store.changes.rev();
        let file = FileId::from("logseq/config.edn".to_owned());
        let disk = FileRev::from_file(&self.store.graph.root.join(file.as_str())).ok();
        Some(TxOutcome::NotCommitted {
            step: 0,
            why: Why::Conflict { file, disk },
            rollback: Rollback::default(),
            publication_errors: Vec::new(),
            graph_rev: current,
        })
    }
    // Disk/permission failures or an external reference in `plan`'s latest
    // publication invalidate an orphan claim. The caller holds the writer, so
    // publication cannot race this check and trash; an external edit after
    // the plan's walk and not yet published remains outside this lock.
    pub(super) fn check_orphan_asset(&self, file: &FileId, plan: &PlanView) -> Result<(), Why> {
        let Some(name) = file.as_str().strip_prefix("assets/") else {
            return Err(Why::Refused(Refusal::InvalidTarget(file.as_str().into())));
        };
        // Never the launch checkpoint before its diff (ADR 0070): an edit
        // made while Tine was closed may reference this asset. Under the
        // writer a served-but-unreconciled state cannot be observed, since
        // `checkpoint::launch_from` holds the writer from serving until
        // Ready, so the plain view here is the reconciled one.
        let view = plan.latest(self.store).map_err(|error| {
            Why::Failed(
                io::Error::other(format!("asset reference inventory unavailable: {error:?}"))
                    .into(),
            )
        })?;
        let check = || self.store.asset_referenced_in(&view, name);
        #[cfg(feature = "test-faults")]
        let check = || tine_base::cost_counters::orphan_check(check);
        if check().map_err(|error| Why::Failed(error.into()))? {
            return Err(Why::Refused(Refusal::AssetReferenced));
        }
        Ok(())
    }
}
impl PagePlan<'_> {
    /// Stage-2 test injections for `file`, then its path.
    pub(super) fn stage2_faults(
        &self,
        file: &FileId,
        old: Option<&[u8]>,
        index: usize,
    ) -> Result<PathBuf, Why> {
        let path = self.path(file)?;
        if fault(self.store, FaultPoint::Stage2ConfigExternal) {
            atomic_write(&path, b"{:external true :start-of-week 1}\n").map_err(failed)?;
        }
        if fault(self.store, FaultPoint::Stage2ValidSidecar) {
            let external = b"{:highlights [] :foreign \"external\"}";
            let result = if old.is_some() {
                atomic_write(&path, external)
            } else {
                atomic_write_new(&path, external)
            };
            result.map_err(failed)?;
        }
        if fault(self.store, FaultPoint::Stage2Mismatch)
            || fault(self.store, FaultPoint::Stage2MismatchAt(index))
        {
            let result = if old.is_some() {
                atomic_write(&path, b"external stage-2")
            } else {
                atomic_write_new(&path, b"external stage-2")
            };
            result.map_err(failed)?;
        }
        if fault(self.store, FaultPoint::Stage2ExternalDelete) {
            #[cfg(any(test, feature = "test-faults"))]
            inject_external_delete(&path).map_err(failed)?;
        }
        Ok(path)
    }

    /// Stage-2 base-revision check: `file` still holds `old` (absent for
    /// `None`). Scenario: an external editor or sync service wrote the file
    /// after preflight staged it (refusal table: base-revision conflict).
    pub(super) fn verify(
        &self,
        file: &FileId,
        old: Option<&[u8]>,
        index: usize,
    ) -> Result<(), Why> {
        let path = self.stage2_faults(file, old, index)?;
        match if self.page(file) {
            crate::model::read_parse_bytes(&path)
        } else {
            fs::read(path)
        } {
            Ok(now) if old == Some(now.as_slice()) => Ok(()),
            Ok(now) => Err(Why::Conflict {
                file: file.clone(),
                disk: Some(FileRev::from_bytes(&now)),
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound && old.is_none() => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(Why::Conflict {
                file: file.clone(),
                disk: None,
            }),
            Err(error) => Err(Why::Failed(error.into())),
        }
    }
}
impl Store {
    /// Whether a streaming descriptor still names the live validated file.
    /// Cost O(1) open/identity checks, no content read. IO/path failures are
    /// errors; false means external editor/sync replacement. A later external
    /// replacement can still occur after this observation.
    pub fn read_is_current(&self, file: &FileId, input: &File) -> Result<bool, StoreError> {
        let (live, _) = self.open_read(file)?;
        let held = same_file::Handle::from_file(input.try_clone().map_err(StoreError::from_io)?)
            .map_err(StoreError::from_io)?;
        let current = same_file::Handle::from_file(live).map_err(StoreError::from_io)?;
        Ok(held == current)
    }
}
