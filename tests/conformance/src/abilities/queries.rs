//! `queries/`: the cases and the comparing, also used by the command line checks.

use super::{connected, Subject};
use crate::fixtures;
use crate::report::{same, Check, Report};

/// A result block: its page, its first line (without bullet), and the first lines of blocks shown within it.
#[derive(Debug, Clone, Default)]
pub struct Result {
    pub page: String,
    pub block: String,
    pub inside: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Answer {
    /// In their order.
    pub blocks: Vec<Result>,
    pub pages: Vec<String>,
    /// The reason, when the query does not run.
    pub refused: Option<String>,
    /// The conditions marked as not run.
    pub ignored: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Query {
    pub query: String,
    pub current_page: Option<String>,
    /// As wanted. For a sample, `blocks` are those to choose from.
    pub answer: Answer,
    /// So many of `blocks`, chosen at random.
    pub sample: Option<usize>,
}

pub mod examples {
    use super::*;
    use crate::fixtures::Get;

    pub const TODAY: &str = "2026-12-10";
    const KNOWN: [&str; 9] =
        ["query", "blocks", "pages", "refused_naming", "ignored", "any_of", "how_many", "current_page", "note"];

    /// Every case of the three files, named.
    pub fn all() -> Vec<(String, Query)> {
        let mut all = Vec::new();
        for file in ["simple", "advanced", "tine"] {
            let data = fixtures::json(&format!("queries/{file}.json"));
            assert_eq!(data.s("today"), TODAY);
            for (i, case) in data.a("cases").iter().enumerate() {
                for k in case.as_object().unwrap().keys() {
                    assert!(KNOWN.contains(&k.as_str()), "queries/{file}.json: unknown key {k:?}");
                }
                let blocks = case["blocks"].as_array().or(case["any_of"].as_array());
                let answer = Answer {
                    blocks: blocks
                        .into_iter()
                        .flatten()
                        .map(|b| super::Result {
                            page: b.s("page").into(),
                            block: b.s("block").into(),
                            inside: b.get("inside").map(Get::strings).unwrap_or_default(),
                        })
                        .collect(),
                    pages: case.get("pages").map(Get::strings).unwrap_or_default(),
                    refused: case["refused_naming"].as_str().map(String::from),
                    ignored: case.get("ignored").map(Get::strings).unwrap_or_default(),
                };
                let query = Query {
                    query: case.s("query").into(),
                    current_page: case["current_page"].as_str().map(String::from),
                    answer,
                    sample: case["how_many"].as_u64().map(|n| n as usize),
                };
                let short: String =
                    query.query.lines().map(str::trim).collect::<Vec<_>>().join(" ").chars().take(60).collect();
                all.push((format!("queries/{file}/{}-{short}", i + 1), query));
            }
        }
        all
    }
}

fn names(r: &[Result]) -> Vec<String> {
    r.iter().map(|b| format!("{} | {}", b.page, b.block)).collect()
}

pub fn compare(q: &Query, given: &Answer) -> Check {
    let wanted = &q.answer;
    match (&wanted.refused, &given.refused) {
        (Some(part), Some(reason)) => {
            if !reason.contains(part.as_str()) {
                return Err(format!("the reason should name {part:?}: {reason:?}").into());
            }
        }
        (Some(part), None) => {
            return Err(format!("the query should be refused, naming {part:?}; given {:?}", names(&given.blocks)).into())
        }
        (None, Some(reason)) => return Err(format!("the query should run; refused: {reason:?}").into()),
        (None, None) => {}
    }
    if let Some(n) = q.sample {
        let from = names(&wanted.blocks);
        let mut chosen = names(&given.blocks);
        chosen.sort();
        chosen.dedup();
        if chosen.len() != n || given.blocks.len() != n || chosen.iter().any(|c| !from.contains(c)) {
            return Err(format!("wanted {n} of {from:?}; given {:?}", names(&given.blocks)).into());
        }
        return Ok(());
    }
    same("blocks, in order (page | first line)", names(&wanted.blocks), names(&given.blocks))?;
    for (w, g) in wanted.blocks.iter().zip(&given.blocks) {
        if let Some(missing) = w.inside.iter().find(|i| !g.inside.contains(i)) {
            return Err(format!("{missing:?} should show within {:?}; within it are {:?}", w.block, g.inside).into());
        }
    }
    let sorted = |p: &[String]| {
        let mut p = p.to_vec();
        p.sort();
        p
    };
    same("pages (any order)", sorted(&wanted.pages), sorted(&given.pages))?;
    for part in &wanted.ignored {
        if !given.ignored.iter().any(|i| i.contains(part.as_str())) {
            return Err(format!("{part:?} should be marked as not run; marked: {:?}", given.ignored).into());
        }
    }
    if wanted.ignored.is_empty() && wanted.refused.is_none() && !given.ignored.is_empty() {
        return Err(format!("nothing should be marked as not run: {:?}", given.ignored).into());
    }
    Ok(())
}

pub fn run(s: &mut dyn Subject, report: &mut Report) {
    let graph = fixtures::dir().join("queries/graph");
    for (name, q) in examples::all() {
        report.case(name, || {
            let answer = connected(s.query(&graph, examples::TODAY, q.current_page.as_deref(), &q.query), "query")?;
            compare(&q, &answer)
        });
    }
}
