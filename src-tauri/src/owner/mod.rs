//! The graph's owner (CLI PROTOCOL, `tine-agents/specs/campaigns/2026-10-cli/
//! PROTOCOL.md`): the one process running a graph's page host, the app or a
//! headless `tine serve`, holding the graph's owner lock and answering the
//! command line on a per-user endpoint. The command line is a client of the
//! owner; it never opens a page host of its own. The protocol, verbs,
//! `serve` and `terminal` live in `tine_owner`; here is only the app's
//! `GraphSlot` binding and `WindowLink`.

use std::path::Path;
use std::sync::Arc;

use serde_json::Value;
use tine_engine::HostOp;
use tine_names::PageKind;
use tine_ops::pages::RenameReport;
use tine_owner::git_autocommit::{GitEnvironment, WorkerBinding};
use tine_owner::lease::{Claimed, Lease};
#[cfg(desktop)]
use tine_owner::register::{Folder, GraphKey};
use tine_owner::wire::{CurrentPage, Drafts, ErrorBody, Request};
use tine_owner::OwnerError;
use tine_pagehost::{ApplyRefusal, PageHost};

use crate::state::GraphSlot;

pub(crate) mod window;

// Both exercise `serve`, `client` and `terminal`, which are desktop only.
#[cfg(test)]
#[path = "git_harness_tests.rs"]
mod git_autocommit;
#[cfg(all(test, desktop))]
mod output_tests;
#[cfg(all(test, desktop))]
mod owner_tests;

pub(crate) static GIT: GitEnvironment = GitEnvironment {
    user_name: crate::settings::your_name,
    log: crate::debug::diag_private,
    notice_dismissed: crate::settings::notice_dismissed,
    set_notice: crate::settings::set_notice_at,
};

impl WorkerBinding for GraphSlot {
    fn root_key(&self) -> &Path {
        &self.root_key
    }

    fn store(&self) -> &Arc<tine_store::Store> {
        &self.store
    }

    fn cancelled(&self) -> bool {
        self.background_cancelled
            .load(std::sync::atomic::Ordering::Acquire)
    }

    fn identify(&self) -> bool {
        crate::settings::identify(&self.store, &self.root_key, &self.key, true).is_ok()
    }

    fn apply_on_host(&self, op: HostOp) -> Result<Result<(), ApplyRefusal>, String> {
        crate::page_commands::with_host(self, |host| host.apply(op))
    }

    fn save_open_input(&self) -> Result<Result<(), ApplyRefusal>, String> {
        use tine_owner::write::Flushed;
        let window = self.window.get().map(|window| window.flush_all());
        // The host names the page; the window only says there is one.
        let host = crate::page_commands::with_host(self, |host| {
            let inputs = host.inputs()?;
            let pages: Vec<_> = inputs.pages().map(|(page, ..)| page.clone()).collect();
            host.flush_input(&pages)
        })?;
        Ok(host.and(match window {
            None | Some(Flushed::Saved) => Ok(()),
            Some(Flushed::Unsaved | Flushed::NoAnswer) => Err(ApplyRefusal::Busy),
        }))
    }
}

/// The app lease's requests reach the slot holding the host now.
impl tine_owner::Answer for GraphSlot {
    fn answer_verb(&self, request: &Request) -> Result<Value, ErrorBody> {
        tine_owner::verbs::answer_owner_verb(self, request)
    }
}

impl tine_owner::verbs::Binding for GraphSlot {
    fn store(&self) -> &Arc<tine_store::Store> {
        &self.store
    }

    fn git_environment(&self) -> &'static GitEnvironment {
        &GIT
    }

    fn view(&self) -> Result<tine_store::WholeGraph, tine_store::LoadError> {
        self.store.view(tine_store::Purpose::Lookup)
    }

    fn root_key(&self) -> &Path {
        &self.root_key
    }

    fn turn_wait(&self) -> std::time::Duration {
        self.turn_wait
    }

    fn with_host<T>(&self, work: impl FnOnce(&PageHost) -> T) -> Result<T, ErrorBody> {
        crate::page_commands::with_host(self, work).map_err(host_failed)
    }

    fn flush_window(&self, page: Option<&str>) -> Option<tine_owner::write::Flushed> {
        self.window
            .get()
            .map(|w| page.map_or_else(|| w.flush_all(), |name| w.flush_page(name)))
    }

    fn shell_text(&self, id: &'static str) -> &'static str {
        english_shell_text(id)
    }

    fn search_lanes(&self) -> &tine_store::search::SearchLanes {
        &self.block_search_lanes
    }

    fn query_run<T>(&self, work: impl FnOnce(&tine_store::Cancel) -> T) -> T {
        work(self.begin_query_run().cancel())
    }

    fn current_page(&self) -> Result<Value, ErrorBody> {
        self.window.get().map_or_else(
            || Ok(CurrentPage::absent().payload()),
            |window| {
                let id = crate::settings::identify(&self.store, &self.root_key, &self.key, false);
                window.current_page(id)
            },
        )
    }

    fn log(&self) -> tine_owner::verbs::Log {
        debug_log
    }

    fn renamed(
        &self,
        old: &str,
        new: &str,
        path: Option<&str>,
        kind: PageKind,
        report: &RenameReport,
    ) {
        if let Some(window) = self.window.get() {
            window.renamed(old, new, path, kind, report);
        }
    }

    #[cfg(desktop)]
    fn export_bundle(&self) -> Vec<(String, Vec<u8>)> {
        crate::cli::bundle()
    }
}

pub(crate) fn english_shell_text(id: &'static str) -> &'static str {
    crate::i18n_shell::shell_text("en", id)
}

#[cfg(desktop)]
impl tine_owner::serve::ServeBinding for GraphSlot {
    fn start_background(self: &Arc<Self>, app_data: &Path) -> Option<std::thread::JoinHandle<()>> {
        // Settle the binding's launch warm once the graph has loaded, as
        // `graph::warm_cache_async` does; the launch backup waits on it.
        let (slot, gen) = (self.clone(), self.begin_startup_warm());
        std::thread::spawn(move || {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = slot.store.whole_graph();
            }));
            slot.finish_startup_warm(gen);
        });
        crate::backup::launch_backup_headless(self.clone(), app_data.to_owned())
    }

    fn cancel_background(&self) {
        GraphSlot::cancel_background(self);
    }

    fn stop_host_pass(&self, backoff: &mut std::time::Duration) -> Option<std::time::Duration> {
        let mut host = self.host.write().unwrap_or_else(|e| e.into_inner());
        crate::host_retirement::stop_pass(&mut host, backoff)
    }
}

/// Write down where the graph `key` is for `tine serve`, before anything uses what Tine keeps
/// for it: until then that is offered to other graphs. A graph that is where it was, or that
/// no settings know, needs no write.
#[cfg(desktop)]
pub(crate) fn settle(
    settings_path: &Path,
    settings: &Value,
    folder: &Folder,
    key: &GraphKey,
) -> Result<(), String> {
    let known = GraphKey::whose(settings, &[], |known| known == key);
    if known.is_none_or(|(_, graph)| graph.called() == folder.place && graph.place().is_some()) {
        return Ok(());
    }
    let arrive = |json: &mut _| crate::settings::arrive(json, folder, folder);
    crate::settings::update_settings_at(settings_path, arrive).map_err(|error| {
        let at = settings_path.display();
        format!(
            "This graph's folder was renamed, and its new place cannot be written to {at}: {error}"
        )
    })
}

#[cfg(desktop)]
pub(crate) fn serve_graph(graph: &Path) -> Result<(), tine_owner::serve::ServeFailure> {
    // Before anything reads settings, as the app's startup does (§3.5).
    crate::data_home::ensure_usable(crate::app_identity::APP_IDENTIFIER);
    tine_owner::serve::serve_graph(graph, |root, drafts| {
        let app_data = crate::app_identity::current_app_data_dir()
            .ok_or("no app data directory for crash drafts")?;
        let settings_path = crate::settings::settings_path_in(&app_data);
        let settings = crate::settings::read_settings_value_at(&settings_path).unwrap_or_default();
        let folder = Folder::read(root);
        let (key, was) = folder.graph(&settings);
        was.map_or(Ok(()), |was| {
            crate::root_identity::refuse_if_open_at(&was, false)
        })?;
        let approved = crate::settings::approved_external_assets_in(&settings, &key);
        let (store, _, _) = tine_store::Store::open(
            root,
            tine_store::OpenOptions {
                approved_external_assets: approved,
                watch: crate::watcher::watch_mode_in(&app_data),
                launch_checkpoint: Some(crate::graph::launch_checkpoint_path(&app_data, &key)),
            },
        )
        .map_err(|error| crate::graph::open_error_text(error, true))?;
        settle(&settings_path, &settings, &folder, &key)?;
        let slot = Arc::new(GraphSlot::of(store, root.to_owned(), key));
        let host = crate::graph::launch_host(&slot.store, &app_data, &slot.key, drafts, |_| {})?;
        *slot.host.write().unwrap() = crate::state::PageHostSlot::Running(host);
        let drafts = Drafts {
            app_data: app_data.display().to_string(),
            graph_id: slot.key.id(),
        };
        Ok((slot, app_data, drafts))
    })
}

fn host_failed(message: String) -> ErrorBody {
    if message == crate::state::STALE_BINDING {
        tine_owner::endpoint::busy()
    } else {
        tine_owner::write::refused("no-host", None, message)
    }
}

fn debug_log(event: &'static str, detail: &str) {
    crate::debug::diag_private(event, detail);
}

/// The app's claim at a fresh open (`tine_owner::lease::claim_for_app`); a
/// lock call that failed is logged before the editable fallback.
pub(crate) fn claim_for_app(
    root: &Path,
    drafts: Drafts,
    bound: std::time::Duration,
    waiting: impl FnMut(&str),
    mut unavailable: impl FnMut(&OwnerError),
) -> Result<Option<Claimed>, String> {
    tine_owner::lease::claim_for_app(root, drafts, bound, waiting, |error| {
        crate::debug::diag_private("owner-lock-unavailable", &error.to_string());
        unavailable(error);
    })
}

/// The app's lease for `slot`, whose host just started.
pub(crate) fn serve_app(claimed: Claimed, slot: &Arc<GraphSlot>) -> Lease {
    endpoint_logged(claimed.serve_app(slot, &slot.root_key))
}

/// A lease whose endpoint could not open still holds the lock; say why.
fn endpoint_logged(lease: Lease) -> Lease {
    if let Some(error) = lease.endpoint_error() {
        crate::debug::diag_private("owner-endpoint-unavailable", &error.to_string());
    }
    lease
}

#[cfg(test)]
mod platform_gate_tests {
    use std::path::Path;

    /// A test module that reaches a desktop-only owner module is itself
    /// desktop only, else `cargo check --tests` fails for Android and iOS.
    #[test]
    fn test_modules_that_use_desktop_only_modules_are_desktop_gated() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/owner");
        // The protocol crate spells the desktop alias out.
        let sources = [
            (include_str!("mod.rs"), "#[cfg(desktop)]", true),
            (
                include_str!("../../../crates/tine-owner/src/lib.rs"),
                "#[cfg(not(any(target_os = \"android\", target_os = \"ios\")))]",
                false,
            ),
        ];
        let mut desktop_only = Vec::new();
        let mut test_modules = Vec::new();
        for (source, desktop, scan_tests) in sources {
            let mut cfg = "";
            for line in source.lines().map(str::trim) {
                if line.starts_with("#[cfg") {
                    cfg = line;
                    continue;
                }
                let Some(name) = line
                    .strip_prefix("pub(crate) mod ")
                    .or_else(|| line.strip_prefix("pub mod "))
                    .or_else(|| line.strip_prefix("mod "))
                    .and_then(|rest| rest.strip_suffix(';'))
                else {
                    cfg = "";
                    continue;
                };
                if cfg == desktop {
                    desktop_only.push(name);
                } else if scan_tests && cfg.contains("test") {
                    test_modules.push((name, cfg));
                }
                cfg = "";
            }
        }
        assert!(desktop_only.contains(&"serve"), "{desktop_only:?}");
        assert!(desktop_only.contains(&"client"), "{desktop_only:?}");
        assert!(test_modules.iter().any(|(name, _)| *name == "owner_tests"));
        for (name, cfg) in test_modules {
            let mut text =
                std::fs::read_to_string(dir.join(format!("{name}.rs"))).unwrap_or_default();
            if let Ok(entries) = std::fs::read_dir(dir.join(name)) {
                for entry in entries.flatten() {
                    if entry.path().extension().is_some_and(|ext| ext == "rs") {
                        text += &std::fs::read_to_string(entry.path()).unwrap();
                    }
                }
            }
            assert!(!text.is_empty(), "{name}: no source found");
            let uses = desktop_only
                .iter()
                .find(|module| text.contains(&format!("{module}::")));
            if let Some(module) = uses {
                assert!(
                    cfg.contains("desktop"),
                    "owner::{name} uses the desktop-only `{module}` but is gated `{cfg}`"
                );
            }
        }
    }

    #[test]
    fn windows_and_unix_enable_the_shared_owner_protocol() {
        let source = include_str!("../../../crates/tine-owner/src/serve.rs");
        let function = &source[source.find("fn serve_graph").unwrap()..];
        let before_claim = &function[..function.find("lease::claim(").unwrap()];
        assert!(!before_claim.contains("OwnerError::Unsupported"));
        assert!(include_str!("../../../crates/tine-owner/src/windows.rs")
            .contains("first_pipe_instance(first)"));
        assert!(!include_str!("../../../crates/tine-owner/src/client.rs")
            .contains("Err(OwnerError::Unsupported)"));
    }
    #[test]
    fn desktop_exclusion_names_all_five_targets() {
        let source = include_str!("../../../crates/tine-owner/src/namespace.rs");
        let production = &source[..source.find("#[cfg(test)]\nmod tests").unwrap()];
        for os in ["linux", "macos", "windows", "ios", "android"] {
            assert!(production.contains(&format!("target_os = \"{os}\"")));
        }
        let recovery = include_str!("../owner_protection.rs");
        let cfgs: Vec<_> = recovery
            .match_indices("fn recovery_instructions(")
            .map(|(at, _)| {
                let head = &recovery[..at];
                &head[head.rfind("#[cfg(").unwrap()..]
            })
            .collect();
        for os in ["linux", "macos", "windows", "ios", "android"] {
            assert_eq!(
                cfgs.iter()
                    .filter(|cfg| cfg.contains(&format!("target_os = \"{os}\"")))
                    .count(),
                1,
                "one recovery policy per shipped target: {os}"
            );
        }
        let start = production
            .find("#[cfg(target_os = \"windows\")]\nfn account_dir")
            .expect("Windows takes an account-wide owner lock, independently of single-instance");
        let arm = &production[start..];
        let arm = &arm[..arm.find("\n}\n").unwrap()];
        assert!(arm.contains("SHGetKnownFolderPath"));
        assert!(arm.contains("FOLDERID_LocalAppData"));
        assert!(arm.contains("join(\"tine-owners\")"));
        assert!(!arm.contains("std::env"));
        assert!(!arm.contains("Unsupported"));
        let mobile = production
            .find("#[cfg(any(target_os = \"ios\", target_os = \"android\"))]\nfn account_dir")
            .expect("mobile exclusion is one process per sandboxed app");
        assert!(production[mobile..].contains("Err(OwnerError::Unsupported)"));
    }
}
