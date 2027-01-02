//! Opening a graph: the drawer and its lock, a new log, what the older ones say (D5), and the lanes.

use crate::desk::{Desk, Moment, Start, loosely};
use crate::drawer::{Drawer, Stage, copy_noted, noted, remembers, to_empty};
use crate::first_copy::{FirstCopy, ForTests, is_needed};
use crate::graph::Graph;
use crate::lanes::{Alarm, First, Hands, LogLane, Shared, moment_of, time_of_day};
use crate::line::OwedLine;
use crate::log::{Logs, Remembered};
use crate::*;
use calls::System;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Error, ErrorKind};
use std::sync::Arc;

/// How large and how many; a simulated world has less of both.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    /// Bytes set aside for one log file (14, M4).
    pub log: usize,
    /// Threads that only read.
    pub readers: usize,
    /// For tests: so much longer between a text lying ready and its getting into the file's place.
    pub save_takes: Duration,
    /// D11: so long after its youngest entry a start still reads a log, and the authority remembers versions (T6, D8). Any
    /// time is right: no text depends on it, only where it comes to stand.
    pub young: Duration,
    /// Bytes that the history may take.
    pub history: u64,
}

impl Sizes {
    pub const USUAL: Sizes = Sizes {
        log: 1 << 20,
        readers: 3,
        save_takes: Duration::ZERO,
        young: Duration::from_secs(600),
        history: 200 << 20,
    };
}

pub(crate) fn open<S: System, M: From<Message> + Send + 'static>(
    system: S,
    place: &Path,
    drawers: &Path,
    may_lack_lock: bool,
    queue: Sender<M>,
    sizes: Sizes,
    first_copy: Option<ForTests>,
) -> Result<(Arc<Shared>, Parts, Own, Opened), NotOpened> {
    let in_drawer = |e: Error| NotOpened::Drawer(e.into());
    let in_graph = |e: Error| NotOpened::Graph(e.into());

    let mut graph = Graph::hold(system.clone(), place).map_err(in_graph)?;
    let drawer = Drawer::open(&graph, drawers, may_lack_lock, &|| first_copy.is_some() && is_needed(place, drawers))?;
    let copying = match first_copy {
        Some(_) => copy_noted(&system, &drawer.folder).map_err(in_drawer)?.map(|note| note.stage),
        None => None,
    };
    graph.mark = drawer.mark.clone();
    let (temps, parts) = graph.temps().map_err(in_graph)?;

    // First the new log's name, so that a writer before sees that it is replaced; then its last words (D1).
    let folder = drawer.folder.join("log");
    let numbers = Logs::numbers(&system, &folder).map_err(in_drawer)?;
    let last = numbers.last().copied().unwrap_or(0);
    let past = Logs::past(&system, &folder).map_err(in_drawer)?;
    let logs = Logs::new(system.clone(), folder.clone(), sizes.log);
    // No number is given twice, also not if a process before could not make the log that its numbers are called by.
    let given = [
        last,
        past.last().copied().unwrap_or(0),
        logs.remember(last).map_err(in_drawer)?.highest,
        temps.iter().map(|n| n.log).max().unwrap_or(0),
        graph.highest_in_trash().map_err(in_graph)?,
        drawer.highest_kept().map_err(in_drawer)?,
    ];
    let session = given.into_iter().max().unwrap_or(0) + 1;
    let named = logs.name_first(session);
    let named_at = moment_of(&system);
    if named.as_ref().is_err_and(|e| e.kind() == ErrorKind::AlreadyExists) {
        return Err(NotOpened::HeldBy(None));
    }
    let mut remembered = logs.remember(session - 1).map_err(in_drawer)?;
    let damaged = std::mem::take(&mut remembered.damaged);
    let first = First { number: session, named, last: remembered.current };
    let mut count = 0;
    if drawer.is_unsure {
        only_untouched(&mut remembered, &graph, &drawer, session, &mut count)?;
    }

    graph.session = session;
    if copying != Some(Stage::Notes) {
        graph.settle(&parts, drawer.graph_id.clone());
    }
    // Before the files are listed, so that no change falls between the two.
    let watch = graph.inside.watch(Path::new(""));
    let (is_there, mut files, closed) = match eyes::explore(&graph, "").map_err(in_graph)? {
        eyes::There::Folder { files, closed, .. } => (true, files, closed),
        eyes::There::Nothing | eyes::There::File(_) => (false, vec![], vec![]),
    };

    one_name_each(&mut files, &mut remembered, &graph).map_err(in_graph)?;

    let (now, today) = (moment_of(&system), time_of_day(&system));
    // A clock that was put back makes things young again, never old (D11).
    let age = |at: u64| today.saturating_sub(at);
    let since = |at: u64| now - age(at) as Moment;
    let versions = remembered.versions.into_iter().map(|v| {
        let (path, holds, ours, number, note) = (v.path, v.holds, v.ours, v.number, v.note);
        Version { path, holds, ours, number, note, age: Duration::from_millis(age(v.at)) }
    });
    let mut opened = Opened {
        log: session,
        files: files.clone(),
        owed: vec![],
        versions: versions.collect(),
        gone: vec![],
        answers: remembered.answers,
        without_lock: drawer.without_lock,
        notices: watch.is_ok(),
        young: sizes.young,
        noted: noted(&system, &drawer.folder).map_err(in_drawer)?,
        remembers: remembers(&system, &drawer.folder).map_err(in_drawer)?,
    };

    let start = Start {
        session,
        named_at,
        count,
        files,
        closed,
        owed: remembered.owed.into_iter().map(|line| (since(line.since), line)).map(|(at, line)| (line, at)).collect(),
        last: remembered.last,
        logs: remembered.youngest.into_iter().map(|(number, at)| (number, since(at))).collect(),
        past,
        young: sizes.young,
        asides: remembered.asides,
        moved: remembered.moved,
        emptying: to_empty(&system, &drawer.folder).map_err(in_drawer)?,
        temps,
        lanes: 3 + sizes.readers + usize::from(copying.is_some()),
        copying,
        has_notices: opened.notices,
    };
    opened.gone = if is_there { start.gone() } else { vec![] };
    let post = move |message: Message| drop(queue.send(message.into()));
    if !damaged.is_empty() {
        post(Message::LogDamaged(folder.clone()));
    }
    let shared = Arc::new(Shared::new(Desk::new(start, now, Box::new(post))));
    opened.owed = shared.at_desk(|desk| desk.owed(now));

    let copy = |_| Arc::new(FirstCopy::new(place, &drawer.folder, drawer.backups(), first_copy.unwrap_or_default()));
    let (copy, graph_id) = (copying.map(copy), drawer.graph_id.clone());
    let hands = Hands {
        copy: copy.clone(),
        system: system.clone(),
        graph: Arc::new(graph),
        shared: shared.clone(),
        logs: folder,
        backups: drawer.backups(),
        history: (drawer.folder.join("history"), sizes.history),
        save_takes: sizes.save_takes,
    };
    let (reads, own) = (Parts::of(hands.graph.clone()), drawer.own());
    let lane = LogLane { hands: hands.clone(), logs, drawer, renamed: vec![] };

    let spawn = |name, work: Box<dyn FnOnce() + Send>| {
        let alarm = Alarm(shared.clone());
        system.spawn(name, move |_| {
            let _alarm = alarm;
            work();
        });
    };
    spawn("store: log", Box::new(move || lane.write_log(first)));
    let of_files = hands.clone();
    spawn("store: files", Box::new(move || of_files.write_files()));
    let of_added = hands.clone();
    spawn("store: add", Box::new(move || of_added.add_files()));
    let of_slow = hands.clone();
    spawn("store: slow", Box::new(move || of_slow.take_time(session, &damaged)));
    if let Some(copy) = copy {
        let of_copy = hands.clone();
        spawn("store: copy", Box::new(move || of_copy.copy_first(&copy, &graph_id)));
    }
    let watch = watch.ok().map(Arc::new);
    for _ in 0..sizes.readers {
        let (eyes, watch) = (hands.clone(), watch.clone());
        let look = move || {
            eyes.look();
            // the graph is closed: a thread that listens hears nothing of that
            watch.iter().for_each(|watch| eyes.graph.inside.wake(watch));
        };
        spawn("store: look", Box::new(look));
    }
    if let Some(watch) = watch {
        spawn("store: listen", Box::new(move || hands.listen(&watch)));
    }
    Ok((shared, reads, own, opened))
}

/// N1: it is likely, but not sure, that this is the graph whose drawer it is. Then what is owed goes to the kept texts,
/// and into a file only if that holds exactly what one of its errands began from, or wanted; or if something lies under
/// an errand's number, which bears the mark of this drawer.
fn only_untouched<S: System>(
    remembered: &mut Remembered,
    graph: &Graph<S>,
    drawer: &Drawer<S>,
    session: u32,
    count: &mut u32,
) -> Result<(), NotOpened> {
    let paths: BTreeSet<FilePath> = remembered.owed.iter().map(|o| o.path.clone()).collect();
    for path in paths {
        let of_path = |o: &&OwedLine| o.path == path;
        // Of a deletion, what it was to take into the trash: it may never come there.
        let last = remembered.owed.iter().rfind(of_path).and_then(|o| o.to.clone().or_else(|| o.from.clone()));
        if let Some(text) = last {
            *count += 1;
            let id = KeptId(Number { log: session, count: *count });
            let what = Unplaced { id, belongs_to: path.to_string(), written_as: String::new(), text };
            let kept = drawer.keep(&what, false);
            kept.map_err(|e| NotOpened::Drawer(e.into()))?;
        }
        let there = graph.read_now(path.as_ref()).map_err(|e| NotOpened::Graph(e.into()))?;
        let is_ours = |o: &OwedLine| {
            let aside = if o.to.is_some() { graph.temp(o.number) } else { graph.trash(o.number, &o.path) };
            Ok(o.from == there || o.to == there || graph.read_now(&aside)?.is_some())
        };
        let ours = remembered.owed.iter().filter(of_path).map(is_ours).collect::<Result<Vec<bool>, Error>>();
        if !ours.map_err(|e| NotOpened::Graph(e.into()))?.contains(&true) {
            remembered.owed.retain(|o| o.path != path);
            remembered.last.remove(&path);
        }
    }
    Ok(())
}

/// The folder may spell a page in other capitals by now than the log does. Where both names lead to one file, it is one page
/// (M6): under the log's name as long as something is owed for that, else under the folder's, and its versions with it.
fn one_name_each<S: System>(files: &mut [FilePath], log: &mut Remembered, graph: &Graph<S>) -> Result<(), Error> {
    let listed: BTreeSet<&FilePath> = files.iter().collect();
    let in_log = log.owed.iter().map(|o| &o.path).chain(log.last.keys()).chain(log.versions.iter().map(|v| &v.path));
    let others: BTreeSet<FilePath> = in_log.filter(|path| !listed.contains(path)).cloned().collect();
    if others.is_empty() {
        return Ok(());
    }
    let mut alike: BTreeMap<String, Vec<&mut FilePath>> = BTreeMap::new();
    files.iter_mut().for_each(|path| alike.entry(loosely(path)).or_default().push(path));
    for other in others {
        for path in alike.get_mut(&loosely(&other)).into_iter().flatten() {
            if graph.one_file(path.as_str(), other.as_str())?.is_none() {
                continue;
            }
            let owes = |path: &FilePath| log.owed.iter().any(|o| o.path == *path);
            if owes(path) {
                // Both are the log's: it is just being renamed.
            } else if owes(&other) {
                **path = other.clone();
            } else {
                log.versions.iter_mut().filter(|v| v.path == other).for_each(|v| v.path = path.clone());
                if let Some(last) = log.last.remove(&other) {
                    log.last.entry(path.clone()).or_insert(last);
                }
            }
        }
    }
    Ok(())
}
