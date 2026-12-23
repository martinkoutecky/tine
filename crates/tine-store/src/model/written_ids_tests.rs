//! K09: a save that splits a block keeps the id of every block whose own line it wrote
//! ([`page_parse::keep_written_ids`]), and gives no id to another block.
use super::*;
use tine_index::model::{BlockDto, PageDto};

/// What a user can type after a block's first line; many split it.
const TAILS: &[&str] = &[
    "",
    "\nplain",
    "\n- item",
    "\n- item\n- two",
    "\n# head",
    "\n* star",
    "\n** deep",
    "\n```\ncode",
    "\n```\n- x\n```",
    "\nterm\n: means",
    "\nkey:: v",
    "\r",
    "\rmore",
    "\n\n- far",
    "\n",
    "\n\n",
    "\n1. one",
    "\n#+BEGIN_QUOTE\n- q",
    "\n#+BEGIN_QUOTE\n- q\n#+END_QUOTE",
    "\n---",
];

fn block(n: usize, first: &str, tail: &str) -> BlockDto {
    BlockDto {
        id: format!("k{n}"),
        raw: format!("{first}{tail}"),
        ..Default::default()
    }
}

/// Four blocks in one of three shapes, `tails` on the second and third.
fn page(shape: usize, first: impl Fn(usize) -> String, tails: [&str; 2]) -> PageDto {
    let mut b: Vec<_> = ["", tails[0], tails[1], ""]
        .iter()
        .enumerate()
        .map(|(n, tail)| block(n, &first(n), tail))
        .collect();
    let blocks = match shape {
        0 => b,
        1 => {
            let c = b.remove(2);
            b[1].children.push(c);
            b
        }
        _ => {
            let rest = b.split_off(1);
            b[0].children = rest;
            b
        }
    };
    PageDto {
        name: "Note".into(),
        kind: PageKind::Page,
        title: "Note".into(),
        pre_block: None,
        blocks,
        stamp: None,
        rev: None,
        format: Format::Md,
        read_only: false,
        guide: false,
    }
}

/// The blocks of the bytes written for `page`, as (id, first line).
fn saved(page: &PageDto, org: bool, base: bool) -> Vec<(String, String)> {
    fn walk(blocks: &[DocBlock], out: &mut Vec<(String, String)>) {
        for b in blocks {
            out.push((
                b.uuid.to_string(),
                b.raw().lines().next().unwrap_or("").to_owned(),
            ));
            walk(&b.children, out);
        }
    }
    let path = Path::new(if org { "Note.org" } else { "Note.md" });
    let source = if org {
        "* old\n* page\n"
    } else {
        "- old\n- page\n"
    };
    let (old, opts) = parse_page(Format::from_path(path), source, true);
    let opts = opts.unwrap_or_default();
    let doc = tine_index::projection::page_dto_document(page, org);
    let (_, (parsed, exact)) =
        unchanged_save::save_content(doc, path, base.then_some((source, &old, &opts))).unwrap();
    let mut out = Vec::new();
    walk(&parsed.roots, &mut out);
    assert!(!exact || out.iter().all(|(id, _)| !id.is_empty()));
    out
}

#[test]
fn a_written_block_keeps_its_id_and_no_other_block_gets_it() {
    let (mut saves, mut split, mut kept, mut dropped) = (0, 0, 0, 0);
    for (org, base) in [(false, false), (false, true), (true, false), (true, true)] {
        for shape in 0..3 {
            for a in TAILS {
                for b in TAILS {
                    // The oracle: a mark in each block's first line says which block a read-back line is.
                    let marked = saved(&page(shape, |n| format!("mark{n}"), [a, b]), org, base);
                    let ids: Vec<_> = marked.iter().map(|(id, _)| id.clone()).collect();
                    for (id, first) in &marked {
                        let own = first.strip_prefix("mark").map(|n| format!("k{}", &n[..1]));
                        let own = own.unwrap_or_default();
                        // A lone return may change the page's line ends: then no id is given.
                        let free = id.is_empty() && format!("{a}{b}").contains('\r');
                        assert!(free || *id == own, "{org} {shape} {a:?} {b:?} {marked:?}");
                    }
                    // Equal texts change nothing: no id is given by text.
                    let same = saved(&page(shape, |_| "same".into(), [a, b]), org, base);
                    let same: Vec<_> = same.into_iter().map(|(id, _)| id).collect();
                    assert_eq!(same, ids, "{org} {shape} {a:?} {b:?}");
                    saves += 2;
                    split += usize::from(ids.iter().any(String::is_empty));
                    let named = ids.iter().filter(|id| !id.is_empty()).count();
                    kept += named;
                    dropped += 4 - named;
                }
            }
        }
    }
    println!("saves {saves}; splits {split}; kept {kept}; submitted blocks with no line of their own {dropped}");
    assert!(split > 1000 && kept > 10_000);
}

/// A block ending in a lone return is written one line shorter, and the last block's CRLF is one
/// line break: the two must not cancel and move an id onto an equal neighbour. A lost id is allowed.
#[test]
fn a_lone_return_never_moves_an_id_to_an_equal_line() {
    for (org, base) in [(false, false), (false, true), (true, false), (true, true)] {
        for tail in ["\r", "\r\r", "x\r"] {
            let mut page = page(0, |_| "same".into(), [tail, ""]);
            page.blocks[3].raw.push_str("\r\n");
            for (n, (id, _)) in saved(&page, org, base).iter().enumerate() {
                assert!(
                    id.is_empty() || *id == format!("k{n}"),
                    "{org} {base} {tail:?} {n} {id}"
                );
            }
        }
    }
}
