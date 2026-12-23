//! The site kinds a rename respells beyond references (query page-name
//! arguments, links in other macros' arguments, Org `file:` link stems): each
//! is observed, the rename writer's own output for it passes the check, and a
//! wrong output fails it, in Markdown and in Org. The first test pins that
//! every rule the writer rewrites has an observed kind.

use super::*;
use crate::rename::TestQueryMacros as Q;
use tine_query::FormFamily;
use tine_text::reference_evidence::RewriteTarget;

const NAMES: &str = "pages/Page.md";
const MD: Format = Format::Md;
const ORG: Format = Format::Org;

/// O1/O7: exercise the spelling decisions shared with the writer across
/// every non-nested site family, with inline syntax and separator names.
#[test]
fn spelling_rules_agree_at_every_site_kind() {
    let mut failures = Vec::new();
    for (before, format) in [
        ("- #Old\n", MD),
        ("- #[[Old]]\n", MD),
        ("- block\n  tags:: Old\n", MD),
        ("alias:: Old\n\n- body\n", MD),
        ("- old:: value\n", MD),
        ("* heading :Old:\n", ORG),
        ("- {{renderer [[Old]]}}\n", MD),
        ("- {{query (page Old)}}\n", MD),
        ("- {{tine-query @page and name = 'Old'}}\n", MD),
        ("- {{query #Old}}\n", MD),
        ("#+alias: Old\n* body\n", ORG),
        ("alias:: [Old](file:x.md)\n\n- body\n", MD),
        ("#+alias: [[file:x.org][Old]]\n* body\n", ORG),
        ("* h\n:PROPERTIES:\n:tags: Old\n:END:\n", ORG),
        ("* [[Old]]\n", ORG),
        ("* [[file:Old.org][label]]\n", ORG),
        ("- [[Old]]\n", MD),
        ("* [[Old][label]]\n", ORG),
        ("- [label]([[Old]])\n", MD),
        ("- **[[Old]]**\n", MD),
        ("- {{embed [[Old]]}}\n", MD),
    ] {
        for to in [
            "a]b",
            r"New\\Tail",
            "a*b",
            "a#b",
            "a_b",
            "a`b",
            "a,b",
            "a:b",
            "a\"b",
            "a b",
            "a+b",
        ] {
            let after = written("Old", to, before, format);
            if !accepts("Old", to, before, &after, format) {
                failures.push(format!(
                    "{before:?} -> {to:?}: {after:?}; reading {:?}",
                    read(&after, format)
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Sharing the spelling answer must not erase the parser's actual name.
/// Equal native text with a different observed name is still a P2 mismatch.
#[test]
fn a_labels_parsed_name_is_compared_even_with_equal_native_text() {
    let before = read("- [Old](file:x.md)\n", MD);
    let map = RenameMap::new([("Old", "New")], None);
    let rename = Rename::new(&map, &Q);
    let want = expected(
        &rename,
        MD,
        Expect::File {
            content: &before,
            skip: false,
        },
    );
    let mut actual = read("- [New](file:x.md)\n", MD);
    assert!(matches(&want, &actual, false));
    assert!(!matches(
        &want,
        &read("- [**New**](file:x.md)\n", MD),
        false
    ));
    for atom in &mut actual.blocks[0].body {
        if let Atom::Site(s) = atom {
            s.name = "Another".into();
        }
    }
    assert!(!matches(&want, &actual, false));
}

/// OG's answer (manager ruling 2026-11-17): a file link in a property value
/// is an `ast-link?` (og-0.10.9 `mldoc.cljc`), so it contributes no member and
/// its label is no alias. The declaration is ordinary header text: the label
/// is no site, a rename of `Old` leaves the line byte-identical, and the check
/// accepts exactly that. The Org link's path stem is still the file site it
/// is everywhere.
#[test]
fn file_link_labels_are_not_alias_members() {
    for (before, format) in [
        ("alias:: [Old](file:x.md)\n\n- body\n", MD),
        ("alias:: [Old](x.md)\n\n- body\n", MD),
        ("#+alias: [[file:x.org][Old]]\n* body\n", ORG),
    ] {
        let content = read(before, format);
        assert_eq!(content.header[0].role, HeaderRole::Other, "{before:?}");
        assert!(
            !text_sites(&content.header[0].text).any(|s| s.name == "Old"),
            "{before:?}"
        );
        let after = written("Old", "New", before, format);
        assert_eq!(after, before);
        assert!(accepts("Old", "New", before, &after, format));
        assert!(!accepts(
            "Old",
            "New",
            before,
            &before.replacen("Old", "New", 1),
            format
        ));
    }
}

fn read(text: &str, format: Format) -> Content {
    observe(text, format, NAMES, &Q)
}

fn kinds(text: &str, format: Format) -> Vec<SiteKind> {
    let c = read(text, format);
    c.header
        .iter()
        .flat_map(|h| text_sites(&h.text))
        .chain(c.blocks.iter().flat_map(|b| text_sites(&b.body)))
        .map(|s| s.kind)
        .collect()
}

/// The rename of the page `old` and its sub-page `x`, whose files are
/// `pages/<name>` in either format.
fn map(old: &str, new: &str) -> RenameMap {
    let mut map = RenameMap::new([(old, new)], None);
    let mut config = tine_config::Config::default();
    config.file_name_format = FileNameFormat::TripleLowbar;
    map.move_unwritten(old, new, None, &config, |_| false);
    map.move_unwritten(
        &format!("{old}/x"),
        &format!("{new}/x"),
        None,
        &config,
        |_| false,
    );
    map
}

fn accepts(old: &str, new: &str, before: &str, after: &str, format: Format) -> bool {
    let map = map(old, new);
    let rename = Rename::new(&map, &Q);
    let content = read(before, format);
    let want = expected(
        &rename,
        format,
        Expect::File {
            content: &content,
            skip: false,
        },
    );
    matches(&want, &read(after, format), false)
}

/// The rename writer's text for `before` (`refs::rename_proposal`).
fn written(old: &str, new: &str, before: &str, format: Format) -> String {
    let map = map(old, new);
    crate::refs::rename_proposal(
        before,
        format == ORG,
        &map,
        crate::refs::RenameFormat::new("pages/Page.md", &Q),
    )
    .unwrap()
    .text
}

/// The writer turns `before` into `after`, the check accepts that, and it
/// rejects `wrong`.
fn case(old: &str, new: &str, before: &str, after: &str, wrong: &str, format: Format) {
    assert_eq!(
        written(old, new, before, format),
        after,
        "writer on {before:?}"
    );
    assert!(
        accepts(old, new, before, after, format),
        "{before:?} → {after:?} refused"
    );
    assert!(
        !accepts(old, new, before, wrong, format),
        "{before:?} → {wrong:?} accepted"
    );
}

fn first_raw(text: &str, format: Format) -> String {
    let doc = if format == ORG {
        tine_text::org::parse_org(text)
    } else {
        tine_text::doc::parse(text)
    };
    doc.roots[0].raw().to_owned()
}

/// Every reference rule (the closed set `reference_rule::RULES`), every
/// rewrite target and every query family the writer rewrites has a site kind
/// here. A new rule fails the table; a new target or family fails to compile
/// (the matches are exhaustive).
#[test]
fn every_rewriter_rule_has_an_observed_kind() {
    use tine_text::reference_evidence::reference_rule::RULES;
    let rules: &[(&str, &str, SiteKind)] = &[
        ("explicit_link", "- [[Old]]\n", SiteKind::Link),
        ("explicit_nested_link", "- [[a [[Old]]]]\n", SiteKind::Link),
        ("explicit_tag", "- #Old\n", SiteKind::Tag),
        ("explicit_embed", "- {{embed [[Old]]}}\n", SiteKind::Embed),
        (
            "explicit_property_key",
            "- old:: v\n",
            SiteKind::PropertyKey,
        ),
        ("explicit_task_marker", "- TODO x\n", SiteKind::Task),
        ("explicit_priority", "- [#A] x\n", SiteKind::Priority),
        (
            "implicit_linkable_property",
            "- tags:: Old\n",
            SiteKind::PropertyValue,
        ),
    ];
    let mut named: Vec<&str> = rules.iter().map(|r| r.0).collect();
    let mut all = RULES.to_vec();
    named.sort_unstable();
    all.sort_unstable();
    assert_eq!(named, all, "a reference rule without an observed kind");
    for (rule, text, kind) in rules {
        let doc = tine_text::doc::parse(text);
        let evidence = doc.roots[0].projection();
        assert!(
            evidence
                .reference_source()
                .explicit
                .iter()
                .any(|r| r.rule == *rule),
            "{text:?} has no {rule}"
        );
        assert!(kinds(text, MD).contains(kind), "{rule}: {text:?}");
    }
    let target_kind = |t: &RewriteTarget| match t {
        RewriteTarget::FileLink { .. } => SiteKind::FilePath,
        RewriteTarget::MacroLink(_) => SiteKind::MacroArg,
    };
    for (text, format) in [
        ("* [[file:Old.org][x]]\n", ORG),
        ("- {{cloze [[Old]]}}\n", MD),
        ("- {{cloze [[a [[Old]]]]}}\n", MD),
    ] {
        let targets =
            tine_text::reference_evidence::rename_targets(&first_raw(text, format), format == ORG);
        assert!(!targets.is_empty(), "{text:?}");
        for t in &targets {
            assert!(kinds(text, format).contains(&target_kind(t)), "{text:?}");
        }
    }
    let family = |f: FormFamily| match f {
        FormFamily::Edn => "- {{query [[Old]]}}\n",
        FormFamily::Tql => "- {{tine-query @page and name = 'Old'}}\n",
    };
    for f in [FormFamily::Edn, FormFamily::Tql] {
        assert!(kinds(family(f), MD).contains(&SiteKind::Query), "{f:?}");
    }
    // Every name the evidence reports is a site, at every nesting level: an
    // enclosing name and its inner names, a link inside a tag, the levels of
    // a link in a macro argument.
    for (text, format) in [
        ("- [[a [[Old]]]]\n", MD),
        ("- [[a [[b [[Old]]]]]]\n", MD),
        ("- #[[a [[Old]]]]\n", MD),
        ("- #[[Old]]\n", MD),
        ("- {{cloze [[a [[Old]]]]}}\n", MD),
        ("* x [[a [[Old]]]]\n", ORG),
    ] {
        let raw = first_raw(text, format);
        let doc = if format == ORG {
            tine_text::org::parse_org(text)
        } else {
            tine_text::doc::parse(text)
        };
        let projection = doc.roots[0].projection();
        let mut reported: Vec<String> = projection
            .reference_source()
            .explicit
            .iter()
            .map(|r| r.name.clone())
            .chain(
                tine_text::reference_evidence::rename_targets(&raw, format == ORG)
                    .into_iter()
                    .filter_map(|t| match t {
                        RewriteTarget::MacroLink(p) => Some(p.reference.name),
                        RewriteTarget::FileLink { .. } => None,
                    }),
            )
            .collect();
        let c = read(text, format);
        let mut observed: Vec<String> = Vec::new();
        let mut stack: Vec<&Site> = c.blocks.iter().flat_map(|b| text_sites(&b.body)).collect();
        while let Some(s) = stack.pop() {
            observed.push(s.name.clone());
            stack.extend(s.inner.iter().map(|(_, i)| i));
        }
        for list in [&mut reported, &mut observed] {
            list.sort_unstable();
            list.dedup();
        }
        assert_eq!(observed, reported, "{text:?}");
    }
}

/// The legality of a macro's respelled tokens is one reading of the macro
/// (design "Cost"): a macro with 1, 10 or 100 renamed tokens is read once.
/// Red before: once per token (1, 10, 100).
#[test]
fn a_query_macro_is_read_once_however_many_tokens_it_holds() {
    for n in [1, 10, 100] {
        let before = format!("- {{{{query (or {})}}}}\n", "[[Old]] ".repeat(n).trim_end());
        let after = before.replace("Old", "New");
        counters::MACRO_READINGS.with(|r| r.set(0));
        assert!(accepts("Old", "New", &before, &after, MD));
        assert_eq!(counters::MACRO_READINGS.with(|r| r.get()), 1, "{n} tokens");
    }
}

/// One query macro with 1,000 page-name arguments: its observation holds the
/// macro once (all its sites share it), so the observation's size is linear
/// in the text; the writer's spelling of every argument passes.
#[test]
fn many_query_arguments_share_one_macro() {
    let n = 1_000;
    let before = format!("- {{{{query (or {})}}}}\n", "[[A]] ".repeat(n));
    let after = before.replace("[[A]]", "[[B]]");
    let c = read(&before, MD);
    let mut seen = std::collections::HashSet::new();
    let mut held = 0;
    for s in c.blocks.iter().flat_map(|b| text_sites(&b.body)) {
        if let Some((q, _)) = &s.within {
            if seen.insert(Arc::as_ptr(q)) {
                held += q.argument.len();
            }
        }
    }
    assert_eq!(
        c.blocks[0]
            .body
            .iter()
            .filter(|a| matches!(a, Atom::Site(_)))
            .count(),
        n
    );
    assert!(
        held <= 2 * before.len(),
        "{held} bytes of macro for a {}-byte text",
        before.len()
    );
    assert!(accepts("A", "B", &before, &after, MD));
    assert!(!accepts("A", "B", &before, &before, MD));
}

/// O6: "Text before the first block of a file is read as that file's first
/// block": a query in preamble prose is a query site, as in a block.
#[test]
fn a_query_in_preamble_prose_reads_as_in_a_block() {
    let within = |c: &Content| {
        text_sites(&c.blocks[0].body)
            .map(|s| (s.kind, s.within.as_ref().map(|w| w.0.name.clone())))
            .collect::<Vec<_>>()
    };
    let block = read("- {{query [[A]]}}\n- x\n", MD);
    assert_eq!(within(&read("{{query [[A]]}}\n- x\n", MD)), within(&block));
    assert_eq!(
        within(&read("title:: t\n{{query [[A]]}}\n- x\n", MD)),
        within(&block)
    );
}

/// A macro's tokens follow together or keep their bytes, the writer's rule: a
/// new name that would end the macro leaves every token of it, and the check
/// accepts exactly that.
#[test]
fn a_query_macro_that_cannot_hold_the_name_keeps_every_token() {
    let before = "- {{query (or [[Old]] [[Old]])}}\n";
    assert_eq!(written("Old", "a}b", before, MD), before);
    assert!(accepts("Old", "a}b", before, before, MD));
    assert!(!accepts(
        "Old",
        "a}b",
        before,
        &before.replace("Old", "a}b"),
        MD
    ));
}

#[test]
fn a_query_page_argument_is_respelled() {
    case(
        "Old",
        "New",
        "- {{query [[Old]]}}\n",
        "- {{query [[New]]}}\n",
        "- {{query [[Old]]}}\n",
        MD,
    );
    case(
        "Old",
        "New Name",
        "- {{query (and [[Old]] (page Old))}}\n",
        "- {{query (and [[New Name]] (page \"New Name\"))}}\n",
        "- {{query (and [[New Name]] (page Old))}}\n",
        MD,
    );
    case(
        "Old",
        "New",
        "- {{tine-query @page and name = 'Old'}}\n",
        "- {{tine-query @page and name = 'New'}}\n",
        "- {{tine-query @page and name = 'Old'}}\n",
        MD,
    );
    case(
        "Old",
        "New",
        "q:: {{query [[Old]]}}\n- x {{query #Old}}\n",
        "q:: {{query [[New]]}}\n- x {{query #New}}\n",
        "q:: {{query [[Old]]}}\n- x {{query #New}}\n",
        MD,
    );
    case(
        "Old",
        "New",
        "* {{query [[Old]]}}\n",
        "* {{query [[New]]}}\n",
        "* {{query [[Old]]}}\n",
        ORG,
    );
    case(
        "Old",
        "New",
        "* h\n:PROPERTIES:\n:q: {{query (page Old)}}\n:END:\n",
        "* h\n:PROPERTIES:\n:q: {{query (page New)}}\n:END:\n",
        "* h\n:PROPERTIES:\n:q: {{query (page Old)}}\n:END:\n",
        ORG,
    );
}

/// Negative controls of the kind: search text, a macro in code, and a name
/// the macro cannot hold are no site the rename respells.
#[test]
fn query_search_text_code_and_unspellable_names_stay() {
    for (before, wrong, format) in [
        ("- {{query \"Old\"}}\n", "- {{query \"New\"}}\n", MD),
        ("- `{{query [[Old]]}}`\n", "- `{{query [[New]]}}`\n", MD),
        (
            "- q:: `{{query [[Old]]}}`\n",
            "- q:: `{{query [[New]]}}`\n",
            MD,
        ),
        ("* {{query \"Old\"}}\n", "* {{query \"New\"}}\n", ORG),
        (
            "* =x {{query [[Old]]}}=\n",
            "* =x {{query [[New]]}}=\n",
            ORG,
        ),
    ] {
        case("Old", "New", before, before, wrong, format);
    }
    let before = "- {{query [[Old]]}}\n";
    case("Old", "a}b", before, before, "- {{query [[a}b]]}}\n", MD);
    let before = "* {{query [[Old]]}}\n";
    case("Old", "a}b", before, before, "* {{query [[a}b]]}}\n", ORG);
}

#[test]
fn a_link_in_a_macro_argument_is_respelled() {
    case(
        "Old",
        "New",
        "- {{cloze [[Old]]}} x\n",
        "- {{cloze [[New]]}} x\n",
        "- {{cloze [[Old]]}} x\n",
        MD,
    );
    case(
        "Old",
        "New",
        "- {{cloze [[a [[Old]]]]}}\n",
        "- {{cloze [[a [[Old]]]]}}\n",
        "- {{cloze [[a [[New]]]]}}\n",
        MD,
    );
    case(
        "Old",
        "New",
        "* {{cloze [[Old]]}}\n",
        "* {{cloze [[New]]}}\n",
        "* {{cloze [[Old]]}}\n",
        ORG,
    );
}

/// Negative controls of the kind: plain macro text, and a name with `}`.
#[test]
fn macro_text_and_a_closing_brace_stay() {
    for (before, wrong, format) in [
        ("- {{cloze Old}}\n", "- {{cloze New}}\n", MD),
        ("* {{cloze Old}}\n", "* {{cloze New}}\n", ORG),
    ] {
        case("Old", "New", before, before, wrong, format);
    }
    let before = "- {{cloze [[Old]]}}\n";
    case("Old", "a}b", before, before, "- {{cloze [[a}b]]}}\n", MD);
    let before = "* {{cloze [[Old]]}}\n";
    case("Old", "a}b", before, before, "* {{cloze [[a}b]]}}\n", ORG);
}

#[test]
fn an_org_link_to_the_pages_file_is_respelled() {
    case(
        "Old",
        "New",
        "* see [[file:Old.org][there]]\n",
        "* see [[file:New.org][there]]\n",
        "* see [[file:Old.org][there]]\n",
        ORG,
    );
    case(
        "Old",
        "New",
        "* [[file:Old.org]]\n",
        "* [[file:New.org]]\n",
        "* [[file:Old.org]]\n",
        ORG,
    );
    case(
        "Old",
        "New",
        "* [[file:Old.org][Old]]\n",
        "* [[file:New.org][New]]\n",
        "* [[file:New.org][Old]]\n",
        ORG,
    );
    case(
        "Old",
        "New",
        "* [[file:../pages/Old___x.org][x]]\n",
        "* [[file:../pages/New___x.org][x]]\n",
        "* [[file:../pages/New/x.org][x]]\n",
        ORG,
    );
}

/// The evidence names a Markdown file link `[Old](file:x.md)` by its label,
/// so it is a link to `Old` (Q-f), and slice 2's label rule respells a
/// contiguous name in the label with its formatting kept: the writer's output
/// passes, the unchanged text fails. Org file links are respelled by their
/// label too (above).
#[test]
fn a_markdown_file_link_label_is_respelled_with_its_formatting() {
    for (before, after) in [
        ("- [Old](file:x.md)\n", "- [New](file:x.md)\n"),
        ("- [Old](../pages/x.md)\n", "- [New](../pages/x.md)\n"),
    ] {
        case("Old", "New", before, after, before, MD);
    }
    // M6b (OG first-label-value / lsdoc::refs): a formatted file-link label is
    // not a page reference, so rename leaves it intact.
    let formatted = "- [**Old**](file:x.md)\n";
    assert_eq!(written("Old", "New", formatted, MD), formatted);
    assert!(accepts("Old", "New", formatted, formatted, MD));
}

/// A name split by markup in a Markdown file-link label (`O**ld**`) has no
/// contiguous spelling to replace: the writer leaves it and reports it (O7),
/// and the check accepts the text it left.
#[test]
fn a_markdown_file_link_label_split_by_markup_is_left() {
    let before = "- [O**ld**](file:x.md)\n";
    assert_eq!(written("Old", "New", before, MD), before);
    assert!(accepts("Old", "New", before, before, MD));
}

/// O7 and the nested-reference ruling: an inner name cannot be respelled
/// without repointing its enclosing reference. An enclosing site follows
/// its own name; the forbidden inner rewrite is a negative control.
#[test]
fn every_level_of_a_nested_reference_follows_its_own_name() {
    let unchanged = |old, new, before, after, format| case(old, new, before, after, before, format);
    case(
        "Old",
        "New",
        "- #[[a [[Old]]]]\n",
        "- #[[a [[Old]]]]\n",
        "- #[[a [[New]]]]\n",
        MD,
    );
    unchanged("a [[X]]", "New", "- [[a [[X]]]]\n", "- [[New]]\n", MD);
    case(
        "a [[Old]]",
        "New",
        "- #[[a [[Old]]]]\n",
        "- #[[New]]\n",
        "- #[[a [[Old]]]]\n",
        MD,
    );
    case(
        "Old",
        "New",
        "- [[a [[Old]]]]\n",
        "- [[a [[Old]]]]\n",
        "- [[a [[New]]]]\n",
        MD,
    );
    case(
        "Old",
        "New",
        "- [[ a  [[Old]] ]]\n",
        "- [[ a  [[Old]] ]]\n",
        "- [[ a  [[New]] ]]\n",
        MD,
    );
    case(
        "Old",
        "New",
        "- [[a [[b [[Old]]]]]]\n",
        "- [[a [[b [[Old]]]]]]\n",
        "- [[a [[b [[New]]]]]]\n",
        MD,
    );
    case(
        "b [[Old]]",
        "New",
        "- [[a [[b [[Old]]]]]]\n",
        "- [[a [[b [[Old]]]]]]\n",
        "- [[a [[New]]]]\n",
        MD,
    );
    case(
        "Old",
        "New",
        "- tags:: [[a [[Old]]]]\n",
        "- tags:: [[a [[Old]]]]\n",
        "- tags:: [[a [[New]]]]\n",
        MD,
    );
    case(
        "Old",
        "New",
        "* x [[a [[Old]]]]\n",
        "* x [[a [[Old]]]]\n",
        "* x [[a [[New]]]]\n",
        ORG,
    );
    case(
        "Old",
        "New",
        "- {{cloze [[a [[Old]]]]}}\n",
        "- {{cloze [[a [[Old]]]]}}\n",
        "- {{cloze [[a [[New]]]]}}\n",
        MD,
    );
    unchanged(
        "a [[Old]]",
        "New",
        "- {{cloze [[a [[Old]]]]}}\n",
        "- {{cloze [[New]]}}\n",
        MD,
    );
    // A link that spells its tag (`#[[Old]]`) is a site too.
    unchanged("Old", "New", "- #[[Old]]\n", "- #[[New]]\n", MD);
    // Respelling only one level of a nested name is refused.
    assert!(!accepts(
        "Old",
        "New",
        "- [[a [[Old]]]]\n",
        "- [[New]]\n",
        MD
    ));
    assert!(!accepts(
        "a [[X]]",
        "New",
        "- [[a [[X]]]]\n",
        "- [[a [[New]]]]\n",
        MD
    ));
}

/// O1/O7: the enclosing namespace follows its own name; its nested inner
/// reference is unspellable and stays in the kept namespace suffix.
#[test]
fn a_nested_namespace_name_keeps_its_inner_name() {
    let before = "- [[Old/[[Old]]]]\n";
    assert_eq!(written("Old", "New", before, MD), "- [[New/[[Old]]]]\n");
    assert!(accepts("Old", "New", before, "- [[New/[[Old]]]]\n", MD));
    assert!(!accepts("Old", "New", before, "- [[New/[[New]]]]\n", MD));
}

/// What the rename plan does with a page whose own name holds the renamed
/// name (review round 2, finding 1): `a [[Old]]` is neither `Old` nor in its
/// namespace, so its file stays where it is.
#[test]
fn a_page_whose_name_holds_the_renamed_name_stays() {
    let map = RenameMap::new([("Old", "New")], None);
    let rename = Rename::new(&map, &Q);
    let path = "pages/a [[Old]].md";
    assert_eq!(
        expected_path(
            &rename,
            FileNameFormat::TripleLowbar,
            path,
            "a [[Old]]",
            false
        ),
        path
    );
}

/// A link to the page's own file follows it in both formats; one to another
/// file stays, also when it has the page's name.
#[test]
fn a_link_follows_only_the_pages_own_file() {
    for (before, after, wrong, format) in [
        (
            "* [[file:Other.org][x]]\n",
            "* [[file:Other.org][x]]\n",
            "* [[file:New.org][x]]\n",
            ORG,
        ),
        (
            "* [[file:../draws/Old.org]]\n",
            "* [[file:../draws/Old.org]]\n",
            "* [[file:../draws/New.org]]\n",
            ORG,
        ),
        (
            "- [x](file:Old.md)\n",
            "- [x](file:New.md)\n",
            "- [x](file:Old.md)\n",
            MD,
        ),
        (
            "- [x](../pages/Old.md)\n",
            "- [x](../pages/New.md)\n",
            "- [x](../pages/Old.md)\n",
            MD,
        ),
        (
            "- [x](../assets/Old.md)\n",
            "- [x](../assets/Old.md)\n",
            "- [x](../assets/New.md)\n",
            MD,
        ),
    ] {
        case("Old", "New", before, after, wrong, format);
    }
}

/// A tag in a property value respelled into its bracket form (`#x` →
/// `#[[Next Name]]`) is one site, as a block's tag is: the `[[Next Name]]`
/// that spells it is no site of its own. (Found by the transaction check on
/// `client::page_rename_matches_legacy_for_refs_namespace_case_and_tags`.)
#[test]
fn a_property_value_tag_in_bracket_form_is_one_site() {
    let c = read("tags:: #[[Next Name]]\n", MD);
    let sites: Vec<_> = c.header.iter().flat_map(|h| text_sites(&h.text)).collect();
    assert_eq!(sites.len(), 1, "{sites:?}");
    assert!(sites[0].inner.is_empty(), "{sites:?}");
    case(
        "x",
        "Next Name",
        "tags:: #x\n- a\n",
        "tags:: #[[Next Name]]\n- a\n",
        "tags:: #[[Other]]\n- a\n",
        MD,
    );
}

/// A new name that holds links is written plain: the parser reads one
/// reference of that name, with exactly the links written in it. The same
/// rename backwards restores the bytes.
#[test]
fn a_name_holding_links_is_written_plain() {
    let linked: &[(&str, Format)] = &[
        ("- [[{}]]\n", MD),
        ("- #[[{}]]\n", MD),
        ("- block\n  tags:: [[{}]]\n", MD),
        ("- block\n  tags:: #[[{}]]\n", MD),
        ("alias:: [[{}]]\n\n- body\n", MD),
        ("- {{cloze [[{}]]}} {{embed [[{}]]}}\n", MD),
        ("* [[{}]]\n", ORG),
        ("* #[[{}]]\n", ORG),
        ("* h\n:PROPERTIES:\n:tags: [[{}]]\n:END:\n", ORG),
        ("#+alias: [[{}]]\n* body\n", ORG),
        ("* {{cloze [[{}]]}} {{embed [[{}]]}}\n", ORG),
    ];
    for (old, new) in [
        ("Lorem [[Impsum]]", "Dolor [[Impsum]]"),
        ("Old", "b [[Old]]"),
        ("Old", "b [[X]] [[Y]]"),
        ("Old", "b [[c [[X]]]]"),
        ("Old", "New [[X]]/k"),
    ] {
        // A tag ends at a space after an inner link: see the next test.
        let spaced = new.contains("]] ");
        for &(template, format) in linked.iter().filter(|t| !(spaced && t.0.contains('#'))) {
            let (before, after) = (template.replace("{}", old), template.replace("{}", new));
            assert_eq!(written(old, new, &before, format), after);
            assert!(accepts(old, new, &before, &after, format), "{after:?}");
            assert_eq!(written(new, old, &after, format), before);
            assert!(accepts(new, old, &after, &before, format), "{before:?}");
        }
    }
}

/// The forms that write the name's brackets themselves, and the ones that
/// keep their old answer: a link's destination, and a name neither spelling
/// carries.
#[test]
fn a_name_holding_links_in_the_other_forms() {
    let md = |before: &str, after: &str| {
        assert_eq!(written("Old", "b [[X]]", before, MD), after);
        assert!(accepts("Old", "b [[X]]", before, after, MD), "{after:?}");
    };
    md("- #Old\n", "- #[[b [[X]]]]\n");
    md("- block\n  tags:: Old\n", "- block\n  tags:: [[b [[X]]]]\n");
    md("- [x]([[Old]])\n", "- [x]([[b [[X]]]])\n");
    md("- [[Old/c]]\n", "- [[b [[X]]/c]]\n");
    assert_eq!(
        crate::rename::markdown_page_link("b [[X]]").as_deref(),
        Some("[[b [[X]]]]")
    );
    assert_eq!(
        crate::rename::bracket_name("b [[X]]", true).as_deref(),
        Some("b [[X]]")
    );
    // Logseq reads no `#[[…]]` with a space after an inner link, so the tag
    // keeps the escaped spelling, and Org, which has none, is left.
    let spaced = "b [[X]] [[Y]]";
    assert_eq!(
        written("Old", spaced, "- #[[Old]]\n", MD),
        "- #[[b \\[\\[X\\]\\] \\[\\[Y\\]\\]]]\n"
    );
    assert_eq!(written("Old", spaced, "* #[[Old]]\n", ORG), "* #[[Old]]\n");
    // Org reads `[[b [[X]]][label]]` under another name: left.
    let labelled = "* [[Old][label]]\n";
    assert_eq!(written("Old", "b [[X]]", labelled, ORG), labelled);
    // `]]` alone still needs escapes, which Org has none of.
    assert_eq!(
        written("Old", "a]]b", "- [[Old]]\n", MD),
        "- [[a\\]\\]b]]\n"
    );
    assert_eq!(written("Old", "a]]b", "* [[Old]]\n", ORG), "* [[Old]]\n");
}

/// A tag written `#[[a [[b]]]]` names `a [[b]]`, as the link does.
#[test]
fn a_nested_tag_names_the_page_inside_its_brackets() {
    let doc = tine_text::doc::parse("- #[[a [[b]]]]\n");
    assert_eq!(doc.roots[0].projection().tags(), ["a [[b]]"]);
    case(
        "a [[b]]",
        "New",
        "- #[[a [[b]]]]\n",
        "- #[[New]]\n",
        "- #[[a [[b]]]]\n",
        MD,
    );
}

/// A property value reads only its member, never a link inside that name: the
/// check expects none there, and the rename backwards restores the bytes.
#[test]
fn a_name_holding_links_is_written_in_any_property() {
    let templates: &[(&str, Format)] = &[
        ("- block\n  related:: [[{}]]\n", MD),
        ("- block\n  related:: #[[{}]]\n", MD),
        ("- block\n  related:: a, [[{}]]\n", MD),
        ("- block\n  related:: \"see [[{}]]\"\n", MD),
        ("- block\n  related:: {{cloze [[{}]]}}\n", MD),
        ("related:: [[{}]]\n\n- body\n", MD),
        ("title:: [[{}]]\n\n- body\n", MD),
        ("* h\n:PROPERTIES:\n:related: [[{}]]\n:END:\n", ORG),
        ("* h\n:PROPERTIES:\n:related: #[[{}]]\n:END:\n", ORG),
        ("#+related: [[{}]]\n* body\n", ORG),
        // Body contexts, where the inner link is read.
        ("- # h [[{}]]\n", MD),
        ("- > [[{}]]\n", MD),
        ("- **[[{}]]**\n", MD),
        ("- | [[{}]] |\n  |---|\n", MD),
        ("- [see [[{}]]](http://x.y)\n", MD),
        ("* TODO [#A] [[{}]] :tag:\n", ORG),
        ("* | [[{}]] |\n", ORG),
    ];
    let mut failures = Vec::new();
    for (old, new) in [("Old", "b [[X]]"), ("Lorem [[Impsum]]", "Dolor [[Impsum]]")] {
        for &(template, format) in templates {
            let (before, after) = (template.replace("{}", old), template.replace("{}", new));
            let got = written(old, new, &before, format);
            if got != before && !accepts(old, new, &before, &got, format) {
                failures.push(format!("{before:?} → {got:?} refused"));
            }
            if got != before && got != after {
                failures.push(format!("{before:?} → {got:?}, expected {after:?}"));
            }
            if got == after && written(new, old, &after, format) != before {
                failures.push(format!("{after:?} does not rename back"));
            }
        }
        let tag = "- block\n  related:: #Old\n";
        let tagged = "- block\n  related:: #[[b [[X]]]]\n";
        assert_eq!(written("Old", "b [[X]]", tag, MD), tagged);
        assert!(accepts("Old", "b [[X]]", tag, tagged, MD), "{tagged:?}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Escapes never turn a link the old name held, and the new name still
/// writes, into plain text: that site is left.
#[test]
fn escapes_never_unlink_a_link_the_new_name_keeps() {
    for before in [
        "- [[Old/[[X]]]]\n",
        "- #[[Old/[[X]]]]\n",
        "- {{cloze [[Old/[[X]]]]}}\n",
        "- block\n  tags:: [[Old/[[X]]]]\n",
    ] {
        assert_eq!(written("Old", "a]]b", before, MD), before);
        assert!(accepts("Old", "a]]b", before, before, MD), "{before:?}");
        let erased = before.replace("Old/[[X]]", "a\\]\\]b\\/\\[\\[X\\]\\]");
        assert!(!accepts("Old", "a]]b", before, &erased, MD), "{erased:?}");
    }
    let (old, new) = ("Lorem [[Impsum]]", "a]]b [[Impsum]]");
    let before = "- [[Lorem [[Impsum]]]]\n";
    assert_eq!(written(old, new, before, MD), before);
    // A link the new name does not write is replaced with the old name.
    assert_eq!(written(old, "a]]b", before, MD), "- [[a\\]\\]b]]\n");
}
