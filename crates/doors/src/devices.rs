//! Do two devices hold the same graph (chapter 12)? One's report is pasted into the other. It comes from outside: nothing in
//! it is ever used as a path.
use crate::windows::ToWindow;
use authority::{Inventory, Running};
use serde::{Deserialize, Serialize};
use std::sync::{Weak, mpsc};
use ts_rs::TS;

const VERSION: u8 = 1;
/// Bytes of a report: some 200,000 files. More than that the window could hardly hand over.
const LIMIT: usize = 16 << 20;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Report {
    version: u8,
    stable: bool,
    files: Vec<(String, String)>,
}

#[derive(Clone, Debug, Serialize, TS)]
pub enum DeviceResult {
    Invalid,
    TooLarge,
    Copy { stable: bool, text: String },
    Differences { here: bool, there: bool, only_here: Vec<String>, only_there: Vec<String>, different: Vec<String> },
}

fn parse(text: &str) -> Option<Report> {
    if !text.trim_start().starts_with('{') {
        // serde would take a list of the same values, too
        return None;
    }
    let mut report: Report = serde_json::from_str(text).ok()?;
    if report.version != VERSION {
        return None;
    }
    let valid = |(name, print): &(String, String)| {
        Inventory::includes(name)
            && print.len() == 32
            && print.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    if !report.files.iter().all(valid) {
        return None;
    }
    if !report.files.is_sorted() {
        report.files.sort_unstable();
    }
    (!report.files.windows(2).any(|w| w[0].0 == w[1].0)).then_some(report)
}

fn compare(local: Inventory, other: Report) -> DeviceResult {
    let (mut only_here, mut only_there, mut different) = (vec![], vec![], vec![]);
    let mut there = other.files.into_iter().peekable();
    for (name, print) in local.files {
        while let Some((path, _)) = there.next_if(|r| r.0 < name) {
            only_there.push(path);
        }
        match there.next_if(|r| r.0 == name) {
            None => only_here.push(name),
            Some((_, was)) if was != print => different.push(name),
            _ => {}
        }
    }
    only_there.extend(there.map(|r| r.0));
    DeviceResult::Differences { here: local.stable, there: other.stable, only_here, only_there, different }
}

/// `None`: nobody waits for it any more, or the graph was let go.
fn answer(graph: &Running, pasted: Option<String>, stop: &dyn Fn() -> bool) -> Option<DeviceResult> {
    if let Some(text) = pasted {
        if text.len() > LIMIT {
            return Some(DeviceResult::TooLarge);
        }
        let Some(other) = parse(&text) else { return Some(DeviceResult::Invalid) };
        return Some(compare(graph.inventory(stop)?, other));
    }
    let Inventory { stable, files } = graph.inventory(stop)?;
    Some(match serde_json::to_string(&Report { version: VERSION, stable, files }) {
        Ok(text) if text.len() <= LIMIT => DeviceResult::Copy { stable, text },
        _ => DeviceResult::TooLarge,
    })
}

pub(crate) fn start(graph: Running, ticket: u64, pasted: Option<String>, live: Weak<()>, to: mpsc::Sender<ToWindow>) {
    std::thread::spawn(move || {
        let stop = || live.strong_count() == 0;
        if let Some(result) = answer(&graph, pasted, &stop) {
            let _ = to.send(ToWindow::DeviceResult { ticket, result });
        }
    });
}
