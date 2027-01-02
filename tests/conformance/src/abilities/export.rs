//! `export/`.

use super::{ask, connected, Subject, Target};
use crate::fixtures::{self, Get};
use crate::report::{same, Report};

/// The cell texts of an HTML table, however it is marked up.
pub fn cells(html: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut inside = false;
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(tag) = rest.strip_prefix('<') {
            let (tag, after) = tag.split_once('>').unwrap_or((tag, ""));
            let name: String = tag.trim_start_matches('/').chars().take_while(char::is_ascii_alphanumeric).collect();
            match (name.to_ascii_lowercase().as_str(), tag.starts_with('/')) {
                ("tr", false) => rows.push(Vec::new()),
                ("td" | "th", false) => {
                    if let Some(row) = rows.last_mut() {
                        row.push(String::new());
                        inside = true;
                    }
                }
                ("td" | "th" | "tr", true) => inside = false,
                _ => {}
            }
            rest = after;
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            if let Some(cell) = rows.last_mut().and_then(|r| r.last_mut()).filter(|_| inside) {
                cell.push_str(&unescape(&rest[..end]));
            }
            rest = &rest[end..];
        }
    }
    rows
}

fn unescape(s: &str) -> String {
    let mut s = s.to_string();
    for (from, to) in [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&nbsp;", " "), ("&amp;", "&")]
    {
        s = s.replace(from, to);
    }
    s
}

pub fn run(s: &mut dyn Subject, report: &mut Report) {
    let load = |f: &str| fixtures::json(&format!("export/{f}.json")).as_array().unwrap().clone();

    for (i, case) in load("copy-blocks").iter().enumerate() {
        let select = case["select"].strings();
        report.case(format!("export/copy-blocks/{}-{}", i + 1, select.join(",")), || {
            let given = connected(s.copy_blocks(case.s("format"), case.s("page"), &select), "copy_blocks")?;
            // A final line end is not compared.
            same("clipboard", case.s("clipboard"), given.strip_suffix('\n').unwrap_or(&given))
        });
    }
    for case in load("copy-reference") {
        let (id, kind) = (case.s("block_id"), case.s("copy"));
        ask(report, format!("export/copy-reference/{kind}"), "copy_reference", case.s("clipboard").to_string(), || {
            s.copy_reference(id, kind == "embed")
        });
    }
    for case in load("paste-address-over-words") {
        let format = case.s("format");
        ask(report, format!("export/paste-address/{format}"), "paste_over", case.s("result").to_string(), || {
            s.paste_over(format, case.s("selected"), case.s("pasted"))
        });
    }
    for (i, case) in load("copied-cells").iter().enumerate() {
        report.case(format!("export/copied-cells/{}", i + 1), || {
            let grid: Vec<Vec<String>> = case.a("cells").iter().map(Get::strings).collect();
            let (text, html) = connected(s.copy_cells(&grid), "copy_cells")?;
            same("tab-separated text", case.s("text"), &text)?;
            let wanted: Vec<Vec<String>> = case.a("html_table_cells").iter().map(Get::strings).collect();
            same("cells of the HTML table", wanted, cells(&html))
        });
    }
    for (i, case) in load("capture").iter().enumerate() {
        report.case(format!("export/capture/{}-{}", i + 1, case.s("from")), || {
            if case.s("from") == "desktop" {
                let template = case["templates"]["text"].as_str();
                let given = connected(s.capture_typed(template, case.s("typed")), "capture_typed")?;
                let given = given.trim_end_matches('\n');
                match case["first_block"].as_str() {
                    None => same("written", case.s("written"), given)?,
                    Some(first) => {
                        // The other blocks follow as typed.
                        let others = case.s("typed").split_once('\n').map_or("", |x| x.1);
                        same("written", format!("- {first}\n{others}").as_str(), given)?;
                    }
                }
            } else {
                let given =
                    connected(s.capture_shared(case.s("shared_text"), case.s("shared_link")), "capture_shared")?;
                let wanted = case.s("written");
                let (a, b) = wanted.split_once("<TIME>").expect("<TIME>");
                let time = given.trim_end_matches('\n').strip_prefix(a).and_then(|g| g.strip_suffix(b));
                let is_time = time.is_some_and(|t| {
                    t.len() == 5
                        && t.chars().enumerate().all(|(i, c)| if i == 2 { c == ':' } else { c.is_ascii_digit() })
                });
                if !is_time {
                    return Err(format!("written\nwanted: {wanted:?}\ngiven:  {given:?}").into());
                }
            }
            Ok(())
        });
    }
    for (i, case) in load("capture-target").iter().enumerate() {
        let wanted = match case.s("goes_to") {
            "today's journal" => Target::TodaysJournal,
            page => Target::Page(page.into()),
        };
        let journals = case["journals_on"].as_bool().unwrap();
        ask(report, format!("export/capture-target/{}", i + 1), "capture_target", wanted, || {
            s.capture_target(&case["options"], journals, case["typed_page"].as_str())
        });
    }
    for case in load("set-aside-names") {
        let (what, file) = (case.s("what"), case.s("file"));
        let deleted = what == "deleted page";
        report.case(format!("export/set-aside/{what}/{file}"), || {
            let time = case["local_time"].as_str().unwrap_or("2026-12-10 14:30:05");
            let given = connected(s.set_aside_name(file, time, deleted), "set_aside_name")?;
            match case["name"].as_str() {
                Some(name) => same("name", name, &given),
                None if given.starts_with(case.s("name_starts")) && given.ends_with(case.s("name_ends")) => Ok(()),
                None => {
                    Err(format!("name should be {}…{}: {given:?}", case.s("name_starts"), case.s("name_ends")).into())
                }
            }
        });
    }
    for case in load("tine-links") {
        let what = case.s("what");
        // "page NAME in graph ID", "page NAME", "block ID", "graph ID", "search for TEXT", "today", "capture".
        let (kind, rest) = what.split_once(' ').unwrap_or((what, ""));
        let rest = rest.strip_prefix("for ").unwrap_or(rest);
        let (name, graph) = match rest.split_once(" in graph ") {
            Some((n, g)) => (n, Some(g)),
            None => (rest, None),
        };
        ask(report, format!("export/link/{what}"), "tine_link", case.s("link").to_string(), || {
            s.tine_link(kind, name, graph)
        });
    }
    for (i, case) in load("gitignore").iter().enumerate() {
        ask(report, format!("export/gitignore/{}", i + 1), "gitignore", case.s("after").to_string(), || {
            s.gitignore(case["before"].as_str())
        });
    }
    for case in load("commit-messages") {
        let when = case.s("when");
        let event = ["automatic", "first commit", "renamed", "merged", "deleted"]
            .iter()
            .zip(["autosave", "initial", "rename", "merge", "delete"])
            .find(|(word, _)| when.contains(**word))
            .expect("a known event")
            .1;
        ask(report, format!("export/commit-message/{event}"), "commit_message", case.s("message").to_string(), || {
            s.commit_message(event)
        });
    }
}
