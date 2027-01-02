//! The holder is gone after a wish was accepted and before it could answer; the next one gives the same answer (N3).
#![allow(clippy::disallowed_methods)] // the test puts files where the store finds them
use super::{Call, Role, carry_out};
use crate::answers::Questions;
use crate::arguments::{self, Goal};
use crate::wire::Begun;
use authority::Running;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const ID: &str = "6a3f0c1e-0041-4c2b-9d5a-7e10b2c40041";

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Place {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let place = Place(std::env::temp_dir().join(format!("tine-again-{}-{count}", std::process::id())));
        for folder in ["graph/pages", "graph/journals", "graph/logseq", "drawers"] {
            fs::create_dir_all(place.0.join(folder)).unwrap();
        }
        place
    }
    /// All files of the pages, by their paths.
    fn files(&self) -> BTreeMap<PathBuf, String> {
        let all = ["pages", "journals"].map(|folder| fs::read_dir(self.0.join("graph").join(folder)).unwrap());
        let paths = all.into_iter().flatten().map(|entry| entry.unwrap().path());
        paths.map(|path| (path.clone(), fs::read_to_string(path).unwrap())).collect()
    }
    /// `A/1~MARK` with the mark that a read prints.
    fn with_mark(&self, word: &str) -> String {
        let Some(name) = word.strip_suffix("MARK") else { return word.into() };
        let (read, _) = self.answers(&["page", "show", &name[..1]], None);
        let place = &name[2..];
        let line = read.lines().map(str::trim).find(|line| line.starts_with(place)).unwrap();
        format!("{}/{}", &name[..1], line.split(' ').next().unwrap())
    }
    fn asks(&self, line: &[&str]) -> (PathBuf, Call) {
        let graph = self.0.join("graph");
        let of_graph = ["-g", graph.to_str().unwrap()];
        let words = of_graph.iter().chain(line).map(|word| word.to_string());
        let Ok(Goal::Command(call)) = arguments::read(words.collect()).map(|called| called.goal) else {
            panic!("{line:?}")
        };
        (graph, call)
    }
    /// A program that a test beside this one starts holds all locks of this process too, until it runs.
    fn opens(&self, graph: &Path) -> Running {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match Running::open(graph, &self.0.join("drawers"), false) {
                Err(authority::NotOpened::HeldBy(_)) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                opened => return opened.unwrap(),
            }
        }
    }
    /// Another holder takes the graph, answers this and is gone; also what the caller has then.
    fn answers(&self, line: &[&str], again: Option<Begun>) -> (String, Option<Begun>) {
        let (graph, call) = self.asks(line);
        let running = self.opens(&graph);
        let mut kept = None;
        let questions = Arc::new(Questions::of(&running));
        let answer = carry_out(&graph, &running, questions, Role::Serve, call, again, &mut |now| kept = Some(now));
        let answer = match answer.expect("it has the graph") {
            Ok(printed) => format!("{}{}{}", printed.out, printed.err, printed.exit),
            Err(failure) => panic!("{line:?}: {}", failure.as_text()),
        };
        running.close(Duration::ZERO);
        (answer, kept)
    }
}

/// On a graph of these files; as text and as data, side by side, as each is mostly waiting for the drive.
fn is_the_same_again(files: &[(&str, &str)], line: &[&str]) {
    std::thread::scope(|scope| {
        scope.spawn(|| with_options(files, line, &[]));
        scope.spawn(|| with_options(files, line, &["--json"]));
    });
}

fn with_options(files: &[(&str, &str)], line: &[&str], options: &[&str]) {
    let place = Place::new();
    for (file, text) in files {
        fs::write(place.0.join("graph").join(file), text.replace("ID", ID)).unwrap();
    }
    let line: Vec<String> = line.iter().map(|word| place.with_mark(&word.replace("ID", ID))).collect();
    let line: Vec<&str> = line.iter().map(String::as_str).chain(options.iter().copied()).collect();
    let (answer, begun) = place.answers(&line, None);
    let then = place.files();
    let (again, anew) = place.answers(&line, Some(begun.expect("it makes a wish")));
    assert_eq!(again, answer, "{line:?}");
    assert!(anew.is_none() && place.files() == then, "{line:?} was done twice");
}

const A: (&str, &str) = ("pages/A.md", "- one\n  id:: ID\n\t- under\n- two\n- two\n");
const REFERS: (&str, &str) = ("pages/B.md", "- see ((ID)) and [[A]]\n");

#[test]
fn what_goes() {
    is_the_same_again(&[A, REFERS], &["page", "delete", "A", "--yes"]);
    is_the_same_again(&[A, REFERS], &["delete", "ID", "--overwrite", "--yes"]);
    is_the_same_again(&[A], &["page", "create", "New"]);
}

#[test]
fn what_is_written() {
    is_the_same_again(&[A], &["add", "- two\n\t- two\n- three", "--page", "A"]);
    is_the_same_again(&[A], &["add", "two", "--before", "ID", "--no-author"]);
    is_the_same_again(&[A], &["add", "two", "--under", "ID"]);
    is_the_same_again(&[], &["add", "icon:: x\n\n- first", "--page", "New"]);
    is_the_same_again(&[A], &["edit", "ID", "two\nmore", "--overwrite"]);
    is_the_same_again(&[A, REFERS], &["move", "ID", "--under", "B/1~MARK"]);
}

#[test]
fn ids_and_properties() {
    is_the_same_again(&[A], &["ref", "A/1.1~MARK"]);
    is_the_same_again(&[A], &["embed", "A/1.1~MARK"]);
    is_the_same_again(&[A], &["prop", "set", "ID", "status", "x"]);
    is_the_same_again(&[A], &["prop", "set", "ID", "deadline", "2026-12-31"]);
    is_the_same_again(&[A], &["prop", "set", "--page", "A", "status", "x"]);
    is_the_same_again(&[("pages/A.md", "- icon:: x\n- a\n")], &["prop", "set", "--page", "A", "icon", "y"]);
    is_the_same_again(&[("pages/A.md", "- a\n  status:: x\n  id:: ID\n")], &["prop", "remove", "ID", "status"]);
}

#[test]
fn a_name() {
    let under = ("pages/A___sub.md", "- about [[A]]\n");
    let had = ("pages/C.md", "- [[New]] already\n");
    is_the_same_again(&[A, REFERS, under], &["page", "rename", "A", "New"]);
    is_the_same_again(&[A, REFERS, under, had], &["page", "rename", "A", "New", "--yes"]);
}

/// The graph goes to the next holder while a command is at work, in every moment of it: whoever says that it was not done is
/// right, and nobody says it only because the graph is gone.
#[test]
fn let_go_in_the_middle() {
    for later in (0..40).map(|n| Duration::from_micros(n * n * 10)) {
        let place = Place::new();
        fs::write(place.0.join("graph/pages/A.md"), "- one\n").unwrap();
        let line = ["add", "two", "--page", "A", "--no-author"];
        let (graph, call) = place.asks(&line);
        let running = place.opens(&graph);
        let questions = Arc::new(Questions::of(&running));
        let (mut begun, mut gone) = (None, None);
        let answer = carry_out(&graph, &running, questions, Role::Serve, call, None, &mut |now| {
            begun = Some(now);
            let running = running.clone();
            gone = Some(std::thread::spawn(move || {
                std::thread::sleep(later);
                running.close(Duration::ZERO);
            }));
        });
        gone.expect("it makes a wish").join().unwrap();
        match answer {
            Some(answer) => drop(answer.unwrap_or_else(|failure| panic!("{later:?}: {}", failure.as_text()))),
            None => drop(place.answers(&line, begun)),
        }
        drop(place.answers(&["page", "show", "A"], None)); // whoever has it last writes what is owed
        assert_eq!(place.files().into_values().collect::<Vec<_>>(), ["- one\n- two\n"], "{later:?}");
    }
}
