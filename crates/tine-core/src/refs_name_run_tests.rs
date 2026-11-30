//! REG-RENAME-NAME-RUN-PADDING: a rename replaces only a reference's name run,
//! the interior its delimiters enclose without its whitespace edges, and leaves
//! a `file:` link to an asset alone. One generated equality table at
//! [`super::rename_proposal`]: every form whose name is delimited, crossed with
//! the paddings, Markdown and Org contexts and new names. The expected text is
//! built from the form, never from the rule under test.

use std::collections::HashMap;
use tine_config::FileNameFormat;

/// `(org, form)`: `{n}` is the padded name, `{s}` an Org file link's stem.
const FORMS: &[(bool, &str)] = &[
    (false, "[[{n}]]"),
    (false, "#[[{n}]]"),
    (false, "[lbl]([[{n}]])"),
    (false, "{{embed [[{n}]]}}"),
    (false, "{{query [[{n}]]}}"),
    (false, "{{query (page \"{n}\")}}"),
    (false, "{{query (and [[{n}]] \"[[{n}]]\")}}"),
    (false, "{{cloze [[{n}]]}}"),
    (false, "[{n}](../pages/Old.md)"),
    (true, "[[{n}]]"),
    (true, "[[{n}][lbl]]"),
    (true, "{{embed [[{n}]]}}"),
    (true, "[[file:../pages/{s}.org][{n}]]"),
];

/// Property values: the value is the form.
const VALUES: &[(bool, &str)] = &[
    (false, "tags:: [[{n}]]"),
    (false, "ref:: [[{n}]]"),
    (false, "ref:: {{embed [[{n}]]}}"),
    (false, "ref:: {{cloze [[{n}]]}}"),
    (false, "#+tags: [[{n}]]"),
    (true, ":PROPERTIES:\n:tags: [[{n}]]\n:END:"),
];

const PADDINGS: &[(&str, &str)] = &[
    ("", ""),
    (" ", " "),
    ("\t", "\t"),
    ("\u{a0}", "\u{a0}"),
    ("\u{3000}", "\u{3000}"),
    ("\u{85}", "\u{85}"),
    (" ", ""),
    ("", " "),
    ("  ", "  "),
];

const NEW_NAMES: &[&str] = &["New", "New Name", "x]y"];

/// One page text per context, with `{f}` the form.
fn contexts(org: bool, value: bool) -> &'static [&'static str] {
    match (org, value) {
        (false, false) => &[
            "- see {f} end\n",
            "- T\n  {f}\n",
            "- a\r\n- see {f} end\r\n",
        ],
        (true, false) => &["* see {f} end\n", "* T\n{f}\n"],
        (false, true) => &["- Title\n  {f}\n", "- a\r\n- Title\r\n  {f}\r\n"],
        (true, true) => &["* Title\n{f}\n"],
    }
}

/// The spelling a form writes for `to` in its name run and its file stem, and
/// whether the rename reports a site it leaves. Only `x]y` differs from the
/// name: Markdown escapes the `]` in a label; in an Org link target it ends
/// the target, so the link is left; a file name cannot hold it, so a file
/// link's stem is left while its label is renamed.
fn spelling(org: bool, form: &str, to: &str) -> (String, String, bool) {
    match (to.contains(']'), org, form) {
        (true, false, "[{n}](../pages/Old.md)") => (to.replace(']', "\\]"), to.into(), false),
        (true, true, "[[{n}][lbl]]") => ("Old".into(), "Old".into(), true),
        (true, true, f) if f.contains("{s}") => (to.into(), "Old".into(), true),
        _ => (to.into(), to.into(), false),
    }
}

#[test]
fn a_rename_replaces_only_the_name_run_of_every_delimited_form() {
    let mut cases = 0;
    let mut wrong = Vec::new();
    let forms = (FORMS.iter().map(|f| (f, false))).chain(VALUES.iter().map(|f| (f, true)));
    for (&(org, form), value) in forms {
        for &(lead, trail) in PADDINGS {
            for &to in NEW_NAMES {
                let pages = HashMap::from([("old".to_owned(), to.to_owned())]);
                for context in contexts(org, value) {
                    let page = |name: &str, stem: &str| {
                        let padded = format!("{lead}{name}{trail}");
                        let form = form.replace("{n}", &padded).replace("{s}", stem);
                        context.replace("{f}", &form)
                    };
                    let text = page("Old", "Old");
                    let (name, stem, reported) = spelling(org, form, to);
                    let want = (page(&name, &stem), !reported);
                    cases += 1;
                    let got =
                        super::rename_proposal(&text, org, &pages, FileNameFormat::TripleLowbar)
                            .map(|p| (p.text, p.unrealized.is_empty()));
                    if got.as_ref().ok() != Some(&want) {
                        wrong.push((text, want, got));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {cases}: {wrong:#?}", wrong.len());
}

/// A namespace child keeps its padding on both sides (`[[ Old/Child ]]` →
/// `[[ New/Child ]]`), and an Org `file:` link to an asset is no rename target.
#[test]
fn a_rename_keeps_a_namespace_childs_padding_and_leaves_asset_links() {
    let pages = HashMap::from([("old".to_owned(), "New".to_owned())]);
    let rename = |text: &str, org| {
        super::rename_proposal(text, org, &pages, FileNameFormat::TripleLowbar)
            .unwrap()
            .text
    };
    for &(lead, trail) in PADDINGS {
        let text = format!("- see [[{lead}Old/Child{trail}]] end\n");
        let want = format!("- see [[{lead}New/Child{trail}]] end\n");
        assert_eq!(rename(&text, false), want, "{text:?}");
    }
    for text in [
        "* see [[file:../assets/Old.pdf][doc]] end\n",
        "* see [[file:../assets/Old.org]] end\n",
        "* see [[file:./assets/Old.png]] end\n",
        "* T\n:PROPERTIES:\n:ref: [[file:../assets/Old.pdf][doc]]\n:END:\n",
    ] {
        assert_eq!(rename(text, true), text, "{text:?}");
    }
}

/// Forms a whole token spells, `{n}` the padded name: TQL literals, OG
/// strings whose edge is an escape, Org `file:` stems (plain and percent
/// encoded). Rows without `{n}` are taken once.
const TOKENS: &[(bool, &str)] = &[
    (false, "{{tine-query @page and name = '{n}'}}"),
    (true, "{{tine-query @page and name = '{n}'}}"),
    (false, "{{query (page \"Old\\t\")}}"),
    (false, "{{query (page \"\\tOld\")}}"),
    (false, "{{query (page \"\\u0020Old\")}}"),
    (false, "{{query (page \"Old\\u0020\")}}"),
    (false, "{{query (and \"[[Old\\t]]\")}}"),
    (true, "{{query (page \"Old\\n\")}}"),
    (true, "[[file:./{n}.org]]"),
    (true, "[[file:{n}.org][lbl]]"),
    (true, "[[file:Old%20.org]]"),
    (true, "[[file:%20Old.org]]"),
];

/// The writer and the model check give one answer to what a rewritten site
/// reads as: for every form of both tables, padding and context, the model
/// check accepts the rename writer's text, and the writer renamed the site or
/// reported it.
#[test]
fn the_model_check_accepts_what_the_writer_writes_at_every_padded_site() {
    use crate::cm_check::{expected, matches, observe, Expect, Rename};
    let names = FileNameFormat::TripleLowbar;
    let mut cases = 0;
    let mut wrong = Vec::new();
    let forms =
        (FORMS.iter().chain(TOKENS).map(|f| (f, false))).chain(VALUES.iter().map(|f| (f, true)));
    for (&(org, form), value) in forms {
        let paddings = if form.contains("{n}") {
            PADDINGS
        } else {
            &PADDINGS[..1]
        };
        let format = if org {
            crate::model::Format::Org
        } else {
            crate::model::Format::Md
        };
        let (literal, stem) = (form.contains("tine-query"), form.contains("{n}.org"));
        for &(lead, trail) in paddings {
            let form = form
                .replace("{n}", &format!("{lead}Old{trail}"))
                .replace("{s}", "Old");
            for &to in NEW_NAMES {
                let pages = HashMap::from([("old".to_owned(), to.to_owned())]);
                for context in contexts(org, value) {
                    let text = context.replace("{f}", &form);
                    cases += 1;
                    let written = super::rename_proposal(&text, org, &pages, names).unwrap();
                    let rename = Rename::new("Old", to, None, names);
                    let content = observe(&text, format, names);
                    let file = Expect::File {
                        content: &content,
                        skip: false,
                    };
                    let want = expected(&rename, format, file);
                    let accepted = matches(&want, &observe(&written.text, format, names), false);
                    // A padded literal or stem keeps its padding, as a link does.
                    let padded = format!("{lead}{to}{trail}");
                    let kept = if !written.unrealized.is_empty() {
                        true
                    } else if literal {
                        written.text.contains(&format!("'{padded}'"))
                    } else if stem {
                        let stem = crate::model::encode_page_name(&padded, names);
                        written.text.contains(&format!("{stem}.org"))
                    } else {
                        true
                    };
                    if !accepted || !kept || (written.text == text && written.unrealized.is_empty())
                    {
                        wrong.push((text, to, written.text, accepted));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {cases}: {wrong:#?}", wrong.len());
}
