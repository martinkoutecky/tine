//! The example folders as far as commands show them: `graphs/`, `names/`, `dates/`.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::harness::{Graph, Tine};
use crate::dates;
use crate::fixtures::{self, Get};
use crate::report::{same, Check, Fail, Report};
use crate::system::symlink;

pub fn run(tine: &Tine, report: &mut Report) {
    graphs(tine, report);
    config_states(tine, report);
    names(tine, report);
    days(tine, report);
}

/// The listed pages that have a file: path to (name, journal).
fn listed(g: &Graph) -> Result<BTreeMap<String, (String, bool)>, Fail> {
    let v = g.json(&["pages"])?;
    let pages = v["pages"].as_array().ok_or("`pages` gives no list")?;
    Ok(pages
        .iter()
        .filter_map(|p| Some((p["id"].as_str()?.to_string(), (p["name"].as_str()?.to_string(), p["journal"] == true))))
        .collect())
}

fn page_file(g: &Graph, name: &str) -> Result<Value, Fail> {
    g.json(&["page", "show", name])
}

fn graphs(tine: &Tine, report: &mut Report) {
    for graph in ["notebook", "org-notes", "old-mixed", "odd-files", "research"] {
        let expected = fixtures::json(&format!("graphs/{graph}.expected.json"));
        let copy = || tine.copy(&format!("graphs/{graph}"));
        report.case(format!("cli/graphs/{graph}/pages"), || {
            let g = copy();
            let given = listed(&g)?;
            let wanted: BTreeMap<String, (String, bool)> = expected
                .a("pages")
                .iter()
                .map(|p| (p.s("file").to_string(), (p.s("name").to_string(), p.s("kind") == "journal")))
                .collect();
            for (file, w) in &wanted {
                same(&format!("`pages`: (name, journal) of {file}"), Some(w), given.get(file))?;
            }
            let extra: Vec<&String> = given.keys().filter(|k| !wanted.contains_key(*k)).collect();
            same("`pages` lists files that are not pages", Vec::<&String>::new(), extra)
        });
        report.case(format!("cli/graphs/{graph}/each-page"), || {
            let g = copy();
            let mut wrong = Vec::new();
            for p in expected.a("pages") {
                let (file, name) = (p.s("file"), p.s("name"));
                let check = || -> Check {
                    let v = page_file(&g, name)?;
                    same("name", name, v["page"]["name"].as_str().unwrap_or("?"))?;
                    same("file", file, v["id"].as_str().unwrap_or("?"))?;
                    same("kind", p.s("kind"), v["page"]["kind"].as_str().unwrap_or("?"))?;
                    same("format", p.s("format"), v["page"]["format"].as_str().unwrap_or("?"))?;
                    let text = g.read(file).unwrap_or_default();
                    // `text` is the whole file; a byte order mark may be left out.
                    let text = String::from_utf8_lossy(&text);
                    let given = v["text"].as_str().unwrap_or("?");
                    same("text", text.trim_start_matches('\u{feff}'), given.trim_start_matches('\u{feff}'))
                };
                match check() {
                    Ok(()) => {}
                    Err(Fail::Wrong(why)) => wrong.push(format!("page show {name:?}\n{why}")),
                    Err(skip) => return Err(skip),
                }
            }
            match wrong.len() {
                0 => Ok(()),
                n => Err(format!("{n} page(s) differ; the first:\n{}", wrong[0]).into()),
            }
        });
        let named = expected.get("names_reaching_a_page").is_some()
            || expected.a("pages").iter().any(|p| p.get("aliases").is_some());
        if named {
            report.case(format!("cli/graphs/{graph}/names-reaching"), || {
                let g = copy();
                let files: BTreeMap<&str, &str> =
                    expected.a("pages").iter().map(|p| (p.s("name"), p.s("file"))).collect();
                let mut reach: Vec<(String, String)> = expected["names_reaching_a_page"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
                    .collect();
                for p in expected.a("pages") {
                    for alias in p["aliases"].as_array().into_iter().flatten() {
                        reach.push((alias.as_str().unwrap().into(), p.s("name").into()));
                    }
                }
                for (from, to) in reach {
                    let v = page_file(&g, &from)?;
                    same(&format!("page show {from:?} opens"), files[to.as_str()], v["id"].as_str().unwrap_or("?"))?;
                }
                Ok(())
            });
        }
        if let Some(ids) = expected["block_ids"].as_object() {
            report.case(format!("cli/graphs/{graph}/block-ids"), || {
                let g = copy();
                for (id, file) in ids {
                    let page = expected.a("pages").iter().find(|p| p["file"] == *file).expect("the page of the block");
                    let v = g.json(&["block", "show", id])?;
                    same(
                        &format!("block show {id}: page"),
                        page.s("name"),
                        v["block"]["group"]["page"].as_str().unwrap_or("?"),
                    )?;
                }
                Ok(())
            });
        }
        report.case(format!("cli/graphs/{graph}/reading-leaves-every-byte"), || {
            let g = copy();
            let before = g.tree();
            // Otherwise nothing was read, and leaving it unchanged says nothing.
            if listed(&g)?.is_empty() {
                return Err("`pages` lists nothing".into());
            }
            for p in expected.a("pages") {
                // Whether the answer is right is checked above; here only that it does not write.
                g.run(&["page", "show", p.s("name")]);
                g.run(&["refs", p.s("name")]);
            }
            for args in [["search", "a"], ["query", "(task TODO DOING NOW LATER)"], ["query", "(property rating)"]] {
                g.run(&args);
            }
            let doctor = g.run(&["doctor", &g.path.to_string_lossy()]);
            // `odd-files` holds one id twice; whether that counts as a problem is not said.
            if doctor.code != 0 && !(graph == "odd-files" && doctor.code == 1) {
                return Err(doctor.wrong("nothing is wrong with this graph: wanted exit 0"));
            }
            g.only_changed(&before, &[]).map_err(Fail::Wrong)
        });
    }
    report.case("cli/graphs/doctor-finds-a-doubled-name", || {
        let g = tine.graph(&[("pages/a.md", "title:: Ideas\n\n- one\n"), ("pages/b.md", "title:: Ideas\n\n- two\n")]);
        let o = g.run(&["doctor", &g.path.to_string_lossy()]).exit(1)?;
        if !(o.stdout.contains("pages/a.md") && o.stdout.contains("pages/b.md") || o.stderr.contains("pages/b.md")) {
            return Err(o.wrong("both files that claim the name should be listed"));
        }
        Ok(())
    });
}

/// What `config-states/expected.json` says is in force, seen through where new things land.
fn config_states(tine: &Tine, report: &mut Report) {
    for state in fixtures::json("graphs/config-states/expected.json").as_array().unwrap() {
        let file = state["file"].as_str();
        report.case(format!("cli/config-states/{}", file.unwrap_or("no-file")), || {
            let g = tine.empty();
            g.write("pages/There.md", b"- there\n");
            if let Some(f) = file {
                g.write("logseq/config.edn", &fixtures::bytes(&format!("graphs/config-states/{f}")));
            }
            g.ok(&["page", "show", "There"])?;
            if state["read_only"] == true {
                return g.refused(&["add", "x", "--page", "There"], 6, "tine: refused:read-only:").map(|_| ());
            }
            let e = &state["effective"];
            let ext = e.s("preferred_format");
            let stem = if e.s("name_format") == "legacy" { "A%2FB" } else { "A___B" };
            let day = dates::parse_iso("2026-12-10");
            let journal = dates::iso(day, '-');
            let file_stem = match e.s("journal_file_format") {
                "yyyy_MM_dd" => dates::iso(day, '_'),
                "yyyy-MM-dd" => dates::iso(day, '-'),
                other => panic!("journal file format {other}"),
            };
            let title = match e.s("journal_title_format") {
                "MMM do, yyyy" => dates::title(day),
                "dd.MM.yyyy" => "10.12.2026".into(),
                "dd-MM-yyyy" => "10-12-2026".into(),
                "yyyy/MM/dd" => "2026/12/10".into(),
                other => panic!("journal title format {other}"),
            };
            g.ok(&["add", "x", "--page", "A/B", "--no-author"])?;
            let page = format!("{}/{stem}.{ext}", e.s("pages_directory"));
            let files = || g.tree().into_keys().collect::<Vec<_>>();
            if g.read(&page).is_none() {
                return Err(format!("the page A/B should be {page}; the files are {:?}", files()).into());
            }
            let o = g.ok(&["add", "x", &format!("--journal={journal}"), "--no-author"])?;
            let day_file = format!("{}/{file_stem}.{ext}", e.s("journals_directory"));
            if g.read(&day_file).is_none() {
                return Err(format!("the day should be {day_file}; the files are {:?}", files()).into());
            }
            if !o.stdout.starts_with(&format!("written {title} rev ")) {
                return Err(o.wrong(format!("the day's title should be {title:?}")));
            }
            Ok(())
        });
    }
}

fn config(format: &str) -> &'static str {
    if format == "legacy" {
        "{:file/name-format :legacy}\n"
    } else {
        "{:file/name-format :triple-lowbar}\n"
    }
}

fn names(tine: &Tine, report: &mut Report) {
    let rows = fixtures::json("names/name-to-file.json");
    let all: Vec<&Value> = rows.a("rows").iter().chain(rows["reserved_on_windows"].a("rows")).collect();
    for format in ["triple_lowbar", "legacy"] {
        for row in &all {
            let name = row.s("name");
            report.case(format!("cli/names/create/{format}/{name}"), || {
                let g = tine.graph(&[("logseq/config.edn", config(format))]);
                let o = g.ok(&["page", "create", name])?;
                let wanted = format!("pages/{}.md", row.s(format));
                let made: Vec<String> = g.tree().into_keys().filter(|n| n.starts_with("pages/")).collect();
                same(&format!("{}: the file made", o.line), vec![wanted.clone()], made)?;
                let v = g.json(&["page", "show", name])?;
                same("and the name still reaches it", wanted.as_str(), v["id"].as_str().unwrap_or("?"))
            });
        }
        for row in fixtures::json("names/file-to-name.json").as_array().unwrap() {
            report.case(format!("cli/names/read/{format}/{}", row.s("stem")), || {
                let file = format!("pages/{}.md", row.s("stem"));
                let g = tine.graph(&[("logseq/config.edn", config(format)), (&file, "- x\n")]);
                let name = listed(&g)?.remove(&file).map(|p| p.0);
                same(&format!("`pages`: the name of {file}"), Some(row.s(format)), name.as_deref())
            });
        }
    }

    for (i, case) in fixtures::json("names/which-file.json").as_array().unwrap().iter().enumerate() {
        let name = case.s("name");
        report.case(format!("cli/names/which-file/{}-{name}", i + 1), || {
            let g = tine.graph(&[("logseq/config.edn", config("triple_lowbar"))]);
            for (path, content) in case["files"].as_object().unwrap() {
                g.write(path, content.as_str().unwrap().as_bytes());
            }
            let before = g.tree();
            let o = g.run(&["--json", "page", "show", name]);
            g.only_changed(&before, &[]).map_err(|e| o.wrong(e))?;
            match case["opens"].as_str() {
                None => o.exit(3).map(|_| ()),
                // Chapter 16 lets a command say that two files claim the name instead (see notes/examples.md).
                Some(file) if o.code == 3 && o.stderr.contains("\"ambiguous\"") && o.stderr.contains(file) => Ok(()),
                Some(file) => {
                    let v = o.exit(0)?.json()?;
                    same(&format!("page show {name:?} opens"), file, v["id"].as_str().unwrap_or("?"))
                }
            }
        });
    }

    let pages = fixtures::json("names/which-files-are-pages.json");
    let hidden = json!(pages["hidden_setting"]).to_string().replace(',', " ");
    let config = format!("{{:file/name-format :triple-lowbar\n :hidden {hidden}}}\n");
    for row in pages.a("files") {
        let path = row.s("path");
        report.case(format!("cli/names/is-a-page/{path}"), || {
            let g = tine.graph(&[("logseq/config.edn", &config)]);
            match row["symbolic_link_to"].as_str() {
                Some(target) => {
                    let at = g.path.join(path);
                    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                    std::fs::write(at.with_file_name(target), "- x\n").unwrap();
                    symlink(target, at).unwrap();
                }
                None => g.write(path, b"- x\n"),
            }
            same("listed by `pages`", row["page"] == true, listed(&g)?.contains_key(path))
        });
    }
}

fn days(tine: &Tine, report: &mut Report) {
    let format_config =
        |format: &str| format!("{{:file/name-format :triple-lowbar\n :journal/page-title-format {}}}\n", json!(format));
    // The title each journal file gets under a format.
    let titles = |format: &str, days: &BTreeMap<String, String>| -> Check {
        let g = tine.graph(&[("logseq/config.edn", &format_config(format))]);
        let file = |day: &str| format!("journals/{}.md", day.replace('-', "_"));
        for day in days.keys() {
            g.write(&file(day), b"- x\n");
        }
        let given = listed(&g)?;
        for (day, title) in days {
            same(
                &format!("format {format:?}: title of {day}"),
                Some(title.as_str()),
                given.get(&file(day)).map(|p| p.0.as_str()),
            )?;
        }
        Ok(())
    };
    for row in fixtures::json("dates/journal-title-formats.json").as_array().unwrap() {
        let format = row.s("format");
        report.case(format!("cli/dates/title/{format}"), || {
            let days = row["titles"].as_object().unwrap().iter();
            titles(format, &days.map(|(d, t)| (d.clone(), t.as_str().unwrap().into())).collect())
        });
    }
    report.case("cli/dates/ordinals", || {
        let ordinals = fixtures::json("dates/ordinals.json");
        let days = ordinals.as_object().unwrap().iter();
        titles(
            "do MMM yyyy",
            &days.map(|(d, o)| (format!("2026-01-{d:0>2}"), format!("{} Jan 2026", o.as_str().unwrap()))).collect(),
        )
    });
    for row in fixtures::json("dates/unusable-title-formats.json").as_array().unwrap() {
        let format = row.s("format");
        report.case(format!("cli/dates/unusable-format/{format:?}"), || {
            assert_eq!(row.s("used_instead"), "MMM do, yyyy");
            titles(format, &BTreeMap::from([("2026-12-10".into(), "Dec 10th, 2026".into())]))
        });
    }
    for row in fixtures::json("dates/link-to-day.json").as_array().unwrap() {
        let (format, link) = (row.s("title_format"), row.s("link"));
        report.case(format!("cli/dates/link/{format}/{link}"), || {
            let g = tine.graph(&[("logseq/config.edn", &format_config(format))]);
            match row["day"].as_str() {
                Some(day) => {
                    let file = format!("journals/{}.md", day.replace('-', "_"));
                    g.write(&file, b"- x\n");
                    let v = g.json(&["page", "show", link])?;
                    same(&format!("page show {link:?} opens"), file.as_str(), v["id"].as_str().unwrap_or("?"))
                }
                // It is no day, and there is no page of that name.
                None => {
                    g.write("journals/2026_03_01.md", b"- x\n");
                    g.refused(&["page", "show", link], 3, "tine: not-found:").map(|_| ())
                }
            }
        });
    }
}
