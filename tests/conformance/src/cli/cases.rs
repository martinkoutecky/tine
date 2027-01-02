//! `fixtures/cli/cases.json`, read as its README says. Beyond it: files a case does not name must not change.

use std::collections::HashMap;

use serde_json::Value;

use super::harness::{How, Out, Tine};
use crate::fixtures::{self, Get};
use crate::report::{Check, Fail, Report};

const KNOWN: [&str; 13] = [
    "name",
    "graph",
    "args",
    "exit",
    "stdout",
    "stdout_starts",
    "stderr_starts",
    "json",
    "stderr_json",
    "names_include",
    "files_after",
    "recycled",
    "before",
];

pub fn run(tine: &Tine, report: &mut Report) {
    for case in fixtures::json("cli/cases.json").as_array().unwrap() {
        report.case(format!("cli/cases/{}", case.s("name")), || one(tine, case));
    }
}

fn one(tine: &Tine, case: &Value) -> Check {
    for key in case.as_object().unwrap().keys() {
        if !KNOWN.contains(&key.as_str()) && key != "stdin" {
            panic!("cases.json: the runner does not know {key:?} in {}", case.s("name"));
        }
    }
    let g = tine.copy(&format!("cli/{}", case.s("graph")));
    let mut marks: HashMap<String, String> = HashMap::new();
    for b in case["before"].as_array().into_iter().flatten() {
        let args = b["args"].strings();
        let out = g.ok(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
        // "<FP2> is the mark of block 2 ..."
        let take = b.s("take");
        let name = take.split_whitespace().next().unwrap();
        let after = take.split("of block ").nth(1).expect("`take` names a block");
        let pos: String = after.chars().take_while(char::is_ascii_digit).collect();
        let mark = out
            .stdout
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{pos}~"))?.split_whitespace().next())
            .ok_or_else(|| out.wrong(format!("no line `{pos}~<mark> ...` to take {name} from")))?;
        marks.insert(name.to_string(), mark.to_string());
    }
    let fill = |s: &str| {
        let mut s = s.replace("<GRAPH>", &g.path.to_string_lossy());
        for (k, v) in &marks {
            s = s.replace(k, v);
        }
        s
    };
    let args: Vec<String> = case["args"].strings().iter().map(|a| fill(a)).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let before = g.tree();
    let out = g.run_how(&args, How { stdin: case["stdin"].as_str().unwrap_or(""), ..How::default() });
    let out = out.exit(case["exit"].as_i64().unwrap() as i32)?;

    if let Some(w) = case["stdout"].as_str() {
        if !matches_text(w, &out.stdout, true) {
            return Err(out.wrong(format!("standard output\nwanted: {w:?}")));
        }
    }
    if let Some(w) = case["stdout_starts"].as_str() {
        if !matches_text(w, &out.stdout, false) {
            return Err(out.wrong(format!("standard output should begin {w:?}")));
        }
    }
    if let Some(w) = case["stderr_starts"].as_str() {
        if !out.stderr.starts_with(w) {
            return Err(out.wrong(format!("standard error should begin {w:?}")));
        }
    }
    for key in ["json", "stderr_json"] {
        if let Some(w) = case.get(key) {
            holds(&out, w, &out.json()?)?;
        }
    }
    if let Some(names) = case.get("names_include") {
        let given = out.json()?;
        let listed: Vec<&str> =
            given["pages"].as_array().into_iter().flatten().filter_map(|p| p["name"].as_str()).collect();
        for n in names.strings() {
            if !listed.contains(&n.as_str()) {
                return Err(out.wrong(format!("page {n:?} is not listed")));
            }
        }
    }
    let mut touched = Vec::new();
    for (path, content) in case["files_after"].as_object().into_iter().flatten() {
        g.file_is(path, content.as_str().map(str::as_bytes)).map_err(|e| with(e, &out))?;
        touched.push(path.as_str());
    }
    for r in case["recycled"].as_array().into_iter().flatten() {
        let found = g.tree().iter().any(|(n, c)| {
            n.starts_with("logseq/.recycle/") && n.ends_with(r.s("name_ends")) && c == r.s("content").as_bytes()
        });
        if !found {
            let files: Vec<String> = g.tree().into_keys().filter(|n| n.contains("recycle")).collect();
            return Err(out.wrong(format!(
                "no file logseq/.recycle/*{} with the old content; in the trash: {files:?}",
                r.s("name_ends")
            )));
        }
    }
    g.only_changed(&before, &touched).map_err(|e| out.wrong(e))
}

fn with(e: Fail, out: &Out) -> Fail {
    match e {
        Fail::Wrong(s) => out.wrong(s),
        skip => skip,
    }
}

/// `<REV>` and `<FP>` stand for one word without blanks. The indentation of lines that continue a block is free.
/// `whole`: the texts must end together.
pub fn matches_text(wanted: &str, given: &str, whole: bool) -> bool {
    let w: Vec<&str> = wanted.split('\n').collect();
    let g: Vec<&str> = given.split('\n').collect();
    if g.len() < w.len() || (whole && g.len() != w.len()) {
        return false;
    }
    w.iter().enumerate().all(|(i, w_line)| {
        let prefix = !whole && i == w.len() - 1;
        let g_line = g[i];
        let block = |l: &str| {
            let t = l.trim_start();
            t.split_once('~')
                .is_some_and(|(pos, _)| !pos.is_empty() && pos.chars().all(|c| c.is_ascii_digit() || c == '.'))
        };
        if w_line.starts_with(' ') && !block(w_line) {
            return g_line.starts_with(' ') && matches_line(w_line.trim_start(), g_line.trim_start(), prefix);
        }
        matches_line(w_line, g_line, prefix)
    })
}

fn matches_line(wanted: &str, given: &str, prefix: bool) -> bool {
    let mark = ["<REV>", "<FP>"].iter().filter_map(|m| wanted.find(m).map(|i| (i, m.len()))).min();
    let Some((i, len)) = mark else {
        return if prefix { given.starts_with(wanted) } else { given == wanted };
    };
    let Some(rest) = given.strip_prefix(&wanted[..i]) else { return false };
    let word = rest.find(char::is_whitespace).unwrap_or(rest.len());
    // The word may be followed directly by text of the pattern: try every end.
    (1..=word).filter(|&n| rest.is_char_boundary(n)).any(|n| matches_line(&wanted[i + len..], &rest[n..], prefix))
}

/// The given JSON holds the wanted fields; objects may hold more, lists at least these entries.
fn holds(out: &Out, wanted: &Value, given: &Value) -> Check {
    if subset(wanted, given) {
        Ok(())
    } else {
        Err(out.wrong(format!("the JSON does not hold\nwanted: {wanted}")))
    }
}

pub fn subset(wanted: &Value, given: &Value) -> bool {
    match wanted {
        Value::Object(o) => o.iter().all(|(k, v)| given.get(k).is_some_and(|g| subset(v, g))),
        Value::Array(a) => given.as_array().is_some_and(|g| a.iter().all(|w| g.iter().any(|g| subset(w, g)))),
        v => v == given,
    }
}
