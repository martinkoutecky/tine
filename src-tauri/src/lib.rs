//! Module map: debug startup logging; state graph lock; watcher external changes;
//! graph open/create/warm cache; backup snapshots; settings/session prefs;
//! spellcheck WebKit integration; platform OS bridges; commands thin IPC.
#[cfg(target_os = "android")]
mod android_clipboard;
mod android_folder_picker;
mod android_media;
#[cfg(target_os = "android")]
mod android_quick_share_tls;
mod android_safe_back;
mod android_system_bars;
mod app_identity;
mod backup;
mod capture_asset;
mod capture_receipts;
mod capture_target;
#[cfg(desktop)]
mod cli;
mod command_surface;
mod commands;
#[path = "commands/concord.rs"]
mod concord;
mod concord_ledger;
mod css_files;
mod data_home;
mod debug;
mod deep_links;
mod defender;
mod drafts;
#[cfg(test)]
mod edit_kind_guard_tests;
mod event_surface;
#[cfg(desktop)]
mod experiment_config_seed;
mod external_pdf;
#[cfg(test)]
mod file_lock_tests;
mod flight;
mod flight_store;
mod git_settings;
mod git_setup;
mod graph;
mod graph_move;
mod graph_verification;
#[cfg(test)]
mod host_off_refusal_tests;
mod host_retirement;
#[cfg(test)]
mod host_slot_guard_tests;
mod i18n_shell;
mod identity_follow;
#[cfg(target_os = "ios")]
mod ios_folder_picker;
mod kept_text;
#[cfg(target_os = "linux")]
mod linux_clipboard;
#[cfg(target_os = "linux")]
mod linux_gpu;
mod linux_inline_preedit;
#[cfg(target_os = "linux")]
mod linux_window_identity;
#[cfg(test)]
mod load_wait_guard_tests;
mod main_thread_liveness;
mod media_protocol;
mod migrate_identifier;
#[cfg(any(target_os = "android", target_os = "ios"))]
mod native_integrations;
mod native_mouse_history;
mod outside_file;
mod owner;
mod owner_protection;
mod page_backlinks;
mod page_commands;
mod paste_menu;
mod pdf_crop_rollback;
mod platform;
mod plugins;
mod portable;
mod print_document;
#[path = "commands/query_export.rs"]
mod query_export;
#[path = "commands/query_ir.rs"]
mod query_ir;
mod quick_share;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod quit_signal;
mod rename_would_change;
mod root_identity;
mod search_workspace;
mod seen;
mod settings;
mod share_inbox;
mod shell_handoff;
mod spellcheck;
mod spotlight;
#[cfg(test)]
mod startup_window_order_tests;
mod state;
#[cfg(test)]
#[path = "../../crates/test-support/temp_dir.rs"]
mod test_support;
mod tray;
mod watcher;
#[cfg(any(target_os = "windows", test))]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
mod webview2_args;
#[cfg(target_os = "windows")]
mod window_frame;
mod workspace_windows;
mod youtube_identity;
use debug::{debug_header, debug_init, diag, diag_private, install_panic_logger};
use graph::open_graph_window;
use spellcheck::apply_spellcheck_all;
use state::AppState;
#[cfg(desktop)]
use std::sync::atomic::AtomicU64;
use std::sync::{Mutex, RwLock};
#[cfg(desktop)]
use tauri::Emitter;
use tauri::Manager;

#[cfg(desktop)]
const MAIN_WINDOW_REVEAL_FALLBACK_MS: u64 = 3_000;

/// Test-only policy used by the native WebKit drawer scenario.  Keeping this
/// narrow (only `main`) prevents a phone-sized E2E process from changing capture
/// or later graph windows.
fn force_mobile_drawers_e2e() -> bool {
    std::env::var("TINE_E2E_FORCE_MOBILE_DRAWERS").as_deref() == Ok("1")
}

/// Test-only: `TINE_E2E_TOUCH_GESTURES=ios|android` makes the frontend's touch
/// gesture layer (left-edge swipe, block swipe, image viewer) behave as on that
/// OS inside a desktop WebKitGTK process, so the native E2E can drive real
/// synthetic touch sequences through the app (GH #501, #492). Anything else,
/// including unset, is `None`. The frontend reads it through
/// `touchGesturePlatform()` and nothing else changes platform identity.
fn e2e_touch_gestures_platform() -> Option<&'static str> {
    match std::env::var("TINE_E2E_TOUCH_GESTURES").as_deref() {
        Ok("ios") => Some("ios"),
        Ok("android") => Some("android"),
        _ => None,
    }
}

/// Which windows `tauri-plugin-window-state` saves and restores: `main` and
/// `graph-N`. Not `capture` (centered on demand), not `main` in the forced
/// mobile-drawer e2e mode, and never a workspace popup (`ws-*`). Tine places
/// each popup itself (`workspace_windows::place`, from the geometry its session
/// keeps). And a popup is built on the main thread inside Wry's new-window
/// handler, where Tauri runs the plugin's restore while it holds its plugin-store
/// lock: on Windows the restore's `SetWindowPos` delivers `Moved`/`Resized` at
/// once, the event handler locks that store again, and Tine freezes (GH #809).
fn window_state_tracks(label: &str, deny_main: bool) -> bool {
    label != "capture"
        && !(deny_main && label == "main")
        && workspace_windows::opener_of(label).is_none()
}

fn apply_mobile_drawer_e2e_window_policy(
    windows: &mut [tauri::utils::config::WindowConfig],
    force: bool,
) -> bool {
    if !force {
        return false;
    }
    if let Some(main) = windows.iter_mut().find(|window| window.label == "main") {
        main.width = 390.0;
        main.height = 844.0;
        true
    } else {
        false
    }
}

/// Xlib's thread mode is process-global and must be selected before the first
/// GTK/Xlib call. Secondary `--capture` launches are short-lived forwarders, but
/// GTK and Tauri can still touch X11 from separate threads during their startup
/// and teardown; without this initialization XCB aborts instead of forwarding.
#[cfg(target_os = "linux")]
fn init_xlib_threads() {
    // SAFETY: this is the first native-window call in `run`, before GTK/Tauri is
    // initialized. Repeated calls across tests or an AppImage re-exec are safe.
    unsafe {
        let _ = x11::xlib::XInitThreads();
    }
}

/// The frontend normally reveals the main window after its themed App has
/// painted. Keep a native fail-safe so a parser/session/frontend failure cannot
/// strand the process as an invisible application.
#[cfg(desktop)]
fn schedule_main_window_reveal_fallback(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(
            MAIN_WINDOW_REVEAL_FALLBACK_MS,
        ));
        let main_thread_app = app.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(window) = main_thread_app.get_webview_window("main") else {
                return;
            };
            // Start-minimized keeps main hidden on purpose (the tray icon
            // exists, or the setting would not be in effect).
            if tray::main_start_hidden_pending(&main_thread_app) {
                return;
            }
            if !window.is_visible().unwrap_or(false) {
                let _ = window.show();
            }
        });
    });
}

/// A window that can own a graph (`main`, `graph-*`); the hidden capture
/// window never keeps the process alive.
pub(crate) fn graph_window(label: &str) -> bool {
    label == "main" || label.starts_with("graph-")
}

/// The exit the last graph window's close leaves, off the event thread:
/// the decision waits for retiring hosts and then for `graph_load`
/// (`state::exit_when_unowned`). Any graph window other than `closed`,
/// loaded or not, keeps the process. The only place that exits the process
/// (G6, pinned by `state::tests::every_exit_goes_through_the_retirement_waiter`).
/// On Linux it first SIGKILLs WebKitGTK's helpers (GH #28, ADR 0029). A
/// graph still saving past the bound gets a window again, which adopts its
/// host and names the pages not on disk and why (STEP3-DESIGN B-QA). When it
/// does not exit, a `closed` window still waiting for it is then destroyed.
pub(crate) fn exit_after_retirement(app: &tauri::AppHandle, closed: &str) {
    let (app, closed) = (app.clone(), closed.to_owned());
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let windows = || {
            app.webview_windows()
                .keys()
                .any(|label| label != &closed && graph_window(label))
        };
        let exit = || {
            #[cfg(target_os = "linux")]
            platform::kill_webkit_children();
            app.exit(0);
        };
        let bound = std::time::Duration::from_secs(30);
        match state::exit_when_unowned(&state, bound, windows, exit) {
            Ok(true) => return,
            Ok(false) => {}
            Err(stuck) => reopen_stuck(&app, stuck),
        }
        if let Some(window) = app.get_webview_window(&closed) {
            let _ = window.destroy();
        }
    });
}

/// B-QA: a window on each graph whose host the exit could not stop, before
/// the closed window goes (its `Destroyed` then finds a graph bound).
fn reopen_stuck(app: &tauri::AppHandle, stuck: Vec<std::path::PathBuf>) {
    for root in stuck {
        #[cfg(desktop)]
        let reopened = graph::open_graph_window_blocking(app, root.display().to_string());
        #[cfg(not(desktop))]
        let reopened: Result<(), String> = {
            let _ = (app, &root);
            Err("graph windows are desktop-only".into())
        };
        if reopened.is_err() {
            diag("page-host-stuck-graph-reopen-failed");
        }
    }
}

/// GH #967: a window-manager close request (Alt+F4, Cmd+W, a taskbar or
/// task-switcher close) on Quick Capture hides the window like losing focus
/// does, so the draft stays and the next capture shortcut shows it again. A
/// real close would destroy the editor and lose the draft.
/// Quitting is unaffected: it ends through `app.exit` and `destroy`, neither of
/// which sends a close request, and the process exits when the last graph
/// window goes, not when Quick Capture does.
#[cfg(desktop)]
fn capture_window_event<R: tauri::Runtime>(window: &tauri::Window<R>, event: &tauri::WindowEvent) {
    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
        if window.label() == "capture" {
            api.prevent_close();
            // The page hides itself; one that cannot is hidden a second later.
            if let Some(state) = window.try_state::<AppState>() {
                let show = state.capture().generation;
                capture_later(window.app_handle(), show, &[1000], |window| {
                    let _ = window.hide();
                });
            }
        }
    }
}

/// Run `act` on the capture window after each of `delays` (ms from now) while
/// `show` is still the current show.
#[cfg(desktop)]
fn capture_later<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    show: u64,
    delays: &'static [u64],
    act: impl Fn(tauri::WebviewWindow<R>) + Clone + Send + 'static,
) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut elapsed = 0;
        for &at in delays {
            std::thread::sleep(std::time::Duration::from_millis(at - elapsed));
            elapsed = at;
            let (handle, act) = (app.clone(), act.clone());
            let _ = app.run_on_main_thread(move || {
                let current = handle.state::<AppState>().capture().generation == show;
                if let Some(window) = handle.get_webview_window("capture").filter(|_| current) {
                    act(window);
                }
            });
        }
    });
}

/// One hidden shell, built off the command thread (WebView2). An explicit
/// request during preparation joins it through the listener handshake.
#[cfg(desktop)]
fn prepare_capture(app: &tauri::AppHandle) {
    let existing = app.get_webview_window("capture");
    let state = app.state::<AppState>();
    let Some(attempt) = state.capture().prepare(existing.is_some()) else {
        return;
    };
    if let Some(window) = existing {
        let _ = window.reload();
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let config = app
            .config()
            .app
            .windows
            .iter()
            .find(|w| w.label == "capture")
            .unwrap();
        let build = |with_identity: bool| {
            let builder = tauri::WebviewWindowBuilder::from_config(&app, config)?;
            #[cfg(target_os = "linux")]
            let builder = if with_identity {
                youtube_identity::configure(builder, &app)
            } else {
                builder
            };
            builder.build()
        };
        let result = build(true);
        #[cfg(target_os = "linux")]
        let result = result.or_else(|_| build(false));
        match result {
            Ok(window) => {
                #[cfg(target_os = "linux")]
                let _ =
                    app.run_on_main_thread(move || linux_window_identity::apply_to_window(&window));
            }
            Err(error) => {
                app.state::<AppState>().capture().failed(attempt);
                debug::diag_private("startup-window-failed", error.to_string());
            }
        }
    });
}

#[cfg(desktop)]
pub(crate) fn show_capture(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let show_generation = state.begin_capture_show();
    prepare_capture(app);
    match graph::refresh_capture_graph_binding(&state, show_generation) {
        Ok(Some(_)) => {}
        Ok(None) => return, // A newer show already owns this window.
        Err(_) => {
            // Cold startup opens the graph asynchronously in the main WebView.
            // Leave Capture hidden until publication installs its read lease.
            if state.pending_capture_show() == Some(show_generation) {
                if let Some(window) = app.get_webview_window("capture") {
                    let _ = window.hide();
                }
            }
            return;
        }
    }
    announce_capture(app, show_generation);
}

/// Tell the page about a bound show. A listening page that has not answered
/// within a second still gets its window (suspended page, stale binding).
#[cfg(desktop)]
fn announce_capture(app: &tauri::AppHandle, show: u64) {
    let _ = app.emit_to("capture", event_surface::CAPTURE_SHOWN, show);
    if app.state::<AppState>().capture().registered() {
        await_capture_page(app, show);
    }
}

#[cfg(desktop)]
fn await_capture_page(app: &tauri::AppHandle, show: u64) {
    let was = app
        .get_webview_window("capture")
        .is_some_and(|window| window.is_visible().unwrap_or(false));
    capture_later(app, show, &[1000], move |window| {
        let visible = window.is_visible().unwrap_or(false);
        let state = window.state::<AppState>();
        let claimed = state.capture().unanswered(show, was, visible);
        if claimed {
            let _ = present_capture(window, show);
        }
    });
}

#[cfg(desktop)]
fn complete_pending_capture_show(app: &tauri::AppHandle, label: String, binding_generation: u64) {
    let Some(show_generation) = app.state::<AppState>().pending_capture_show() else {
        return;
    };
    let ready_app = app.clone();
    let _ = app.run_on_main_thread(move || {
        if ready_app.get_webview_window(&label).is_none() {
            return;
        }
        let state = ready_app.state::<AppState>();
        // Keep the slot stable while installing the lease. A completed older
        // graph open must not resurrect its binding after a switch or close.
        let completed = {
            let graphs = state.graphs.read().unwrap();
            graphs.slot(&label).is_some_and(|slot| {
                slot.binding_generation == binding_generation
                    && state.complete_capture_show(
                        show_generation,
                        label.clone(),
                        binding_generation,
                    )
            })
        };
        if completed {
            announce_capture(&ready_app, show_generation);
        }
    });
}

#[cfg(desktop)]
const CAPTURE_FOCUS_RETRY_DELAYS_MS: [u64; 5] = [40, 120, 260, 520, 900];

/// Map the window for `show`: base size, near the top centre, shown, focused.
#[cfg(desktop)]
fn present_capture(window: tauri::WebviewWindow, show: u64) -> Result<(), String> {
    let _ = window.set_size(tauri::LogicalSize::new(600.0, 92.0));
    if let Ok(Some(mon)) = window.current_monitor() {
        let area = workspace_windows::work_area(&mon);
        let x = area.x + ((area.width - 600.0) / 2.0).max(0.0);
        let y = area.y + area.height * 0.18;
        let _ = window.set_position(tauri::LogicalPosition::new(x, y));
    } else {
        let _ = window.center();
    }
    window.show().map_err(|error| error.to_string())?;
    settings::capture_opened(window.app_handle());
    let _ = window.unminimize();
    let _ = window.set_focus();
    // KWin may reject the first focus request before paint.
    capture_later(
        window.app_handle(),
        show,
        &CAPTURE_FOCUS_RETRY_DELAYS_MS,
        |window| {
            if window.is_visible().unwrap_or(false) && !window.is_focused().unwrap_or(false) {
                let _ = window.set_focus();
            }
        },
    );
    Ok(())
}

/// Whether the Quick Capture page runs, and so can be asked what it could not keep.
#[tine_interface::command]
fn capture_answers(app: tauri::AppHandle) -> bool {
    #[cfg(desktop)]
    return app.get_webview_window("capture").is_some()
        && app.state::<AppState>().capture().registered();
    #[cfg(not(desktop))]
    {
        let _ = app;
        false
    }
}

/// No number registers the listener and reconciles a missed event. An editor
/// acknowledgement for the leased show admits it, and maps the window unless the
/// unanswered-page fallback already did.
#[tine_interface::command]
fn capture_frontend_ready(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    generation: Option<u64>,
) -> Result<Option<u64>, String> {
    #[cfg(desktop)]
    {
        if window.label() != "capture" {
            return Err("capture activation is only available to the capture window".into());
        }
        let state = app.state::<AppState>();
        let Some(show_generation) = generation else {
            let pending = state.capture().listening();
            if let Some(show) = pending {
                await_capture_page(&app, show);
            }
            return Ok(pending);
        };
        if state.admit_capture(show_generation) {
            if state.capture().map(show_generation) {
                present_capture(window, show_generation)?;
            } else if window.is_visible().unwrap_or(false) {
                // The fallback already mapped it: a late answer only takes focus.
                let _ = window.set_focus();
            }
        }
        Ok(None)
    }

    #[cfg(not(desktop))]
    {
        let _ = (window, app, generation);
        Err("quick capture is only available on desktop".into())
    }
}

#[cfg(desktop)]
fn focus_last_graph_window(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let label = state.last_focused.lock().unwrap().clone().or_else(|| {
        state
            .graphs
            .read()
            .unwrap()
            .entries()
            .into_iter()
            .next()
            .map(|e| e.0)
    });
    if let Some(window) = label.and_then(|label| app.get_webview_window(&label)) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[cfg(all(test, desktop))]
mod multi_window_tests {
    use super::*;

    #[test]
    fn forwarded_path_ignores_flags_and_resolves_against_sender_cwd() {
        let argv = vec![
            "tine".to_string(),
            "--debug".to_string(),
            "graphs/second".to_string(),
        ];
        assert_eq!(
            cli::launch_request(&argv, std::path::Path::new("/home/user")),
            cli::LaunchRequest::Open(std::path::PathBuf::from("/home/user/graphs/second"))
        );
    }

    #[test]
    fn forwarded_open_command_opens_the_named_graph_not_a_page_called_open() {
        let argv = vec!["tine".to_string(), "open".to_string(), "second".to_string()];
        assert_eq!(
            cli::launch_request(&argv, std::path::Path::new("/home/user")),
            cli::LaunchRequest::Open(std::path::PathBuf::from("/home/user/second"))
        );
    }

    #[test]
    fn capture_only_launch_has_no_graph_path() {
        for spelling in ["--capture", "capture"] {
            let argv = vec!["tine".to_string(), spelling.to_string()];
            assert_eq!(
                cli::launch_request(&argv, std::path::Path::new("/tmp")),
                cli::LaunchRequest::Capture
            );
        }
    }

    #[test]
    fn capture_activation_retries_after_the_frontend_ready_handshake() {
        assert!(!include_str!("lib.rs").contains(concat!("CAPTURE_INITIAL_", "FOCUS_DELAY_MS")));
        assert_eq!(CAPTURE_FOCUS_RETRY_DELAYS_MS, [40, 120, 260, 520, 900]);
        assert!(CAPTURE_FOCUS_RETRY_DELAYS_MS
            .windows(2)
            .all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn graph_window_creation_stays_out_of_synchronous_windows_handlers() {
        // Windows WebView2 can deadlock the process if WebviewWindowBuilder is
        // reached from a synchronous command or event callback. Guard both
        // entry points: Shift-click IPC and single-instance argv forwarding.
        let graph_source = include_str!("graph.rs");
        let lib_source = include_str!("lib.rs");
        assert!(graph_source.contains("pub(crate) async fn open_graph_window("));
        assert!(lib_source.contains("tauri::async_runtime::spawn(async move"));
        assert!(lib_source.contains("open_graph_window(path, command_app.clone(), state).await"));
    }
}

/// GH #719: stop a portable instance whose `tine-data` folder cannot be
/// written, before the CLI or the app writes anything (`portable.rs`).
pub fn portable_preflight() {
    portable::preflight();
}

/// Dispatch a desktop command before GUI initialization. A returned exit code
/// means the command already printed its outcome and no app should start.
#[cfg(desktop)]
pub fn cli_dispatch() -> Option<i32> {
    cli::dispatch()
}

tine_interface::commands! {
    typed: [
        // `=>` emits a positional window method; `_` derives its name.
        settings::list_known_graphs => _,
        #[ordered] settings::forget_known_graph => _,
        settings::reveal_known_graph => _,
        settings::get_capture_enter_files => _,
        #[ordered] settings::set_capture_enter_files => _,
        settings::get_link_first_match => _,
        settings::get_smooth_scroll => _,
        #[ordered] settings::set_smooth_scroll => _,
        settings::get_app_bool => _,
        #[ordered] settings::set_app_bool => _,
        settings::get_app_string => _,
        deep_links::graph_link_identity => link identity,
        deep_links::scan_known_graphs_for_link => link scanKnownGraphs,
        deep_links::take_tine_links => link take,
        deep_links::handoff_tine_link => link handoff,
        share_inbox::share_inbox_list,
        share_inbox::share_inbox_prepare,
        share_inbox::share_inbox_commit,
        workspace_windows::workspace_window_prepare,
        workspace_windows::workspace_window_destroy,
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows", target_os = "android"))]
        android_folder_picker::pick_graph_folder => _,
        #[cfg(target_os = "ios")]
        ios_folder_picker::pick_graph_folder => _,
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows", target_os = "android"))]
        android_folder_picker::prepare_graph_folder => _,
        #[cfg(target_os = "ios")]
        ios_folder_picker::prepare_graph_folder => _,
        android_media::capture_photo => _,
        android_media::start_recording => _,
        android_media::stop_recording => _,
        android_media::cancel_recording => _,
        android_system_bars::set_system_bar_appearance => _,
        search_workspace::close_search_workspace,
        commands::read_custom_css => _,
        css_files::read_css_file => _,
        css_files::edit_global_css => _,
        css_files::save_css_file => _,
        commands::edit_custom_css => _,
        platform::clipboard_files => _,
        watcher::get_watch_mode => _,
        #[ordered] watcher::set_watch_mode => _,
        watcher::rescan_graph_now,
        watcher::watcher_latency_recent => _,
        page_commands::owner_current_page_answer => link currentPageAnswer,
        settings::load_session => _,
        settings::save_session => _,
        commands::load_workspaces => _,
        #[ordered] commands::save_workspaces => _,
        #[ordered] settings::set_app_string => _,
        #[ordered] i18n_shell::set_ui_locale => _,
        spellcheck::apply_spellcheck => _,
        spellcheck::get_spellcheck_languages => _ {},
        spellcheck::list_spellcheck_dictionaries => _ {},
        defender::defender_hint => _,
        #[ordered] defender::dismiss_defender_hint => _,
        defender::add_defender_exclusion => _,
        commands::close_graph_window => _,
        commands::tine_open_devtools => openDevtools,
        git_settings::git_autocommit_status => _,
        git_setup::git_clone_graph => _,
        git_setup::git_init_graph,
        git_setup::git_finish_setup => _,
        git_setup::git_setup_sign_in => _,
        git_settings::set_git_autocommit => _,
        git_settings::git_sync_now => _,
        git_settings::git_disable_line_endings => _,
        git_settings::git_remove_stale_lock => _,
        git_settings::git_sync_notice => _,
        git_settings::git_sign_in => _,
        git_settings::git_sign_out => _,
        git_settings::git_app_lifecycle => _,
        data_home::take_data_home_fallback_notice => _,
        migrate_identifier::take_identifier_migration_notice => _,
        root_identity::orphan_drafts => _,
        root_identity::elsewhere::kept_elsewhere => _,
        root_identity::elsewhere::read_kept_elsewhere => _,
        #[ordered] root_identity::elsewhere::remind_of_kept_elsewhere => _,
        owner_protection::owner_protection_status => _,
        owner_protection::retry_owner_protection => _,
        root_identity::recover_orphan_drafts => _,
        backup::old_locations::delete_old_backups => _,
        graph_verification::create_graph_verification => _,
        graph_verification::cancel_graph_verification => _,
        graph_verification::save_graph_verification_report => _,
        backup::get_backup_keep => _,
        #[ordered] backup::set_backup_keep => _,
        backup::list_backups => _,
        backup::restore::restore_backup,
        drafts::legacy_drafts_file => _,
        kept_text::kept_texts => _,
        kept_text::keep_text => _,
        kept_text::drop_kept_text => _,
        #[ordered] plugins::install_plugin,
        #[ordered] plugins::uninstall_plugin => _,
        plugins::list_installed_plugins => _,
        #[ordered] plugins::set_plugin_enabled => _,
        plugins::verify_plugin_registry => _,
        plugins::load_plugin_registry_cache => _,
        #[ordered] plugins::store_plugin_registry_cache => _,
        platform::gpu_env => _,
        #[diagnostic] debug::debug_info => _,
        #[diagnostic] debug::debug_log => _,
        flight::app_architecture => _,
        #[ordered] #[diagnostic] flight::clear_diagnostics,
        #[diagnostic] flight::diagnostic_frontend_event,
        #[diagnostic] flight::diagnostic_ipc_event,
        #[diagnostic] flight::diagnostic_report,
        #[ordered] #[diagnostic] flight::diagnostic_session_active => _,
        #[diagnostic] flight::diagnostic_timing_event,
        #[diagnostic] flight::diagnostic_workspace_open,
        #[diagnostic] flight::save_diagnostic_report,
        tray::tray_apply => _,
        tray::request_app_quit,
        graph::load_graph,
        graph::inspect_graph_access => _,
        #[ordered] graph::approve_external_assets => _,
        graph::open_graph_window,
        graph::startup_graph_path => _,
        graph::capture_target => _,
        capture_receipts::capture_receipt => _,
        graph::capture_graph_binding,
        capture_answers => _,
        capture_frontend_ready,
        #[ordered] graph::create_graph => _,
        graph::suggest_graph_name => _,
        android_folder_picker::request_graph_parent => _,
        graph_move::graph_home => _,
        graph_move::move_destination => _,
        graph_move::move_graph,
        graph_move::delete_old_graph_copy => _,
        commands::guide_pages => _,
        commands::copy_guide_into_graph,
        #[ordered] settings::change_favorites => _,
        #[ordered] settings::set_default_home => _,
        #[ordered] commands::set_preferred_workflow => _,
        #[ordered] commands::set_timetracking_enabled => _,
        #[ordered] commands::set_show_brackets => _,
        #[ordered] commands::set_enable_tooltip => _,
        #[ordered] commands::set_doc_mode_enter_for_new_block => _,
        #[ordered] commands::set_logical_outdenting => _,
        #[ordered] commands::set_guide_announced => _,
        #[ordered] commands::set_preferred_format => _,
        #[ordered] commands::set_journal_title_format,
        #[ordered] commands::set_default_journal_template => _,
        #[ordered] commands::set_start_of_week => _,
        commands::list_journal_filename_migrations => _,
        commands::apply_journal_filename_migrations => _,
        commands::capture_quick_switch,
        #[ordered] capture_asset::capture_import_asset,
        #[ordered] capture_asset::capture_save_asset,
        commands::read_highlights => _,
        commands::open_pdf,
        commands::write_highlights,
        #[ordered] commands::save_pdf_area_image,
        #[ordered] pdf_crop_rollback::rollback_pdf_area_image,
        seen::get_page_changes => _,
        seen::get_page_last_changed => _,
        seen::mark_page_seen => _,
        seen::mark_graph_seen => _,
        seen::forget_seen_state => _,
        commands::rename_offer => _,
        commands::rename_page,
        rename_would_change::rename_affects_texts => renameWouldChange,
        identity_follow::follow_page_identity => _,
        commands::merge_pages,
        commands::merge_duplicate_journal_day,
        commands::rename_file_to_page,
        #[timed] commands::page_inventory => _,
        commands::discovery::name_snapshot => _,
        commands::written_create::written_proposal => _,
        #[ordered] commands::written_create::create_written_page => _,
        #[refresh_read] commands::page_modified => _,
        #[refresh_read] page_backlinks::page_backlink_counts => _,
        commands::resolve_page => _,
        commands::page_alias_group => _,
        commands::quick_switch,
        query_export::publish_query_plan => _,
        query_export::publish_query => _,
        quick_share::quick_share_prepare => _,
        quick_share::quick_share_create => _,
        quick_share::quick_share_discard => _,
        quick_share::quick_share_list => _,
        quick_share::quick_share_test_connection => _,
        quick_share::quick_share_check => _,
        quick_share::quick_share_find => _,
        quick_share::quick_share_delete,
        quick_share::quick_share_forget => _,
        quick_share::quick_share_copy_link => _,
        quick_share::quick_share_connect_start => _,
        quick_share::quick_share_connect_status => _,
        quick_share::quick_share_connect_cancel => _,
        quick_share::quick_share_disconnect => _,
        query_export::publish_live,
        query_export::sheet_export_inputs,
        commands::page_print_html => _,
        print_document::print_document => _,
        print_document::cancel_print_document => _,
        commands::export_query_subtrees => _,
        commands::query_facets => _,
        #[refresh_read] query_ir::query_registry => _,
        query_ir::tagged_pages => _,
        query_ir::tag_table_available => _,
        query_ir::register_query_subscription,
        #[refresh_read] commands::run_graph_search,
        #[refresh_read] query_ir::query_parse,
        query_ir::query_print,
        query_ir::query_og_expressible => _,
        #[refresh_read] query_ir::query_run => _,
        query_ir::query_explain_empty => _,
        #[refresh_read] commands::page_icons => _,
        commands::reveal_export => _,
        commands::open_asset,
        commands::open_graph_file,
        commands::open_page_file,
        commands::edit_asset_external,
        commands::detect_media_editor => _,
        commands::list_orphan_assets => _,
        commands::trash_asset,
        commands::asset_trash_stats => _,
        #[ordered] commands::empty_asset_trash,
        commands::stream_asset_path,
        commands::asset_ranges::stat_asset,
        commands::read_text_file => _,
        #[ordered] commands::import_asset,
        #[ordered] commands::import_native_capture,
        #[ordered] commands::save_asset,
        platform::copy_asset_file_to_clipboard,
        graph::local_clock => _,
        platform::open_external,
        commands::list_journal_conflicts => _,
        concord::sync_conflict_diff => _,
        #[ordered] concord::resolve_sync_conflict,
        concord::duplicate_journal_diff => _,
        concord::resolve_duplicate_journal_day,
        #[ordered] concord::trash_sync_conflict,
        concord::conflict_inventory => _,
        concord::vcs_marker_conflict_diff => _,
        concord::resolve_vcs_marker_conflict,
        concord::live_conflict_diff => _,
        concord::merge_live_conflict => _,
        #[ordered] commands::trash_journal_file,
        commands::read_journal_file => _,
        graph::app_platform => _,
        page_commands::page_window_reloaded => _,
        #[ordered] page_commands::page_open,
        page_commands::owner_flush_answer => _,
        #[ordered] page_commands::page_submit => _,
        #[ordered] page_commands::page_move => _,
        #[ordered] page_commands::page_discard => _,
        #[ordered] page_commands::page_close => _,
        page_commands::page_delete,
        page_commands::page_delete_file,
        page_commands::page_wait => _,
        page_commands::page_shown => _,
        page_commands::page_save_now => _,
        page_commands::page_owed => _,
        page_commands::page_unsaved => _,
        page_commands::page_drafts_retry => _,
        page_commands::bench_event,
        #[refresh_read] #[timed] commands::journals_feed::journal_feed_page,
        commands::journals_feed::journal_day => _,
        #[timed] commands::get_page => _,
        #[refresh_read] commands::get_backlink_filter_context => _,
        #[refresh_read] #[timed] commands::get_backlinks => _,
        #[refresh_read] commands::get_unlinked_refs => _,
        commands::register_unlinked_reference,
        commands::block_reference_counts::block_ref_counts => getBlockRefCounts {},
        #[refresh_read] commands::block_referrers => getBlockReferrers,
        #[timed] commands::get_page_by_path,
        #[timed] commands::search,
        #[refresh_read] commands::templates::list_templates,
        #[refresh_read] commands::templates::list_template_names => _,
        #[refresh_read] commands::journal_content_days => _,
        commands::resolve_block => _,
        #[refresh_read] commands::resolve_blocks => _,
        #[refresh_read] commands::preview_block => _,
        platform::read_clipboard_image,
        commands::read_asset => _,
        commands::asset_ranges::read_asset_range,
        commands::read_local_image => _,
        external_pdf::read_external_pdf,
        plugins::read_plugin_entry => _,
        platform::copy_image_to_clipboard,
    ],
    by_hand: [],
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    init_xlib_threads();
    // GH #719: refuse an unwritable portable folder before anything writes.
    portable::preflight();

    // Bring up debug logging FIRST (TINE_DEBUG=1 / --debug), so every later
    // milestone — and any panic — is captured to the log file from the very start.
    debug_init();
    flight::flight_init();
    install_panic_logger();
    debug_header();
    diag("main() entered");

    // AppImages bundle their own libwayland-client.so; on a Wayland session it can
    // mismatch the host compositor and abort WebKitGTK's EGL init ("Could not
    // create default EGL display: EGL_BAD_PARAMETER"). Self-heal by re-exec'ing
    // ONCE with the host's libwayland-client preloaded — so users never have to
    // set LD_PRELOAD by hand. Guarded to the actual problem case: only inside an
    // AppImage (`APPIMAGE` set), only on Wayland, only once (`TINE_WL_PRELOADED`),
    // only if a host lib is found. No effect on the raw binary / deb / rpm.
    #[cfg(target_os = "linux")]
    if std::env::var_os("APPIMAGE").is_some()
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var_os("TINE_WL_PRELOADED").is_none()
        && !std::env::var("LD_PRELOAD")
            .unwrap_or_default()
            .contains("libwayland-client")
    {
        // Common host locations across distros (Debian/Ubuntu, Fedora/openSUSE, Arch).
        const CANDIDATES: &[&str] = &[
            "/usr/lib/x86_64-linux-gnu/libwayland-client.so.0",
            "/usr/lib64/libwayland-client.so.0",
            "/usr/lib/libwayland-client.so.0",
            "/lib/x86_64-linux-gnu/libwayland-client.so.0",
        ];
        if let (Some(lib), Ok(exe)) = (
            CANDIDATES.iter().find(|p| std::path::Path::new(p).exists()),
            std::env::current_exe(),
        ) {
            use std::os::unix::process::CommandExt;
            let existing = std::env::var("LD_PRELOAD").unwrap_or_default();
            let preload = if existing.is_empty() {
                lib.to_string()
            } else {
                format!("{lib}:{existing}")
            };
            // `exec` only returns on failure; on success it replaces this process
            // (same PID, env + bundled LD_LIBRARY_PATH inherited, host lib preloaded).
            diag_private(
                "wayland-preload",
                format!("Wayland AppImage: re-exec with LD_PRELOAD={preload}"),
            );
            let err = std::process::Command::new(exe)
                .args(std::env::args_os().skip(1))
                .env("LD_PRELOAD", preload)
                .env("TINE_WL_PRELOADED", "1")
                .exec();
            diag_private(
                "wayland-preload-failed",
                format!("Wayland libwayland-client preload re-exec failed ({err}); continuing"),
            );
        }
    }

    // Tauri creates the WebView data dir inside its own setup() and panics if it
    // cannot; an unwritable app-data home was a crash loop. Probe it (and
    // relocate for this launch) before anything resolves that path.
    data_home::ensure_usable(app_identity::APP_IDENTIFIER);
    migrate_identifier::run_early();

    // Configure rendering before GTK/WebKit initializes. NVIDIA needs the
    // DMABUF workaround by default; explicit user overrides take precedence.
    #[cfg(target_os = "linux")]
    linux_gpu::configure();

    // TEMPORARY (docs/app-identity.md): an experiment build with no graph of its
    // own starts from the released Tine's config. Before the Builder, because
    // WebKitGTK creates the app-data dir while the Builder is assembled.
    #[cfg(desktop)]
    experiment_config_seed::seed_from_release_once();

    // Wayland resolves the shell/titlebar icon by matching a window app ID to a
    // desktop-entry basename. Packages ship that identity themselves; the raw
    // binary Martin runs is self-contained, so publish its marker-owned entry
    // before Tauri maps the first window.
    #[cfg(target_os = "linux")]
    linux_window_identity::install_desktop_identity();

    // Tao cannot reliably change Linux decorations after a GTK window exists.
    // Read the device preference before Tauri constructs the configured windows,
    // and expose the frozen value to each webview so custom controls never flash.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let native_frame_active = settings::init_native_frame_active();
    let force_mobile_drawers = force_mobile_drawers_e2e();
    let mut context = tauri::generate_context!();
    // GH #719: a portable Windows instance keeps every app directory, and so
    // the WebView2 user data, in `tine-data` beside the exe (portable.rs).
    portable::apply(context.config_mut());
    // GH #804: every Windows window gets wry's defaults plus sRGB (webview2_args.rs).
    #[cfg(target_os = "windows")]
    webview2_args::apply_to_config_windows(&mut context.config_mut().app.windows);
    let deny_main_window_state_restore = apply_mobile_drawer_e2e_window_policy(
        &mut context.config_mut().app.windows,
        force_mobile_drawers,
    );
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        if let Some(main) = context
            .config_mut()
            .app
            .windows
            .iter_mut()
            .find(|window| window.label == "main")
        {
            main.decorations = native_frame_active;
        }
    }

    // Desktop builds `main` in setup so the workspace-window door can attach.
    #[cfg(desktop)]
    let main_window = workspace_windows::take_main_config(&mut context);
    let builder = tauri::Builder::default()
        .register_uri_scheme_protocol("tine-media", |ctx, request| {
            media_protocol::respond(ctx, request)
        });
    // The ignored Linux hang journey runs the real app from a libtest thread.
    #[cfg(all(test, target_os = "linux"))]
    let builder = builder.any_thread();

    // The frontend's platform identity. It cannot be derived from the WebView's
    // user agent: iPadOS 13+ serves a desktop-class `Macintosh; Intel Mac OS X`
    // UA from a stock WKWebView, so UA sniffing reported an iPad as a Mac
    // desktop and every mobile affordance stayed hidden (GH #446). The build
    // knows the truth, so hand it over before frontend code runs -- the same
    // idiom as `__TINE_NATIVE_FRAME__`, and synchronous for the same reason:
    // an async `app_platform` round-trip would flash desktop-only chrome.
    let builder = builder.append_invoke_initialization_script(format!(
        "globalThis.__TINE_PLATFORM__ = {:?};",
        crate::graph::app_platform()
    ));
    // Side-button ownership comes from the build, not the WebView2 user agent (#948).
    let builder = builder.append_invoke_initialization_script(format!(
        "globalThis.__TINE_MOUSE_HISTORY__ = {:?};",
        crate::native_mouse_history::HISTORY_SOURCE
    ));

    let builder = match e2e_touch_gestures_platform() {
        Some(kind) => builder.append_invoke_initialization_script(format!(
            "globalThis.__TINE_E2E_TOUCH_GESTURES__ = {kind:?};"
        )),
        None => builder,
    };

    // Bench-only (`tine_base::bench_events`): the window reports its
    // carry-over unfreeze only while `TINE_BENCH_EVENTS` names an events file.
    let builder = if tine_base::bench_events::enabled() {
        builder.append_invoke_initialization_script("globalThis.__TINE_BENCH_EVENTS__ = true;")
    } else {
        builder
    };

    // The backend's zone offset at launch, so the frontend's first "today" is
    // already the backend's (GH #607); `local_clock` keeps it current.
    let (offset_minutes, unix_ms) = tine_config::date::JournalDate::local_utc_offset_now();
    let builder = builder.append_invoke_initialization_script(format!(
        "globalThis.__TINE_LOCAL_CLOCK__ = {{ offset_minutes: {offset_minutes}, unix_ms: {unix_ms} }};"
    ));

    // The boot card in the last resolved UI language (tine#107).
    let builder = builder.append_invoke_initialization_script(i18n_shell::boot_text_script());

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let builder = builder.append_invoke_initialization_script(format!(
        "globalThis.__TINE_NATIVE_FRAME__ = {native_frame_active};"
    ));

    #[cfg(desktop)]
    let builder = builder
        // MUST be the first plugin. A second launch (e.g. the DE hotkey running
        // `tine --capture`) doesn't start a new process — this fires in the
        // already-running instance with the new argv. `--capture` pops the
        // capture window; a plain re-launch just surfaces the main window.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            match cli::launch_request(&argv, std::path::Path::new(&cwd)) {
                cli::LaunchRequest::Capture => show_capture(app),
                cli::LaunchRequest::Open(path) => {
                    // WebView2 deadlocks if a WebviewWindow is built directly from
                    // a synchronous event handler. Use the async command path so
                    // Windows' event loop remains available while Tauri creates it.
                    let path = path.display().to_string();
                    let command_app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let state = command_app.state::<AppState>();
                        let _ = open_graph_window(path, command_app.clone(), state).await;
                    });
                }
                cli::LaunchRequest::Link(url) => deep_links::receive_url(app, url),
                cli::LaunchRequest::Focus => {
                    // A second launch always surfaces main, even when the tray
                    // (or start-minimized) is hiding it.
                    tray::reveal_main_if_hidden(app);
                    focus_last_graph_window(app);
                }
            }
        }))
        // In-app self-update. The updater reads `plugins.updater` from
        // tauri.conf.json (endpoints, minisign pubkey, and requireSignedVersion,
        // which refuses an update whose signature does not name the version the
        // endpoint offers: GH #983); process powers the
        // frontend's post-install `relaunch()`. Inert until a signed release with
        // a `latest.json` exists — the frontend catches any check() error and
        // falls back to opening the releases page (see src/update.ts).
        .plugin(tauri_plugin_updater::Builder::new().build());
    // GH #1043: a frameless Windows window gets its real frame before the
    // window-state plugin below restores its size (window_frame.rs).
    #[cfg(target_os = "windows")]
    let builder = builder.plugin(window_frame::plugin(move |label| {
        window_state_tracks(label, deny_main_window_state_restore)
    }));
    #[cfg(desktop)]
    let builder = builder
        // Remember window size/position/maximized across launches (Wayland
        // compositors don't restore this per-app). Exclude FULLSCREEN so it
        // doesn't conflict with focus mode, which is intentionally not persisted.
        // `window_state_tracks` names the windows it manages (GH #809).
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .with_filter(move |label| {
                    window_state_tracks(label, deny_main_window_state_restore)
                })
                .build(),
        );

    // Desktop system tray (GH #625). Mobile has no tray and no state for it.
    #[cfg(desktop)]
    let builder = builder.manage(tray::TrayState::default());

    // Bootstrap Android's process-wide platform verifier before the WebView can
    // invoke any quick-share command. Linux/macOS/Windows/iOS need no JNI hook.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_quick_share_tls::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_folder_picker::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_media::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_clipboard::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_system_bars::init());
    // Android's permanent Back owner (see android_safe_back.rs). The other four
    // shipped targets (Linux, Windows, macOS, iOS) have no native Back owner by design:
    // desktop has no Back gesture and iOS Back is the JS edge swipe
    // (src/edgeSwipe.ts). src/androidBack.test.ts pins this set.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_safe_back::init());
    #[cfg(target_os = "ios")]
    let builder = builder.plugin(ios_folder_picker::init());
    // Share inbox, Spotlight and routes (native_integrations.rs, ADR 0073).
    // Desktop has no share sheet producer: share_inbox.rs and spotlight.rs
    // name all five targets in their own platform splits.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let builder = builder.plugin(native_integrations::init());
    // Mobile has no xdg-open/open/explorer, so `open_external` routes URL opens
    // through this plugin's platform Intent instead (GH #49). Windows uses it
    // for ShellExecute, because `explorer <url>` opens a File Explorer window
    // instead of the browser (GH #215). `app.opener()` reads this plugin's
    // state, so both arms need it registered. Linux/macOS keep their
    // env-scrubbed spawn and do not compile the plugin at all.
    #[cfg(any(mobile, target_os = "windows"))]
    let builder = builder.plugin(tauri_plugin_opener::init());

    let builder = linux_inline_preedit::configure(builder);
    builder
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .on_page_load(workspace_windows::page_load)
        .on_window_event(|window, event| {
            workspace_windows::window_event(window, event);
            #[cfg(desktop)]
            tray::window_event(window, event);
            #[cfg(desktop)]
            capture_window_event(window, event);
            let label = window.label();
            if !graph_window(label) {
                return;
            }
            let app = window.app_handle();
            let state = app.state::<AppState>();
            match event {
                tauri::WindowEvent::Focused(true) => {
                    // Auxiliary windows (Quick Capture in particular) never own
                    // a graph slot. Letting one replace `last_focused` makes a
                    // later capture fall back to HashMap iteration and can route
                    // it to the wrong graph in a multi-window session.
                    if let Ok(slot) = state::slot_for_window(&state, label) {
                        if state.note_focused(label) {
                            let folder = tine_owner::register::Folder::read(&slot.root_key);
                            if settings::remember_graph(app, &folder).is_err() {
                                // Refused (unparseable settings file) or I/O failure:
                                // the known-graph list is stale until it is repaired.
                                diag("remember-graph-refused");
                            }
                        }
                    }
                }
                tauri::WindowEvent::Destroyed => {
                    spotlight::released(app, label, None);
                    // Unbind the window's graph, which retires its running
                    // host (plan v3 §3), before any exit is decided (G6).
                    let unowned = state::release_window_graph(&state.graphs, label);
                    if unowned {
                        exit_after_retirement(app, label);
                    }
                }
                _ => {}
            }
        })
        .manage(workspace_windows::Pending::default())
        .manage(workspace_windows::CloseRequests::default())
        .manage(graph::StartupGraph::default())
        .manage(capture_receipts::CaptureReceipts::default())
        .manage(deep_links::PendingLinks::default())
        .manage(AppState {
            graphs: RwLock::new(state::GraphRegistry::default()),
            graph_load: Mutex::new(()),
            last_focused: Mutex::new(None),
            capture_graph: Mutex::new(Default::default()),
            #[cfg(desktop)]
            next_window: AtomicU64::new(1),
        })
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            if let Err(error) = paste_menu::install(app) {
                debug::diag_private("paste-menu", error.to_string());
            }
            root_identity::capture_container_change(app.handle());
            // After the single-instance plugin: a forwarded second launch has
            // already exited and cannot rotate the primary's diagnostics.
            // Tauri's app-data path is the sandbox-private home on mobile too.
            if let Ok(dir) = app.path().app_data_dir() {
                data_home::classify_at_launch(&dir);
                settings::note_app_data(&dir);
                flight::persist_init(dir.join("diagnostics"));
            }
            main_thread_liveness::start(app.handle());
            diag("setup() begin");
            if let Err(error) = css_files::install_global_css_watcher(app.handle()) {
                debug::diag_private("global-css-watch", error);
            }
            // The persisted Spotlight index may hold a graph this launch never binds.
            spotlight::launched(app.handle());
            #[cfg(target_os = "linux")]
            youtube_identity::install_extension(app);
            // The tray decides first whether main is created hidden
            // (start-minimized); a tray that cannot be created never hides it.
            #[cfg(desktop)]
            let start_hidden = tray::init(app);
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            quit_signal::install(app.handle());
            #[cfg(desktop)]
            if let Some(config) = &main_window {
                workspace_windows::create_main(app, config, start_hidden);
            }
            #[cfg(desktop)]
            if settings::device_string(app.handle(), settings::file_prefs::KEEP_CAPTURE_READY)
                == "on"
            {
                prepare_capture(app.handle());
            }
            #[cfg(desktop)]
            if let cli::LaunchRequest::Link(url) = cli::launch_request_env() {
                deep_links::receive_url(app.handle(), url);
            }
            graph::prepare_startup_graph(app.handle());
            #[cfg(target_os = "linux")]
            {
                if let Some(window) = app.get_webview_window("main") {
                    linux_window_identity::apply_to_window(&window);
                }
            }
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            if let Some(window) = app.get_webview_window("main") {
                native_mouse_history::install(&window);
            }
            #[cfg(desktop)]
            schedule_main_window_reveal_fallback(app.handle());
            // The webview owns activation and Welcome error presentation.
            // The launch-owned background open never returns errors from setup
            // (I-22); its result is consumed by the ordinary load command.
            diag("setup() defers graph open to the visible webview");
            // Watch for external changes (reads whichever graph is current).
            diag("setup() done — watcher started, handing off to webview");
            // Spell checking (WebKitGTK): apply the persisted prefs to every window.
            // Default ON (matches Logseq); languages empty ⇒ OS locale; listing
            // several ⇒ bilingual. The frontend re-applies after its own init too.
            {
                let h = app.handle();
                let enabled = settings::device_bool(h, settings::file_prefs::SPELLCHECK_ENABLED);
                let langs = spellcheck::stored_languages(h);
                apply_spellcheck_all(h, enabled, &langs);
            }
            // Cold start via `tine --capture` (app wasn't already running): pop
            // the capture window once we're up (the main window loads too).
            // Desktop-only: the capture window and `--capture` argv don't exist on mobile.
            #[cfg(desktop)]
            if cli::launch_request_env() == cli::LaunchRequest::Capture {
                show_capture(app.handle());
            }
            Ok(())
        })
        .invoke_handler(command_handler())
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| {
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
            if let tauri::RunEvent::Opened { ref urls } = event {
                for url in urls {
                    deep_links::receive_url(app, url.to_string());
                }
            }
            if matches!(event, tauri::RunEvent::Exit) {
                workspace_windows::popup_size::flush(app);
                youtube_identity::cleanup(app);
                // Queued Concord base-ledger updates get one bounded drain
                // (`EXIT_DRAIN_BUDGET`); the ledger is never a save authority.
                concord_ledger::drain_all_for_exit(&app.state::<AppState>());
                // Git graphs get one bounded autocommit (ADR 0078, G9).
                git_settings::exiting();
                // `App::run` never returns, so the orderly end of a run is
                // here: clear the unclean-exit marker (master d9763603).
                flight::mark_clean_shutdown();
                // tao delivers this callback for WM_ENDSESSION (Windows sign-out,
                // restart, shutdown), but on that path its message loop neither
                // receives WM_QUIT nor switches to an exiting ControlFlow.
                // Returning would leave Tine alive until Windows names it on the
                // "app is preventing shutdown" screen and force-terminates it
                // (GH #455). Nothing else remains to flush: page saves are
                // already durable when they report success, so terminate.
                #[cfg(target_os = "windows")]
                std::process::exit(0);
            }
        });
}

#[cfg(test)]
mod window_state_policy_tests {
    use super::window_state_tracks;
    use crate::workspace_windows::popup_label;

    // GH #809: a popup restored by the plugin from inside Tauri's
    // window-created hook freezes Tine on Windows. Every popup label the
    // producer can make, for either opener kind and either e2e mode, is out.
    #[test]
    fn workspace_popups_never_reach_the_plugin_restore() {
        for deny_main in [false, true] {
            for opener in ["main", "graph-1", "graph-12"] {
                for n in [1, 2, 9, 10, 4096] {
                    let label = popup_label(opener, n);
                    assert!(!window_state_tracks(&label, deny_main), "{label}");
                }
            }
        }
    }

    /// Closes a one-window mock app's only window and reports whether the
    /// window is still there after the close request: the mock loop ends as soon
    /// as a close request leaves no window, and keeps ticking while one remains.
    #[cfg(desktop)]
    fn survives_a_close_request(label: &str) -> bool {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let window = WebviewWindowBuilder::new(&app, label, WebviewUrl::default())
            .build()
            .unwrap();
        let handle = app.handle().clone();
        let survived = Arc::new(AtomicBool::new(false));
        let survived_in_loop = survived.clone();
        let mut tick = 0;
        app.run(move |_, event| match event {
            tauri::RunEvent::Ready => window.close().unwrap(),
            // The mock runtime hands window events to the run callback instead
            // of the builder's window-event hook, so deliver them to the same
            // handler the app registers.
            tauri::RunEvent::WindowEvent { label, event, .. } => {
                if let Some(window) = handle
                    .get_webview_window(&label)
                    .map(|window| window.as_ref().window())
                {
                    crate::capture_window_event(&window, &event);
                }
            }
            tauri::RunEvent::MainEventsCleared => {
                tick += 1;
                if tick == 2 {
                    survived_in_loop.store(true, Ordering::SeqCst);
                    // Ends the mock loop: destroy sends no close request.
                    if let Some(window) = handle.webview_windows().into_values().next() {
                        window.destroy().unwrap();
                    }
                }
            }
            _ => {}
        });
        survived.load(Ordering::SeqCst)
    }

    /// GH #967: Alt+F4 on Quick Capture used to destroy the window (draft lost,
    /// capture dead until restart). Drives the real handler with the mock
    /// runtime's close request: `capture` must survive it, every other window
    /// must close as before.
    #[cfg(desktop)]
    #[test]
    fn a_close_request_leaves_quick_capture_alive_and_closes_others() {
        assert!(survives_a_close_request("capture"));
        for label in ["main", "graph-1"] {
            assert!(!survives_a_close_request(label), "{label}");
        }
    }

    /// A close (or retry, or unanswered-page fallback) scheduled for a show acts
    /// on the capture window only while that show is still the current one.
    #[cfg(desktop)]
    #[test]
    fn a_delayed_capture_action_runs_only_for_the_show_it_was_scheduled_for() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

        let app = tauri::test::mock_builder()
            .manage(crate::AppState {
                graphs: Default::default(),
                graph_load: Default::default(),
                last_focused: Default::default(),
                capture_graph: Default::default(),
                next_window: Default::default(),
            })
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        WebviewWindowBuilder::new(&app, "capture", WebviewUrl::default())
            .build()
            .unwrap();
        let [superseded, current] = [(); 2].map(|_| Arc::new(AtomicUsize::new(0)));
        let state = app.state::<crate::AppState>();
        for (ran, delays) in [(&superseded, &[20u64][..]), (&current, &[60][..])] {
            let show = state.begin_capture_show();
            let ran = ran.clone();
            crate::capture_later(app.handle(), show, delays, move |_| {
                ran.fetch_add(1, Ordering::SeqCst);
            });
        }
        let started = std::time::Instant::now();
        app.run(move |handle, event| {
            if matches!(event, tauri::RunEvent::MainEventsCleared)
                && started.elapsed() > std::time::Duration::from_millis(400)
            {
                for window in handle.webview_windows().into_values() {
                    window.destroy().unwrap();
                }
            }
        });
        assert_eq!(superseded.load(Ordering::SeqCst), 0);
        assert_eq!(current.load(Ordering::SeqCst), 1);
    }

    #[cfg(desktop)]
    #[test]
    fn the_app_routes_window_events_through_the_capture_close_guard() {
        // The needle is split so this test's own text cannot satisfy it.
        let wired = concat!("capture_window_event", "(window, event);");
        assert!(include_str!("lib.rs").contains(wired));
    }

    #[test]
    fn graph_windows_keep_their_geometry_and_capture_never_has_one() {
        for deny_main in [false, true] {
            assert!(window_state_tracks("graph-1", deny_main));
            assert!(window_state_tracks("graph-12", deny_main));
            assert!(!window_state_tracks("capture", deny_main));
        }
        assert!(window_state_tracks("main", false));
        assert!(!window_state_tracks("main", true));
    }

    // The plugin learns its windows only from `window_state_tracks`: a
    // label list beside it would be a second answer that misses popups.
    #[test]
    fn the_plugin_is_configured_only_by_the_policy() {
        let source = include_str!("lib.rs");
        let builder = source
            .split("tauri_plugin_window_state::Builder::default()")
            .nth(1)
            .and_then(|rest| rest.split(".build()").next())
            .expect("window-state plugin builder");
        assert!(builder.contains(".with_filter("), "{builder}");
        assert!(builder.contains("window_state_tracks("), "{builder}");
        assert!(!builder.contains(".with_denylist("), "{builder}");
        assert!(!builder.contains(".skip_initial_state("), "{builder}");
    }

    // GH #1043: the frame refresh must reach a window before the restore that
    // measures its frame, and only the windows the restore touches.
    #[test]
    fn the_frame_refresh_runs_before_the_restore_on_the_same_windows() {
        let source = include_str!("lib.rs");
        let refresh = source
            .find("window_frame::plugin(")
            .expect("window-frame plugin");
        let restore = source
            .find("tauri_plugin_window_state::Builder::default()")
            .expect("window-state plugin builder");
        assert!(
            refresh < restore,
            "the frame refresh must be registered first"
        );
        let filter = source[refresh..restore]
            .split("}));")
            .next()
            .expect("window-frame plugin call");
        assert!(filter.contains("window_state_tracks("), "{filter}");
    }
}

#[cfg(test)]
mod mobile_drawer_policy_tests {
    use super::apply_mobile_drawer_e2e_window_policy;

    #[test]
    fn production_policy_does_not_mutate_the_real_window_config() {
        let mut context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let before = context.config_mut().app.windows.clone();
        assert!(!apply_mobile_drawer_e2e_window_policy(
            &mut context.config_mut().app.windows,
            false,
        ));
        assert_eq!(context.config_mut().app.windows, before);
    }

    #[test]
    fn forced_policy_changes_only_main_in_the_real_window_config() {
        let mut context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let capture = context
            .config_mut()
            .app
            .windows
            .iter()
            .find(|window| window.label == "capture")
            .expect("configured capture window")
            .clone();
        let mut neighbor = capture.clone();
        neighbor.label = "neighbor".into();
        neighbor.width = 777.0;
        context.config_mut().app.windows.push(neighbor.clone());

        assert!(apply_mobile_drawer_e2e_window_policy(
            &mut context.config_mut().app.windows,
            true,
        ));
        let windows = &context.config_mut().app.windows;
        let main = windows
            .iter()
            .find(|window| window.label == "main")
            .unwrap();
        assert_eq!(
            (main.width, main.height, main.min_width),
            (390.0, 844.0, None)
        );
        assert_eq!(
            windows.iter().find(|window| window.label == "capture"),
            Some(&capture)
        );
        assert_eq!(
            windows.iter().find(|window| window.label == "neighbor"),
            Some(&neighbor)
        );
    }
}

#[cfg(all(test, desktop))]
mod updater_config_tests {
    #[test]
    fn the_updater_requires_the_signed_version() {
        // GH #983: read through the plugin's own parser, so a misspelt key fails here.
        let source: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let config: tauri_plugin_updater::Config =
            serde_json::from_value(source["plugins"]["updater"].clone()).unwrap();
        assert!(config.require_signed_version);
    }
}

#[cfg(all(test, feature = "custom-protocol"))]
mod packaged_csp_tests {
    #[test]
    fn production_context_embeds_the_configured_csp_and_frontend() {
        let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let source: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let embedded = context
            .config()
            .app
            .security
            .csp
            .as_ref()
            .expect("packaged CSP");
        assert!(
            !tauri::is_dev(),
            "test must exercise the production protocol"
        );
        assert_eq!(
            serde_json::to_value(embedded).unwrap(),
            source["app"]["security"]["csp"],
            "the compiled context must carry every configured directive"
        );
        assert!(context.assets().get(&"index.html".into()).is_some());
        assert!(context.assets().get(&"capture.html".into()).is_some());
    }
}

#[cfg(test)]
mod platform_lifecycle_guard_tests;
