//! The outline kernel asks the text modules (`editor_text`, `block_regions`,
//! `block_text`) every question about a block's text by name and spells no text
//! primitive itself; a block's text leaves the kernel only through serde and
//! one transport accessor. A spelling check, not a proof.
use std::fs;
use std::path::{Path, PathBuf};

/// The only text a verb builds itself: a fresh key.
const KEY_LINE: &str =
    r#"let key = format!("{}{}", self.keys.prefix, self.keys.next + self.used);"#;

/// What the kernel never spells: text assembly, the parsers, and the text
/// modules' low-level primitives.
const PRIMITIVES: &[&str] = &[
    "format!",
    "lsdoc",
    "editor_text::split",
    "split_with",
    "raw_to_visible_with",
    "visible_to_raw_with",
    "block_regions::parse",
    "BlockRegions",
    "bound::",
];

const TEXT_MODULES: &[&str] = &[
    "authored",
    "block_regions",
    "block_text",
    "editor_text",
    "parse_depth",
];
const LAYOUT_ITEMS: &[&str] = &[
    "Layout",
    "BlockText",
    "Positions",
    "property_keys",
    "removed_indent",
    "lf_form",
];

fn words(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
}

fn uses_only_text_modules(line: &str) -> bool {
    line.match_indices("tine_text").all(|(at, name)| {
        let Some(path) = line[at + name.len()..].strip_prefix("::") else {
            return false;
        };
        if let Some((group, _)) = path.strip_prefix('{').and_then(|p| p.split_once('}')) {
            return line.trim_start().starts_with("use tine_text::{")
                && group
                    .trim_end()
                    .trim_end_matches(',')
                    .split(',')
                    .all(|module| TEXT_MODULES.contains(&module.trim()));
        }
        words(path)
            .next()
            .is_some_and(|module| TEXT_MODULES.contains(&module))
    })
}

/// Exclude top-level test items, including declarations in a separate file.
fn production_lines(source: &str) -> impl Iterator<Item = &str> {
    let mut in_test = false;
    source.lines().filter(move |line| {
        let line = line.trim_end();
        if line == "#[cfg(test)]" {
            in_test = true;
            false
        } else if in_test {
            if line == "}" || (line.starts_with("mod ") && line.ends_with(';')) {
                in_test = false;
            }
            false
        } else {
            true
        }
    })
}

/// The production lines of `source` (top-level `#[cfg(test)]` items removed)
/// that spell a text primitive.
fn breaches(source: &str) -> Vec<String> {
    production_lines(source)
        .map(str::trim)
        .filter(|&line| {
            line != KEY_LINE
                && (PRIMITIVES.iter().any(|t| line.contains(t))
                    || words(line).any(|word| LAYOUT_ITEMS.contains(&word))
                    || !uses_only_text_modules(line))
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_kernel_asks_the_text_modules_for_block_text() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![src.join("outline.rs")];
    for entry in fs::read_dir(src.join("outline")).unwrap() {
        files.push(entry.unwrap().path());
    }
    let found: Vec<String> = files
        .iter()
        .flat_map(|f| {
            let name = f.display().to_string();
            breaches(&fs::read_to_string(f).unwrap())
                .into_iter()
                .map(move |l| format!("{name}: {l}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "ask a text module (editor_text, block_regions, block_text) instead:\n{}",
        found.join("\n")
    );
    // The scan sees a text primitive, and skips test code.
    let planted = "fn f() {\n    let t = editor_text::split(raw);\n}\n#[cfg(test)]\nmod tests {\n    format!(\"x\");\n}\n";
    assert_eq!(breaches(planted), ["let t = editor_text::split(raw);"]);
    assert_eq!(
        breaches(concat!(
            "use tine_text::{block_regions, block_text, editor_text};\n",
            "use tine_text::Layout;\n",
            "tine_text::property_keys::fold_property_key(key);\n",
        )),
        [
            "use tine_text::Layout;",
            "tine_text::property_keys::fold_property_key(key);"
        ]
    );
}

fn names_kernel_text_item(source: &str) -> bool {
    let items = [
        "Absorbed",
        "Pasted",
        "without_id",
        "with_list_type",
        "reusable_host",
        "editor_caret",
        "own_list_type",
    ];
    let mut names_editor = false;
    let mut names_cut_or_absorb = false;
    for line in production_lines(source) {
        let code = line.split("//").next().unwrap();
        for word in words(code) {
            if items.contains(&word) {
                return true;
            }
            names_editor |= word == "editor_text";
            names_cut_or_absorb |= matches!(word, "Cut" | "absorb");
        }
    }
    names_editor && names_cut_or_absorb
}

#[test]
fn only_the_kernel_names_its_text_items() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut callers = Vec::new();
    for path in repo_rust_files(&repo) {
        let relative = path.strip_prefix(&repo).unwrap();
        if relative.starts_with("crates/tine-text")
            || relative.starts_with("crates/tine-outline/src")
            || relative.components().any(|part| {
                let part = part.as_os_str().to_string_lossy();
                matches!(part.as_ref(), "tests" | "examples")
                    || part.ends_with("_tests")
                    || part.ends_with("_tests.rs")
            })
        {
            continue;
        }
        if names_kernel_text_item(&fs::read_to_string(&path).unwrap()) {
            callers.push(relative.display().to_string());
        }
    }
    callers.sort();
    assert!(callers.is_empty(), "{}", callers.join("\n"));
    assert!(names_kernel_text_item(
        "use tine_text::editor_text::{Cut, absorb};"
    ));
    assert!(names_kernel_text_item(
        "let pasted = editor_text::Pasted::read(raw, org);"
    ));
    assert!(!names_kernel_text_item("fn absorb(&self) {}"));
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "target") {
                files.extend(rust_files(&path));
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
    files
}

fn repo_rust_files(repo: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    ["crates", "src-tauri/src"]
        .into_iter()
        .flat_map(move |dir| rust_files(&repo.join(dir)))
}

#[test]
fn only_the_command_line_arena_takes_block_text_out() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut callers: Vec<String> = repo_rust_files(&repo)
        // Spelled in two parts, so this file is not a caller.
        .filter(|f| {
            fs::read_to_string(f)
                .unwrap()
                .contains(concat!(".transport", "_raw()"))
        })
        .map(|f| {
            f.strip_prefix(&repo)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/")
        })
        .collect();
    callers.sort();
    assert_eq!(callers, ["crates/tine-owner/src/arena.rs"]);
}
