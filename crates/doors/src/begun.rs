//! Which days have been begun with their template on this device (06, N14): kept in the graph's drawer, so that a day that
//! was emptied on purpose stays empty after a restart. It never travels with the graph.
use authority::Running;
use page::Day;
use std::thread;

/// Where it lies in the drawer.
const FILE: &str = "begun";

/// From now on each new day begins with its template. What cannot be read counts as nothing.
pub(crate) fn begins_days(running: &Running) {
    let bytes = running.own().remembered(FILE);
    let begun: Vec<Day> = bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    let (own, told) = (running.own().clone(), running.begins_days(begun));
    thread::spawn(move || {
        for days in told {
            // with a full disk it is as after a crash: what the page says decides
            let _ = own.remember(FILE, &serde_json::to_vec(&days).expect("it is JSON"));
        }
    });
}
