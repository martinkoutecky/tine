//! Observed-state driver: the oracle supplies successors, never client input,
//! host fields, physical draft selection or guarantee history.
use super::*;
use crate::page_state::conformance::Oracle;
use io::Phase;
use model_fs::{Fault, ModelFs};
use serde_json::{json, Value};
use tine_names::PageId;

#[path = "conformance_creation.rs"]
mod creation;
#[path = "native_conformance_tests.rs"]
mod native_conformance;
#[path = "native_environment_tests.rs"]
mod native_environment_tests;
#[cfg(windows)]
pub(super) use native_environment_tests::junction;
/// A second path to a folder: a symlink, on Windows a junction.
pub(super) use native_environment_tests::symlink;

/// Test physical environment; the native implementation independently checks
/// the real paths after every production I/O phase. Power stays ModelFs-only.
trait ConformanceIo: HostIo {
    fn inject_env(&mut self, _phase: Phase, _k: usize, _step: model_fs::EnvStep) {
        panic!("environment syscall replay is ModelFs-only until M3");
    }
    fn fresh(profile: &str, count: usize) -> Self;
    fn physical(&self) -> &ModelFs;
    fn physical_mut(&mut self) -> &mut ModelFs;
    fn external(&mut self, page: &str, bytes: Text, durable: bool);
    fn crash(&mut self);
    fn power(&mut self, keep: &BTreeSet<String>, keep_drafts: bool);
    fn fork(&self) -> Option<Self>
    where
        Self: Sized;
}

impl ConformanceIo for ModelFs {
    fn inject_env(&mut self, phase: Phase, k: usize, step: model_fs::EnvStep) {
        self.inject_env(phase, k, step);
    }
    fn fresh(profile: &str, count: usize) -> Self {
        let mut fs = Self {
            weak_graph: matches!(profile, "weak" | "all"),
            ..Self::default()
        };
        for (p, t) in [(0, 1), (1, 2)].into_iter().filter(|(p, _)| *p < count) {
            fs.external(&key(p), text(t), true);
        }
        fs.epochs.clear();
        fs
    }
    fn physical(&self) -> &ModelFs {
        self
    }
    fn physical_mut(&mut self) -> &mut ModelFs {
        self
    }
    fn external(&mut self, page: &str, bytes: Text, durable: bool) {
        self.external(page, bytes, durable);
    }
    fn crash(&mut self) {
        self.crash();
    }
    fn power(&mut self, keep: &BTreeSet<String>, keep_drafts: bool) {
        self.power(keep, keep_drafts);
    }
    fn fork(&self) -> Option<Self> {
        Some(self.clone())
    }
}

#[path = "conformance_values.rs"]
mod values;
use values::*;

#[derive(Clone, Serialize)]
struct Window {
    on: bool,
    text: i64,
    bv: i64,
    pend: bool,
    sent: bool,
    obs: i64,
    conf: bool,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            on: false,
            text: ABSENT,
            bv: -1,
            pend: false,
            sent: false,
            obs: ABSENT,
            conf: false,
        }
    }
}

struct Driver<F: ConformanceIo = ModelFs> {
    host: Host<F>,
    oracle: Oracle,
    /// The pages the last launch found written after their newest record.
    later: Vec<usize>,
    windows: Vec<Window>,
    pending_ids: Vec<Option<u64>>,
    /// The raw version the window held at each admitted Discard, by
    /// (generation, id): the model's `bv`, which the host's Discard does not
    /// carry (`upDiscard` never reads it).
    discard_versions: BTreeMap<(u64, u64), u64>,
    observed: Value,
    versions: BTreeMap<(u64, u64), i64>,
    record_versions: BTreeMap<u64, i64>,
    counter: i64,
    profile: String,
    barriers: usize,
    actions: usize,
    twin_failures: usize,
    owner_failures: usize,
    occupied_refusals: usize,
    queued_refusals: usize,
    effective_renames: usize,
    save_kind_refinements: usize,
    refinement_schedule: bool,
    twin_suffix: bool,
    /// Scripted actions accepted as no-mutation stutters, by why the refined
    /// oracle disabled them (`Driver::continuation`, F4), and action name.
    stutters: BTreeMap<String, usize>,
    /// Negative control: the next refusal of this action mutates a component.
    refusal_mutant: Option<(&'static str, RefusalMutant)>,
    /// Set when replay must end this trace at a lifecycle divergence.
    truncated: Option<String>,
    stepped: bool,
    prepare_operations: bool,
    effect: Option<(String, Vec<Value>, u64, u64)>,
    whole_retires: usize,
    /// Trash keys whose custody a save escaped (R-STORAGE-ERROR).
    escaped: BTreeMap<String, i64>,
    /// The next saveFail lands after this many system calls of its HostIo
    /// call instead of before the call (REVIEW-2b-r2 R1).
    cut: Option<usize>,
    lapsed: std::cell::RefCell<BTreeSet<(i64, usize, usize)>>,
}

/// Everything a refusal must leave untouched.
struct Untouched {
    state: Value,
    files: BTreeMap<String, Arc<[u8]>>,
    stable: BTreeMap<String, Arc<[u8]>>,
    version: u64,
    versions: BTreeMap<(u64, u64), i64>,
}

/// The component a deliberately mutating refusal changes (negative control).
#[derive(Clone, Copy, Debug)]
enum RefusalMutant {
    State,
    Files,
    Stable,
    Version,
    Versions,
}

impl Clone for Driver<ModelFs> {
    fn clone(&self) -> Self {
        self.fork().unwrap()
    }
}

impl Driver<ModelFs> {
    fn new(profile: &str, count: usize) -> Self {
        Self::new_with_io(profile, count)
    }
}

impl<F: ConformanceIo> Driver<F> {
    fn new_with_io(profile: &str, count: usize) -> Self {
        let fs = F::fresh(profile, count);
        let oracle = Oracle::new(profile, count);
        let observed = oracle.state(); // Only the model's fixed init state.
                                       // STEP3 §2: keys register dynamically, as the binding opens them.
        let mut host = Host::new(fs, BTreeMap::new());
        host.test.no_kept_texts = true;
        Self {
            host,
            oracle,
            later: vec![],
            windows: vec![Window::default(); count],
            pending_ids: vec![None; count],
            discard_versions: BTreeMap::new(),
            observed,
            versions: BTreeMap::new(),
            record_versions: BTreeMap::new(),
            counter: 0,
            profile: profile.into(),
            barriers: 0,
            actions: 0,
            twin_failures: 0,
            owner_failures: 0,
            occupied_refusals: 0,
            queued_refusals: 0,
            effective_renames: 0,
            save_kind_refinements: 0,
            refinement_schedule: false,
            twin_suffix: false,
            stutters: BTreeMap::new(),
            refusal_mutant: None,
            truncated: None,
            stepped: false,
            prepare_operations: false,
            effect: None,
            whole_retires: 0,
            escaped: BTreeMap::new(),
            cut: None,
            lapsed: Default::default(),
        }
    }

    fn fork(&self) -> Option<Self> {
        let h = &self.host;
        Some(Self {
            host: Host {
                storage_diag: Arc::new(Default::default()),
                custody: h.custody.clone(),
                retire: h.retire.clone(),
                custody_errors: h.custody_errors.clone(),
                custody_unknown: h.custody_unknown.clone(),
                vehicle_debt: h.vehicle_debt.clone(),
                fs: h.fs.fork()?,
                keys: h.keys.clone(),
                locks: h.locks.clone(),
                lock_ownership: h.lock_ownership.clone(),
                held: h.held.clone(),
                lock_request: h.lock_request.clone(),
                contended: h.contended.clone(),
                drafts: h.drafts.clone(),
                vehicles_of: h.vehicles_of.clone(),
                durable: h.durable.clone(),
                live_ops: h.live_ops.clone(),
                changed: h.changed.clone(),
                pages: h.pages.clone(),
                queue: h.queue.clone(),
                applying: h.applying.clone(),
                outbox: h.outbox.clone(),
                subscriptions: h.subscriptions.clone(),
                events: h.events.clone(),
                aside: h.aside.clone(),
                job: h.job.clone(),
                worker: h.worker.clone(),
                order: h.order.clone(),
                version: h.version,
                wseq: h.wseq,
                incarnation: h.incarnation,
                generation: h.generation,
                last_admitted: h.last_admitted,
                last_applied: h.last_applied,
                admission_open: h.admission_open,
                switch_confirmation: h.switch_confirmation,
                alive: h.alive,
                #[cfg(test)]
                test: Default::default(),
                paused_for_tests: BTreeSet::new(),
            },
            oracle: self.oracle.clone(),
            later: self.later.clone(),
            windows: self.windows.clone(),
            pending_ids: self.pending_ids.clone(),
            discard_versions: self.discard_versions.clone(),
            observed: self.observed.clone(),
            versions: self.versions.clone(),
            record_versions: self.record_versions.clone(),
            counter: self.counter,
            profile: self.profile.clone(),
            barriers: self.barriers,
            actions: self.actions,
            twin_failures: self.twin_failures,
            owner_failures: self.owner_failures,
            occupied_refusals: self.occupied_refusals,
            queued_refusals: self.queued_refusals,
            effective_renames: self.effective_renames,
            save_kind_refinements: self.save_kind_refinements,
            refinement_schedule: self.refinement_schedule,
            twin_suffix: self.twin_suffix,
            stutters: self.stutters.clone(),
            refusal_mutant: self.refusal_mutant,
            truncated: self.truncated.clone(),
            stepped: self.stepped,
            prepare_operations: self.prepare_operations,
            effect: self.effect.clone(),
            whole_retires: self.whole_retires,
            escaped: self.escaped.clone(),
            cut: self.cut,
            lapsed: self.lapsed.clone(),
        })
    }

    fn version(&self, raw: u64) -> i64 {
        if raw == 0 {
            0
        } else {
            self.versions[&(self.host.incarnation, raw)]
        }
    }

    fn raw(&self, version: i64) -> u64 {
        if version <= 0 {
            return 0;
        }
        self.versions
            .iter()
            .find_map(|(&(inc, raw), &v)| {
                (inc == self.host.incarnation && v == version).then_some(raw)
            })
            .unwrap()
    }

    /// STEP2-DESIGN §2's version abstraction, as STEP3 §2 refines it: an
    /// order- and equality-preserving map from `(incarnation, raw)` to model
    /// versions, learned where the host first shows a version (a held page,
    /// its mail, the job) from the model's value in the same position. Host
    /// ranks count registered keys while the model reserves `PAGES.size()`
    /// (L524/L547), so allocation gaps differ and literal numbering cannot be
    /// compared once keys register dynamically (STEP3-REVIEW-1 F8). Every
    /// shown version must map, no model version may have two host versions,
    /// and the map must be strictly increasing; a version a host step shows
    /// that the model did not allocate there fails one of these.
    fn register_versions(&mut self, name: &str, args: &[Value], previous_inc: u64) {
        let model = self.successor(name, args).expect("enabled").state();
        self.learn_versions(&model, previous_inc, name);
    }

    /// The model's next state, a launch with the dates its own ledger gives.
    pub(super) fn successor(&self, name: &str, args: &[Value]) -> Option<Oracle> {
        if name == "launch" {
            self.oracle.launch(&self.later)
        } else {
            self.oracle.next(name, args)
        }
    }

    /// The pages whose newest record is not known to be newer than their file:
    /// what the model's `later` holds before a launch.
    pub(super) fn written_later(&mut self) -> Vec<usize> {
        let scan = drafts::scan(self.host.fs.draft_files(false));
        let stranded = self.host.stranded(&scan);
        let own = (scan.logical.values())
            .filter(|r| stranded.contains(&r.page) || !self.host.known(r, &scan));
        own.map(|r| index(&r.page)).collect()
    }

    /// A physical step the model sees as a stutter learns against its
    /// current state.
    fn learn_versions(&mut self, model: &Value, previous_inc: u64, name: &str) {
        if previous_inc != self.host.incarnation {
            let surviving: BTreeSet<_> = drafts::scan(self.host.fs.draft_files(false))
                .files
                .values()
                .flatten()
                .map(|r| r.wseq)
                .collect();
            self.record_versions
                .retain(|seq, _| surviving.contains(seq));
        }
        let inc = self.host.incarnation;
        let mut shown: Vec<(u64, &Value)> = vec![];
        for p in 0..self.windows.len() {
            if let Some(pg) = self.host.pages.get(&key(p)) {
                shown.push((pg.version, &model["s"]["pages"][p]["ver"]));
            }
            if let Some(m) = self.host.outbox.get(&key(p)) {
                if let Some(pg) = &m.page {
                    shown.push((pg.version, &model["s"]["mb"][p]["ver"]));
                }
                if let Some(a) = &m.answer {
                    shown.push((a.version, &model["s"]["mb"][p]["ack"]));
                }
            }
        }
        if let Some(j) = &self.host.job {
            shown.push((j.version, &model["s"]["job"]["ver"]));
        }
        for (raw, value) in shown {
            let v = value.as_i64().expect("model version");
            if raw == 0 || self.versions.contains_key(&(inc, raw)) {
                continue;
            }
            assert!(
                !self.versions.values().any(|&mapped| mapped == v),
                "{name}: model version {v} already has a host version"
            );
            self.versions.insert((inc, raw), v);
        }
        let mut last = 0;
        for (&(i, raw), &v) in &self.versions {
            assert!(
                v > last,
                "{name}: version map not order-preserving at ({i}, {raw})"
            );
            last = v;
        }
        self.counter = model["g"]["vc"].as_i64().expect("model vc");
        for records in drafts::scan(self.host.fs.draft_files(false)).files.values() {
            for r in records {
                if !self.record_versions.contains_key(&r.wseq) {
                    if let Some(&v) = self.versions.get(&(inc, r.version)) {
                        self.record_versions.insert(r.wseq, v);
                    }
                }
            }
        }
    }

    fn abstract_state(&self) -> Value {
        let drafts = self.host.logical_drafts();
        let pages: Vec<_> = (0..self.windows.len())
            .map(|p| {
                self.host.pages.get(&key(p)).map_or_else(
                    || {
                        json!({"held":false,"buf":ABSENT,"base":ABSENT,"ver":0,
                    "typed":false,"risk":false,"conflict":false,"obs":ABSENT})
                    },
                    |pg| {
                        json!({"held":true,"buf":label(&pg.buf),"base":base(&pg.base),
                    "ver":self.version(pg.version),"typed":pg.typed,"risk":pg.risk,
                    "conflict":pg.conflict,"obs":pg.obs.as_ref().map_or(NONE,label)})
                    },
                )
            })
            .collect();
        let records: Vec<_> = (0..self.windows.len())
            .map(|p| {
                drafts.get(&key(p)).map_or_else(
                    || json!({"bytes":NONE,"base":NONE,"ver":0}),
                    |r| {
                        json!({"bytes":label(&r.bytes),"base":base(&r.base),
                    "ver":self.record_versions[&r.wseq]})
                    },
                )
            })
            .collect();
        let mail: Vec<_> = (0..self.windows.len())
            .map(|p| {
                self.host.outbox.get(&key(p)).map_or_else(
                    || {
                        json!({"on":false,"held":false,"ver":0,"text":ABSENT,
                    "obs":ABSENT,"conf":false,"ack":-1,"took":false})
                    },
                    |m| {
                        json!({"on":true,"held":m.page.is_some(),
                    "ver":m.page.as_ref().map_or(0,|p| self.version(p.version)),
                    "text":m.page.as_ref().map_or(ABSENT,|p| label(&p.buf)),
                    "obs":m.page.as_ref().map_or(ABSENT,|p| p.obs.as_ref().map_or(NONE,label)),
                    "conf":m.page.as_ref().is_some_and(|p|p.conflict),
                    "ack":m.answer.as_ref().map_or(-1,|a|self.version(a.version)),
                    "took":m.answer.as_ref().is_some_and(|a|a.took)})
                    },
                )
            })
            .collect();
        let up: Vec<_> = self
            .host
            .abstract_queue()
            .iter()
            .map(|r| {
                let p = index(&r.page);
                let mut u = json!({"kind":"open","p":p,"q":0,"t":0,"t2":0,
                "bv":0,"bv2":0,"ro":NONE,"cur":r.generation==self.host.generation});
                match &r.kind {
                    RequestKind::Open => {}
                    RequestKind::Close => u["kind"] = json!("close"),
                    RequestKind::Discard { .. } => {
                        u["kind"] = json!("discard");
                        let version = self.discard_versions[&(r.generation, r.id)];
                        u["bv"] = json!(self.version(version));
                    }
                    RequestKind::Submit {
                        bytes,
                        version,
                        resolve,
                    } => {
                        u["kind"] = json!("submit");
                        u["t"] = json!(label(bytes));
                        u["bv"] = json!(self.version(*version));
                        u["ro"] = json!(match resolve {
                            Some(Reviewed::Over(base)) => label(base),
                            _ => NONE,
                        });
                    }
                    RequestKind::Move {
                        receiver,
                        source_text,
                        receiver_text,
                        source_version,
                        receiver_version,
                    } => {
                        u["kind"] = json!("op");
                        u["q"] = json!(index(receiver));
                        u["t"] = json!(label(source_text));
                        u["t2"] = json!(label(receiver_text));
                        u["bv"] = json!(self.version(*source_version));
                        u["bv2"] = json!(self.version(*receiver_version));
                    }
                }
                u
            })
            .collect();
        let job = self.host.job.as_ref().map_or_else(
            || json!({"on":false,"p":0,"bytes":0,"base":0,"ver":0,"phase":0,"ep":0}),
            |j| json!({"on":true,"p":index(&j.page),
                "bytes":label(&j.bytes),"base":base(&j.base),"ver":self.version(j.version),
                "phase":match j.phase { SavePhase::Custody|SavePhase::Temp|SavePhase::Publish|SavePhase::Check=>1,
                    SavePhase::Marker|SavePhase::Rename=>2,SavePhase::TrashSync|SavePhase::DirectorySync=>3 },"ep":j.epoch})
        );
        let disk = |durable| -> Vec<_> {
            (0..self.windows.len())
                .map(|p| label(&self.host.fs.physical().alpha(&key(p), durable)))
                .collect()
        };
        let trash = |files| self.trash_labels(files);
        let gates: Vec<_> = self
            .host
            .order
            .view()
            .filter_map(|(moves, versions, open)| {
                // Declared: after a start the model lets the linking pages of
                // a move go once its removal is cancelled. The host keeps them
                // behind the new page: it waits more and writes nothing else.
                let choice = |src: &str| self.host.order.source_state(src).map(|(_, c)| c);
                let (extra, moves): (Vec<_>, Vec<_>) = moves.iter().partition(|(_, src)| {
                    use order::PairChoice::{Lapsed, SourceDisk};
                    !versions.contains_key(src) && matches!(choice(src), Some(SourceDisk | Lapsed))
                });
                let extra = |key: &str| extra.iter().any(|(dst, _)| dst == key);
                let vers: Vec<_> = (0..self.windows.len())
                    .map(|p| versions.get(&key(p)).filter(|_| !extra(&key(p))))
                    .map(|v| v.map_or(NONE, |v| self.version(*v)))
                    .collect();
                let open: BTreeSet<_> = (open.iter().filter(|k| !extra(k)))
                    .map(|k| index(k))
                    .collect();
                let moves: BTreeSet<_> = (moves.iter())
                    .map(|(dst, src)| (index(dst), index(src)))
                    .collect();
                (!moves.is_empty()).then(|| json!({"moves":moves,"vers":vers,"open":open}))
            })
            .collect();
        let pairs = self.abstract_pairs();
        json!({"alive":self.host.alive,"claimed":self.claims(),"gates":gates,"disk":disk(false),
            "stable":disk(true),"drafts":records,"pages":pages,
            "mb":mail,"up":up,"job":job,"w":self.windows,
            "pairs":pairs,"owners":if self.host.alive { vec![0] } else { vec![] },
            "draftOK":true,
            "trash":trash(&self.host.fs.physical().files),"trashStable":trash(&self.host.fs.physical().stable)})
    }

    /// Whether the removal of a pair lapsed with its source's newer text. The
    /// model writes that down with the text; the host reads it off the file at
    /// the next start, so a stopped host answers what its pair last did.
    fn lapsed(&self, pair: (i64, usize, usize), live: Option<&order::Pair>) -> bool {
        let mut known = self.lapsed.borrow_mut();
        if let Some(live) = live {
            if live.choice == order::PairChoice::Lapsed {
                known.insert(pair);
            } else {
                known.remove(&pair);
            }
        }
        known.contains(&pair)
    }

    fn abstract_pairs(&self) -> Vec<Value> {
        use order::PairPhase;
        let installing = self
            .host
            .worker
            .as_ref()
            .filter(|worker| worker.application.is_some() && worker.task.bytes.is_some())
            .map(|worker| worker.task.name.as_str());
        let files = self
            .host
            .fs
            .draft_files(self.host.alive)
            .into_iter()
            .filter(|(name, _)| Some(name.as_str()) != installing)
            .collect();
        let scan = drafts::scan(files);
        let mut pairs = Vec::new();
        for (name, members) in &scan.pairs {
            let records = &scan.files[name];
            let id = drafts::op_id(name).expect("paired vehicle has an operation id");
            let ends: BTreeSet<_> = members
                .iter()
                .flat_map(|&(dst, src)| [dst as usize, src as usize])
                .collect();
            // Admission reserves one model version per page. Subtracting a
            // member's slot recovers that reservation's start even after a rewrite.
            let vehicle = records
                .iter()
                .map(|r| self.record_versions[&r.wseq] - index(&r.page) as i64)
                .min()
                .unwrap();
            for &(receiver, source) in members {
                let dst = index(&records[receiver as usize].page);
                let src = index(&records[source as usize].page);
                // By endpoints: a settlement rewrite moves the surviving
                // pairs to its new draft before the original leaves.
                let (dst_key, src_key) = (
                    &records[receiver as usize].page,
                    &records[source as usize].page,
                );
                let same =
                    |pair: &&order::Pair| pair.receiver == *dst_key && pair.source == *src_key;
                let live = (self.host.order.paired(name))
                    .and_then(|op| op.pairs.iter().find(same))
                    .or_else(|| self.host.order.live_pair(dst_key, src_key));
                let took = |member| {
                    scan.decisions.values().any(|d| {
                        d.op == id && d.member == member && d.choice == drafts::Choice::TakeDisk
                    })
                };
                let decision = if took(receiver) {
                    "cancelled"
                } else if took(source) {
                    "sourceDisk"
                } else if scan.blocking.values().any(|blocked| blocked == name) {
                    "unreadable"
                } else if self.lapsed((vehicle, dst, src), live) {
                    "disarmed"
                } else {
                    "none"
                };
                let phase = match live.map(|pair| pair.phase) {
                    Some(PairPhase::Held { removed: false }) => "held",
                    Some(PairPhase::Held { removed: true }) => "moved",
                    Some(PairPhase::Settled) => "settled",
                    Some(PairPhase::Disarmed) => "disarmed",
                    Some(PairPhase::Cancelled) => "cancelled",
                    Some(PairPhase::Blocked) => "blocked",
                    Some(PairPhase::Restore) => "restore",
                    Some(PairPhase::Retained) => "retained",
                    Some(PairPhase::Armed) | None => match decision {
                        // Down, a decided pair's phase is its decision
                        // until launch recomputes it (model `down`).
                        "cancelled" => "cancelled",
                        "sourceDisk" => "sourceDisk",
                        "unreadable" => "blocked",
                        "disarmed" => "disarmed",
                        _ => "armed",
                    },
                };
                let mut footprint =
                    vec![json!({"bytes":NONE,"base":NONE,"ver":0}); self.windows.len()];
                for (i, record) in records.iter().enumerate() {
                    if ends.contains(&i) && i != receiver as usize && i != source as usize {
                        continue;
                    }
                    footprint[index(&record.page)] = json!({
                        "bytes":label(&record.bytes), "base":base(&record.base),
                        "ver":self.record_versions[&record.wseq],
                    });
                }
                pairs.push(((vehicle, dst),
                    json!({"vehicle":vehicle,"dst":dst,"src":src,"records":footprint,"phase":phase,"decision":decision})));
            }
        }
        // Like the logical draft records, a pending logical removal retains
        // its input vehicle until the application terminal. The physical
        // unlink can already be durable at an earlier worker turn.
        if self.host.worker.as_ref().is_some_and(|worker| {
            matches!(
                worker.application,
                Some(Application::Removal | Application::Retire | Application::Rewrite(_))
            )
        }) {
            for old in self.observed["s"]["pairs"].as_array().into_iter().flatten() {
                let key = (
                    old["vehicle"].as_i64().unwrap(),
                    old["dst"].as_u64().unwrap() as usize,
                );
                if !pairs.iter().any(|(current, _)| *current == key) {
                    pairs.push((key, old.clone()));
                }
            }
        }
        pairs.sort_by_key(|(seq, _)| *seq);
        pairs.into_iter().map(|(_, pair)| pair).collect()
    }

    fn trash_labels(&self, files: &BTreeMap<String, Arc<[u8]>>) -> Vec<BTreeSet<i64>> {
        (0..self.windows.len())
            .map(|p| {
                files
                    .iter()
                    .filter(|(k, _)| k.starts_with(&format!("trash/{}/", key(p))))
                    .map(|(_, b)| label(&Some(b.clone())))
                    .collect()
            })
            .collect()
    }

    /// Every power outcome ModelFs permits must keep the oracle's trash (L604,
    /// L695), unless the missing bytes are a named A4 residual. Anything else
    /// is a structural hole in A4: this panics and the lane stops.
    fn refine_power_cuts(&self, keep: &BTreeSet<String>, expected: &Value) {
        let fs = self.host.fs.physical();
        for cut in fs.cuts(keep) {
            let mut after = fs.clone();
            after.power_cut(keep, false, &cut);
            let actual = self.trash_labels(&after.files);
            for (p, labels) in expected.as_array().unwrap().iter().enumerate() {
                for t in labels.as_array().unwrap() {
                    let t = t.as_i64().unwrap();
                    if actual[p].contains(&t) {
                        continue;
                    }
                    let residual = fs.files.iter().any(|(k, b)| {
                        k.starts_with(&format!("trash/{}/", key(p)))
                            && label(&Some(b.clone())) == t
                            && (cut.lose.contains(k) || self.escaped.contains_key(k))
                    });
                    assert!(
                        residual,
                        "A4 hole: power keep={keep:?} cut={cut:?} loses trash {t} of page {p}"
                    );
                }
            }
        }
    }

    /// Why a scripted action the oracle disables may still replay as a
    /// stutter in which Host refuses and changes nothing (F4). Only a random
    /// trace (`refinement_schedule`) whose oracle already took a declared
    /// alternative qualifies: its script was generated for the unrefined
    /// successor, so a later action can be disabled in the refined one (a
    /// twin saveFail leaves the page dirty and unpublished, so the script's
    /// later delete of it is Unsaved). Before any alternative the oracle
    /// equals the Quint trace (`page_state::tests`), so there a disabled
    /// action fails replay. Callers accept only listed action kinds, after
    /// the host's own refusal and `assert_untouched`.
    fn continuation(&self) -> Option<&'static str> {
        if !self.refinement_schedule {
            None
        } else if self.queued_refusals > 0 || self.occupied_refusals > 0 {
            Some("refusal-continuation")
        } else if self.twin_failures > 0 || self.owner_failures > 0 {
            Some("twin-continuation")
        } else {
            None
        }
    }

    fn accept_stutter(&mut self, kind: &str, name: &str) -> bool {
        *self.stutters.entry(format!("{kind}/{name}")).or_default() += 1;
        self.actions += 1;
        true
    }

    fn untouched(&self) -> Untouched {
        Untouched {
            state: self.abstract_state(),
            files: self.host.fs.physical().files.clone(),
            stable: self.host.fs.physical().stable.clone(),
            version: self.host.version,
            versions: self.versions.clone(),
        }
    }

    fn assert_untouched(&self, before: &Untouched, context: &str) {
        assert_eq!(
            self.abstract_state(),
            before.state,
            "{context}: refusal changed host state"
        );
        let physical = self.host.fs.physical();
        assert_eq!(
            physical.files, before.files,
            "{context}: refusal changed files"
        );
        assert_eq!(
            physical.stable, before.stable,
            "{context}: refusal changed stable files"
        );
        assert_eq!(
            self.host.version, before.version,
            "{context}: refusal changed the host version"
        );
        assert_eq!(
            self.versions, before.versions,
            "{context}: refusal changed recorded versions"
        );
    }

    /// Negative control (F4): the armed action's refusal changes one
    /// component anyway, as a host that refused but still wrote would.
    fn mutate_refusal(&mut self, name: &str) {
        let Some((_, mutant)) = self.refusal_mutant.filter(|(armed, _)| *armed == name) else {
            return;
        };
        self.refusal_mutant = None;
        let mark = || Arc::from(&b"mutant"[..]);
        match mutant {
            RefusalMutant::State => {
                let page = self.host.pages.values_mut().next().expect("a held page");
                page.risk = !page.risk;
            }
            RefusalMutant::Files => {
                self.host
                    .fs
                    .physical_mut()
                    .files
                    .insert("mutant".into(), mark());
            }
            RefusalMutant::Stable => {
                self.host
                    .fs
                    .physical_mut()
                    .stable
                    .insert("mutant".into(), mark());
            }
            RefusalMutant::Version => self.host.version += 1,
            RefusalMutant::Versions => {
                self.versions.insert((u64::MAX, u64::MAX), 0);
            }
        }
    }

    fn compare(&mut self, context: &str) {
        let actual = self.abstract_state();
        self.compare_projection(&actual, context);
    }

    fn compare_projection(&mut self, actual: &Value, context: &str) {
        self.host.fs.physical().assert_no_escapes();
        let expected = self.oracle.state();
        for (name, value) in actual.as_object().unwrap() {
            if matches!(name.as_str(), "trash" | "trashStable") {
                // The declared trash inclusion simulation permits a copy
                // synced before the source directory has been synced.
                // R-STORAGE-ERROR: an escaped payload's stability claim is
                // not kept, so a power cut may lose it; nothing else is exempt.
                let escaped = |p: usize, t: &Value| {
                    self.escaped.iter().any(|(k, label)| {
                        k.starts_with(&format!("trash/{}/", key(p))) && t.as_i64() == Some(*label)
                    })
                };
                for (p, set) in expected["s"][name].as_array().unwrap().iter().enumerate() {
                    for t in set.as_array().unwrap() {
                        assert!(
                            value[p].as_array().unwrap().contains(t) || escaped(p, t),
                            "{context}/{name}/{p}"
                        );
                    }
                }
            } else {
                assert_eq!(value, &expected["s"][name], "{context}/{name}");
            }
        }
        self.barriers += 1;
    }

    fn admit(&mut self, p: usize, kind: RequestKind) -> u64 {
        let id = self.host.last_admitted + 1;
        if !matches!(kind, RequestKind::Close) {
            self.pending_ids[p] = Some(id);
        }
        if let RequestKind::Move { receiver, .. } = &kind {
            let q = index(receiver);
            self.pending_ids[q] = Some(id);
        }
        assert_eq!(
            self.host.admit(Request {
                id,
                generation: self.host.generation,
                page: key(p),
                kind
            }),
            Disposition::Applied
        );
        id
    }

    /// The binding registers a key when the window opens it or an operation
    /// names it (STEP3 §2), in trace order, not key order.
    fn register(&mut self, p: usize) {
        let spelling = self.host.fs.spelling(&key(p));
        self.host
            .register(key(p), &spelling, Arc::new(Mutex::new(())));
    }

    /// A process fault ends the binding: the next one registers afresh,
    /// its recovered keys first (§2).
    fn fresh_binding(&mut self) {
        self.host.keys = Keys::default();
        self.host.locks.clear();
    }

    fn receive(&mut self, p: usize) {
        let mail = self.host.receive(&key(p)).unwrap();
        assert_eq!(mail.generation, self.host.generation);
        let w = &self.windows[p];
        let ack = mail.answer.as_ref().is_some_and(|answer| {
            answer.generation == self.host.generation && Some(answer.id) == self.pending_ids[p]
        }) && w.sent;
        if ack {
            self.pending_ids[p] = None;
        }
        let mut nw = w.clone();
        let pg = mail.page.as_ref();
        let obs = pg.map_or(ABSENT, |p| p.obs.as_ref().map_or(NONE, label));
        let conf = pg.is_some_and(|p| p.conflict);
        if ack && pg.is_none() {
            nw = Window::default();
        } else if ack && w.pend {
            nw.sent = false;
            if mail.answer.as_ref().unwrap().took {
                nw.bv = self.version(mail.answer.unwrap().version);
            }
            nw.obs = obs;
            nw.conf = conf;
        } else if ack {
            let pg = pg.unwrap();
            nw = Window {
                on: true,
                text: label(&pg.buf),
                bv: self.version(pg.version),
                pend: false,
                sent: false,
                obs,
                conf,
            };
        } else if w.on && !w.sent && !w.pend {
            if let Some(pg) = pg {
                nw.text = label(&pg.buf);
                nw.bv = self.version(pg.version);
            }
            nw.obs = obs;
            nw.conf = conf;
        } else if w.on {
            nw.obs = obs;
            nw.conf = conf;
        }
        self.windows[p] = nw;
    }

    fn drain(&mut self, name: &str, args: &[Value], old_inc: u64, old_version: u64) {
        if self.stepped {
            assert!(self.effect.is_none());
            self.effect = Some((name.into(), args.to_vec(), old_inc, old_version));
            return;
        }
        let mut applied = false;
        for _ in 0..200 {
            let Some(worker) = &self.host.worker else {
                assert!(applied);
                return;
            };
            let application = applies_next(worker);
            self.host.advance_draft();
            if application {
                assert!(!applied);
                self.register_versions(name, args, old_inc);
                self.finish(name, args);
                applied = true;
            } else {
                self.compare(&format!("{name}/physical"));
            }
        }
        panic!("{name}: nonterminal draft effect");
    }

    /// Physical claimant paths are durable external files, separate from the
    /// canonical page path. Occupancy is read from the filesystem witness.
    fn claims(&self) -> Vec<usize> {
        (0..self.windows.len())
            .filter(|&p| {
                self.host
                    .fs
                    .physical()
                    .files
                    .contains_key(&format!("graph/{p:04}.org"))
            })
            .collect()
    }

    /// The binding's C3 predicate on a native projection of readable files.
    /// The oracle never supplies occupancy or the transaction's answer.
    fn slot_refusal(
        &self,
        eff: &BTreeMap<usize, i64>,
        plan: &BTreeMap<usize, i64>,
    ) -> Option<ApplyRefusal> {
        let creations: Vec<_> = eff
            .iter()
            .filter(|(p, t)| **t != ABSENT && plan.get(p) == Some(&ABSENT))
            .map(|(&p, _)| {
                (
                    tine_names::FileId::from(format!("pages/{}", key(p))),
                    None,
                    None,
                )
            })
            .collect();
        if creations.is_empty() {
            return None;
        }
        let root = tempfile::tempdir().unwrap();
        native_conformance::write_pages(self.host.fs.physical(), &root.path().join("pages"));
        // This immutable projection needs the initial load and real binding
        // predicate, with no notification watcher or its shutdown wait.
        let store = tine_store::Store::open(
            root.path(),
            tine_store::OpenOptions {
                watch: tine_store::WatchMode::Poll,
                ..Default::default()
            },
        )
        .unwrap()
        .0;
        let refusal = binding::creation_refusal(&store, &creations);
        store.close();
        refusal
    }

    fn rename_operation(&mut self, name: &str, args: &[Value]) -> Disposition {
        let p = args[0].as_u64().unwrap() as usize;
        let q = args[1].as_u64().unwrap() as usize;
        let refs: BTreeSet<usize> = if name == "opRename" {
            serde_json::from_value(args[2].clone()).unwrap()
        } else {
            (0..3)
                .filter(|&i| {
                    args[2 + i]
                        .as_bool()
                        .unwrap_or_else(|| args[2 + i].as_i64() == Some(1))
                        && (name == "opRenameRaw" || i != p && i != q)
                })
                .collect()
        };
        let rt: BTreeMap<usize, i64> = if name == "opRename" {
            args[3]
                .as_array()
                .unwrap()
                .iter()
                .map(|pair| {
                    (
                        pair[0].as_u64().unwrap() as usize,
                        pair[1].as_i64().unwrap(),
                    )
                })
                .collect()
        } else {
            (0..3).map(|i| (i, args[5 + i].as_i64().unwrap())).collect()
        };
        let refkeys = refs.iter().map(|&r| key(r)).collect();
        self.host
            .rename_with(&key(p), &key(q), &refkeys, |bytes, k, moving| {
                let r = k.trim_end_matches(".md").parse::<usize>().unwrap();
                Ok(if !moving && refs.contains(&r) {
                    text(rt[&r])
                } else {
                    bytes.clone()
                })
            })
    }

    fn apply_admission(&mut self, name: &str, args: &[Value]) -> Result<Disposition, ApplyRefusal> {
        let (eff, plan, moves) = apply_args(name, args);
        let keys = eff.keys().map(|&p| key(p)).collect();
        let actual: BTreeSet<_> = binding::unsaved(&self.host, &keys).cloned().collect();
        // Compare the complete production admission set with the independent
        // oracle, not merely the first page selected for the public refusal.
        let expected: BTreeSet<_> = eff
            .keys()
            .filter(|&&p| {
                let page = &self.oracle.state()["s"]["pages"][p];
                page["held"] == true
                    && (page["typed"] == true
                        || page["risk"] == true
                        || page["buf"] != page["base"])
            })
            .map(|&p| key(p))
            .collect();
        assert!(
            expected.is_subset(&actual),
            "{name}: production omitted oracle-dirty page"
        );
        for &p in eff.keys() {
            if actual.contains(&key(p)) && !expected.contains(&key(p)) {
                let state = &self.oracle.state()["s"];
                assert!(
                    state["w"][p]["pend"] == true
                        || state["w"][p]["sent"] == true
                        || state["up"].as_array().unwrap().iter().any(|u| {
                            u["p"] == json!(p) || (u["kind"] == "op" && u["q"] == json!(p))
                        }),
                    "{name}: production unsaved page outside dirty-or-pending predicate"
                );
            }
        }
        if let Some(key) = actual.first() {
            return Err(ApplyRefusal::Unsaved {
                participant: PageId::from(key.as_str()),
                spelling: PageId::from(self.host.fs.spelling(key)),
            });
        }
        if let Some(refusal) = self.slot_refusal(&eff, &plan) {
            return Err(refusal);
        }
        let effects = eff
            .iter()
            .map(|(&p, &t)| (key(p), (text(t), text(plan[&p]))))
            .collect();
        let moves: Vec<_> = moves
            .into_iter()
            .map(|(dst, src)| (key(dst), key(src)))
            .collect();
        match self.host.apply(&effects, &moves) {
            Disposition::Waiting => Err(ApplyRefusal::Busy),
            disposition @ (Disposition::Applied | Disposition::Pending) => Ok(disposition),
            // Refused, Stale, Disabled.
            _ => Err(ApplyRefusal::Changed),
        }
    }

    // The window side is the existing synthetic adapter, not native frontend
    // conformance. Submit only when that adapter's current window permits it.
    fn submit_input(&mut self, p: usize, resolve: Option<i64>) -> bool {
        let w = self.windows[p].clone();
        if !self.host.alive || !w.on || w.sent || if resolve.is_some() { !w.conf } else { !w.pend }
        {
            return false;
        }
        let t = resolve.unwrap_or(w.text);
        self.windows[p].text = t;
        self.windows[p].pend = false;
        self.windows[p].sent = true;
        self.admit(
            p,
            RequestKind::Submit {
                bytes: text(t),
                version: self.raw(w.bv),
                // NONE is the model's absent resolution token, not bytes.
                resolve: (resolve.filter(|_| w.obs != NONE)).map(|_| Reviewed::Over(text(w.obs))),
            },
        );
        true
    }

    fn edit_input(&mut self, p: usize, text: i64) -> bool {
        if !self.host.alive || !self.windows[p].on || self.windows[p].text == text {
            return false;
        }
        self.windows[p].text = text;
        self.windows[p].pend = true;
        true
    }

    fn move_input(&mut self, p: usize, q: usize, ts: i64, td: i64) -> bool {
        let a = &self.windows[p];
        let Some(b) = self.windows.get(q) else {
            return false;
        };
        if !self.host.alive
            || p == q
            || !a.on
            || !b.on
            || a.pend
            || a.sent
            || b.pend
            || b.sent
            || ts == a.text
            || td == b.text
        {
            return false;
        }
        let vs = self.raw(a.bv);
        let vd = self.raw(b.bv);
        self.windows[p].text = ts;
        self.windows[q].text = td;
        self.windows[p].sent = true;
        self.windows[q].sent = true;
        self.admit(
            p,
            RequestKind::Move {
                receiver: key(q),
                source_text: text(ts),
                receiver_text: text(td),
                source_version: vs,
                receiver_version: vd,
            },
        );
        true
    }

    /// The host never starts a save the model forbids (s3.2: a gated page's
    /// save waits). Traces schedule only enabled model steps, so without
    /// this a host that ignored its order would replay them unchanged.
    fn saves_start_only_where_the_model_may(&self) {
        for p in 0..self.windows.len() {
            let Some(mut probe) = self.fork() else {
                return;
            };
            if probe.host.start_save(&key(p)) == Disposition::Pending {
                assert!(
                    ["flush", "flushDel"]
                        .iter()
                        .any(|name| self.oracle.next(name, &[json!(p)]).is_some()),
                    "the host starts a save of page {p} the model forbids"
                );
            }
        }
    }

    /// Earlier trash custody before a save is internal to the flush step
    /// (A4 rule 4): Custody and Temp are both abstract phase 1.
    fn custody_stutter(&mut self) {
        if self.host.job.as_ref().unwrap().phase == SavePhase::Custody {
            self.host.advance_save();
        }
    }

    /// The observed state as an s3 script expects it after a launch: it does
    /// not know that a start holds a record on an unknown base (s3.6).
    fn with_known_bases(&self) -> Value {
        let mut observed = self.observed.clone();
        for &p in &self.later {
            let base = observed["s"]["drafts"][p]["base"].clone();
            let page = &mut observed["s"]["pages"][p];
            if page["risk"] == true && page["base"] == json!(UNKNOWN) {
                page["base"] = base;
            }
        }
        observed
    }

    fn program(&mut self, program: &[Value]) -> Result<(), &'static str> {
        for op in program {
            match op[0].as_str().unwrap() {
                "init" => *self = Self::new_with_io(&self.profile, self.windows.len()),
                "expect" => {
                    let holds = |observed: &Value| {
                        (self.oracle.eval_observed(&op[1], observed).as_bool()).unwrap()
                    };
                    if !holds(&self.observed) && !holds(&self.with_known_bases()) {
                        return Err("assertion");
                    }
                }
                "if" => {
                    let branch = if self
                        .oracle
                        .eval_observed(&op[1], &self.observed)
                        .as_bool()
                        .unwrap()
                    {
                        2
                    } else {
                        3
                    };
                    self.program(op[branch].as_array().unwrap())?;
                }
                "fail" => {
                    let Some(mut probe) = self.fork() else {
                        if op[1].as_array().is_some_and(|ops| ops.len() == 1)
                            && op[1][0][0] == "action"
                            && matches!(
                                op[1][0][1].as_str(),
                                Some(
                                    "opApply"
                                        | "opApplyMoves"
                                        | "planCreate"
                                        | "opDelete"
                                        | "opRename"
                                        | "pairRewrite"
                                )
                            )
                        {
                            let before = self.abstract_state();
                            let outcome = self.program(op[1].as_array().unwrap());
                            if outcome == Err("effective-rename-refinement") {
                                return outcome;
                            }
                            if outcome != Err("disabled") {
                                return Err("false");
                            }
                            assert_eq!(
                                self.abstract_state(),
                                before,
                                "native refusal changed state"
                            );
                            continue;
                        }
                        return Err("unsupported-native-probe");
                    };
                    let outcome = probe.program(op[1].as_array().unwrap());
                    self.effective_renames = probe.effective_renames;
                    if outcome.is_ok() {
                        return Err("false");
                    }
                }
                "action" => {
                    let twin_failures = self.twin_failures;
                    let effective_renames = self.effective_renames;
                    let args: Vec<_> = op[2]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|e| self.oracle.eval_observed(e, &self.observed))
                        .collect();
                    if !self.step(op[1].as_str().unwrap(), &args) {
                        if !self.later.is_empty() && op[1] == "rename" {
                            // The script saves a record the start only offers
                            // (s3.6 `qOldDraftAfterStaleCrash` waits there).
                            return Err("older-record-refinement");
                        }
                        return Err("disabled");
                    }
                    if self.twin_failures > twin_failures {
                        // The complete saveFail successor was compared. The
                        // scripted publication suffix belongs to another choice.
                        return Err("twin-saveFail-refinement");
                    }
                    if self.effective_renames > effective_renames {
                        return Err("effective-rename-refinement");
                    }
                    if op[1] == "rename" && self.twin_suffix {
                        // The host's comparison found the write the script
                        // puts after the model's check; that check's mismatch
                        // was compared, the scripted publication is not taken.
                        return Err("publish-refinement");
                    }
                }
                _ => panic!("unsupported program opcode {op}"),
            }
        }
        Ok(())
    }
}

#[path = "conformance_environment_tests.rs"]
mod environment_tests;
#[path = "scheduler.rs"]
mod scheduler;
#[path = "conformance_step.rs"]
mod step;
#[path = "conformance_tests.rs"]
mod tests;

fn run(d: &mut Driver, actions: &[(&str, Value)]) {
    for (name, args) in actions {
        let preparing = d.prepare_operations;
        d.prepare_operations = true;
        assert!(d.step(name, args.as_array().unwrap()), "{name}/{args}");
        d.prepare_operations = preparing;
    }
}

/// Whether the worker's next advance applies its effect: a removal only at
/// its last vehicle step, after the copies an operation vehicle it retires
/// owes its other pages (RENAME-COST L2); anything else at its first
/// vehicle's terminal. A failed copy is rewritten first (`advance_draft`).
pub(super) fn applies_next(worker: &DraftWorker) -> bool {
    let removal = matches!(
        worker.application,
        Some(Application::Removal | Application::Retire | Application::Rewrite(_))
    );
    let retry = worker.retry_copy && worker.task.stage == Stage::Absent;
    worker.application.is_some()
        && matches!(worker.task.stage, Stage::Present | Stage::Absent)
        && !(retry && worker.task.bytes.is_some())
        && (worker.remaining.is_empty() || !removal && worker.task.bytes.is_some())
}
