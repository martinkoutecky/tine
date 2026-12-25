//! Memory-only storage evidence. Each terminal outcome adds one relaxed
//! atomic increment; no names, payloads, file I/O or extra locks enter here.
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering::Relaxed};

// Retain counts when a graph closes and reopens during this process. The path
// is only an in-memory lookup key and never enters the exported snapshot.
pub fn for_graph(root: &std::path::Path) -> std::sync::Arc<StorageCounters> {
    use std::sync::{Arc, Mutex, OnceLock};
    static GRAPHS: OnceLock<
        Mutex<std::collections::BTreeMap<std::path::PathBuf, Arc<StorageCounters>>>,
    > = OnceLock::new();
    GRAPHS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(root.into())
        .or_default()
        .clone()
}

/// Why a device-local draft namespace was adopted. Closed privacy-safe tokens.
#[derive(Clone, Copy)]
pub enum DraftAdoptionReason {
    /// The iOS Documents container changed its absolute location.
    AppContainerMove,
    /// The user explicitly recovered orphan drafts into this graph.
    UserRecovery,
}

/// The post-rename proof a page save could not make, so it ended Uncertain
/// (GH #811: every save of one Android 16 phone was Uncertain and its toast
/// named no step). Closed tokens; no names, paths or stamp values.
#[derive(Clone, Copy)]
pub enum UncertainProof {
    /// The parent directory's sync failed (its step and errno are in the toast).
    DirectorySync,
    /// The post-rename read established no stamp for the published file.
    PublicationUnread,
    /// The post-rename read found other bytes than the save wrote.
    PublicationDiffers,
    /// No regular file stood at the page path after the directory sync.
    PublicationMissing,
    /// The file at the page path had other metadata after the directory sync
    /// than the post-rename read's handle (M3-1).
    PublicationChanged(StampChange),
}

/// How the post-sync stamp differs from the publication stamp: which fields,
/// and the time and size deltas (actual minus published), never the values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StampChange {
    pub modified_ns: Option<i64>,
    pub size: Option<i64>,
    pub identity_device: bool,
    pub identity_file: bool,
    pub change_time_ns: Option<i64>,
}

/// `i64::MIN` stands for "no delta recorded" (never a real delta here).
const NO_DELTA: i64 = i64::MIN;

#[derive(Default)]
struct UncertainProofs {
    directory_sync: AtomicU64,
    publication_unread: AtomicU64,
    publication_differs: AtomicU64,
    publication_missing: AtomicU64,
    publication_changed: AtomicU64,
    changed_modified: AtomicU64,
    changed_size: AtomicU64,
    changed_identity_device: AtomicU64,
    changed_identity_file: AtomicU64,
    changed_change_time: AtomicU64,
    last_modified_ns: AtomicI64,
    last_size: AtomicI64,
    last_change_time_ns: AtomicI64,
}

impl UncertainProofs {
    fn record(&self, proof: UncertainProof) {
        let counter = match proof {
            UncertainProof::DirectorySync => &self.directory_sync,
            UncertainProof::PublicationUnread => &self.publication_unread,
            UncertainProof::PublicationDiffers => &self.publication_differs,
            UncertainProof::PublicationMissing => &self.publication_missing,
            UncertainProof::PublicationChanged(change) => {
                for (changed, counter) in [
                    (change.modified_ns.is_some(), &self.changed_modified),
                    (change.size.is_some(), &self.changed_size),
                    (change.identity_device, &self.changed_identity_device),
                    (change.identity_file, &self.changed_identity_file),
                    (change.change_time_ns.is_some(), &self.changed_change_time),
                ] {
                    if changed {
                        counter.fetch_add(1, Relaxed);
                    }
                }
                self.last_modified_ns
                    .store(change.modified_ns.unwrap_or(NO_DELTA), Relaxed);
                self.last_size
                    .store(change.size.unwrap_or(NO_DELTA), Relaxed);
                self.last_change_time_ns
                    .store(change.change_time_ns.unwrap_or(NO_DELTA), Relaxed);
                &self.publication_changed
            }
        };
        counter.fetch_add(1, Relaxed);
    }

    fn snapshot(&self) -> serde_json::Value {
        let delta = |value: &AtomicI64| match value.load(Relaxed) {
            NO_DELTA => serde_json::Value::Null,
            value => value.into(),
        };
        let changed = self.publication_changed.load(Relaxed);
        // The deltas hold a value only once a change was recorded.
        let last = (changed > 0).then(|| {
            serde_json::json!({
                "modifiedDeltaNs": delta(&self.last_modified_ns),
                "sizeDelta": delta(&self.last_size),
                "changeTimeDeltaNs": delta(&self.last_change_time_ns),
            })
        });
        serde_json::json!({
            "directorySync": self.directory_sync.load(Relaxed),
            "publicationUnread": self.publication_unread.load(Relaxed),
            "publicationDiffers": self.publication_differs.load(Relaxed),
            "publicationMissing": self.publication_missing.load(Relaxed),
            "publicationChanged": changed,
            "changedFields": {
                "modified": self.changed_modified.load(Relaxed),
                "size": self.changed_size.load(Relaxed),
                "identityDevice": self.changed_identity_device.load(Relaxed),
                "identityFile": self.changed_identity_file.load(Relaxed),
                "changeTime": self.changed_change_time.load(Relaxed),
            },
            "lastChange": last,
        })
    }
}

/// The custody source witness's steps, in `page_host::io::WitnessStep`'s
/// order: closed tokens, no names or paths.
const SOURCE_WITNESS_STEPS: [&str; 8] = [
    "containment",
    "open",
    "read",
    "fileSync",
    "reread",
    "changed",
    "directorySync",
    "replaced",
];

#[derive(Default)]
pub struct StorageCounters {
    pub published: AtomicU64,
    pub uncertain: AtomicU64,
    pub failed: AtomicU64,
    pub drafts_written: AtomicU64,
    pub drafts_recovered: AtomicU64,
    /// Case moves a launch finished from their temporary entry (GS1).
    pub case_moves_completed: AtomicU64,
    /// Temporary case-move entries a launch kept in trash: their spelling was taken.
    pub case_moves_kept_in_trash: AtomicU64,
    container_adoptions: AtomicU64,
    user_adoptions: AtomicU64,
    uncertain_proofs: UncertainProofs,
    /// Failed custody source witnesses, one per failure, by failing step.
    source_witness_failed: [AtomicU64; SOURCE_WITNESS_STEPS.len()],
}

impl StorageCounters {
    pub fn adopted(&self, reason: DraftAdoptionReason) {
        let counter = match reason {
            DraftAdoptionReason::AppContainerMove => &self.container_adoptions,
            DraftAdoptionReason::UserRecovery => &self.user_adoptions,
        };
        counter.fetch_add(1, Relaxed);
    }

    /// Which proof a page save that ended Uncertain could not make (GH #811).
    pub fn uncertain_proof(&self, proof: UncertainProof) {
        self.uncertain_proofs.record(proof);
    }

    /// A custody source witness failed at step `step` (an index into
    /// `SOURCE_WITNESS_STEPS`): one record per failed witness.
    pub fn source_witness_failed(&self, step: usize) {
        self.source_witness_failed[step].fetch_add(1, Relaxed);
    }

    pub fn snapshot(&self) -> serde_json::Value {
        let witness_failures: serde_json::Map<String, serde_json::Value> = (SOURCE_WITNESS_STEPS
            .iter())
        .zip(&self.source_witness_failed)
        .map(|(step, count)| ((*step).to_owned(), count.load(Relaxed).into()))
        .collect();
        #[allow(unused_mut)]
        let mut report = serde_json::json!({
            "scope": "since-launch",
            "pageSaves": {
                "published": self.published.load(Relaxed),
                "uncertain": self.uncertain.load(Relaxed),
                "failedOrRefused": self.failed.load(Relaxed),
                // Page saves only; a deletion's Uncertain trash steps are not split.
                "uncertainProof": self.uncertain_proofs.snapshot(),
            },
            "draftsWritten": self.drafts_written.load(Relaxed),
            "draftsRecovered": self.drafts_recovered.load(Relaxed),
            "caseMovesFinishedAtLaunch": {
                "completed": self.case_moves_completed.load(Relaxed),
                "keptInTrash": self.case_moves_kept_in_trash.load(Relaxed),
            },
            // Failed custody source witnesses by step (the pair keeps its
            // draft each time).
            "custodySourceWitnessFailed": witness_failures,
            "draftNamespaceAdoptions": {
                "appContainerMove": self.container_adoptions.load(Relaxed),
                "userRecovery": self.user_adoptions.load(Relaxed),
            },
            // Tine has no general storage-backend classifier. Do not infer
            // a filesystem or cloud provider from a graph's private path.
            "backendClass": "unclassified",
        });
        #[cfg(target_os = "android")]
        {
            report["androidMtimeReset"] = serde_json::json!({
                "scope": "process-since-launch",
                "succeeded": crate::atomic_file::ANDROID_MTIME_RESET_SUCCEEDED.load(Relaxed),
                "failed": crate::atomic_file::ANDROID_MTIME_RESET_FAILED.load(Relaxed),
            });
        }
        #[cfg(target_os = "windows")]
        let report = {
            let mut report = report;
            let (succeeded, failed) = crate::directory_durability::windows_directory_flushes();
            report["windowsDirectoryFlush"] = serde_json::json!({
                "scope": "process-since-launch",
                "apiSucceeded": succeeded,
                "apiFailed": failed,
            });
            report
        };
        report
    }
}

#[cfg(all(test, target_os = "windows"))]
mod windows_flush_report_tests {
    /// The report carries tine-files' process-wide Windows directory flush
    /// counts: one private directory flush moves the reported total by at
    /// least one, and the report never runs ahead of the counters.
    #[test]
    fn the_report_carries_the_process_wide_windows_flush_counts() {
        let total = |report: &serde_json::Value| {
            let flush = &report["windowsDirectoryFlush"];
            assert_eq!(flush["scope"], "process-since-launch");
            flush["apiSucceeded"].as_u64().unwrap() + flush["apiFailed"].as_u64().unwrap()
        };
        let before = total(&super::StorageCounters::default().snapshot());
        let dir = tempfile::tempdir().unwrap();
        crate::directory_durability::sync_private_directory(dir.path()).unwrap();
        let after = total(&super::StorageCounters::default().snapshot());
        let (succeeded, failed) = crate::directory_durability::windows_directory_flushes();
        assert!(after >= before + 1);
        assert!(after <= succeeded + failed);
    }
}
