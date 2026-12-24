//! Same committed programs and observed-state driver on real files. ModelFs
//! is a physical witness ledger: readable entries and results are independently
//! checked against the native adapter at every phase. Stable entries represent
//! API witnesses, not power-cut evidence. Power and speculative `.fail()` forks
//! stay ModelFs-only, explicitly excluded by the corpus selector below.
use super::*;
use crate::page_host::io::{
    DraftStatus, IoResult, MoveResult, PagePublished, SourceWitness, Witness,
};
use crate::page_host::production::ProductionIo;
use std::fs;
use std::io;
use std::path::PathBuf;

/// Replay the model's phase-boundary root schedules on real directories. The
/// model's interior mkdir schedules are separately pinned by bounded-creation
/// tests: the production filesystem has no general syscall scheduler.
#[test]
fn l9_native_and_model_refuse_the_same_detached_root_phases() {
    for replaced in [false, true] {
        if replaced && cfg!(target_os = "android") {
            continue; // The Android fallback does not claim replacement identity.
        }
        for phase in [
            Phase::Read,
            Phase::PageTemp,
            Phase::PageRename,
            Phase::PageSync,
            Phase::TrashMove,
        ] {
            let temp = tempfile::tempdir().unwrap();
            let graph = temp.path().join("graph");
            fs::create_dir(&graph).unwrap();
            fs::write(graph.join("a.md"), b"original").unwrap();
            let mut native = ProductionIo::attach(
                &graph,
                &temp.path().join("app"),
                "native",
                &graph.join("logseq/.recycle"),
            );
            let mut model = ModelFs::default();
            model.external("a.md", Some(Arc::from(&b"original"[..])), true);
            if phase == Phase::PageRename {
                native
                    .page_temp("a.md", &Some(Arc::from(&b"typed"[..])), &[])
                    .unwrap();
                model
                    .page_temp("a.md", &Some(Arc::from(&b"typed"[..])), &[])
                    .unwrap();
            }
            fs::rename(&graph, temp.path().join("moved")).unwrap();
            if replaced {
                fs::create_dir(&graph).unwrap();
            }
            model.inject(
                phase,
                [if replaced {
                    Fault::RootReplaced(0)
                } else {
                    Fault::RootGone(0)
                }],
            );
            let exercise = |fs: &mut dyn HostIo| -> IoResult<()> {
                match phase {
                    Phase::Read => fs.read_page("a.md").map(|_| ()),
                    Phase::PageTemp => fs.page_temp("a.md", &Some(Arc::from(&b"typed"[..])), &[]),
                    Phase::PageRename => fs.page_publish("a.md", None).map(|_| ()),
                    Phase::PageSync => fs.page_sync("a.md").map(|_| ()),
                    Phase::TrashMove => fs.trash_move("a.md", ".recycle/payload").result,
                    _ => unreachable!(),
                }
            };
            assert_eq!(
                exercise(&mut native).unwrap_err().operation,
                Some("GraphRootMoved")
            );
            assert_eq!(
                exercise(&mut model).unwrap_err().operation,
                Some("GraphRootMoved")
            );
            assert_eq!(
                fs::read(temp.path().join("moved/a.md")).unwrap(),
                b"original"
            );
            assert!(!graph.join("a.md").exists());
        }
    }
}

struct NativeFs {
    root: tempfile::TempDir,
    graph: PathBuf,
    app: PathBuf,
    trash: PathBuf,
    native: ProductionIo,
    ledger: ModelFs,
    count: usize,
}

impl NativeFs {
    /// A source witness's native answer, which the ledger's model of the
    /// same input must match: both hold the original (D or W: a weak
    /// ledger graph over a strong native one), or both failed.
    fn agree(&self, page: &str, native: SourceWitness, ledger: SourceWitness) -> SourceWitness {
        let failed = |w: SourceWitness| matches!(w, SourceWitness::Failed(_));
        assert_eq!(
            failed(native),
            failed(ledger),
            "source witness of {page}: native {native:?}, ledger {ledger:?}"
        );
        native
    }

    fn check_readable(&self) {
        for p in 0..self.count {
            let twin = self.graph.join(format!("{p:04}.org"));
            assert_eq!(
                fs::read(twin).ok(),
                self.ledger
                    .files
                    .get(&format!("graph/{p:04}.org"))
                    .map(|b| b.to_vec()),
                "native claimant occupancy"
            );
            let bytes = match fs::read(self.graph.join(key(p))) {
                Ok(bytes) => Some(Arc::<[u8]>::from(bytes)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => panic!("native graph read: {error}"),
            };
            assert_eq!(
                bytes,
                self.ledger.files.get(&format!("graph/{}", key(p))).cloned()
            );
        }
        let real: BTreeMap<_, _> = fs::read_dir(self.app.join("drafts-v2/native"))
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".draft"))
            .map(|entry| {
                (
                    entry.file_name().into_string().unwrap(),
                    fs::read(entry.path()).unwrap(),
                )
            })
            .collect();
        let ledger: BTreeMap<_, _> = self.ledger.draft_files(false).into_iter().collect();
        assert_eq!(real, ledger, "readable native draft files");
        assert_eq!(
            self.native
                .draft_files(false)
                .into_iter()
                .collect::<BTreeMap<_, _>>(),
            real
        );
        let mut real_trash: Vec<_> = fs::read_dir(&self.trash)
            .unwrap()
            .map(|entry| fs::read(entry.unwrap().path()).unwrap())
            .collect();
        let mut ledger_trash: Vec<_> = self
            .ledger
            .files
            .iter()
            .filter(|(key, _)| key.starts_with("trash/"))
            .map(|(_, bytes)| bytes.to_vec())
            .collect();
        real_trash.sort();
        ledger_trash.sort();
        assert_eq!(real_trash, ledger_trash, "native trash bytes");
        let real_markers: BTreeMap<_, _> =
            fs::read_dir(self.app.join("drafts-v2/native/trash-custody"))
                .into_iter()
                .flatten()
                .map(|entry| entry.unwrap())
                .map(|entry| {
                    (
                        entry.file_name().into_string().unwrap(),
                        fs::read(entry.path()).unwrap(),
                    )
                })
                .collect();
        let ledger_markers: BTreeMap<_, _> = self
            .ledger
            .files
            .iter()
            .filter_map(|(key, bytes)| {
                Some((
                    key.strip_prefix("draft/trash-custody/")?.to_string(),
                    bytes.to_vec(),
                ))
            })
            .collect();
        assert_eq!(real_markers, ledger_markers, "native custody markers");
        assert!(self.root.path().exists());
    }

    fn phase<T: std::fmt::Debug + PartialEq>(
        &mut self,
        phase: Phase,
        model: impl FnOnce(&mut ModelFs) -> IoResult<T>,
        native: impl FnOnce(&mut ProductionIo) -> IoResult<T>,
    ) -> IoResult<T> {
        if let Some(fault) = self
            .ledger
            .faults
            .get(&phase)
            .and_then(|faults| faults.front())
        {
            assert!(
                matches!(fault, Fault::Before),
                "native corpus only injects pre-phase errors"
            );
            self.native
                .faults
                .insert(phase, [io::ErrorKind::Other].into());
        } else if self.ledger.weak_graph && matches!(phase, Phase::PageSync | Phase::TrashSync) {
            tine_files::directory_durability::SYNC_ERROR
                .with(|error| error.set(Some(io::ErrorKind::InvalidInput)));
        }
        let expected = model(&mut self.ledger);
        let actual = native(&mut self.native);
        // The one-shot seam must not leak into a later phase that did not use it.
        tine_files::directory_durability::SYNC_ERROR.with(|error| error.set(None));
        assert_eq!(
            actual.as_ref().map_err(|e| e.kind),
            expected.as_ref().map_err(|e| e.kind),
            "{phase:?}"
        );
        self.check_readable();
        actual
    }
}

/// The ledger's readable pages as real files under `dir`, for evaluating a
/// production predicate over them (C3 occupancy in `slot_refusal`).
pub(super) fn write_pages(ledger: &ModelFs, dir: &std::path::Path) {
    fs::create_dir(dir).unwrap();
    for (path, bytes) in &ledger.files {
        if let Some(page) = path.strip_prefix("graph/") {
            if page.ends_with(".md") || page.ends_with(".org") {
                fs::write(dir.join(page), bytes).unwrap();
            }
        }
    }
}

impl ConformanceIo for NativeFs {
    fn fresh(profile: &str, count: usize) -> Self {
        let root = match std::env::var_os("TINE_HOST_FS_ROOT") {
            Some(base) => tempfile::tempdir_in(base).unwrap(),
            None => tempfile::tempdir().unwrap(),
        };
        let graph = root.path().join("graph");
        let app = root.path().join("app");
        let trash = graph.join("logseq/.recycle");
        fs::create_dir_all(&graph).unwrap();
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(&trash).unwrap();
        let ledger = ModelFs::fresh(profile, count);
        for (key, bytes) in &ledger.files {
            if let Some(page) = key.strip_prefix("graph/") {
                fs::write(graph.join(page), bytes).unwrap();
            }
        }
        let native = ProductionIo::attach(&graph, &app, "native", &trash);
        Self {
            root,
            graph,
            app,
            trash,
            native,
            ledger,
            count,
        }
    }
    fn physical(&self) -> &ModelFs {
        &self.ledger
    }
    fn physical_mut(&mut self) -> &mut ModelFs {
        &mut self.ledger
    }
    fn external(&mut self, page: &str, bytes: Text, durable: bool) {
        match &bytes {
            Some(bytes) => {
                if durable {
                    tine_files::atomic_file::atomic_write(&self.graph.join(page), bytes).unwrap();
                } else {
                    fs::write(self.graph.join(page), bytes).unwrap();
                }
            }
            None => {
                if self.graph.join(page).exists() {
                    fs::remove_file(self.graph.join(page)).unwrap();
                }
                if durable {
                    tine_files::directory_durability::sync_directory_entry(&self.graph).unwrap();
                }
            }
        }
        self.ledger.external(page, bytes, durable);
        self.check_readable();
    }
    fn crash(&mut self) {
        self.ledger.crash();
        self.native = ProductionIo::attach(&self.graph, &self.app, "native", &self.trash);
        self.check_readable();
    }
    fn power(&mut self, _keep: &BTreeSet<String>, _keep_drafts: bool) {
        panic!("power cuts are excluded from the native corpus");
    }
    fn fork(&self) -> Option<Self> {
        None
    }
}

impl HostIo for NativeFs {
    fn spelling(&self, key: &str) -> String {
        self.native.spelling(key)
    }
    fn spell(&mut self, key: &str, spelling: &str) {
        self.ledger.spell(key, spelling);
        self.native.spell(key, spelling);
    }
    fn page_twin(&mut self, page: &str) -> IoResult<Option<String>> {
        self.native.page_twin(page)
    }
    fn launch_displaced(&mut self, recovered: &[(&str, &super::drafts::Record)]) {
        self.native.launch_displaced(recovered);
    }
    fn graph_launch(
        &mut self,
        pages: &BTreeSet<String>,
        sources: &[(String, Text)],
    ) -> Vec<SourceWitness> {
        let native = self.native.graph_launch(pages, sources);
        (sources.iter().zip(native))
            .map(|((page, bytes), native)| {
                let ledger = self.ledger.source_witnessed(page, bytes);
                self.agree(page, native, ledger)
            })
            .collect()
    }
    fn page_finish(&mut self, page: &str) {
        self.ledger.page_finish(page);
        self.native.page_finish(page);
        self.check_readable();
    }
    fn read_page(&mut self, page: &str) -> IoResult<Text> {
        self.phase(
            Phase::Read,
            |fs| fs.read_page(page),
            |fs| fs.read_page(page),
        )
    }
    fn page_temp(&mut self, page: &str, bytes: &Text, records: &[String]) -> IoResult<()> {
        self.phase(
            Phase::PageTemp,
            |fs| fs.page_temp(page, bytes, records),
            |fs| fs.page_temp(page, bytes, records),
        )
    }
    fn page_publish(&mut self, page: &str, expected: Option<&[u8]>) -> IoResult<PagePublished> {
        self.phase(
            Phase::PageRename,
            |fs| fs.page_publish(page, expected),
            |fs| fs.page_publish(page, expected),
        )
    }
    fn page_sync(&mut self, page: &str) -> IoResult<Witness> {
        self.phase(
            Phase::PageSync,
            |fs| fs.page_sync(page),
            |fs| fs.page_sync(page),
        )
    }
    fn durable_page(&mut self, page: &str) -> bool {
        // The ledger is the refined model's answer; the native adapter must
        // not certify more than it does.
        let ledger = self.ledger.durable_page(page);
        let native = self.native.durable_page(page);
        assert!(
            !native || ledger || self.ledger.weak_graph,
            "native witness beyond the ledger: {page}"
        );
        ledger
    }
    fn source_witnessed(&mut self, page: &str, bytes: &Text) -> SourceWitness {
        // The native witness is the answer; the ledger models the same
        // witness input (and a durable witness's flush), so it must agree.
        let native = self.native.source_witnessed(page, bytes);
        let ledger = self.ledger.source_witnessed(page, bytes);
        self.agree(page, native, ledger)
    }
    fn release_durable(&mut self, page: &str) {
        // Only the native witness is bounded; the ledger's is the model's
        // physical durability, which no release changes.
        self.native.release_durable(page);
    }
    fn trash_payload(&self, page: &str, id: &str) -> String {
        self.native.trash_payload(page, id)
    }
    fn valid_trash_payload(&self, payload: &str) -> bool {
        self.native.valid_trash_payload(payload)
    }
    fn trash_move(&mut self, page: &str, name: &str) -> MoveResult {
        let mut removed = None;
        let result = self.phase(
            Phase::TrashMove,
            |fs| {
                let moved = fs.trash_move(page, name);
                Ok((moved.removed, moved.result))
            },
            |fs| {
                let moved = fs.trash_move(page, name);
                removed = moved.removed.clone();
                Ok((moved.removed, moved.result))
            },
        );
        MoveResult {
            removed,
            result: result.unwrap().1,
        }
    }
    fn trash_sync(&mut self, page: &str, payload: &str) -> IoResult<Witness> {
        self.phase(
            Phase::TrashSync,
            |fs| fs.trash_sync(page, payload),
            |fs| fs.trash_sync(page, payload),
        )
    }
    fn custody_write(&mut self, name: &str, bytes: &[u8]) -> IoResult<()> {
        self.phase(
            Phase::CustodyWrite,
            |fs| fs.custody_write(name, bytes),
            |fs| fs.custody_write(name, bytes),
        )
    }
    fn custody_retire(&mut self, name: &str) -> IoResult<()> {
        self.phase(
            Phase::CustodyRetire,
            |fs| fs.custody_retire(name),
            |fs| fs.custody_retire(name),
        )
    }
    fn custody_markers(&mut self) -> Result<Vec<(String, Vec<u8>)>, String> {
        let expected = self.ledger.custody_markers();
        let actual = self.native.custody_markers();
        assert_eq!(
            actual.as_ref().ok(),
            expected.as_ref().ok(),
            "custody markers"
        );
        actual
    }
    fn draft_files(&self, durable: bool) -> Vec<(String, Vec<u8>)> {
        self.native.draft_files(durable)
    }
    fn draft_changes(&mut self) -> Vec<(String, Option<Vec<u8>>)> {
        // The host's index is checked against the durable census itself
        // (`Host::logical_drafts` under test); the ledger only keeps pace.
        self.ledger.draft_changes();
        self.native.draft_changes()
    }
    fn saved_since(&self, page: &str, record: &str) -> bool {
        // Another program's test write can share the record's clock tick, so
        // the ledger's order is the answer; the native one never adds to it.
        let ledger = self.ledger.saved_since(page, record);
        let native = self.native.saved_since(page, record);
        assert!(!native || ledger, "native date beyond the ledger: {page}");
        ledger
    }
    fn draft_temp(&mut self, name: &str, bytes: &[u8], dated: &Dated) -> IoResult<()> {
        self.phase(
            Phase::DraftTemp,
            |fs| fs.draft_temp(name, bytes, dated),
            |fs| fs.draft_temp(name, bytes, dated),
        )
    }
    fn draft_rename(&mut self, name: &str) -> IoResult<()> {
        self.phase(
            Phase::DraftRename,
            |fs| fs.draft_rename(name),
            |fs| fs.draft_rename(name),
        )
    }
    fn draft_unlink(&mut self, name: &str) -> IoResult<()> {
        self.phase(
            Phase::DraftUnlink,
            |fs| fs.draft_unlink(name),
            |fs| fs.draft_unlink(name),
        )
    }
    fn draft_sync(&mut self) -> IoResult<Witness> {
        let result = self.phase(Phase::DraftSync, |fs| fs.draft_sync(), |fs| fs.draft_sync());
        assert_eq!(
            self.native
                .draft_files(true)
                .into_iter()
                .collect::<BTreeMap<_, _>>(),
            self.ledger.draft_files(true).into_iter().collect()
        );
        result
    }
    fn quarantine(&mut self, name: &str) -> IoResult<()> {
        self.phase(
            Phase::Quarantine,
            |fs| fs.quarantine(name),
            |fs| fs.quarantine(name),
        )
    }
    fn draft_status(&self) -> DraftStatus {
        self.native.draft_status()
    }
    fn drafts_unsynced(&mut self) {
        self.ledger.drafts_unsynced();
        self.native.drafts_unsynced();
    }
    fn drafts_reprobe(&mut self) -> Result<(), String> {
        let expected = self.ledger.drafts_reprobe();
        let actual = self.native.drafts_reprobe();
        assert_eq!(actual.is_ok(), expected.is_ok(), "re-probe");
        actual
    }
}

/// Why a scenario stays ModelFs-only: native has no power cut (`power`
/// panics) and cannot fork a speculative probe other than a single refusal.
fn excluded(program: &Value) -> Option<&'static str> {
    let values = program.as_array()?;
    if values.first().and_then(Value::as_str) == Some("fail") {
        let probe = &values[1];
        return (!(probe.as_array().is_some_and(|ops| ops.len() == 1)
            && probe[0][0] == "action"
            && matches!(
                probe[0][1].as_str(),
                Some("opApply" | "planCreate" | "opDelete" | "opRename")
            )))
        .then_some("fork-probe");
    }
    if values.first().and_then(Value::as_str) == Some("action")
        && values
            .get(1)
            .and_then(Value::as_str)
            .is_some_and(|name| name.starts_with("power"))
    {
        return Some("power");
    }
    values.iter().find_map(excluded)
}

// F9 ledger: a scenario leaving native coverage, or ending at a declared
// refinement instead of its full outcome, must be added here deliberately.
/// ModelFs-only scenarios, with the `excluded` reason.
const NATIVE_MODELFS_ONLY: &[&str] = &[
    "mMDE:power",
    "mMForgetChoice:power",
    "mMLS:power",
    "mMQ:power",
    "mMRE:power",
    "mMTS:power",
    "ownApplyRename:fork-probe",
    "ownDeleteRevertedByPower:power",
    "ownDeleteTrashPower:power",
    "ownLoadRenameTargetPower0:power",
    "ownLoadRenameTargetPower1:power",
    "ownLoadRenameTargetPower2:power",
    "ownLoadRenameTargetPower3:power",
    "ownLoadRenameTargetPower4:power",
    "ownLoadRenameTargetPower5:power",
    "ownLoadRenameTargetPower6:power",
    "ownLoadRenameTargetPower7:power",
    "ownMergeCrashSrcFirst:fork-probe",
    "ownMergeSrcWaits:fork-probe",
    "ownMergeSrcWaitsUncertain:fork-probe",
    "ownOrderAcceptedAcrossCrash:fork-probe",
    "ownOrderFailingDstKeepsSrc:fork-probe",
    "ownOrderRefWaitsForDst:fork-probe",
    "ownOrderSrcWaitsForDst:fork-probe",
    "ownOrderSrcWaitsForRef:fork-probe",
    "ownOrderUncertainDstHolds:fork-probe",
    "ownRenamePower:power",
    "ownSlotPowerKeepsClaim:power",
    "qBareRenameDraftDiscarded:power",
    "qCrashForgetsUncertain:power",
    "qCrashForgetsUncertainCold:power",
    "qDiscardAfterExemptCrash:power",
    "qDiscardDuringUncertainKeepsPromise:power",
    "qDiscardOverVolatileResaves:power",
    "qDiscardOverVolatileRestored:power",
    "qMovePowerAfterSrc:power",
    "qR1DeleteUncertainDiscard:power",
    "qSavedWatermark:power",
    "qUncertainDiscardPower:power",
];

/// Profile runs that end at a named refinement branch.
const NATIVE_REFINEMENTS: &[&str] = &[
    "base/ownRenameRefusedDirtyRef:effective-rename-refinement",
    "R1/ownRenameRefusedDirtyRef:effective-rename-refinement",
    "weak/ownRenameRefusedDirtyRef:effective-rename-refinement",
    "all/ownRenameRefusedDirtyRef:effective-rename-refinement",
    "R1/ownRenameTargetR1:publish-refinement",
    "all/ownRenameTargetR1:publish-refinement",
    "base/ownRenameWaitsForSave:effective-rename-refinement",
    "R1/ownRenameWaitsForSave:effective-rename-refinement",
    "weak/ownRenameWaitsForSave:effective-rename-refinement",
    "all/ownRenameWaitsForSave:effective-rename-refinement",
    "base/ownSlotClaimAfterAdmission:twin-saveFail-refinement",
    "R1/ownSlotClaimAfterAdmission:twin-saveFail-refinement",
    "weak/ownSlotClaimAfterAdmission:twin-saveFail-refinement",
    "all/ownSlotClaimAfterAdmission:twin-saveFail-refinement",
    "base/qOldDraftAfterStaleCrash:older-record-refinement",
    "R1/qOldDraftAfterStaleCrash:older-record-refinement",
    "weak/qOldDraftAfterStaleCrash:older-record-refinement",
    "all/qOldDraftAfterStaleCrash:older-record-refinement",
    "R1/qStaleEqualThenR1:publish-refinement",
    "all/qStaleEqualThenR1:publish-refinement",
];

/// F8: native API/file ordering at each existing temp/rename/sync fault seam.
/// This proves retry and readable whole bytes against ModelFs's independent
/// physical ledger. It makes no claim about losing the machine's page cache.
#[test]
fn native_temp_rename_sync_faults_preserve_whole_bytes_and_retry() {
    for phase in [Phase::PageTemp, Phase::PageRename, Phase::PageSync] {
        let mut fs = NativeFs::fresh("base", 3);
        let page = key(0);
        let old = fs.read_page(&page).unwrap();
        let new = text(3);
        fs.ledger.inject(phase, [Fault::Before]);
        let result = match phase {
            Phase::PageTemp => fs.page_temp(&page, &new, &[]),
            Phase::PageRename => {
                fs.page_temp(&page, &new, &[]).unwrap();
                fs.page_publish(&page, old.as_deref()).map(|_| ())
            }
            Phase::PageSync => {
                fs.page_temp(&page, &new, &[]).unwrap();
                fs.page_publish(&page, old.as_deref()).unwrap();
                fs.page_sync(&page).map(|_| ())
            }
            _ => unreachable!(),
        };
        assert!(
            result.is_err(),
            "native phase {phase:?} must report its injected failure"
        );
        assert_eq!(
            fs.read_page(&page).unwrap(),
            if phase == Phase::PageSync {
                new.clone()
            } else {
                old
            }
        );
        // Repeating from preparation is safe after any of the three errors.
        let current = fs.read_page(&page).unwrap();
        fs.page_temp(&page, &new, &[]).unwrap();
        fs.page_publish(&page, current.as_deref()).unwrap();
        fs.page_sync(&page).unwrap();
        fs.page_finish(&page);
        fs.crash(); // adapter reattach, explicitly not an OS process kill
        assert_eq!(fs.read_page(&page).unwrap(), new);
    }
    eprintln!("F8 native faults: temp=1 rename=1 sync=1, retry=3");
}

#[test]
fn s35_native_creation_positive_control() {
    let mut driver = Driver::<NativeFs>::new_with_io("base", 3);
    super::tests::creation_control(&mut driver, false);
    assert!(driver.host.pages[&key(2)].clean());
}

#[test]
fn s35_native_physical_twin_takes_save_fail() {
    super::tests::creation_control(&mut Driver::<NativeFs>::new_with_io("base", 3), true);
}

#[test]
#[cfg(test)]
fn native_committed_scenarios_in_four_profiles() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../tests/fixtures/s2/scenarios.json")).unwrap();
    assert_eq!(fixture["model_sha256"], Oracle::model_sha());
    let mut ran = vec![];
    let mut skipped = vec![];
    let mut refinements = vec![];
    let mut comparisons = 0;
    let mut twins = 0;
    let mut occupied = 0;
    let mut queued = 0;
    let mut effective = 0;
    for (name, program) in fixture["scenarios"].as_object().unwrap() {
        if !fixture["scenario_pages"][name].is_null() {
            continue;
        }
        if let Some(reason) = excluded(program) {
            skipped.push(format!("{name}:{reason}"));
            continue;
        }
        for oracle in fixture["oracles"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["mutant"] == "none")
        {
            let profile = oracle["profile"].as_str().unwrap();
            let mut driver = Driver::<NativeFs>::new_with_io(profile, 3);
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(||
                driver.program(program.as_array().unwrap()))).unwrap_or_else(|failure| {
                    eprintln!("failure capsule: tested revision = this checkout's HEAD; native {profile}/{name}; expected s3.5 scenario outcome; observed host/model state mismatch; classification=product-or-model divergence");
                    std::panic::resume_unwind(failure)
                });
            twins += driver.twin_failures;
            occupied += driver.occupied_refusals;
            queued += driver.queued_refusals;
            effective += driver.effective_renames;
            if let Err(
                reason @ ("publish-refinement"
                | "older-record-refinement"
                | "twin-saveFail-refinement"
                | "effective-rename-refinement"),
            ) = outcome
            {
                refinements.push(format!("{profile}/{name}:{reason}"));
                continue;
            }
            assert_eq!(
                outcome.map_or_else(|e| e, |_| "pass"),
                oracle["outcomes"][name],
                "native {profile}/{name}"
            );
            comparisons += 1;
        }
        ran.push(name.as_str());
    }
    assert_eq!(skipped, NATIVE_MODELFS_ONLY, "native exclusion ledger");
    assert_eq!(refinements, NATIVE_REFINEMENTS, "native refinement ledger");
    assert_eq!((ran.len(), comparisons), (167, 648));
    assert_eq!((twins, occupied, queued, effective), (4, 0, 0, 8));
    eprintln!(
        "native scenarios: {} selected, {comparisons} profile outcomes; {twins} twin saveFail / {occupied} occupied stutters / {queued} queued stutters / {effective} effective renames; ran={ran:?}; ModelFs-only={skipped:?}; refinement={refinements:?}", ran.len()
    );
}

#[test]
fn native_vehicle_recovery_scenarios_in_four_profiles() {
    super::tests::vehicle_scenarios_through_host::<NativeFs>();
}

/// The s3.6 model's two source-witness traces (`ownFailedWitnessRetains`,
/// `ownUnstableWitnessCancels`), as the phase rule's inputs: the native
/// witness is the answer and the ledger's model of the same input agrees.
#[test]
fn s36_source_witness_traces_native_and_ledger() {
    use crate::page_host::io::WitnessStep;
    let decide = |fs: &mut NativeFs, receiver: Text| {
        let (page, preimage) = (key(0), text(1));
        let bytes = fs.read_page(&page).unwrap();
        let original = Host::<NativeFs>::source_original(&preimage, &bytes, || {
            fs.source_witnessed(&page, &bytes)
        });
        // The receiver's divergent bytes are no certified image.
        let certified = receiver == text(1);
        order::cancel_phase(original, &bytes, certified, false)
    };
    // 1. A durable matching source, a failing root sync, a divergent receiver: Retained.
    let mut fs = NativeFs::fresh("base", 3);
    fs.external(&key(2), text(3), true);
    let root = fs.graph.clone();
    fs.native
        .sync_faults
        .insert(root.clone(), io::ErrorKind::Other);
    fs.ledger
        .witness_faults
        .insert(key(0), WitnessStep::DirectorySync);
    assert_eq!(
        fs.ledger.stable.get(&format!("graph/{}", key(0))).cloned(),
        text(1)
    );
    assert_eq!(decide(&mut fs, text(3)), order::PairPhase::Retained);
    // ... and once the fault clears, the same choice cancels.
    fs.native.sync_faults.remove(&root);
    fs.ledger.witness_faults.remove(&key(0));
    assert_eq!(decide(&mut fs, text(3)), order::PairPhase::Cancelled);

    // 2. The matching bytes are not yet durable: a successful witness makes them so, and cancels.
    let mut fs = NativeFs::fresh("base", 3);
    fs.external(&key(0), text(3), true);
    fs.external(&key(0), text(1), false);
    fs.external(&key(2), text(3), true);
    let stable = format!("graph/{}", key(0));
    assert_eq!(fs.ledger.stable.get(&stable).cloned(), text(3));
    assert_eq!(decide(&mut fs, text(3)), order::PairPhase::Cancelled);
    assert_eq!(
        fs.ledger.stable.get(&stable).cloned(),
        text(1),
        "the witness's durability transition"
    );
}
