//! `round-trip/` as far as commands make the edit. The whole file is compared.

use super::harness::{block, handle, Graph, Tine};
use crate::abilities::roundtrip::{self as rt, Edit};
use crate::fixtures;
use crate::report::{Check, Fail, Report};

/// The commands that make the edit; `None`: no command does.
fn command(g: &Graph, edit: &Edit, page: &str) -> Result<Option<Vec<String>>, Fail> {
    let h = |at: &str| handle(g, page, at);
    let v = |words: &[&str]| Ok(Some(words.iter().map(|w| w.to_string()).collect()));
    // Sibling `by` places further, under the same parent.
    let beside = |at: &str, by: i64| {
        let (parent, last) = at.rsplit_once('.').map_or(("", at), |(p, l)| (p, l));
        let n = last.parse::<i64>().unwrap() + by;
        if parent.is_empty() {
            n.to_string()
        } else {
            format!("{parent}.{n}")
        }
    };
    match edit {
        Edit::CopyReference { at } => v(&["ref", &h(at)?]),
        Edit::Delete { at } => v(&["delete", &h(at)?]),
        Edit::Replace { at, from, to } => {
            let raw = block(g, page, at)?["raw"].as_str().unwrap_or_default().to_string();
            // The words only: `edit` keeps the properties the new text does not name.
            let words: Vec<&str> =
                raw.lines().filter(|l| !l.split_whitespace().next().is_some_and(|w| w.ends_with("::"))).collect();
            v(&["edit", &h(at)?, &words.join("\n").replace(from, to)])
        }
        Edit::Rewrite { at, words, dated: false } => v(&["edit", &h(at)?, words]),
        Edit::Fold { at } => v(&["prop", "set", &h(at)?, "collapsed", "true"]),
        Edit::Unfold { at } => v(&["prop", "remove", &h(at)?, "collapsed"]),
        Edit::Indent { at } => v(&["move", &h(at)?, "--under", &h(&beside(at, -1))?]),
        Edit::Outdent { at, logical: true } => {
            let parent = at.rsplit_once('.').expect("an outdented block has a parent").0;
            v(&["move", &h(at)?, "--after", &h(parent)?])
        }
        Edit::MoveUp { at } => v(&["move", &h(at)?, "--before", &h(&beside(at, -1))?]),
        Edit::MoveDown { at } => v(&["move", &h(at)?, "--after", &h(&beside(at, 1))?]),
        Edit::EnterAtEnd { at, typed } => {
            let b = block(g, page, at)?;
            let open = b["children"].as_array().is_some_and(|c| !c.is_empty()) && b["collapsed"] != true;
            if open {
                v(&["add", typed, "--before", &h(&format!("{at}.1"))?, "--no-author"])
            } else {
                v(&["add", typed, "--after", &h(at)?, "--no-author"])
            }
        }
        Edit::SetProperty { at, key, value } => v(&["prop", "set", &h(at)?, key, value]),
        Edit::RemoveProperty { at, key } => v(&["prop", "remove", &h(at)?, key]),
        Edit::PageProperty { key, value } => v(&["prop", "set", "--page", page, key, value]),
        _ => Ok(None),
    }
}

pub fn run(tine: &Tine, report: &mut Report) {
    for case in rt::cases() {
        report.case(format!("cli/round-trip/{}", case.name), || {
            let g = tine.empty();
            g.write("logseq/config.edn", case.config().as_bytes());
            let file = format!("pages/Trip.{}", case.format);
            g.write(&file, &case.before);
            let Some(args) = command(&g, &case.edit, "Trip")? else {
                return Err(Fail::Skip("no command makes this edit".into()));
            };
            let o = g.ok(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
            case.compare(&g.read(&file).unwrap_or_default()).map_err(|e| match e {
                Fail::Wrong(s) => o.wrong(s),
                skip => skip,
            })
        });
    }
    for name in fixtures::list("round-trip/unchanged") {
        report.case(format!("cli/round-trip/unchanged/{name}"), || -> Check {
            let g = tine.graph(&[("logseq/config.edn", "{:file/name-format :triple-lowbar}\n")]);
            let file = format!("pages/{name}");
            let bytes = fixtures::bytes(&format!("round-trip/unchanged/{name}"));
            g.write(&file, &bytes);
            let before = g.tree();
            let page = name.rsplit_once('.').unwrap().0;
            // A file may name its page itself (`title::`, front matter): take the name `pages` gives.
            let v = g.json(&["pages"])?;
            let page = v["pages"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|p| p["id"] == file.as_str())
                .and_then(|p| p["name"].as_str())
                .unwrap_or(page)
                .to_string();
            let o = g.ok(&["page", "show", &page])?;
            g.ok(&["search", "a"])?;
            g.only_changed(&before, &[]).map_err(|e| o.wrong(e))
        });
    }
}
