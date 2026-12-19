//! A-K3: no call path takes `GraphSlot::host_slot()` while it already holds
//! it. `std::sync::RwLock` read guards are not reentrant: once a restore
//! waits for the write lock, a nested read waits for the restore, which waits
//! for the outer read. Every guard is therefore one statement's temporary,
//! `slot.host_slot()?.running()`, passed straight to a `tine_graph_features`,
//! `tine_ops`, or `tine_pagehost` writer, and nothing else that
//! statement runs (closures, callbacks, chained calls) reaches a function
//! that takes the slot's host lock. Exemplar: `commands.rs` `merge_pages`.
//!
//! It also pins the lock order (REVIEW-3b-P1 B1, `GraphSlot::host`):
//! registry, then the host gate. Nothing that runs under a census guard or
//! under a restore's gate (`restore_hosted`) takes the registry.

use std::collections::BTreeSet;
use std::path::Path;

/// Production source of `src-tauri/src`: test files and trailing test
/// modules are left out. Also `file_lock`'s one-lock-module guard.
pub(crate) fn production_files(dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            // A `*_tests/` directory is a test module's tree (as a
            // `*_tests.rs` file is): its helpers are not call paths.
            if !path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with("_tests")
            {
                production_files(&path, out);
            }
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".rs") || name.ends_with("_tests.rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        out.push((path.display().to_string(), without_test_modules(&source)));
    }
}

/// `source` without its top-level `#[cfg(test)] mod … { … }` blocks (each
/// ends at the first column-0 `}`; a test line read as production fails a
/// guard loudly, never silently).
fn without_test_modules(source: &str) -> String {
    let mut production = String::new();
    let mut rest = source;
    while let Some(at) = rest.find("#[cfg(test)]\nmod ") {
        let header = &rest[at..];
        let header_end = header.find('\n').unwrap() + 1;
        let line = &header[header_end..][..header[header_end..].find('\n').unwrap_or(0)];
        production.push_str(&rest[..at]);
        if !line.ends_with('{') {
            // `#[cfg(test)] mod name;`: a test file, skipped by name.
            rest = &rest[at + header_end..];
            continue;
        }
        rest = header.find("\n}\n").map_or("", |end| &header[end + 3..]);
    }
    production.push_str(rest);
    production
}

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `text` runs function `ident`: calls it, or passes it as a value
/// (a callback) to a call. A borrowed `&name` is a variable, and a
/// standard-library path (`std::fs::read`) is not this crate's function.
fn uses(text: &str, ident: &str) -> bool {
    text.match_indices(ident).any(|(at, _)| {
        let (before, after) = (&text[..at], &text[at + ident.len()..]);
        if before.chars().next_back().is_some_and(ident_char)
            || after.chars().next().is_some_and(ident_char)
        {
            return false;
        }
        let path = before.len()
            - before
                .chars()
                .rev()
                .take_while(|c| ident_char(*c) || *c == ':')
                .map(char::len_utf8)
                .sum::<usize>();
        if ["std::", "core::", "alloc::"]
            .iter()
            .any(|root| before[path..].starts_with(root))
        {
            return false;
        }
        let (before, after) = (before.trim_end(), after.trim_start());
        after.starts_with('(')
            || (before.ends_with(['(', ',', ':']) && after.starts_with([')', ',']))
    })
}

/// Every `fn name … { body }` in `source`.
fn functions(source: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (at, _) in source.match_indices("fn ") {
        if source[..at].chars().next_back().is_some_and(ident_char) {
            continue;
        }
        let name: String = source[at + 3..]
            .chars()
            .take_while(|c| ident_char(*c))
            .collect();
        let Some(open) = source[at..].find(['{', ';']).map(|o| o + at) else {
            continue;
        };
        if name.is_empty() || source.as_bytes()[open] == b';' {
            continue;
        }
        let mut depth = 0i32;
        for (offset, c) in source[open..].char_indices() {
            depth += match c {
                '{' => 1,
                '}' => -1,
                _ => 0,
            };
            if depth == 0 {
                found.push((name, source[open..open + offset + 1].to_owned()));
                break;
            }
        }
    }
    found
}

/// Functions that take the slot's host lock or the registry, directly or
/// through a callee (by name; an over-approximation fails loudly, never
/// silently).
fn acquirers(files: &[(String, String)]) -> BTreeSet<String> {
    let all: Vec<(String, String)> = files
        .iter()
        .flat_map(|(file, s)| {
            // The app entry `lib.rs` `run` takes the registry only in the
            // event handlers it registers, never on a command's call path;
            // by name it would claim every other `run`. A `Drop::drop` is
            // never called by name: `drop(x)` is the prelude's.
            functions(s).into_iter().filter(move |(name, _)| {
                !(file.ends_with("lib.rs") && name == "run") && name != "drop"
            })
        })
        .collect();
    let mut found: BTreeSet<String> = all
        .iter()
        .filter(|(_, body)| {
            body.contains("host_slot()")
                || body.contains(".host.read()")
                || body.contains(".host.write()")
                || body.contains("graphs.read()")
                || body.contains("graphs.write()")
        })
        .map(|(name, _)| name.clone())
        .collect();
    loop {
        let more: Vec<String> = all
            .iter()
            .filter(|(name, body)| !found.contains(name) && found.iter().any(|f| uses(body, f)))
            .map(|(name, _)| name.clone())
            .collect();
        if more.is_empty() {
            return found;
        }
        found.extend(more);
    }
}

/// Every `host_slot()` taken outside the one-statement shape, or under
/// which a function that takes the host lock may run.
fn violations(files: &[(String, String)], feature_module: &dyn Fn(&str) -> bool) -> Vec<String> {
    let acquirers = acquirers(files);
    let mut found = Vec::new();
    for (file, source) in files {
        for (at, _) in source.match_indices("host_slot()") {
            if source[..at].ends_with("fn ") {
                continue;
            }
            let line = source[..at].lines().count();
            let site = format!("{file}:{line}");
            let shaped = source[..at].ends_with("slot.")
                && source[at..].starts_with("host_slot()?.running()")
                && source[..at - "slot.".len()]
                    .trim_end()
                    .ends_with(['(', ',']);
            if !shaped {
                found.push(format!(
                    "{site}: not a `slot.host_slot()?.running()` call argument"
                ));
                continue;
            }
            // The innermost call the guard is an argument of.
            let mut depth = 0i32;
            let open = source[..at].char_indices().rev().find_map(|(i, c)| {
                depth += match c {
                    ')' | ']' | '}' => 1,
                    '(' | '[' | '{' => -1,
                    _ => 0,
                };
                (depth < 0).then_some(i)
            });
            let Some(open) = open.filter(|&i| source.as_bytes()[i] == b'(') else {
                found.push(format!("{site}: not inside a call"));
                continue;
            };
            let callee_start = source[..open]
                .char_indices()
                .rev()
                .find(|(_, c)| !(ident_char(*c) || *c == ':'))
                .map_or(0, |(i, c)| i + c.len_utf8());
            let callee = &source[callee_start..open];
            let segments: Vec<&str> = callee.split("::").collect();
            let module = segments.len().checked_sub(2).map(|i| segments[i]);
            if !module.is_some_and(feature_module)
                || !(matches!(
                    segments[0],
                    "tine_graph_features" | "tine_ops" | "tine_pagehost"
                ) || Some(segments[0]) == module)
            {
                found.push(format!(
                    "{site}: the guard is passed to {callee:?}, not a tine_graph_features writer"
                ));
                continue;
            }
            let running = &source[at..];
            let optional_trash = module == Some("conflicts")
                && segments.last() == Some(&"trash_sync_conflict")
                && running.starts_with("host_slot()?.running().ok()");
            if !running.starts_with("host_slot()?.running()?") && !optional_trash {
                found.push(format!(
                    "{site}: propagate running()?; only conflicts::trash_sync_conflict accepts running().ok()"
                ));
                continue;
            }
            let statement = statement(source, open);
            if statement.matches("host_slot()").count() != 1 {
                found.push(format!("{site}: the statement takes host_slot() twice"));
            }
            let rest = statement.replacen("slot.host_slot()?.running()", "", 1);
            under_the_gate(&acquirers, &site, &rest, &mut found);
        }
        // A restore holds the gate's write lock for its whole call.
        for (at, _) in source.match_indices("restore_hosted(") {
            if source[..at].ends_with("fn ") {
                continue;
            }
            let site = format!("{file}:{}", source[..at].lines().count());
            let open = at + "restore_hosted".len();
            under_the_gate(&acquirers, &site, statement(source, open), &mut found);
        }
    }
    found
}

/// The statement a call opened at `open` lives for: to its `;` or
/// enclosing closer.
fn statement(source: &str, open: usize) -> &str {
    let mut depth = 0i32;
    let end = source[open..]
        .char_indices()
        .find_map(|(i, c)| {
            depth += match c {
                '(' | '[' | '{' => 1,
                ')' | ']' | '}' => -1,
                _ => 0,
            };
            (depth < 0 || (depth == 0 && c == ';')).then_some(open + i)
        })
        .unwrap_or(source.len());
    &source[open..end]
}

fn under_the_gate(acquirers: &BTreeSet<String>, site: &str, rest: &str, found: &mut Vec<String>) {
    for name in acquirers {
        if uses(rest, name) {
            found.push(format!(
                "{site}: {name} takes the host lock or the registry and runs under the gate"
            ));
        }
    }
}

fn feature_modules() -> impl Fn(&str) -> bool {
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dirs = [
        "../crates/tine-graph-features/src",
        "../crates/tine-ops/src",
        "../crates/tine-pagehost/src",
        "../crates/tine-render/src",
    ]
    .map(|dir| app.join(dir));
    move |module| {
        dirs.iter()
            .any(|dir| dir.join(format!("{module}.rs")).is_file())
    }
}

#[test]
fn no_call_path_reacquires_the_host_slot_while_holding_it() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    production_files(&app.join("src"), &mut files);
    let owner_start = files.len();
    production_files(&app.join("../crates/tine-owner/src"), &mut files);
    let sites: usize = files
        .iter()
        .map(|(_, s)| s.matches("slot.host_slot()").count())
        .sum();
    assert!(sites >= 10, "the host_slot() scan found {sites} sites");
    let found = violations(&files, &feature_modules());
    assert!(
        found.is_empty(),
        "A-K3: no call path takes host_slot() while holding it (a nested std RwLock read \
         deadlocks once a restore waits for the write lock): {found:?}. Exemplar \
         src-tauri/src/commands.rs merge_pages: one statement-temporary \
         `slot.host_slot()?.running()` passed to a tine_graph_features writer"
    );
    // The feature crates access the host through the app and cannot name the slot.
    let features = app.join("../crates/tine-graph-features/src");
    let mut feature_files = Vec::new();
    production_files(&features, &mut feature_files);
    production_files(&app.join("../crates/tine-ops/src"), &mut feature_files);
    production_files(&app.join("../crates/tine-pagehost/src"), &mut feature_files);
    production_files(&app.join("../crates/tine-render/src"), &mut feature_files);
    for (file, source) in files[owner_start..].iter().chain(&feature_files) {
        assert!(
            !source.contains("host_slot") && !source.contains("GraphSlot"),
            "{file}"
        );
    }
}

#[test]
fn a_planted_reacquisition_fails_the_guard() {
    let planted = r#"
fn ok_writer(slot: &GraphSlot) {
    tine_ops::pages::merge_pages(&slot.store, slot.host_slot()?.running()?, &a)
        .map_err(|error| error.to_string());
}
fn bound(slot: &GraphSlot) {
    let held = slot.host_slot();
}
fn twice(slot: &GraphSlot) {
    tine_ops::pages::merge_pages(&slot.store, slot.host_slot()?.running()?, slot.host_slot()?.running()?);
}
fn nested(slot: &GraphSlot) {
    tine_ops::pages::merge_pages(&slot.store, slot.host_slot()?.running()?, &a)
        .map_err(|_| report(slot));
}
fn report(slot: &GraphSlot) -> String {
    helper(slot)
}
fn helper(slot: &GraphSlot) -> String {
    let _ = slot.host.read();
    String::new()
}
fn callback(slot: &GraphSlot) {
    tine_ops::pages::merge_pages(&slot.store, slot.host_slot()?.running()?, &a)
        .map_err(report);
}
fn local(slot: &GraphSlot) {
    own_writer(&slot.store, slot.host_slot()?.running());
}
fn registry(slot: &GraphSlot) {
    tine_ops::pages::merge_pages(&slot.store, slot.host_slot()?.running()?, &a)
        .map_err(|_| bound_windows(state));
}
fn bound_windows(state: &AppState) -> usize {
    state.graphs.read().unwrap().len()
}
fn restore(slot: &GraphSlot) {
    restore_hosted(&slot.host, 0, || bound_windows(state));
}
fn read(slot: &GraphSlot) {
    let _ = slot.host.read();
}
fn standard(slot: &GraphSlot) {
    tine_ops::pages::merge_pages(&slot.store, slot.host_slot()?.running()?, &a)
        .map(|_| std::fs::read(path));
}
"#;
    let files = vec![("planted.rs".to_owned(), planted.to_owned())];
    let found = violations(&files, &|module: &str| module == "pages");
    let lines: Vec<&str> = found
        .iter()
        .map(|v| v.split(": ").nth(1).unwrap())
        .collect();
    assert_eq!(
        lines,
        [
            "not a `slot.host_slot()?.running()` call argument",
            "the statement takes host_slot() twice",
            "the statement takes host_slot() twice",
            "report takes the host lock or the registry and runs under the gate",
            "report takes the host lock or the registry and runs under the gate",
            "the guard is passed to \"own_writer\", not a tine_graph_features writer",
            "bound_windows takes the host lock or the registry and runs under the gate",
            "bound_windows takes the host lock or the registry and runs under the gate",
        ],
        "{found:?}"
    );
}

#[test]
fn only_conflict_copy_trash_may_tolerate_a_missing_running_host() {
    let planted = r#"
fn bare(slot: &GraphSlot) {
    tine_ops::pages::merge_pages(&slot.store, slot.host_slot()?.running(), &a);
}
fn ignored(slot: &GraphSlot) {
    tine_ops::pages::merge_pages(&slot.store, slot.host_slot()?.running().ok(), &a);
}
fn required(slot: &GraphSlot) {
    tine_ops::pages::merge_pages(&slot.store, slot.host_slot()?.running()?, &a);
}
fn conflict_copy(slot: &GraphSlot) {
    tine_pagehost::conflicts::trash_sync_conflict(&slot.store, slot.host_slot()?.running().ok(), &a);
}
"#;
    let found = violations(&[("planted.rs".into(), planted.into())], &|_| true);
    assert_eq!(
        found.len(),
        2,
        "bare and ignored running-host failures must be rejected: {found:?}"
    );
}

/// Production `GraphRegistry::bind` call sites: every one must give the
/// window a running page host (STEP3 §3, step 3b P2b).
fn binds(files: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (file, source) in files {
        for (name, body) in functions(source) {
            for _ in body.matches(".bind(") {
                found.push(format!(
                    "{}::{name}",
                    Path::new(file).file_name().unwrap().to_string_lossy()
                ));
            }
        }
    }
    found
}

#[test]
fn every_graph_window_binding_runs_a_host() {
    let mut files = Vec::new();
    production_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert_eq!(
        binds(&files),
        ["graph.rs::load_graph_with_relocation"],
        "a graph window binds only in load_graph_with_relocation, which starts its page host \
         (the only writer of the window's page edits; a binding without one has no save \
         path); a second binding site would need its own host start"
    );
    let (_, graph) = files.iter().find(|(f, _)| f.ends_with("graph.rs")).unwrap();
    let (_, load) = functions(graph)
        .into_iter()
        .find(|(name, _)| name == "load_graph_with_relocation")
        .unwrap();
    // The new-open arm starts the host; the adopted arm keeps its own.
    assert!(load.contains("start_host(") && load.contains("PageHostSlot::Running(host)"));
    assert!(load.contains("retirement.adopt("));
}

#[test]
fn a_planted_second_binding_fails_the_guard() {
    let planted = "fn load_graph_for_label() {\n    registry.bind(a, b);\n}\n\
                   fn sneaky() {\n    state.graphs.write().unwrap().bind(a, b);\n}\n\
                   #[cfg(test)]\nmod tests {\n    fn fixture() {\n        registry.bind(a, b);\n    }\n}\n";
    let files = vec![("graph.rs".to_owned(), without_test_modules(planted))];
    assert_eq!(
        binds(&files),
        ["graph.rs::load_graph_for_label", "graph.rs::sneaky"]
    );
}

/// The page host's window admissions (`PageHost::open`, `submit`,
/// `move_blocks`, `discard`, `close`) run only from the window's page
/// commands (`page_commands.rs`), each on a blocking-pool thread of its own
/// that holds no store writer. The driver keeps admissions in arrival order
/// (`Shared::admission`): one issued by a thread holding the store writer
/// could queue behind an open that waits for that writer, and never return
/// (P1 re-review 2). Exemplar: `page_commands.rs` `page_submit`.
#[test]
fn window_admissions_run_only_from_the_page_commands() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    production_files(&root.join("src"), &mut files);
    // Every production crate but tine-pagehost, which defines the admissions.
    for entry in std::fs::read_dir(root.join("../crates")).unwrap() {
        let krate = entry.unwrap().path();
        if krate
            .file_name()
            .is_some_and(|name| name != "tine-pagehost")
            && krate.join("src").is_dir()
        {
            production_files(&krate.join("src"), &mut files);
        }
    }
    // `submit`, `move_blocks` and `discard` are matched on any receiver (a
    // binding named otherwise, or a call split across lines); `open` and
    // `close` are too common a name, so only on a `host`.
    let admissions = [
        "host.open(",
        ".submit(",
        ".submit_admitted(",
        ".move_blocks(",
        ".discard(",
        "host.close(",
    ];
    let mut sites = 0;
    for (file, source) in &files {
        for admission in admissions {
            let count = source.matches(admission).count();
            if file.ends_with("page_commands.rs") {
                sites += count;
            } else {
                assert_eq!(
                    count, 0,
                    "{file} calls {admission}: a window admission runs only from \
                     src-tauri/src/page_commands.rs, on a thread holding no store writer \
                     (exemplar page_submit)"
                );
            }
        }
    }
    assert!(
        sites >= 5,
        "the admission scan found {sites} page command sites"
    );
}
