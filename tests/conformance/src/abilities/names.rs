//! `names/` and what of `graphs/` no command shows.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{ask, connected, Subject};
use crate::fixtures::{self, Get};
use crate::report::{same, Report};

pub fn run(s: &mut dyn Subject, report: &mut Report) {
    let rows = fixtures::json("names/name-to-file.json");
    for row in rows.a("rows").iter().chain(rows["reserved_on_windows"].a("rows")) {
        for (format, legacy) in [("triple_lowbar", false), ("legacy", true)] {
            let name = row.s("name");
            ask(report, format!("names/name-to-file/{format}/{name}"), "file_stem", row.s(format).to_string(), || {
                s.file_stem(name, legacy)
            });
        }
    }
    for row in fixtures::json("names/file-to-name.json").as_array().unwrap() {
        for (format, legacy) in [("triple_lowbar", false), ("legacy", true)] {
            let stem = row.s("stem");
            ask(report, format!("names/file-to-name/{format}/{stem}"), "page_name", row.s(format).to_string(), || {
                s.page_name(stem, legacy)
            });
        }
    }
    for (i, case) in fixtures::json("names/which-file.json").as_array().unwrap().iter().enumerate() {
        let name = case.s("name");
        let files: BTreeMap<String, String> =
            case["files"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().into())).collect();
        let wanted = case["opens"].as_str().map(String::from);
        ask(report, format!("names/which-file/{}-{name}", i + 1), "which_file", wanted, || s.which_file(&files, name));
    }
    let pages = fixtures::json("names/which-files-are-pages.json");
    let hidden = pages["hidden_setting"].strings();
    for row in pages.a("files") {
        let path = row.s("path");
        let wanted = row["page"].as_bool().unwrap();
        ask(report, format!("names/is-a-page/{path}"), "is_page", wanted, || {
            s.is_page(path, &hidden, row["symbolic_link_to"].as_str())
        });
    }
    for row in fixtures::json("names/links-and-tags.json").as_array().unwrap() {
        let name = row.s("name");
        let wanted = (row.s("link").to_string(), row.s("tag").to_string());
        ask(report, format!("names/links-and-tags/{name}"), "link_and_tag", wanted, || s.link_and_tag(name));
    }
    for row in fixtures::json("names/pdf-to-highlights-page.json").as_array().unwrap() {
        let asset = row.s("asset");
        let wanted = (row.s("key").to_string(), row.s("highlights_file").to_string(), row.s("page").to_string());
        ask(report, format!("names/pdf/{asset}"), "highlights_of", wanted, || s.highlights_of(asset));
    }

    let research = fixtures::json("graphs/research.expected.json");
    for h in research.a("highlights") {
        let (pdf, sidecar) = (h.s("pdf"), h.s("sidecar"));
        report.case(format!("graphs/highlights/{pdf}"), || {
            let given = connected(s.highlights(&fixtures::dir().join("graphs/research"), pdf), "highlights")?;
            let mut wanted = h.a("entries").to_vec();
            // The picture's path is checked where it is given.
            for (w, g) in wanted.iter_mut().zip(&given) {
                if g.get("image").is_none() {
                    w.as_object_mut().unwrap().remove("image");
                }
            }
            same("highlights", wanted, given)
        });
        let keep = h["must_survive_an_edit"].as_array().cloned().unwrap_or_default();
        report.case(format!("graphs/highlights-edit/{pdf}"), || {
            let before = fixtures::bytes(&format!("graphs/research/{sidecar}"));
            let id = h.a("entries")[0].s("id");
            let after = connected(s.recolour_highlight(&before, id, "red"), "recolour_highlight")?;
            let after = String::from_utf8_lossy(&after).into_owned();
            if after.as_bytes() == before || !after.contains("\"red\"") {
                return Err("the colour was not changed to red".into());
            }
            for k in keep.iter().filter_map(Value::as_str) {
                if !after.contains(k) {
                    return Err(format!("{k:?} did not survive the edit:\n{after}").into());
                }
            }
            // Only the colour: every other line stays.
            let before = String::from_utf8_lossy(&before).into_owned();
            let differ = before.lines().zip(after.lines()).filter(|(a, b)| a != b).count();
            same("(lines, lines that differ)", (before.lines().count(), 1), (after.lines().count(), differ))
        });
    }

    for state in fixtures::json("graphs/config-states/expected.json").as_array().unwrap() {
        let file = state["file"].as_str();
        let bytes = file.map(|f| fixtures::bytes(&format!("graphs/config-states/{f}")));
        report.case(format!("graphs/config-states/{}", file.unwrap_or("no-file")), || {
            let given = connected(s.config_in_force(bytes.as_deref()), "config_in_force")?;
            same("values in force", &state["effective"], &given)
        });
    }
}
