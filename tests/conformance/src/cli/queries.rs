//! `queries/` through `tine query`. The command takes today from the clock, so the graph, the query and the
//! wanted answer are all moved from the examples' today to the real one.

use super::harness::{Graph, Tine};
use crate::abilities::queries::{compare, examples, Answer, Query, Result as Found};
use crate::dates;
use crate::report::{Check, Fail, Report};

fn graph<'a>(tine: &'a Tine, delta: i64, home: Option<&str>) -> Graph<'a> {
    let g = tine.copy("queries/graph");
    let all = g.tree();
    // first all go: a day may be moved to where another one stood
    all.keys().for_each(|path| std::fs::remove_file(g.path.join(path)).unwrap());
    for (path, content) in all {
        let moved = dates::shift(&path, delta);
        let mut text = dates::shift(&String::from_utf8(content).expect("UTF-8"), delta);
        if let (Some(home), "logseq/config.edn") = (home, path.as_str()) {
            text = text.replacen('{', &format!("{{:default-home {{:page {home:?}}}\n "), 1);
        }
        g.write(&moved, text.as_bytes());
    }
    g
}

fn move_query(q: &Query, delta: i64) -> Query {
    let s = |t: &str| dates::shift(t, delta);
    let found =
        |f: &Found| Found { page: s(&f.page), block: s(&f.block), inside: f.inside.iter().map(|i| s(i)).collect() };
    Query {
        query: s(&q.query),
        current_page: q.current_page.clone(),
        answer: Answer {
            blocks: q.answer.blocks.iter().map(found).collect(),
            pages: q.answer.pages.iter().map(|p| s(p)).collect(),
            refused: q.answer.refused.clone(),
            ignored: q.answer.ignored.iter().map(|i| s(i)).collect(),
        },
        sample: q.sample,
    }
}

/// What the command takes: the text between the braces, with `--tql` for Tine's own language.
pub fn arguments(query: &str) -> Vec<&str> {
    let inner = |open: &str| query.strip_prefix(open).and_then(|q| q.strip_suffix("}}"));
    if let Some(q) = inner("{{query ") {
        vec!["query", q]
    } else if let Some(q) = inner("{{tine-query ") {
        vec!["query", q, "--tql"]
    } else {
        vec!["query", query]
    }
}

fn one(tine: &Tine, q: &Query) -> Check {
    if q.current_page.is_some() && !q.query.contains(":current-page") {
        return Err(Fail::Skip("no command has a current page for `<% current page %>`".into()));
    }
    let today = dates::today();
    let delta = today - dates::parse_iso(examples::TODAY);
    let q = move_query(q, delta);
    let g = graph(tine, delta, q.current_page.as_deref());
    let before = g.tree();
    let args = arguments(&q.query);
    let mut json_args = vec!["--json"];
    json_args.extend(&args);
    let o = g.run(&json_args);
    g.only_changed(&before, &[]).map_err(|e| o.wrong(e))?;
    if today != dates::today() {
        return Err(Fail::Skip("midnight passed".into()));
    }
    let answer = if o.code != 0 {
        // Refused: no results, and the reason names the part.
        if q.answer.refused.is_none() {
            return Err(o.wrong("the query should run"));
        }
        Answer { refused: Some(o.stderr.clone()), ..Answer::default() }
    } else {
        let v = o.json()?;
        let mut answer = Answer::default();
        for group in v["groups"].as_array().into_iter().flatten() {
            let page = group["page"].as_str().unwrap_or("?");
            for b in group["blocks"].as_array().into_iter().flatten() {
                let first =
                    |b: &serde_json::Value| b["raw"].as_str().unwrap_or("?").lines().next().unwrap_or("").to_string();
                let inside = b["children"].as_array().into_iter().flatten().map(first).collect();
                answer.blocks.push(Found { page: page.into(), block: first(b), inside });
            }
        }
        for p in v["pages"].as_array().into_iter().flatten() {
            answer.pages.push(p["name"].as_str().unwrap_or("?").into());
        }
        let notes: Vec<String> = v["diagnostics"].as_array().into_iter().flatten().map(|d| d.to_string()).collect();
        if q.answer.refused.is_some() && answer.blocks.is_empty() && answer.pages.is_empty() && !notes.is_empty() {
            answer.refused = Some(notes.join(" "));
        } else {
            answer.ignored = notes;
        }
        answer
    };
    compare(&q, &answer).map_err(|e| match e {
        Fail::Wrong(s) => o.wrong(s),
        skip => skip,
    })?;
    if !q.answer.ignored.is_empty() {
        // Incomplete answers say so in the readable text too.
        let o = g.ok(&args)?;
        let said = format!("{}{}", o.stdout, o.stderr);
        if !q.answer.ignored.iter().all(|part| said.contains(part.as_str())) {
            return Err(o.wrong("the readable answer does not say which condition was left out"));
        }
    }
    Ok(())
}

pub fn run(tine: &Tine, report: &mut Report) {
    for (name, q) in examples::all() {
        report.case(format!("cli/{name}"), || one(tine, &q));
    }
}
