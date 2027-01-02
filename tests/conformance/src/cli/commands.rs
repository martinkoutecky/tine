//! Chapter 16, the reading side: each verb, the shapes of `--json`, how the graph is found, and that reading
//! leaves every file as it was.

use serde_json::Value;

use super::harness::{Graph, How, Out, Tine};
use crate::dates;
use crate::report::{same, Check, Fail, Report};

pub const ID: &str = "6a3f0c1e-0041-4c2b-9d5a-7e10b2c40041";

/// The fields of an object: `name:type`, types `s`tring, `n`umber, `b`oolean, `a`rray, `o`bject, `?` any, also null.
pub fn shape(v: &Value, fields: &str) -> Result<(), String> {
    for f in fields.split(' ') {
        let (name, kind) = f.split_once(':').unwrap();
        let Some(x) = v.get(name) else { return Err(format!("field {name:?} is missing in {v}")) };
        let fits = match kind {
            "s" => x.is_string(),
            "n" => x.is_number(),
            "b" => x.is_boolean(),
            "a" => x.is_array(),
            "o" => x.is_object(),
            _ => true,
        };
        if !fits {
            return Err(format!("field {name:?} has the wrong type in {v}"));
        }
    }
    Ok(())
}

pub fn kind(v: &Value, kind: &str, fields: &str) -> Result<(), String> {
    if v["kind"] != kind {
        return Err(format!("wanted \"kind\":{kind:?} in {v}"));
    }
    shape(v, fields)
}

fn block_shape(b: &Value) -> Result<(), String> {
    shape(b, "id:s handle:s raw:s children:a collapsed:b breadcrumb:a")?;
    b["children"].as_array().unwrap().iter().try_for_each(block_shape)
}

fn group_shape(g: &Value) -> Result<(), String> {
    shape(g, "page:s kind:s blocks:a")?;
    g["blocks"].as_array().unwrap().iter().try_for_each(block_shape)
}

fn each(v: &Value, f: impl Fn(&Value) -> Result<(), String>) -> Result<(), String> {
    v.as_array().ok_or_else(|| format!("not a list: {v}"))?.iter().try_for_each(f)
}

/// Name, the arguments after `--json`, and what the answer must hold.
type Read = (&'static str, Vec<&'static str>, fn(&Value) -> Result<(), String>);

/// Every reading command on `graph/`.
fn reads() -> Vec<Read> {
    vec![
        ("page", vec!["page", "show", "Proof"], |v| {
            kind(v, "page", "id:s rev:s read_only:? text:s page:o")?;
            shape(&v["page"], "name:s kind:s title:? pre_block:? format:s blocks:a")?;
            each(&v["page"]["blocks"], block_shape)
        }),
        ("pages-at-once", vec!["page", "show", "Shed", "Proof"], |v| {
            kind(v, "pages-read", "pages:a")?;
            each(&v["pages"], |p| shape(p, "asked:s id:s rev:s read_only:? text:s page:o"))?;
            let names: Vec<_> = v["pages"].as_array().unwrap().iter().map(|p| p["page"]["name"].clone()).collect();
            if names == ["Shed", "Proof"] {
                Ok(())
            } else {
                Err(format!("wanted Shed, then Proof: {names:?}"))
            }
        }),
        ("journal", vec!["journal", "2026-12-10"], |v| {
            kind(v, "journal", "id:s rev:s read_only:? text:s page:o")?;
            shape(&v["page"], "name:s kind:s title:? pre_block:? format:s blocks:a")?;
            same_str(&v["page"]["kind"], "journal")
        }),
        ("block", vec!["block", "show", ID], |v| {
            kind(v, "block", "block:o")?;
            shape(&v["block"], "group:o truncated:?")?;
            group_shape(&v["block"]["group"])
        }),
        ("refs-page", vec!["refs", "Proof"], |v| {
            kind(v, "refs", "target:s block:b groups:a")?;
            each(&v["groups"], group_shape)
        }),
        ("refs-block", vec!["refs", ID, "--block"], |v| {
            kind(v, "refs", "target:s block:b groups:a")?;
            each(&v["groups"], group_shape)
        }),
        ("query", vec!["query", "(task TODO)"], |v| {
            kind(v, "query", "anchor:s groups:a total:n diagnostics:a")?;
            same_str(&v["anchor"], "block")?;
            each(&v["groups"], group_shape)
        }),
        (
            "query-totals",
            vec!["query", "(and (task TODO) (group-by tags) (aggregate count) (aggregate sum cost))"],
            |v| {
                kind(v, "query", "anchor:s groups:a total:n totals:a diagnostics:a")?;
                each(&v["totals"], |t| shape(t, "of:s value:s left_out:n"))?;
                same_str(&v["totals"][0]["of"], "count")?;
                same_str(&v["totals"][0]["value"], &v["total"].to_string())?; // each result once, though the text asks for groups
                same_str(&v["diagnostics"][0]["part"], "tags")?; // and so they are said to be left out
                each(&v["groups"], group_shape)
            },
        ),
        ("query-tql", vec!["query", "@page and name = 'Shed'", "--tql"], |v| {
            kind(v, "query", "anchor:s pages:a total:n diagnostics:a")?;
            same_str(&v["anchor"], "page")?;
            each(&v["pages"], |p| shape(p, "path:? name:s kind:s journal_day:? properties:?"))
        }),
        ("search", vec!["search", "rake"], |v| {
            kind(v, "search", "hits:a has_more:o")?;
            shape(&v["has_more"], "pages:b blocks:b")?;
            if v["hits"].as_array().unwrap().is_empty() {
                return Err(format!("`rake` stands in a block, but nothing was found: {v}"));
            }
            each(&v["hits"], |h| {
                shape(h, "entity:s display_text:s page:?")?;
                if h["entity"] == "block" {
                    shape(h, "block:? kind:s path:s")?;
                }
                Ok(())
            })
        }),
        ("pages", vec!["pages"], |v| {
            kind(v, "pages", "namespace:? pages:a")?;
            each(&v["pages"], |p| shape(p, "name:s id:? journal:b"))
        }),
        ("ref", vec!["ref", ID], |v| {
            kind(v, "ref", "uuid:s text:s")?;
            same_str(&v["text"], &format!("(({ID}))"))
        }),
        ("embed", vec!["embed", ID], |v| {
            kind(v, "embed", "uuid:s text:s")?;
            same_str(&v["text"], &format!("{{{{embed (({ID}))}}}}"))
        }),
    ]
}

fn same_str(v: &Value, wanted: &str) -> Result<(), String> {
    if v == wanted {
        Ok(())
    } else {
        Err(format!("wanted {wanted:?}, given {v}"))
    }
}

fn unchanged(g: &Graph, before: &super::harness::Tree, o: &Out) -> Check {
    g.only_changed(before, &[]).map_err(|e| o.wrong(e))
}

fn journal_file(day: i64) -> String {
    format!("journals/{}.md", dates::iso(day, '_'))
}

/// A graph with a journal for the days around today.
fn around_today(tine: &Tine) -> (Graph<'_>, i64) {
    let g = tine.copy("cli/graph");
    let today = dates::today();
    for d in [-7, -1, 0] {
        g.write(&journal_file(today + d), format!("- day {d}\n").as_bytes());
    }
    (g, today)
}

pub fn run(tine: &Tine, report: &mut Report) {
    for (name, args, check) in reads() {
        report.case(format!("cli/json/{name}"), || {
            let g = tine.copy("cli/graph");
            let before = g.tree();
            let mut all = vec!["--json"];
            all.extend(&args);
            let o = g.ok(&all)?;
            check(&o.json()?).map_err(|e| o.wrong(e))?;
            unchanged(&g, &before, &o)
        });
        // The same command as readable text.
        report.case(format!("cli/text/{name}"), || {
            let g = tine.copy("cli/graph");
            let before = g.tree();
            let o = g.ok(&args)?;
            if o.stdout.trim().is_empty() || o.stdout.starts_with("{\"") {
                return Err(o.wrong("wanted readable text on standard output"));
            }
            unchanged(&g, &before, &o)
        });
    }

    report.case("cli/read/untouched-after-every-read", || {
        let g = tine.copy("cli/graph");
        let before = g.tree();
        for round in 0..2 {
            for (_, args, _) in reads() {
                let o = g.ok(&args)?;
                if o.stdout.is_empty() {
                    return Err(o.wrong("nothing was read"));
                }
                unchanged(&g, &before, &o).map_err(|e| match e {
                    Fail::Wrong(s) => Fail::Wrong(format!("in round {round}: {s}")),
                    skip => skip,
                })?;
            }
        }
        let o = g.ok(&["doctor", &g.path.to_string_lossy()])?;
        unchanged(&g, &before, &o)
    });

    report.case("cli/read/author-and-lines-in-readable-page", || {
        let g = tine.graph(&[
            ("logseq/config.edn", "{:file/name-format :triple-lowbar}\n"),
            ("pages/P.md", "- TODO a\n  tine.author:: claude\n\t- b\n\t  more\n"),
        ]);
        let o = g.ok(&["page", "show", "P"])?;
        let lines: Vec<&str> = o.stdout.lines().collect();
        let ok = lines.len() >= 5
            && lines[0] == "# P"
            && lines[1].starts_with("id pages/P.md rev ")
            && lines[2].starts_with("1~")
            && lines[2].contains(" [tine.author:: claude] TODO a")
            && lines.iter().any(|l| l.starts_with("  1.1~") && l.ends_with(" b"))
            && lines.iter().any(|l| l.starts_with(' ') && l.trim() == "more");
        if ok {
            Ok(())
        } else {
            Err(o.wrong("chapter 16: `# NAME`, `id FILE rev REV`, `POS~FP [tine.author:: NAME] first line`, two spaces per level, further lines under the text"))
        }
    });

    report.case("cli/read/several-pages-one-missing", || {
        let g = tine.copy("cli/graph");
        let before = g.tree();
        let names = ["page", "show", "Shed", "Nothing here", "Proof", "Nor here"];
        let single = |name| g.ok(&["page", "show", name]).map(|o| o.stdout);
        let both = format!("{}\n{}", single("Shed")?, single("Proof")?);
        let o = g.run(&names).exit(3)?;
        same("the pages, each as if read alone", both.as_str(), o.stdout.as_str())?;
        let told: Vec<&str> = o.stderr.lines().collect();
        let tells = |line: &str, name: &str| line.starts_with("tine: not-found:") && line.contains(name);
        if told.len() != 2 || !tells(told[0], "Nothing here") || !tells(told[1], "Nor here") {
            return Err(o.wrong("wanted one line of failure for each missing page"));
        }
        let mut as_data = vec!["--json"];
        as_data.extend(names);
        let o = g.run(&as_data).exit(3)?;
        let v: Value = serde_json::from_str(&o.stdout).map_err(|e| o.wrong(format!("not JSON: {e}")))?;
        if v["schema"] != "tine.cli/1" || !o.stderr.is_empty() {
            return Err(o.wrong("wanted the one line of data alone, on standard output"));
        }
        for (at, name) in names[2..].iter().enumerate() {
            let page = &v["pages"][at];
            same("asked", &Value::from(*name), &page["asked"])?;
            if at % 2 == 0 {
                let mut alone = g.json(&["page", "show", name])?;
                let fields = alone.as_object_mut().ok_or("no object")?;
                fields.retain(|field, _| field != "schema" && field != "kind");
                fields.insert("asked".into(), Value::from(*name));
                same("a page, as if read alone", &alone, page)?;
            } else {
                same("code", "not-found", page["error"]["code"].as_str().unwrap_or("?"))?;
            }
        }
        unchanged(&g, &before, &o)
    });

    for (name, arg, back) in [
        ("today", "today", 0),
        ("yesterday", "yesterday", -1),
        ("no-date", "", 0),
        ("offset", "--journal=-7d", -7),
        ("title", "<TITLE>", -1),
        ("file-name", "<FILE>", -1),
    ] {
        report.case(format!("cli/journal/{name}"), || {
            let (g, today) = around_today(tine);
            let day = today + back;
            let arg = arg.replace("<TITLE>", &dates::title(day)).replace("<FILE>", &dates::iso(day, '_'));
            let mut args = vec!["journal"];
            if !arg.is_empty() {
                args.push(&arg);
            }
            let v = g.json(&args)?;
            if dates::today() != today {
                return Err(Fail::Skip("midnight passed".into()));
            }
            same("journal file", journal_file(day).as_str(), v["id"].as_str().unwrap_or("?"))
        });
    }

    report.case("cli/search/limits", || {
        let g = tine.copy("cli/graph");
        let v = g.json(&["search", "same", "--blocks", "1", "--pages", "0"])?;
        let hits = v["hits"].as_array().cloned().unwrap_or_default();
        same("hits with --blocks 1", 1, hits.len())?;
        same("entity", "block", hits[0]["entity"].as_str().unwrap_or("?"))?;
        same("has_more.blocks, two blocks say `same`", &Value::Bool(true), &v["has_more"]["blocks"])?;
        let v = g.json(&["search", "Shed", "--blocks", "0"])?;
        let hits = v["hits"].as_array().cloned().unwrap_or_default();
        if hits.is_empty() || hits.iter().any(|h| h["entity"] != "page") {
            return Err(format!("`search Shed --blocks 0` should give pages only: {v}").into());
        }
        // An answer cut short says so in the readable text too: it is longer than the one block it shows.
        let o = g.ok(&["search", "same", "--blocks", "1", "--pages", "0"])?;
        if o.stdout.lines().count() + o.stderr.lines().count() < 2 {
            return Err(o.wrong("the text should say that there is more"));
        }
        Ok(())
    });

    report.case("cli/status/nothing-runs", || {
        let g = tine.copy("cli/graph");
        let o = g.run(&["status"]);
        // The specification does not say what `status` answers then; only that it must not break or write.
        if ![0, 3, 5].contains(&o.code) {
            return Err(o.wrong("wanted exit 0, 3 or 5"));
        }
        Ok(())
    });

    report.case("cli/serve/start-use-stop", || {
        let g = tine.copy("cli/graph");
        let graph = g.path.to_string_lossy().into_owned();
        let direct = g.json(&["page", "show", "Proof"])?;
        let mut server = g.start(&["serve", &graph])?;
        let started = std::time::Instant::now();
        let status = loop {
            let o = g.run(&["--json", "status"]);
            let v = if o.code == 0 { o.json()? } else { Value::Null };
            if v["owner"] == "serve" {
                break v;
            }
            if started.elapsed().as_secs() > 10 {
                return Err(o.wrong("after `serve`, status should name the owner `serve`"));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        };
        kind(&status, "status", "owner:s graph:s version:s state:? unsaved:n")?;
        same(
            "page read through the server",
            direct["text"].clone(),
            g.json(&["page", "show", "Proof"])?["text"].clone(),
        )?;
        g.ok(&["add", "through the server", "--page", "Proof", "--no-author"])?;
        let file = g.read("pages/Proof.md").unwrap_or_default();
        if !String::from_utf8_lossy(&file).ends_with("- through the server\n") {
            return Err("`add` succeeded, but the file does not hold the block".into());
        }
        g.ok(&["serve", &graph, "--stop"])?;
        if !server.ended(std::time::Duration::from_secs(10)) {
            return Err("`serve --stop` succeeded, but the server still runs after 10 s".into());
        }
        Ok(())
    });

    report.case("cli/current-page/json-without-a-window", || {
        let g = tine.copy("cli/graph");
        let o = g.run(&["--json", "page", "current"]).exit(3)?;
        if !(o.stdout.contains("tine.cli/1") || o.stderr.contains("tine.cli/1")) {
            return Err(o.wrong("--json: wanted a line with \"schema\":\"tine.cli/1\""));
        }
        Ok(())
    });

    for (name, args, code) in [
        ("missing-block", vec!["block", "show", "6a3f0c1e-0999-4c2b-9d5a-7e10b2c40999"], 3),
        ("missing-journal", vec!["journal", "1999-01-01"], 3),
        ("missing-ref", vec!["ref", "6a3f0c1e-0999-4c2b-9d5a-7e10b2c40999"], 3),
    ] {
        report.case(format!("cli/exit/{name}"), || {
            let g = tine.copy("cli/graph");
            g.refused(&args, code, "tine: not-found:").map(|_| ())
        });
    }

    for (name, args) in [
        ("no-arguments-to-add", vec!["add"]),
        ("add-nowhere", vec!["add", "x"]),
        ("add-two-places", vec!["add", "x", "--page", "Proof", "--journal"]),
        ("blank-author", vec!["add", "x", "--page", "Proof", "--author", "  "]),
        ("unknown-option", vec!["pages", "--frobnicate"]),
        ("page-rename-with-rev", vec!["page", "rename", "Proof", "Other", "--rev", "0000000000000000"]),
        ("export-query-without-what", vec!["export", "query", ".", "--name", "q"]),
        ("export-query-without-name", vec!["export", "query", ".", "--query", "(task TODO)"]),
    ] {
        report.case(format!("cli/exit/usage-{name}"), || {
            let g = tine.copy("cli/graph");
            g.refused(&args, 2, "tine: bad-args:").map(|_| ())
        });
    }

    report.case("cli/exit/json-failure-shape", || {
        let g = tine.copy("cli/graph");
        let o = g.run(&["--json", "edit", ID, "ONE", "--rev", "0000000000000000"]).exit(6)?;
        let v = o.json()?;
        shape(&v["error"], "code:s message:s detail:o").map_err(|e| o.wrong(e))?;
        same("code", "stale", v["error"]["code"].as_str().unwrap_or("?"))?;
        same("admitted (nothing changed)", &Value::Bool(false), &v["error"]["detail"]["admitted"])?;
        if !o.stdout.is_empty() {
            return Err(o.wrong("a failure prints nothing on standard output"));
        }
        Ok(())
    });

    for (name, how) in [("--graph", 0), ("TINE_GRAPH", 1), ("folder-around", 2), ("-g-over-TINE_GRAPH", 3)] {
        report.case(format!("cli/graph-choice/{name}"), || {
            let g = tine.copy("cli/graph");
            let path = g.path.to_string_lossy().into_owned();
            let env = [("TINE_GRAPH", path.as_str())];
            let wrong = [("TINE_GRAPH", "/nowhere")];
            let o = match how {
                0 => g.run_how(
                    &["--graph", &path, "page", "show", "Proof"],
                    How { no_graph: true, cwd: Some(".."), ..How::default() },
                ),
                1 => g.run_how(
                    &["page", "show", "Proof"],
                    How { env: &env, no_graph: true, cwd: Some(".."), ..How::default() },
                ),
                2 => g.run_how(&["page", "show", "Proof"], How { cwd: Some("pages"), ..How::default() }),
                _ => g.run_how(&["page", "show", "Proof"], How { env: &wrong, ..How::default() }),
            };
            let o = o.exit(0)?;
            if !o.stdout.starts_with("# Proof\n") {
                return Err(o.wrong("wanted the page Proof"));
            }
            Ok(())
        });
    }

    report.case("cli/graph-choice/none", || {
        let g = tine.graph(&[]);
        let o = g.run_how(&["pages"], How { no_graph: true, ..How::default() });
        if o.code == 0 || !o.stderr.starts_with("tine: ") {
            return Err(o.wrong("no graph is named and none is around: wanted a failure"));
        }
        Ok(())
    });

    report.case("cli/version/three-ways", || {
        let g = tine.graph(&[]);
        let how = || How { no_graph: true, ..How::default() };
        let a = g.run_how(&["--version"], how()).exit(0)?;
        if !a.stdout.chars().any(|c| c.is_ascii_digit()) {
            return Err(a.wrong("no version number"));
        }
        for arg in ["-v", "version"] {
            let b = g.run_how(&[arg], how()).exit(0)?;
            same(&format!("`{arg}` prints what `--version` prints"), &a.stdout, &b.stdout)?;
        }
        Ok(())
    });

    for command in [
        "",
        "open",
        "capture",
        "page",
        "page show",
        "page current",
        "journal",
        "block show",
        "refs",
        "search",
        "query",
        "pages",
        "status",
        "doctor",
        "serve",
        "ref",
        "embed",
        "add",
        "edit",
        "move",
        "delete",
        "prop set",
        "prop remove",
        "page create",
        "page rename",
        "page delete",
        "run begin",
        "run show",
        "run end",
        "run revert",
        "export static",
        "export live",
        "export query",
    ] {
        report.case(format!("cli/help/{}", command.replace(' ', "-")), || {
            let g = tine.graph(&[]);
            let mut args: Vec<&str> = command.split_whitespace().collect();
            args.push("--help");
            let o = g.run_how(&args, How { no_graph: true, ..How::default() }).exit(0)?;
            if o.stdout.trim().is_empty() {
                return Err(o.wrong("no help text"));
            }
            Ok(())
        });
    }
}
