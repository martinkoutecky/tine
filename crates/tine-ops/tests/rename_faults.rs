//! What a rename changes: links to the page's own file and no other file, a
//! query's `#tag` word kept, sub-pages in any capitals, a refusal where a
//! property would lose its value, property-key referrers, and a generated link
//! oracle across renames and merges.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tine_ops::pages::{self, RenameBlocked, RenameReport};

type Files = BTreeMap<String, String>;

fn collect_files(root: &Path, dir: &str, out: &mut Files) {
    let Ok(entries) = fs::read_dir(root.join(dir)) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        let rel = format!("{dir}/{name}");
        if path.is_dir() {
            collect_files(root, &rel, out);
        } else if let Ok(text) = fs::read_to_string(&path) {
            out.insert(rel, text);
        }
    }
}

fn renamed_with(
    files: &[(&str, &[u8])],
    old: &str,
    new: &str,
    merge_into: Option<&str>,
) -> (std::io::Result<RenameReport>, Files) {
    let dir = tempfile::tempdir().unwrap();
    for at in ["pages", "journals", "logseq"] {
        fs::create_dir(dir.path().join(at)).unwrap();
    }
    let config = dir.path().join("logseq/config.edn");
    fs::write(config, "{:file/name-format :triple-lowbar}\n").unwrap();
    for (path, bytes) in files {
        let full = dir.path().join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(full, bytes).unwrap();
    }
    let store = tine_store::Store::open(dir.path(), Default::default());
    let store = Arc::new(store.unwrap().0);
    let host = crate::test_host(&store);
    let done = pages::rename_or_merge_page(&store, &host, old, new, None, merge_into, &[], None);
    let mut after = Files::new();
    for at in ["pages", "journals"] {
        collect_files(dir.path(), at, &mut after);
    }
    (done, after)
}

fn renamed(files: &[(&str, &str)], old: &str, new: &str) -> (std::io::Result<RenameReport>, Files) {
    let bytes: Vec<(&str, &[u8])> = files.iter().map(|(p, t)| (*p, t.as_bytes())).collect();
    renamed_with(&bytes, old, new, None)
}

#[test]
fn a_rename_follows_links_to_the_pages_own_file_only() {
    let _guard = crate::integration_lock();
    for (own, referrer, before, want) in [
        ("pages/Old.md", "pages/r.md", "- [a](../pages/Old.md) [b](Old.md#x) ![c](./Old.md)\n", "- [a](../pages/New.md) [b](New.md#x) ![c](./New.md)\n"),
        ("pages/Old.md", "journals/2026_01_02.md", "- [a](../pages/%4Fld.md \"Old\")\n", "- [a](../pages/New.md \"Old\")\n"),
        ("pages/Old.md", "pages/r.md", "- [a](../assets/Old.md) [b](/x/Old.md) [c](../draws/Old.excalidraw)\n", "- [a](../assets/Old.md) [b](/x/Old.md) [c](../draws/Old.excalidraw)\n"),
        ("pages/Old.org", "pages/r.org", "* [[file:Old.org][a]] [[file:../draws/Old.excalidraw]] [[file:../assets/Old.org][Old]]\n", "* [[file:New.org][a]] [[file:../draws/Old.excalidraw]] [[file:../assets/Old.org][New]]\n"),
        ("pages/Old.md", "pages/r.md", "- {{cloze [a](Old.md)}} `[a](Old.md)`\n", "- {{cloze [a](New.md)}} `[a](Old.md)`\n"),
        ("pages/Old.md", "pages/r.md", "- {{query (and #tag Old [[Old]] #Old)}}\n", "- {{query (and #tag New [[New]] #New)}}\n"),
    ] {
        let (done, after) = renamed(&[(own, "- own\n"), (referrer, before)], "Old", "New");
        done.unwrap();
        assert_eq!(after[referrer], want, "{before:?}");
    }
    // A titled file: the link to the file it has, not to one named as the page.
    let titled = [
        ("pages/f1.md", "title:: Old\n\n- own\n"),
        ("pages/r.md", "- [a](f1.md) [b](Old.md)\n"),
    ];
    let (done, after) = renamed(&titled, "Old", "New");
    done.unwrap();
    assert_eq!(
        after["pages/r.md"], "- [a](New.md) [b](Old.md)\n",
        "{after:?}"
    );
}

#[test]
fn a_sub_page_linked_in_other_capitals_follows() {
    let _guard = crate::integration_lock();
    let files = [
        ("pages/Old.md", "- own\n"),
        ("pages/Old___Kid.md", "- kid\n"),
        ("pages/r.md", "- [[old/kid]] [[OLD/Kid]] [[Old]]\n"),
    ];
    for (to, want) in [
        ("New", "- [[New/kid]] [[New/Kid]] [[New]]\n"),
        ("OLD", "- [[OLD/kid]] [[OLD/Kid]] [[OLD]]\n"),
    ] {
        let (done, after) = renamed(&files, "Old", to);
        done.unwrap();
        assert_eq!(after["pages/r.md"], want);
        assert!(
            after.contains_key(&format!("pages/{to}___Kid.md")),
            "{after:?}"
        );
    }
}

#[test]
fn a_property_some_blocks_already_have_refuses_and_names_the_pages() {
    let _guard = crate::integration_lock();
    let files = [
        ("pages/Old.md", "- own\n"),
        ("pages/a.md", "- x\n  old:: 1\n  new:: 2\n"),
        ("pages/b.md", "old:: 1\nnew:: 2\n\n- x\n"),
        (
            "pages/c.org",
            "* x\n:PROPERTIES:\n:old: 1\n:new: 2\n:END:\n",
        ),
        ("pages/d.md", "- old:: 1\n- new:: 2\n"),
    ];
    let (done, after) = renamed(&files, "Old", "New");
    let error = done.unwrap_err();
    let Some(RenameBlocked::PropertyHeld { pages, .. }) = RenameBlocked::of(&error) else {
        panic!("{error}");
    };
    assert_eq!(pages, &["a", "b", "c"]);
    let before = files.map(|(path, text)| (path.to_owned(), text.to_owned()));
    assert_eq!(after, Files::from(before), "nothing is written");
}

#[test]
fn leading_dollar_tag_is_bracketed_and_unrescuable_punctuation_refuses() {
    let _guard = crate::integration_lock();
    for (ext, line, want) in [
        ("md", "- price $5 and #Old\n", "- price $5 and #[[$ABC]]\n"),
        ("org", "* price $5 and #Old\n", "* price $5 and #[[$ABC]]\n"),
    ] {
        let own = format!("pages/Old.{ext}");
        let r = format!("pages/r.{ext}");
        let (done, after) = renamed(&[(&own, "- own\n"), (&r, line)], "Old", "$ABC");
        done.unwrap();
        assert_eq!(after[&r], want, "{ext}");
    }
    let files = [
        ("pages/Old.md", "- own\n"),
        ("pages/r.md", "- a *b and #Old\n"),
    ];
    let (done, after) = renamed(&files, "Old", "A*B");
    assert!(done.is_err(), "unrescuable * inside #tag must refuse");
    let before = files.map(|(p, t)| (p.to_owned(), t.to_owned()));
    assert_eq!(after, Files::from(before), "nothing is written");
}

#[test]
fn unwritten_page_does_not_steal_another_files_links() {
    let _guard = crate::integration_lock();
    // 1. Renamed page has no file, pages/Old.md is titled Else.
    let (done, after) = renamed(
        &[
            ("pages/Old.md", "title:: Else\n\n- else\n"),
            ("pages/r.md", "- [[Old]] [a](Old.md)\n"),
        ],
        "Old",
        "New",
    );
    done.unwrap();
    assert_eq!(after["pages/r.md"], "- [[New]] [a](Old.md)\n");

    // 2. Sub-page without a file, Old___Kid.md is titled Else.
    let (done, after) = renamed(
        &[
            ("pages/Old.md", "- own\n"),
            ("pages/Old___Kid.md", "title:: Else\n\n- else\n"),
            ("pages/r.md", "- [[Old/Kid]] [a](Old___Kid.md)\n"),
        ],
        "Old",
        "New",
    );
    done.unwrap();
    assert_eq!(after["pages/r.md"], "- [[New/Kid]] [a](Old___Kid.md)\n");

    // 3. Another file differing only in capitals (old.md titled Else).
    let (done, after) = renamed(
        &[
            ("pages/old.md", "title:: Else\n\n- else\n"),
            ("pages/r.md", "- [[Old]] [a](Old.md)\n"),
        ],
        "Old",
        "New",
    );
    done.unwrap();
    assert_eq!(after["pages/r.md"], "- [[New]] [a](Old.md)\n");

    // 4a. Unreadable pages/Old.md (retired on index panic -> listed only in unreadable_files, not corpus).
    let (done, after) = renamed_with(
        &[
            (
                "pages/Old.md",
                b"title:: Else\n\n- __TINE_TEST_INDEX_PANIC__\n",
            ),
            ("pages/r.md", b"- [[Old]] [a](Old.md)\n"),
        ],
        "Old",
        "New",
        None,
    );
    done.unwrap();
    assert_eq!(after["pages/r.md"], "- [[New]] [a](Old.md)\n");

    // 4b. Unreadable non-UTF-8 pages/Old.md: refuses and keeps the link untouched.
    let (done, after) = renamed_with(
        &[
            ("pages/Old.md", &[0xff, 0xfe, 0xfd]),
            ("pages/r.md", b"- [[Old]] [a](Old.md)\n"),
        ],
        "Old",
        "New",
        None,
    );
    assert!(done.is_err());
    assert_eq!(after["pages/r.md"], "- [[Old]] [a](Old.md)\n");

    // Control: no file at all -> link follows.
    let (done, after) = renamed(&[("pages/r.md", "- [[Old]] [a](Old.md)\n")], "Old", "New");
    done.unwrap();
    assert_eq!(after["pages/r.md"], "- [[New]] [a](New.md)\n");
}

#[test]
fn merge_across_folders_rewrites_source_self_links_from_survivor_folder() {
    let _guard = crate::integration_lock();
    for (src, dst, src_body, want) in [
        (
            "pages/Old.md",
            "pages/sub/New.md",
            "- [self](Old.md)\n",
            "- target\n- [self](../../pages/sub/New.md)\n",
        ),
        (
            "pages/sub/Old.md",
            "pages/New.md",
            "- [self](Old.md)\n",
            "- target\n- [self](../pages/New.md)\n",
        ),
        (
            "pages/Old.org",
            "pages/sub/New.org",
            "* [[file:Old.org][self]]\n",
            "* target\n* [[file:../../pages/sub/New.org][self]]\n",
        ),
        (
            "pages/sub/Old.org",
            "pages/New.org",
            "* [[file:Old.org][self]]\n",
            "* target\n* [[file:../pages/New.org][self]]\n",
        ),
    ] {
        let target_body = if dst.ends_with(".org") {
            "* target\n"
        } else {
            "- target\n"
        };
        let (done, after) = renamed_with(
            &[(src, src_body.as_bytes()), (dst, target_body.as_bytes())],
            "Old",
            "New",
            Some(dst),
        );
        done.unwrap();
        assert_eq!(after[dst], want, "{src} -> {dst}");
    }
}

#[test]
fn bare_markdown_destination_escapes_only_what_a_reader_needs() {
    let _guard = crate::integration_lock();
    for (before, new, want) in [
        (
            "- [a](../pages/Old.md)\n",
            "Nová Poznámka",
            "- [a](../pages/Nová%20Poznámka.md)\n",
        ),
        (
            "- [a](../pages/%4Fld.md)\n",
            "Nová Poznámka",
            "- [a](../pages/Nová%20Poznámka.md)\n",
        ),
        ("- [a](Old.md) b)\n", "x(y", "- [a](x%28y.md) b)\n"),
        ("- [a](Old.md)\n", "a`b", "- [a](a%60b.md)\n"),
    ] {
        let (done, after) = renamed(
            &[("pages/Old.md", "- own\n"), ("pages/r.md", before)],
            "Old",
            new,
        );
        done.unwrap();
        assert_eq!(after["pages/r.md"], want, "{before:?} -> {new:?}");
    }
}

#[test]
fn property_clash_refuses_only_when_new_key_would_be_written() {
    let _guard = crate::integration_lock();
    for (new, other_key) in [("title", "title"), ("icon", "icon"), ("New (1)", "new-(1)")] {
        let (done, after) = renamed(
            &[
                ("pages/Old.md", "- own\n"),
                (
                    "pages/r.md",
                    &format!("- x\n  old:: 1\n  {other_key}:: 2\n"),
                ),
            ],
            "Old",
            new,
        );
        let report = done.unwrap();
        assert_eq!(
            after["pages/r.md"],
            format!("- x\n  old:: 1\n  {other_key}:: 2\n"),
            "{new}"
        );
        assert!(
            !report.site_exceptions.is_empty(),
            "{new}: unspellable key stays and is reported"
        );
    }
}

#[test]
fn hyphenated_property_key_follows_multiword_page_everywhere() {
    let _guard = crate::integration_lock();
    // Both linked and unlinked files, page header, and Org drawer.
    let files = [
        ("pages/Old Name.md", "- own\n"),
        ("pages/linked.md", "- [[Old Name]]\n  old-name:: 1\n"),
        ("pages/unlinked.md", "- item\n  old-name:: 2\n"),
        ("pages/header.md", "old-name:: 3\n\n- body\n"),
        (
            "pages/drawer.org",
            "* item\n:PROPERTIES:\n:old-name: 4\n:END:\n",
        ),
    ];
    let (done, after) = renamed(&files, "Old Name", "New Name");
    done.unwrap();
    assert_eq!(after["pages/linked.md"], "- [[New Name]]\n  new-name:: 1\n");
    assert_eq!(after["pages/unlinked.md"], "- item\n  new-name:: 2\n");
    assert_eq!(after["pages/header.md"], "new-name:: 3\n\n- body\n");
    assert_eq!(
        after["pages/drawer.org"],
        "* item\n:PROPERTIES:\n:new-name: 4\n:END:\n"
    );

    // Fileless page referenced only by its hyphenated property key.
    let (done, after) = renamed(
        &[("pages/only.md", "- x\n  old-name:: 1\n")],
        "Old Name",
        "New Name",
    );
    done.unwrap();
    assert_eq!(after["pages/only.md"], "- x\n  new-name:: 1\n");

    // Clash when new-name:: is already present in an unlinked file -> refused, page named.
    let clash_files = [
        ("pages/Old Name.md", "- own\n"),
        ("pages/clash.md", "- item\n  old-name:: 1\n  new-name:: 2\n"),
    ];
    let (done, after) = renamed(&clash_files, "Old Name", "New Name");
    let err = done.unwrap_err();
    let Some(RenameBlocked::PropertyHeld { pages, .. }) = RenameBlocked::of(&err) else {
        panic!("{err}");
    };
    assert_eq!(pages, &["clash"]);
    assert_eq!(
        after["pages/clash.md"],
        "- item\n  old-name:: 1\n  new-name:: 2\n"
    );

    // Rename to a name that is no property key -> line stays and is reported.
    let (done, after) = renamed(
        &[
            ("pages/Old Name.md", "- own\n"),
            ("pages/unlinked.md", "- item\n  old-name:: 2\n"),
        ],
        "Old Name",
        "New (1)",
    );
    let report = done.unwrap();
    assert_eq!(after["pages/unlinked.md"], "- item\n  old-name:: 2\n");
    assert!(!report.site_exceptions.is_empty());
}

/// Independent link oracle (shares no code with `FileLink`): refuses addresses
/// and absolute paths, decodes `%XX`, strips `#`/`?`/`::` tails, joins against
/// `from_file`'s folder then root and normalizes `.`/`..`. The first reading
/// that is a path of `known`, or one of `moving` in other capitals, is the file.
fn oracle_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let hex = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    };
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

fn oracle_norm(base: &str, raw: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for seg in base.split('/').chain(raw.split('/')) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

/// `x:`, the start of a scheme or a drive.
fn oracle_scheme(s: &str) -> bool {
    s.split_once(':').is_some_and(|(name, _)| {
        name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name.chars().all(|c| c.is_ascii_alphanumeric())
    })
}

fn oracle_resolve(
    from_file: &str,
    raw_dest: &str,
    known: &BTreeSet<String>,
    moving: &BTreeMap<String, String>,
) -> Option<String> {
    let path = raw_dest.strip_prefix("file:").unwrap_or(raw_dest);
    if oracle_scheme(path) || oracle_decode(path)[1..].starts_with(':') {
        return None;
    }
    let tail = [path.find(['?', '#']), path.find("::")]
        .into_iter()
        .flatten()
        .min();
    let dir = from_file.rsplit_once('/').map_or("", |(d, _)| d);
    for end in std::iter::once(path.len()).chain(tail) {
        let slice = &path[..end];
        for text in [slice.to_owned(), oracle_decode(slice)] {
            if text.starts_with(['/', '\\']) {
                continue;
            }
            for norm in [dir, ""].iter().filter_map(|base| oracle_norm(base, &text)) {
                let folded = |k: &&String| k.to_lowercase() == norm.to_lowercase();
                if let Some(file) = known.get(&norm).or_else(|| moving.keys().find(folded)) {
                    return Some(file.clone());
                }
            }
        }
    }
    None
}

fn extract_labeled_dests(text: &str, org: bool) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        if org {
            let mut rest = line;
            while let Some(at) = rest.find("[[") {
                let after = &rest[at + 2..];
                let Some(end) = after.find("]]") else { break };
                let inner = &after[..end];
                if let Some((dest, label)) = inner.split_once("][") {
                    if label.starts_with("L") {
                        out.insert(label.to_owned(), dest.to_owned());
                    }
                }
                rest = &after[end + 2..];
            }
        } else {
            let mut rest = line;
            while let Some(at) = rest.find("[L") {
                let after = &rest[at + 1..];
                let Some(mid) = after.find("](") else { break };
                let label = &after[..mid];
                let after_dest = &after[mid + 2..];
                let Some(end) = after_dest.find(')') else {
                    break;
                };
                out.insert(label.to_owned(), after_dest[..end].to_owned());
                rest = &after_dest[end + 1..];
            }
        }
    }
    out
}

/// Generated map test (fixed seeds, independent link oracle): covers pages
/// without files, `title::` differing from file name, sub-pages, folders,
/// capitals, Markdown and Org, plain renames and cross-folder merges. Beside
/// the renamed file may stand a twin that stays and that a link could be read
/// for too (other capitals, a literal `%XX`, a folder below, a literal `#`
/// tail), and every graph links by addresses, drives, encoded slashes and
/// other capitals.
#[test]
fn generated_graphs_link_oracle_matches_rename_and_merge() {
    let _guard = crate::integration_lock();
    let mut seed: u64 = 0x5EED_CAFE_1234_5678;
    let mut next = || -> u64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };

    let new_names = ["New", "New Name", "Nová Poznámka", "Next(1)", "OLD"];
    let volume = tempfile::tempdir().unwrap();
    fs::write(volume.path().join("a"), "").unwrap();
    let case_sensitive = !volume.path().join("A").exists();
    let mut shapes = BTreeSet::new();
    let mut verified_cases = 0usize;
    let mut wrong = Vec::new();
    for case in 0..80 {
        let old = ["Old", "Old Name"][case / 5 % 2];
        let old_url = old.replace(' ', "%20");
        let org = next() & 1 == 1;
        let ext = if org { "org" } else { "md" };
        let merge = (next() % 3) == 0;
        let unwritten_old = !merge && (next() % 3) == 0;
        let hijack_old_path = unwritten_old && (next() & 1 == 1);
        let hijack_caps = hijack_old_path && (next() & 1 == 1);
        let has_kid = next() & 1 == 1;
        let unwritten_kid = has_kid && (next() & 1 == 1);
        let hijack_kid_path = unwritten_kid && (next() & 1 == 1);
        let src_in_sub = next() & 1 == 1;
        let dst_in_sub = merge && ((next() & 1 == 1) || !src_in_sub);
        let new_name = if merge {
            "New"
        } else {
            new_names[(next() as usize) % new_names.len()]
        };
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        let mut moved_paths: BTreeMap<String, String> = BTreeMap::new();
        let title_line = |t: &str| {
            if org {
                format!("#+TITLE: {t}\n")
            } else {
                format!("title:: {t}\n\n")
            }
        };
        let bullet = if org { "*" } else { "-" };

        let src_dir = if src_in_sub { "pages/sub" } else { "pages" };
        let dst_dir = if dst_in_sub { "pages/sub" } else { "pages" };
        let src_path = format!("{src_dir}/{old}.{ext}");
        let dst_path = format!("{dst_dir}/New.{ext}");
        let merge_into = merge.then_some(dst_path.as_str());

        if !unwritten_old {
            let self_link = if org {
                format!("{bullet} [[file:{old_url}.{ext}][Lself]]\n")
            } else {
                format!("{bullet} [Lself]({old_url}.{ext})\n")
            };
            files.insert(src_path.clone(), self_link);
            if merge {
                files.insert(dst_path.clone(), format!("{bullet} survivor\n"));
                moved_paths.insert(src_path.clone(), dst_path.clone());
            } else {
                let encoded = tine_names::encode_page_name(
                    new_name,
                    tine_config::FileNameFormat::TripleLowbar,
                );
                moved_paths.insert(src_path.clone(), format!("{src_dir}/{encoded}.{ext}"));
            }
        } else if hijack_old_path {
            let p = if hijack_caps {
                format!("pages/{}.{ext}", old.to_lowercase())
            } else {
                format!("pages/{old}.{ext}")
            };
            files.insert(p, format!("{}{bullet} else\n", title_line("Else")));
        }

        if has_kid && !unwritten_kid {
            let kid_path = format!("pages/{old}___Kid.{ext}");
            files.insert(kid_path.clone(), format!("{bullet} kid\n"));
            let encoded = tine_names::encode_page_name(
                &format!("{new_name}/Kid"),
                tine_config::FileNameFormat::TripleLowbar,
            );
            moved_paths.insert(kid_path.clone(), format!("pages/{encoded}.{ext}"));
        } else if hijack_kid_path {
            files.insert(
                format!("pages/{old}___Kid.{ext}"),
                format!("{}{bullet} else kid\n", title_line("ElseKid")),
            );
        }

        files.insert(format!("pages/Other.{ext}"), format!("{bullet} other\n"));

        let encoded_name = match old {
            "Old" => format!("%4Fld.{ext}"),
            _ => format!("{old_url}.{ext}"),
        };
        let twin = match case % 5 {
            1 if case_sensitive => format!("{src_dir}/{}.{ext}", old.to_lowercase()),
            2 => format!("{src_dir}/{encoded_name}"),
            3 => format!("pages/{src_dir}/{old}.{ext}"),
            4 => format!("{src_dir}/{old}.{ext}#x.{ext}"),
            _ => String::new(),
        };
        if !twin.is_empty() && !files.contains_key(&twin) {
            shapes.insert((case % 5, org));
            files.insert(twin, format!("{}{bullet} twin\n", title_line("Twin")));
        }

        // Physical files existing before the operation (folded).
        let before_physical: BTreeSet<String> = files.keys().map(|k| k.to_lowercase()).collect();

        // Truly unwritten paths that have NO physical file on disk.
        let mut expected_moves = moved_paths.clone();
        let old_path = format!("pages/{old}.{ext}");
        if unwritten_old && !before_physical.contains(&old_path.to_lowercase()) {
            let encoded =
                tine_names::encode_page_name(new_name, tine_config::FileNameFormat::TripleLowbar);
            expected_moves.insert(old_path, format!("pages/{encoded}.{ext}"));
        }
        let kid_path = format!("pages/{old}___Kid.{ext}");
        if has_kid && unwritten_kid && !before_physical.contains(&kid_path.to_lowercase()) {
            let encoded = tine_names::encode_page_name(
                &format!("{new_name}/Kid"),
                tine_config::FileNameFormat::TripleLowbar,
            );
            expected_moves.insert(kid_path, format!("pages/{encoded}.{ext}"));
        }

        // Referrer file with links to: old's own path, pages/Old, kid, other, and ../assets/Old.
        let link = |lbl: &str, dest: &str| {
            if org {
                let file = if oracle_scheme(dest) { "" } else { "file:" };
                format!("[[{file}{dest}][{lbl}]]")
            } else {
                format!("[{lbl}]({dest})")
            }
        };
        let rel_src = if src_in_sub {
            format!("sub/{old_url}.{ext}")
        } else {
            format!("{old_url}.{ext}")
        };
        let mut ref_lines = vec![if has_kid {
            format!("{bullet} [[{old}]] [[{old}/Kid]]")
        } else {
            format!("{bullet} [[{old}]]")
        }];
        ref_lines.push(format!("{bullet} {}", link("Lsrc", &rel_src)));
        ref_lines.push(format!(
            "{bullet} {}",
            link("Lold", &format!("{old_url}.{ext}"))
        ));
        ref_lines.push(format!(
            "{bullet} {}",
            link("Lkid", &format!("{old_url}___Kid.{ext}"))
        ));
        ref_lines.push(format!(
            "{bullet} {}",
            link("Lother", &format!("Other.{ext}"))
        ));
        ref_lines.push(format!(
            "{bullet} {}",
            link("Lasset", &format!("../assets/{old_url}.{ext}"))
        ));
        let deep = if src_in_sub { "sub/" } else { "" };
        for (lbl, dest) in [
            ("Lweb", format!("https://example.org/../../{rel_src}")),
            ("Lmail", format!("mailto:x/../{rel_src}")),
            ("Ldrive", format!("C:/../{rel_src}")),
            ("Lfiledrive", format!("file:C:/../{rel_src}")),
            ("Lencdrive", format!("C%3A/../{rel_src}")),
            ("Lencroot", format!("%2F{rel_src}")),
            ("Lencback", format!("%5C{rel_src}")),
            ("Lfile", format!("file:{rel_src}")),
            ("Lroot", format!("{src_dir}/{old_url}.{ext}")),
            ("Llower", format!("{deep}{}.{ext}", old_url.to_lowercase())),
            ("Lupper", format!("{deep}{}.{ext}", old_url.to_uppercase())),
            ("Lescaped", format!("{deep}{encoded_name}")),
            ("Ltail", format!("{rel_src}#x.{ext}")),
            ("Lslash", format!("../{src_dir}%2F{old_url}.{ext}")),
            (
                "Lslashlow",
                format!("{}%2f{old_url}.{ext}", if src_in_sub { "sub" } else { "." }),
            ),
        ] {
            ref_lines.push(format!("{bullet} {}", link(lbl, &dest)));
        }
        let ref_path = format!("pages/Ref.{ext}");
        files.insert(ref_path.clone(), format!("{}\n", ref_lines.join("\n")));

        let known_before: BTreeSet<String> = (files.keys())
            .chain(expected_moves.keys())
            .cloned()
            .collect();

        // Record oracle expectations for every link in Ref and (if present) Src.
        let mut ref_expect = BTreeMap::new();
        for (lbl, dest) in extract_labeled_dests(&files[&ref_path], org) {
            let target = oracle_resolve(&ref_path, &dest, &known_before, &expected_moves);
            let moved_to = target.as_ref().and_then(|t| expected_moves.get(t)).cloned();
            ref_expect.insert(lbl, (dest, moved_to));
        }
        let mut self_expect = None;
        if let Some(src_text) = files.get(&src_path) {
            for (lbl, dest) in extract_labeled_dests(src_text, org) {
                let target = oracle_resolve(&src_path, &dest, &known_before, &expected_moves);
                let moved_to = target.as_ref().and_then(|t| expected_moves.get(t)).cloned();
                self_expect = Some((lbl, dest, moved_to));
            }
        }

        let input: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_bytes()))
            .collect();
        let (done, after) = renamed_with(&input, old, new_name, merge_into);
        done.unwrap_or_else(|e| panic!("case {case} ({new_name}, merge={merge}): {e}"));
        verified_cases += 1;

        let known_after: BTreeSet<String> = (after.keys())
            .chain(expected_moves.values())
            .cloned()
            .collect();

        // Check Ref links.
        let ref_after = extract_labeled_dests(&after[&ref_path], org);
        for (lbl, (before_dest, want_moved)) in ref_expect {
            let got_dest = &ref_after[&lbl];
            let right = match &want_moved {
                Some(want) => {
                    oracle_resolve(&ref_path, got_dest, &known_after, &Default::default()).as_ref()
                        == Some(want)
                }
                None => got_dest == &before_dest,
            };
            if !right {
                let files: Vec<_> = files.keys().collect();
                wrong.push(format!(
                    "case {case} {lbl}: {before_dest:?} -> {got_dest:?}, not {want_moved:?} ({files:?})"
                ));
            }
        }

        // Check source's own self-link (in survivor if merged, else in moved source).
        if let Some((lbl, before_dest, Some(want_path))) = self_expect {
            let host_path = after.keys().find(|k| **k == want_path).unwrap_or_else(|| {
                panic!(
                    "case {case}: missing {want_path} in {:?}",
                    after.keys().collect::<Vec<_>>()
                )
            });
            let host_links = extract_labeled_dests(&after[host_path], org);
            let got_dest = &host_links[&lbl];
            let resolved = oracle_resolve(host_path, got_dest, &known_after, &Default::default());
            assert_eq!(
                resolved.as_deref(),
                Some(want_path.as_str()),
                "case {case} self-link in {host_path}: {before_dest:?} -> {got_dest:?}"
            );
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(verified_cases, 80);
    let twins = if case_sensitive { 4 } else { 3 };
    assert_eq!(
        shapes.len(),
        twins * 2,
        "each twin in both formats: {shapes:?}"
    );
}

/// U+FEFF at the edge of a name shows nothing and is not part of the name:
/// such a link opens the page and follows its rename, and two
/// files that differ only by it are one page, refused until one is renamed.
#[test]
fn a_byte_mark_at_the_edge_is_no_part_of_a_name() {
    let _guard = crate::integration_lock();
    let link = (
        "pages/r.md",
        "- [[\u{feff}Foo]] [[Foo\u{feff}]] [[F\u{feff}oo]]\n",
    );
    let (done, after) = renamed(&[("pages/Foo.md", "- own\n"), link], "Foo\u{feff}", "Bar");
    done.unwrap();
    assert_eq!(after["pages/r.md"], "- [[Bar]] [[Bar]] [[F\u{feff}oo]]\n");
    assert!(after.contains_key("pages/Bar.md"), "{after:?}");

    let files = [
        ("pages/Foo.md", "- a\n"),
        ("pages/\u{feff}Foo.md", "- b\n"),
        link,
    ];
    let (done, after) = renamed(&files, "Foo", "Bar");
    let error = done.unwrap_err().to_string();
    for file in ["“pages/Foo.md”", "“pages/\u{feff}Foo.md”"] {
        assert!(error.contains(file), "{error}");
    }
    let before = files.map(|(path, text)| (path.to_owned(), text.to_owned()));
    assert_eq!(after, Files::from(before), "nothing is written");
}
