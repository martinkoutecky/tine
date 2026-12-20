//! The write engine reaches the store through `write_door` and the host
//! seam, and through nothing else (D-20261211-CU2). This guard reads the
//! engine's production text: every store path it names must start at one of
//! the modules below or at a name the crate root exports, and it reads no
//! field of `Store` (the field list is read from the struct).
//!
//! It runs unchanged on both sides of the crate split: inside the store the
//! engine names the store as `crate::`, in its own crate as `tine_store::`.
//!
//! The second test is the other direction: no production file outside the
//! engine names the door, so its verbs have one caller.
//!
//! What it does not see: it has no types. It reads each file without its
//! top-level `#[cfg(test)]` modules and without line comments, so a path
//! built by a macro is not caught here; the crate split catches that,
//! because it stops compiling.
use std::path::{Path, PathBuf};

/// Store modules the engine may name: the door, the narrowed host-seam types,
/// and the public modules and functions any crate may (lower-case root names).
const DOORS: &[&str] = &[
    "write_door",
    "host_seam",
    "feature_refusal",
    "io_error",
    "link_identity",
    "query_rename_macros",
];

/// The only items from `host_seam` the engine may name (no `launch_parts`, no `page_lock`).
const HOST_SEAM_ALLOWED: &[&str] = &["HostView", "Stamp", "DayProposal", "OBSERVED_WAIT"];

/// The engine's own modules while it lives in the store crate.
const OWN: &[&str] = &["transaction", "test_host_writer"];

fn production(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let mut kept = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let module = |line: &&str| line.starts_with("mod ") && line.ends_with('{');
        if lines[at] == "#[cfg(test)]" && lines.get(at + 1).is_some_and(module) {
            // Formatted source: a top-level module ends at the first `}` in column 0.
            while at < lines.len() && lines[at] != "}" {
                at += 1;
            }
        } else {
            kept.push(lines[at].split("//").next().unwrap_or_default());
        }
        at += 1;
    }
    kept.join("\n")
}

fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            rust_files(&path, into);
        } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
            into.push(path);
        }
    }
}

/// The engine's files, the prefix it names the store by, and the store's source.
fn engine() -> (Vec<PathBuf>, &'static str, PathBuf) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    if env!("CARGO_PKG_NAME") == "tine-store" {
        files.push(src.join("transaction.rs"));
        rust_files(&src.join("transaction"), &mut files);
        files.sort();
        return (files, "crate::", src.join("store.rs"));
    }
    rust_files(&src, &mut files);
    files.sort();
    (
        files,
        "tine_store::",
        src.join("../../tine-store/src/store.rs"),
    )
}

/// The names of `Store`'s fields, read from its declaration.
fn store_fields(store: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(store).unwrap();
    let body = text.split("\npub struct Store {\n").nth(1).unwrap();
    let body = body.split("\n}\n").next().unwrap();
    let field = |line: &str| {
        let line = line.trim_start().trim_start_matches("pub(crate) ");
        let name = line.split(':').next()?;
        let named = !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_');
        (line.contains(": ") && named).then(|| name.to_owned())
    };
    let fields: Vec<String> = body.lines().filter_map(field).collect();
    assert!(fields.iter().any(|name| name == "graph"), "{fields:?}");
    fields
}

/// The first segments of the paths `rest` (the text after the store prefix)
/// names: one, or each top-level item of a braced list.
fn first_segments(rest: &str) -> Vec<String> {
    let ident = |text: &str| -> String {
        (text.trim_start().chars())
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect()
    };
    let Some(list) = rest.trim_start().strip_prefix('{') else {
        return vec![ident(rest)];
    };
    let (mut depth, mut item, mut items) = (0usize, String::new(), Vec::new());
    for c in list.chars() {
        match c {
            '}' if depth == 0 => break,
            ',' if depth == 0 => items.push(std::mem::take(&mut item)),
            _ => {
                depth = match c {
                    '{' => depth + 1,
                    '}' => depth - 1,
                    _ => depth,
                };
                item.push(c);
            }
        }
    }
    items.push(item);
    let named = items.iter().filter(|item| !item.trim().is_empty());
    named.map(|item| ident(item)).collect()
}

/// Whether `text[at..at+len]` is bounded by non-identifier characters.
fn word_at(text: &str, at: usize, len: usize) -> bool {
    let before = text[..at].chars().next_back();
    let after = text[at + len..].chars().next();
    let id = |c: char| c.is_alphanumeric() || c == '_';
    !before.is_some_and(id) && !after.is_some_and(id)
}

/// Whether `text` reads the field `name` of something: `.name` with any white
/// space around the dot, not followed by a call.
fn reads_field(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let after = text[at + name.len()..].trim_start();
        let word_ends = !after.starts_with(|c: char| c.is_alphanumeric() || c == '_');
        text[..at].trim_end().ends_with('.') && word_ends && !after.starts_with('(')
    })
}

/// Whether `text` has a `super::` chain deep enough to leave `transaction`
/// (1 for `transaction.rs`, 2 for `transaction/*.rs`).
fn super_leaves_engine(file: &Path, text: &str) -> bool {
    let limit = if file.ends_with("src/transaction.rs") {
        1
    } else {
        2
    };
    for (at, _) in text.match_indices("super") {
        if !word_at(text, at, 5) {
            continue;
        }
        let mut count = 0usize;
        let mut rest = &text[at..];
        while let Some(after) = rest.strip_prefix("super") {
            let after_ws = after.trim_start();
            let Some(next) = after_ws.strip_prefix("::") else {
                break;
            };
            count += 1;
            rest = next.trim_start();
        }
        if count >= limit {
            return true;
        }
    }
    false
}

/// Whether `text` aliases the store crate (`use crate as x`, `use tine_store as x`).
fn aliases_store_crate(text: &str, crate_name: &str) -> bool {
    text.match_indices(crate_name).any(|(at, _)| {
        if !word_at(text, at, crate_name.len()) {
            return false;
        }
        let after = text[at + crate_name.len()..].trim_start();
        after.starts_with("as") && word_at(after, 0, 2)
    })
}

/// Whether `text` destructures a `Store` (`Store { .. }`), excluding `impl ... Store {`.
fn destructures_store(text: &str) -> bool {
    text.match_indices("Store").any(|(at, _)| {
        if !word_at(text, at, 5) || !text[at + 5..].trim_start().starts_with('{') {
            return false;
        }
        let before = text[..at].trim_end();
        let stmt = before
            .rsplit([';', '{', '}'])
            .next()
            .unwrap_or(before)
            .trim();
        !(stmt.starts_with("impl ") || stmt.starts_with("impl<"))
    })
}

/// Check every `host_seam` mention: only the narrowed types in `HOST_SEAM_ALLOWED`
/// are permitted; method calls (`.host_seam()`, `.launch_parts()`, `.page_lock()`)
/// and bare `host_seam` imports are refused.
fn bad_host_seam_uses(file: &Path, text: &str, refused: &mut Vec<String>) {
    for (at, _) in text.match_indices("host_seam") {
        if !word_at(text, at, "host_seam".len()) {
            continue;
        }
        if text[..at].trim_end().ends_with('.') {
            refused.push(format!("{}: calls `.host_seam()`", file.display()));
            continue;
        }
        let after = text[at + "host_seam".len()..].trim_start();
        let Some(rest) = after.strip_prefix("::") else {
            refused.push(format!("{}: bare `host_seam` import/use", file.display()));
            continue;
        };
        for seg in first_segments(rest) {
            if !HOST_SEAM_ALLOWED.contains(&seg.as_str()) {
                refused.push(format!("{}: host_seam::{seg}", file.display()));
            }
        }
    }
    for forbidden in ["launch_parts", "page_lock"] {
        for (at, _) in text.match_indices(forbidden) {
            if word_at(text, at, forbidden.len()) && text[..at].trim_end().ends_with('.') {
                refused.push(format!("{}: calls `.{forbidden}()`", file.display()));
            }
        }
    }
}

/// Whether `text` calls `.path(..)` or `.own_target(..)` with a root-equivalent
/// literal (`""`, `"."`, `"./"`) to fetch the graph root (C3033 F3).
fn calls_root_door_verb(text: &str) -> bool {
    for verb in ["path", "own_target"] {
        for (at, _) in text.match_indices(verb) {
            if !word_at(text, at, verb.len()) || !text[..at].trim_end().ends_with('.') {
                continue;
            }
            let after = text[at + verb.len()..].trim_start();
            let Some(inner) = after.strip_prefix('(') else {
                continue;
            };
            let arg = inner.trim_start();
            if ["\"\"", "\".\"", "\"./\""]
                .iter()
                .any(|lit| arg.starts_with(lit))
            {
                return true;
            }
        }
    }
    false
}

/// Whether `text` calls `.method(` with any white space around the dot/paren.
fn calls_method(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        word_at(text, at, name.len())
            && text[..at].trim_end().ends_with('.')
            && text[at + name.len()..].trim_start().starts_with('(')
    })
}

/// Whether `text` contains `needle` as a standalone word.
fn contains_word(text: &str, needle: &str) -> bool {
    text.match_indices(needle)
        .any(|(at, _)| word_at(text, at, needle.len()))
}

/// Whether `text` calls `.method()` with zero arguments.
fn calls_zero_arg_method(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        word_at(text, at, name.len())
            && text[..at].trim_end().ends_with('.')
            && text[at + name.len()..]
                .trim_start()
                .strip_prefix('(')
                .is_some_and(|rest| rest.trim_start().starts_with(')'))
    })
}

/// Whether `text` calls `.respelled(..)` on a receiver other than `spellings` or `fs`
/// (catches `Writing::respelled(&self, key, from, to)` in `tine-pagehost`, C3033 F4).
fn calls_writing_respelled(text: &str) -> bool {
    text.match_indices("respelled").any(|(at, _)| {
        if !word_at(text, at, "respelled".len())
            || !text[at + "respelled".len()..].trim_start().starts_with('(')
        {
            return false;
        }
        let before = text[..at].trim_end();
        let Some(recv) = before.strip_suffix('.') else {
            return false;
        };
        let recv = recv.trim_end();
        let allowed_recv = |name: &str| {
            recv.ends_with(name)
                && recv[..recv.len() - name.len()]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_alphanumeric() && c != '_')
        };
        !allowed_recv("spellings") && !allowed_recv("fs")
    })
}

/// Engine-only `Landing` / `PageLocks` types and door path/writer items that no
/// production file outside `tine-engine` and `tine-store` may name (C3033 F4).
const ENGINE_ONLY_WORDS: &[&str] = &[
    "Landing",
    "PageLocks",
    "forget_index",
    "moved_paths",
    "spelled_destination",
    "spelled_target",
    "respelled_target",
    "recheck_target",
    "temp_target",
    "own_target",
    "withdraw_exact",
    "withdraw_matching_file",
    "atomic_copy_new",
    "atomic_copy_file_new",
    "read_parse_bytes_observed",
    "validate_parse_bytes_for_path",
    "unchanged_save",
    "remove_graph_file",
    "remove_graph_dir",
    "replace_if",
];

/// Engine-only `Landing` / `Writing` method calls forbidden outside `tine-engine`
/// and `tine-store` (C3033 F4).
const ENGINE_ONLY_METHODS: &[&str] = &[
    "landing",
    "forget_index",
    "moved_paths",
    "stamped",
    "observed",
];

#[test]
fn the_engine_names_the_store_only_through_its_door() {
    let (files, prefix, store) = engine();
    let crate_name = prefix.trim_end_matches("::");
    let fields = store_fields(&store);
    let mut refused = Vec::new();
    for file in files {
        let text = production(&file);
        for (at, _) in text.match_indices(prefix) {
            let before = text[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            for segment in first_segments(&text[at + prefix.len()..]) {
                let exported = segment.starts_with(char::is_uppercase);
                let own = prefix == "crate::" && OWN.contains(&segment.as_str());
                if !exported && !own && !DOORS.contains(&segment.as_str()) {
                    refused.push(format!("{}: {prefix}{segment}", file.display()));
                }
            }
        }
        if prefix == "crate::" && super_leaves_engine(&file, &text) {
            refused.push(format!("{}: `super::` leaves the engine", file.display()));
        }
        if aliases_store_crate(&text, crate_name) {
            refused.push(format!("{}: aliases `{crate_name}`", file.display()));
        }
        if destructures_store(&text) {
            refused.push(format!("{}: destructures `Store`", file.display()));
        }
        bad_host_seam_uses(&file, &text, &mut refused);
        if calls_root_door_verb(&text) {
            refused.push(format!(
                "{}: calls `.path`/`.own_target` for root",
                file.display()
            ));
        }
        for field in &fields {
            if reads_field(&text, field) {
                refused.push(format!("{}: reads the store's `{field}`", file.display()));
            }
        }
    }
    assert!(
        refused.is_empty(),
        "outside the door:\n{}",
        refused.join("\n")
    );
}

#[test]
fn only_the_engine_opens_the_door() {
    let (engine_files, _, store) = engine();
    let workspace = store.parent().unwrap().join("../../..");
    let mut files = Vec::new();
    rust_files(&workspace.join("src-tauri/src"), &mut files);
    for entry in std::fs::read_dir(workspace.join("crates")).unwrap() {
        let src = entry.unwrap().path().join("src");
        if src.is_dir() {
            rust_files(&src, &mut files);
        }
    }
    files.sort();
    let same = |a: &Path, b: &Path| a.canonicalize().unwrap() == b.canonicalize().unwrap();
    let mut refused = Vec::new();
    for file in files {
        let door = file.ends_with("tine-store/src/write_door.rs");
        if door || engine_files.iter().any(|own| same(own, &file)) {
            continue;
        }
        let text = production(&file).replace("pub mod write_door;", "");
        if text.contains("write_door") {
            refused.push(file.display().to_string());
        }
        let norm = file.to_string_lossy().replace('\\', "/");
        if norm.contains("/crates/tine-store/src/") {
            continue;
        }
        // C3033 F4: `Writing`, `Landing`, `PageLocks` and the door's path items
        // have one caller outside `tine-store`: `tine-engine`. Scan `tine-pagehost`,
        // `src-tauri`, and every other crate.
        for word in ENGINE_ONLY_WORDS {
            if contains_word(&text, word) {
                refused.push(format!("{}: names engine-only `{word}`", file.display()));
            }
        }
        if text.contains("FileRev::from_file") {
            refused.push(format!("{}: calls `FileRev::from_file`", file.display()));
        }
        for method in ENGINE_ONLY_METHODS {
            if calls_method(&text, method) {
                refused.push(format!(
                    "{}: calls engine-only `.{method}(..)`",
                    file.display()
                ));
            }
        }
        for qualified in [
            "Writing::respelled",
            "Writing::landing",
            "Writing::pages",
            "Writing::store",
        ] {
            if text.contains(qualified) {
                refused.push(format!("{}: calls `{qualified}`", file.display()));
            }
        }
        if norm.contains("/crates/tine-pagehost/src/") {
            if calls_writing_respelled(&text) {
                refused.push(format!("{}: calls `Writing::respelled`", file.display()));
            }
            if calls_method(&text, "pages") {
                refused.push(format!("{}: calls `Writing::pages`", file.display()));
            }
            if calls_zero_arg_method(&text, "store") {
                refused.push(format!("{}: calls `Writing::store`", file.display()));
            }
        }
    }
    assert!(
        refused.is_empty(),
        "the door is the engine's alone:\n{}",
        refused.join("\n")
    );
}
