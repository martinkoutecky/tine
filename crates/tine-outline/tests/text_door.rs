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
const PRIMITIVES: [&str; 9] = [
    "format!",
    "tine_text",
    "lsdoc",
    "editor_text::split",
    "split_with",
    "raw_to_visible_with",
    "visible_to_raw_with",
    "block_regions::parse",
    "BlockRegions",
];

/// The production lines of `source` (top-level `#[cfg(test)]` items removed)
/// that spell a text primitive.
fn breaches(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_test = false;
    for line in source.lines() {
        if line.trim_end() == "#[cfg(test)]" {
            in_test = true;
        } else if in_test {
            in_test = line.trim_end() != "}";
        } else if PRIMITIVES.iter().any(|t| line.contains(t)) && line.trim() != KEY_LINE {
            out.push(line.trim().to_string());
        }
    }
    out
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
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "target") {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn only_the_command_line_arena_takes_block_text_out() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    rust_files(&repo.join("crates"), &mut files);
    rust_files(&repo.join("src-tauri/src"), &mut files);
    let mut callers: Vec<String> = files
        .iter()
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
