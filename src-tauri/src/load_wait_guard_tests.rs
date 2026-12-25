//! I-13: Tauri commands that can wait for a graph load run off the UI thread.
//! Command membership comes from `crate::command_signatures()` and
//! `crate::KNOWN_COMMANDS` (`tine_commands!`), never from scraping
//! `#[tauri::command]` attributes out of source text (interface I7).

fn non_test_rust_sources(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            non_test_rust_sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs")
            && !path.file_name().unwrap().to_string_lossy().contains("test")
        {
            let source = std::fs::read_to_string(&path).unwrap();
            out.push((path.display().to_string(), source));
        }
    }
}

fn brace_body(tail: &str) -> Option<&str> {
    let open = tail.find('{')?;
    if tail[..open].contains(';') {
        return None;
    }
    let mut depth = 0usize;
    for (offset, byte) in tail.as_bytes()[open..].iter().enumerate() {
        match *byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&tail[open..open + offset + 1]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Extract every top-level `fn <name>` (for `name` in `known`) and every
/// `macro_rules!` command template whose macro is invoked with a `known` name
/// in `source`. This covers platform-gated iOS/Android command variants that do
/// not compile on the Linux test host.
fn source_command_bodies(
    source: &str,
    known: &std::collections::BTreeSet<&str>,
) -> Vec<(String, bool, String)> {
    let mut found = Vec::new();
    let mut offset = 0usize;
    for line in source.split_inclusive('\n') {
        let rest = &source[offset..];
        offset += line.len();
        if line.starts_with(char::is_whitespace) {
            continue;
        }
        let trimmed = line.trim_end();
        let after_vis = trimmed
            .strip_prefix("pub(crate) ")
            .or_else(|| trimmed.strip_prefix("pub "))
            .unwrap_or(trimmed);
        let (asynchronous, after_fn) = if let Some(s) = after_vis.strip_prefix("async fn ") {
            (true, s)
        } else if let Some(s) = after_vis.strip_prefix("fn ") {
            (false, s)
        } else {
            continue;
        };
        let Some((name, _)) = after_fn.split_once(|c: char| c == '(' || c == '<') else {
            continue;
        };
        if !known.contains(name) {
            continue;
        }
        if let Some(body) = brace_body(rest) {
            found.push((name.to_owned(), asynchronous, body.to_owned()));
        }
    }
    // Check `macro_rules! <m>` arms defining `fn $name` when `<m>!(<known>, ...)` is invoked in this file.
    for macro_tail in source.split("macro_rules! ").skip(1) {
        let Some(macro_name) = macro_tail
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .next()
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let Some(macro_body) = brace_body(macro_tail) else {
            continue;
        };
        let call_prefix = format!("{macro_name}!(");
        let invoked: Vec<&str> = source
            .split(&call_prefix)
            .skip(1)
            .filter_map(|t| {
                t.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next()
                    .filter(|name| known.contains(*name))
            })
            .collect();
        if invoked.is_empty() {
            continue;
        }
        for (asynchronous, needle) in [(true, "async fn $"), (false, "fn $")] {
            for arm_tail in macro_body.split(needle).skip(1) {
                if !asynchronous {
                    // Skip the `fn $` substring inside `async fn $`.
                    let before_len = macro_body.len() - arm_tail.len() - needle.len();
                    if macro_body[..before_len].ends_with("async ") {
                        continue;
                    }
                }
                if let Some(body) = brace_body(arm_tail) {
                    for &cmd in &invoked {
                        found.push((cmd.to_owned(), asynchronous, body.to_owned()));
                    }
                }
            }
        }
    }
    found
}

fn reaches_load_wait(body: &str) -> bool {
    // Include the direct store calls and feature functions that delegate to
    // Store::whole_graph / refresh / the cold-cache publication wait.
    [
        ".whole_graph(",
        // The window door and its two off-thread wrappers (commands.rs).
        "graph_view(",
        "off_ui_graph_read(",
        "off_ui_slot_read(",
        "counts_for_slot(",
        ".refresh(",
        // Opens a Store, joins the startup-open worker, and tears the
        // displaced graph's Store down (~200 ms for a Ready graph, measured on
        // a copy of the anonymized graph; master abf7af831884).
        "load_graph_for_label(",
        "capture_quick_switch_for(",
        "tine_ops::pages::delete_page_expected(",
        "tine_ops::pages::merge_pages(",
        "tine_ops::pages::rename_file_to_page(",
        "tine_ops::pages::source_path_for_os_handoff(",
        "tine_ops::guide::copy_guide_into_graph(",
        "tine_render::print::page_print_html(",
        "tine_render::print::page_print_html_with_sheets(",
        "tine_render::publish::sheet_export_inputs(",
        "tine_ops::pdf_graph::open_pdf(",
        "tine_ops::pdf_graph::write_highlights(",
    ]
    .iter()
    .any(|marker| body.contains(marker))
}

#[test]
fn load_waiting_tauri_commands_are_async_and_leave_the_ui_thread() {
    let all = all_commands();
    for (_, name, asynchronous, body) in &all {
        if reaches_load_wait(body) {
            assert!(asynchronous, "I-13 / OG-RULES Rule 4: {name} reaches the initial graph-load wait; a synchronous Tauri command blocks the UI thread. Make it async and use the blocking pool; exemplar resolve_blocks");
            assert!(body.contains("spawn_blocking(") || body.contains("off_ui_graph_read(") || body.contains("off_ui_slot_read(") || body.contains("counts_for_slot(") || body.contains("off_ui("),
                "I-13 / OG-RULES Rule 4: {name} must run load-waiting work on the blocking pool; exemplar resolve_blocks");
        }
    }
    // A new synchronous command needs an explicit load-path audit here. This
    // closed list prevents an indirect helper from silently adding a wait.
    const AUDITED_SYNC: &[&str] = &[
        "load_workspaces",
        "guide_pages",
        "read_asset",
        "stream_asset_path",
        "close_graph_window",
        "tine_open_devtools",
        "read_local_image",
        "read_text_file",
        "detect_media_editor",
        "trash_asset",
        "sync_conflict_diff",
        "read_journal_file",
        "read_highlights",
    ];
    for (file, name, asynchronous, _) in &all {
        if !asynchronous
            && (file.ends_with("src/commands.rs") || file.ends_with("src/commands/file_merge.rs"))
        {
            assert!(AUDITED_SYNC.contains(&name.as_str()),
                "I-13 / OG-RULES Rule 4: new synchronous Tauri command {name} needs a load-wait audit; default to async + blocking pool");
        }
    }
    for name in [
        "list_templates",
        "list_template_names",
        "journal_content_days",
        "resolve_block",
        "resolve_blocks",
        "preview_block",
        "merge_pages",
        "rename_file_to_page",
        "copy_guide_into_graph",
        "page_print_html",
        "capture_quick_switch",
        "open_pdf",
        "write_highlights",
        "open_page_file",
        "get_page_by_path",
    ] {
        assert!(
            all.iter()
                .any(|(_, found, asynchronous, _)| found == name && *asynchronous),
            "I-13 / OG-RULES Rule 4: {name} must stay an asynchronous load-waiting Tauri command"
        );
    }
}

#[test]
fn guard_detects_a_new_synchronous_load_wait() {
    for body in [
        "{ slot.store.whole_graph(); }",
        "{ graph_view(&slot, Purpose::Show); }",
    ] {
        let sig = tine_interface::CommandSig::new::<()>("new_read").meta("x.rs", false, body);
        assert!(!sig.is_async() && reaches_load_wait(sig.body()));
    }
    // Platform-only variants (iOS/Android) must also be covered by all_commands().
    let all = all_commands();
    for (suffix, name) in [
        ("ios_folder_picker.rs", "pick_graph_folder"),
        ("ios_folder_picker.rs", "prepare_graph_folder"),
        ("android_folder_picker.rs", "pick_graph_folder"),
        ("android_system_bars.rs", "set_system_bar_appearance"),
        ("android_media.rs", "capture_photo"),
    ] {
        assert!(
            all.iter()
                .any(|(f, n, _, _)| f.ends_with(suffix) && n == name),
            "platform-gated command {name} in {suffix} must be scanned by all_commands()"
        );
    }
    assert!(
        all.iter()
            .any(|(f, n, _, b)| f.ends_with("android_media.rs")
                && n == "capture_photo"
                && b.contains("media.call($method)")),
        "Android macro arm in android_media.rs must be scanned"
    );
    assert!(
        all.iter()
            .any(|(f, n, _, b)| f.ends_with("android_folder_picker.rs")
                && n == "pick_graph_folder"
                && b.contains("picker.pick_graph_folder()")),
        "Android variant in android_folder_picker.rs must be scanned"
    );
    assert!(
        all.iter()
            .any(|(f, n, _, b)| f.ends_with("android_system_bars.rs")
                && n == "set_system_bar_appearance"
                && b.contains("bars.set_appearance(")),
        "Android variant in android_system_bars.rs must be scanned"
    );
}

/// What starts a child process: a direct spawn, or a helper that spawns one.
/// Spawning searches PATH and execs (the parent blocks until the child has
/// exec'd), and `output()`/`status()` wait for the child to exit.
fn runs_child_process(body: &str) -> bool {
    [
        "Command::new(",
        "opener_command(",
        "opener_command_env(",
        "open_page_source(",
        "reveal_page_source(",
        "discover_dictionaries",
        "linux_copy_image(",
        "open_asset_with_os(",
        "edit_asset_with_os(",
    ]
    .iter()
    .any(|marker| body.contains(marker))
}

#[test]
fn child_process_tauri_commands_leave_the_ui_thread() {
    let all = all_commands();
    assert!(all.len() > 100, "the command sources were found");
    let mut offenders = Vec::new();
    let mut checked = 0;
    for (file, name, asynchronous, body) in &all {
        if runs_child_process(body) {
            checked += 1;
            if !asynchronous || !body.contains("spawn_blocking(") {
                offenders.push(format!("{name} ({file})"));
            }
        }
    }
    assert!(
        checked >= 6,
        "the child-process commands were found ({checked})"
    );
    assert!(
        offenders.is_empty(),
        "I-21 / GH #623: a synchronous Tauri command runs on the UI thread, and every other \
         synchronous command queues behind it; starting a child process there (PATH search, exec, \
         waiting for its exit) froze every IPC call at launch for 5.4 s while \
         list_spellcheck_dictionaries ran enchant-lsmod. Make it async and start the child on the \
         blocking pool; exemplar spellcheck.rs::list_spellcheck_dictionaries. Offenders: {offenders:?}"
    );
}

#[test]
fn guard_detects_a_synchronous_child_process_command() {
    let sig = tine_interface::CommandSig::new::<()>("probe").meta(
        "x.rs",
        false,
        "{ std::process::Command::new(\"x\").output(); }",
    );
    assert!(!sig.is_async() && runs_child_process(sig.body()));
}

// --- R3 (og-flow3 finding 3): a command that takes the store writer or fsyncs
// leaves the main thread. -----------------------------------------------------

/// What takes the store writer (a page, config, asset, journal, PDF or
/// conflict write through `tine_store`) or syncs a file or directory, directly
/// or through a crate helper that does. `*_blocking(` names a command's own
/// blocking body (exemplar graph.rs `create_graph`). A marker that starts with
/// an identifier matches only at an identifier boundary (`store_at(` is not
/// `restore_at(`).
const WRITER_OR_FSYNC: &[&str] = &[
    // store writer (`hosted(` admits to the page host, which saves)
    "hosted(",
    "tine_ops::config::set_",
    "tine_ops::config::FavoritesChange::apply(",
    "tine_ops::assets::save_asset(",
    "import_asset_file(",
    "import_asset_from_path(",
    "purge_asset_trash(",
    "tine_ops::journals::trash_journal_file(",
    "tine_ops::pdf_graph::write_pdf_area_image(",
    "tine_ops::pdf_graph::rollback_pdf_area_image(",
    "tine_pagehost::conflicts::resolve_sync_conflict(",
    "tine_pagehost::conflicts::trash_sync_conflict(",
    "create_demo_graph(",
    // fsync (temp + fsync + rename + directory sync helpers)
    "update_settings(",
    "update_settings_strict_at(",
    "set_notice_at(",
    "set_crossing_notice_at(",
    "store_at(",
    "retire_at(",
    "publish_package(",
    "uninstall_package(",
    "set_plugin_enabled_at(",
    "store_plugin_registry_cache_at(",
    "remember_external_assets_approval(",
    "remember_graph(",
    "save_workspaces_at(",
    "crate::settings::save_workspaces(",
    "atomic_write(",
    "atomic_update(",
    "atomic_write_session(",
    "flush_now(",
    "prune_now(",
    "sync_all(",
    "sync_directory_entry(",
    "_blocking(",
];

fn takes_writer_or_fsyncs(body: &str) -> Option<&'static str> {
    WRITER_OR_FSYNC.iter().copied().find(|marker| {
        let identifier = marker.as_bytes()[0].is_ascii_alphabetic() && !marker.starts_with("_");
        body.match_indices(marker).any(|(at, _)| {
            !identifier
                || at == 0
                || !matches!(body.as_bytes()[at - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')
        })
    })
}

const OFF_THREAD: &[&str] = &[
    "off_ui(",
    "spawn_blocking(",
    "off_ui_graph_read(",
    "off_ui_slot_read(",
];

/// Every `async fn` in the app sources whose own body hands its work to the
/// blocking pool (for example `commands.rs::with_config_store`,
/// `settings.rs::save_workspaces`). A command that awaits one of them leaves
/// the main thread just as if it called `off_ui` itself. One level only: a
/// helper must leave the thread in its own body.
fn off_thread_helpers() -> Vec<String> {
    let mut sources = Vec::new();
    non_test_rust_sources(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut sources,
    );
    sources
        .iter()
        .flat_map(|(_, source)| async_fns(source))
        .filter(|(_, body)| OFF_THREAD.iter().any(|helper| body.contains(helper)))
        .map(|(name, _)| name)
        .collect()
}

fn async_fns(source: &str) -> Vec<(String, String)> {
    source
        .split("async fn ")
        .skip(1)
        .filter_map(|tail| {
            let name = tail
                .split_once(|c: char| c == '(' || c == '<')?
                .0
                .trim()
                .to_owned();
            let open = tail.find('{')?;
            if tail[..open].contains(';') {
                return None;
            }
            let mut depth = 0;
            for (offset, byte) in tail.as_bytes()[open..].iter().enumerate() {
                match *byte {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some((name, tail[open..open + offset + 1].to_owned()));
                        }
                    }
                    _ => {}
                }
            }
            None
        })
        .collect()
}

fn calls(body: &str, function: &str) -> bool {
    let call = format!("{function}(");
    body.match_indices(&call).any(|(at, _)| {
        at == 0
            || !matches!(body.as_bytes()[at - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')
    })
}

fn leaves_main_thread(body: &str, helpers: &[String]) -> bool {
    OFF_THREAD.iter().any(|helper| body.contains(helper))
        || (body.contains(".await") && helpers.iter().any(|helper| calls(body, helper)))
}

fn all_commands() -> Vec<(String, String, bool, String)> {
    let mut out: Vec<(String, String, bool, String)> = crate::command_signatures()
        .into_iter()
        .map(|sig| {
            (
                sig.file().to_owned(),
                sig.name().to_owned(),
                sig.is_async(),
                sig.body().to_owned(),
            )
        })
        .collect();
    let known: std::collections::BTreeSet<&str> = crate::KNOWN_COMMANDS.iter().copied().collect();
    let mut sources = Vec::new();
    non_test_rust_sources(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut sources,
    );
    for (file, source) in sources {
        for (name, asynchronous, body) in source_command_bodies(&source, &known) {
            out.push((file.clone(), name, asynchronous, body));
        }
    }
    out
}

fn writer_offenders(
    commands: &[(String, String, bool, String)],
    helpers: &[String],
) -> Vec<String> {
    commands
        .iter()
        .filter_map(|(file, name, asynchronous, body)| {
            let marker = takes_writer_or_fsyncs(body)?;
            (!asynchronous || !leaves_main_thread(body, helpers))
                .then(|| format!("{name} ({file}, via {marker})"))
        })
        .collect()
}

#[test]
fn writer_and_fsync_tauri_commands_leave_the_ui_thread() {
    let commands = all_commands();
    assert!(
        commands.len() > 100,
        "the command sources were found ({})",
        commands.len()
    );
    let checked = commands
        .iter()
        .filter(|(_, _, _, body)| takes_writer_or_fsyncs(body).is_some())
        .count();
    assert!(
        checked >= crate::ORDERED_COMMANDS.len(),
        "the writer/fsync commands were found ({checked})"
    );
    let helpers = off_thread_helpers();
    let offenders = writer_offenders(&commands, &helpers);
    assert!(
        offenders.is_empty(),
        "R3 / I-21: a synchronous Tauri command runs on the main thread, and every other \
         synchronous command queues behind it. Taking the store writer waits behind a watcher \
         cycle or a checkpoint capture, and an fsync took 2-3 s on a slow Windows disk (GH #623). \
         Make it async and run the write through crate::state::off_ui; exemplar \
         page_commands.rs::page_submit. If it was ordered by the main thread, tag it \
         #[ordered] in the command registry. Offenders: {offenders:?}"
    );
    for exemplar in ["with_config_store", "save_workspaces"] {
        assert!(
            helpers.iter().any(|h| h == exemplar),
            "off-thread helper {exemplar} was found: {helpers:?}"
        );
    }
    for &name in crate::ORDERED_COMMANDS {
        assert!(
            commands
                .iter()
                .any(|(_, found, asynchronous, body)| found == name
                    && *asynchronous
                    && leaves_main_thread(body, &helpers)),
            "R3: {name} must stay an async command that runs its write off the main thread"
        );
    }
}

#[test]
fn ordered_writes_match_the_frontend_ordered_lane() {
    let (_, policy) = include_str!("../../src/interface/ipc.gen.ts")
        .split_once("export const COMMAND_POLICY = {")
        .expect("the generated IPC declares COMMAND_POLICY");
    let (_, ordered) = policy
        .split_once("ordered: new Set([")
        .expect("COMMAND_POLICY declares ordered commands");
    let (members, _) = ordered.split_once(']').expect("the ordered list ends");
    let listed: Vec<_> = members.split('"').skip(1).step_by(2).collect();
    assert_eq!(
        listed,
        crate::ORDERED_COMMANDS,
        "R3: every write command moved off the main thread keeps the main thread's issue order \
         through the frontend's ordered lane"
    );
    // The blocking-pool census also finds reads and separately orchestrated
    // writes. Only these blocking adapters belong to the ordered lane.
    let ordered_adapters = [
        "approve_external_assets_blocking",
        "create_graph_blocking",
        "import_asset_blocking",
        "install_plugin_blocking",
        "save_asset_blocking",
        "create_written",
        "store_journal_page_title_format",
    ];
    let independently_sequenced = [
        "add_defender_exclusion",
        "git_clone_graph",
        "save_session",
        // Page waits and lifecycle/barrier calls are sequenced by the session.
        "page_drafts_retry",
        "page_owed",
        "page_unsaved",
        "page_kept",
        "page_save_now",
        "page_wait",
        "page_window_reloaded",
    ];
    let commands = all_commands();
    let expected: std::collections::BTreeSet<_> = commands
        .iter()
        .filter(|(_, name, _, body)| {
            !independently_sequenced.contains(&name.as_str())
                && (takes_writer_or_fsyncs(body).is_some_and(|marker| marker != "_blocking(")
                    || ordered_adapters.iter().any(|adapter| calls(body, adapter)))
        })
        .map(|(_, name, _, _)| name.as_str())
        .collect();
    assert_eq!(
        listed
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>(),
        expected,
        "R3: writes that depend on the window's issue order must be marked #[ordered]"
    );
}

#[test]
fn guard_detects_a_synchronous_writer_or_fsync_command() {
    let planted = [
        (
            "x.rs".to_string(),
            "page_submit".to_string(),
            false,
            "{ hosted(ctx, move |host| host.submit(s, i, &k, &d, v, None, &e)) }".to_string(),
        ),
        (
            "x.rs".to_string(),
            "set_flag".to_string(),
            false,
            "{ update_settings(&app, |j| ()) }".to_string(),
        ),
        (
            "x.rs".to_string(),
            "lazy".to_string(),
            true,
            "{ crate::settings::set_notice_at(&d, &r, k, true) }".to_string(),
        ),
        (
            "x.rs".to_string(),
            "ok".to_string(),
            true,
            "{ crate::state::off_ui(move || store_at(&p, r)).await }".to_string(),
        ),
        (
            "x.rs".to_string(),
            "restore".to_string(),
            false,
            "{ restore_at(&p) }".to_string(),
        ),
        // Awaiting an off-thread helper counts; naming it in a sync body does not,
        // and neither does a helper-named suffix of another function.
        (
            "x.rs".to_string(),
            "ok_helper".to_string(),
            true,
            "{ with_config_store(&s, move |st| tine_ops::config::set_x(st)).await }".to_string(),
        ),
        (
            "x.rs".to_string(),
            "sync_helper".to_string(),
            false,
            "{ with_config_store(&s, move |st| tine_ops::config::set_x(st)) }".to_string(),
        ),
        (
            "x.rs".to_string(),
            "suffix".to_string(),
            true,
            "{ not_with_config_store(&s, |st| tine_ops::config::set_x(st)).await }".to_string(),
        ),
    ];
    let helpers = vec!["with_config_store".to_string()];
    let offenders = writer_offenders(&planted, &helpers);
    assert_eq!(offenders.len(), 5, "{offenders:?}");
    assert!(offenders.iter().all(|offender| {
        !offender.starts_with("ok ")
            && !offender.starts_with("restore ")
            && !offender.starts_with("ok_helper ")
    }));
}
