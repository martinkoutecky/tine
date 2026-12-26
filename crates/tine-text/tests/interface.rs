//! The block read's interface and its one position map.
//!
//! `src/block.md` lists the public items of `src/block.rs` with the question
//! each answers; the first test compares that list with the module. The
//! others fail when a parser offset is turned into a stored byte outside the
//! read: subtracting the two-byte head and adding a lead taken by trimming.

mod cell_property_spelling;
mod drawer_delimiters;
mod page_cases;
mod page_join;
mod page_like;
mod property_hiding;
mod property_rows;
mod property_values;
mod row_place;
mod text_edits_keep_text;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The module's text above its test module.
fn production(text: &str) -> &str {
    text.split("\n#[cfg(test)]\nmod tests").next().unwrap()
}

/// `Type` for each public struct, `Type::method` for each public method of an
/// inherent `impl Type`; any other public item fails.
fn module_items(text: &str) -> BTreeSet<String> {
    let mut items = BTreeSet::new();
    let mut owner: Option<&str> = None;
    for line in production(text).lines() {
        if let Some(rest) = line.strip_prefix("impl ") {
            owner = rest.strip_suffix(" {").filter(|t| !t.contains(' '));
            continue;
        }
        if line == "}" {
            owner = None;
            continue;
        }
        let trimmed = line.trim_start();
        let Some(decl) = trimmed.strip_prefix("pub ") else {
            continue;
        };
        let (kind, rest) = decl.split_once(' ').unwrap_or((decl, ""));
        let name: String = (rest.chars())
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let indented = trimmed.len() != line.len();
        match (kind, indented, owner) {
            ("fn", true, Some(owner)) => items.insert(format!("{owner}::{name}")),
            ("struct", false, _) => items.insert(name),
            _ => panic!("block.rs: a public item outside the interface's forms: {line}"),
        };
    }
    items
}

/// The first column of `block.md`'s table, each entry cut before its
/// arguments.
fn listed_items(text: &str) -> BTreeSet<String> {
    (text.lines())
        .filter_map(|line| line.strip_prefix("| `"))
        .map(|cell| {
            let item = cell.split('`').next().unwrap();
            let end = item.find(['(', ' ']).unwrap_or(item.len());
            item[..end].to_string()
        })
        .collect()
}

#[test]
fn the_interface_file_lists_the_module_public_items() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let module = module_items(&read(&dir.join("block.rs")));
    let listed = listed_items(&read(&dir.join("block.md")));
    assert!(!listed.is_empty());
    assert_eq!(
        listed, module,
        "block.md and block.rs list different public items"
    );
}

#[test]
fn block_text_is_closed() {
    let text = read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src/block.rs"));
    let text = production(&text);
    let at = text.find("pub struct BlockText {").unwrap();
    let above = text[..at].lines().last().unwrap_or("");
    assert!(!above.starts_with("#[derive"), "BlockText derives {above}");
    for line in text.lines() {
        assert!(
            !(line.starts_with("impl") && line.contains(" for BlockText")),
            "BlockText implements a trait: {line}"
        );
    }
}

/// The spellings of a parser offset turned into a stored byte outside the
/// read, banned in every product file. Built from parts so this file does
/// not match itself.
fn lead_spellings() -> Vec<String> {
    vec![
        ["- 2", " + lead"].concat(),
        ["lead", " - 2"].concat(),
        ["rebulletedSource", "ByteToRawByte"].concat(),
    ]
}

/// The files that turned parser offsets of a block's read into stored bytes
/// themselves; in them a lead taken by trimming and the bare head subtraction
/// are banned too (elsewhere both have unrelated uses).
const READER_FILES: &[&str] = &[
    "crates/tine-render/src/render/query_source.rs",
    "crates/tine-text/src/reference_evidence/walk.rs",
    "src/render/spans.ts",
    "src/comments/quoteHighlight.ts",
    "src/render/queryItems.ts",
    "src/editor/cm6Preview.ts",
    "src/render/previewItems.ts",
    "src/render/export/exportMarkup.ts",
    "src/text/queryMacro.ts",
    "src/actions/nearestLink.ts",
];

fn hits(relative: &str, text: &str, spellings: &[String]) -> Vec<String> {
    (text.lines().enumerate())
        .filter(|(_, line)| spellings.iter().any(|s| line.contains(s.as_str())))
        .map(|(n, line)| format!("{relative}:{}: {}", n + 1, line.trim()))
        .collect()
}

#[test]
fn the_reader_files_take_no_lead_of_their_own() {
    let mut spellings = lead_spellings();
    spellings.push([".trimStart()", ".length"].concat());
    spellings.push(["utf8ByteLength(raw", ".trimStart())"].concat());
    spellings.push(["saturating_sub", "(2)"].concat());
    spellings.push(["checked_sub", "(2)"].concat());
    let root = repo_root();
    let found: Vec<String> = (READER_FILES.iter())
        .flat_map(|relative| hits(relative, &read(&root.join(relative)), &spellings))
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

fn is_product(relative: &str) -> bool {
    let test = ["/tests/", "/examples/", "_tests.rs", ".test.", ".test-"];
    !test.iter().any(|t| relative.contains(t))
        && [".rs", ".ts", ".tsx"].iter().any(|e| relative.ends_with(e))
}

fn product_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<PathBuf> = (std::fs::read_dir(dir).unwrap())
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy();
        if path.is_dir() {
            // Build output and the vendored wasm glue are not written here.
            if !matches!(
                name.as_ref(),
                "target" | "node_modules" | "wasm" | "wasm-core"
            ) {
                product_files(root, &path, out);
            }
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        if is_product(&relative) {
            out.push(relative);
        }
    }
}

#[test]
fn no_product_file_takes_a_lead_of_its_own() {
    let root = repo_root();
    let mut files = Vec::new();
    for top in ["crates", "src"] {
        product_files(&root, &root.join(top), &mut files);
    }
    assert!(files.len() > 100, "{} product files", files.len());
    let spellings = lead_spellings();
    let found: Vec<String> = (files.iter())
        .flat_map(|relative| hits(relative, &read(&root.join(relative)), &spellings))
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}
