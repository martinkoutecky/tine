//! Which of all acts the hands of this world do (`every!` in `crates/acts/tests/each/law.rs`). One that they never do stands
//! below with the reason; a new act is in neither, and this fails until somebody says which. (bin/check --early looks for the
//! names in the text of sim/whole, so that a train needn't find it out; Leave comes by itself with other deeds.)
#![allow(dead_code, unused_imports)] // of the acts' law only the list is needed

#[path = "../../../crates/acts/tests/each/back.rs"]
mod back;
#[path = "../../../crates/acts/tests/each/law.rs"]
mod law;
#[path = "../../../crates/acts/tests/each/small.rs"]
mod small;

use law::EVERY;
use sim_whole::{Case, USUAL};
use std::collections::BTreeSet;

/// What the core alone does; a match in `whole_take.rs` stops who adds one.
const OF_CORE: [&str; 6] = ["Press", "PutBack", "Redo", "Restore", "Set", "Undo"];

const NEVER_DONE: &[(&str, &[&str])] = &[
    (
        "changes lines or letters of blocks that stay, as Tick and Fold do: no other way to the file, and no block goes",
        &[
            "Check",
            "Complete",
            "Correct",
            "Cycle",
            "Filter",
            "Format",
            "GiveId",
            "Instead",
            "KeepSearch",
            "LinkMentions",
            "LinkToDay",
            "MakeTemplate",
            "Nest",
            "Number",
            "PutTitleBack",
            "Refer",
            "Replace",
            "RenameField",
            "Resize",
            "Rewrite",
            "SetAnswerLook",
            "SetCells",
            "SetColour",
            "SetDate",
            "SetDirection",
            "SetHeading",
            "SetIcon",
            "SetLanguage",
            "SetPriority",
            "SetProperty",
            "SetQueryTitle",
            "SetState",
            "Switch",
            "TurnReference",
            "Unsign",
        ],
    ),
    (
        "moves blocks, or makes empty ones, by the same changes as Move, Shift and Enter",
        &["MoveToEnd", "NewBlock", "Sort", "TakeOut"],
    ),
    ("makes a second copy of words, and here each word stands once", &["Duplicate", "Keep"]),
    (
        "splits or joins as Enter and Join do; the words here stand in blocks of one line",
        &["EnterInText", "JoinLines", "SplitLines"],
    ),
    (
        "needs journals, a template or files, and the graph here is two pages",
        &["Attach", "BeginDay", "Carry", "InsertTemplate", "MoveNotes", "RemovePicture"],
    ),
    ("a rename: RenamePage goes the same way; and nobody here writes a title", &["RenameAlias", "Retitle"]),
    ("makes a page, and here nobody asks for a third one", &["ArrangeToday", "CreatePage"]),
    ("files what the box for captures holds; the windows here have no such box", &["Capture"]),
    ("only a command does it, and the one here adds", &["TakeBack"]),
    ("takes letters away, as the hand does here by Type with nothing in their place", &["Erase"]),
    ("changes the settings and no page", &["Set"]),
];

const NAME: &str = "every_act_is_done_here_or_says_why_not";

/// nextest asks a program for its tests, and once more for the ignored ones.
fn main() {
    let asked: Vec<String> = std::env::args().skip(1).collect();
    let is = |word: &str| asked.iter().any(|a| a == word);
    if is("--list") {
        if !is("--ignored") {
            println!("{NAME}: test");
        }
        return;
    }
    let case = Case { by_chance: 12, adds: 1, ..USUAL };
    let mut done: BTreeSet<&str> = BTreeSet::new();
    let every = || EVERY.iter().copied().filter(|name| *name != "OfCore").chain(OF_CORE);
    let excused: Vec<&str> = NEVER_DONE.iter().flat_map(|(_, names)| names.iter().copied()).collect();
    // some are rare, and every change of what is asked of the drive gives each seed another story
    let is_enough = |done: &BTreeSet<&str>| every().all(|name| done.contains(name) || excused.contains(&name));
    for seed in 0..4000 {
        if seed >= 400 && is_enough(&done) {
            break;
        }
        let story = sim_world::story_of(&|sim| case.run(sim), seed);
        let is_in =
            |name: &&str| story.contains(&format!(": {name}({name}")) || story.contains(&format!("OfCore({name}("));
        done.extend(every().filter(is_in));
        if story.contains("add c") {
            done.insert("Add");
        }
    }
    let missing: Vec<&str> = every().filter(|name| !done.contains(name) && !excused.contains(name)).collect();
    let needless: Vec<&str> =
        excused.into_iter().filter(|name| done.contains(name) || !every().any(|e| e == *name)).collect();
    println!("done: {done:?}");
    assert!(missing.is_empty(), "never done here, and nobody says why: {missing:?}");
    assert!(needless.is_empty(), "said to be never done, but it is, or there is none: {needless:?}");
}
