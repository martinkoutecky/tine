//! What the program was called with (spec/16). Nothing here looks at a graph.
use crate::commands::given::{Agent, Given, Words, run, variable};
use crate::commands::{ALL, Call, Entry, InRun};
use crate::links::is_tine_link;
use crate::places::{PROGRAM, VERSION};
use crate::{Show, Wants};
use std::env;
use std::path::PathBuf;

pub(crate) struct Called {
    pub graph: PathBuf,
    pub goal: Goal,
}

pub(crate) enum Goal {
    /// The app, on the graph that was used last.
    Start {
        debug: bool,
        wants: Wants,
    },
    Open {
        debug: bool,
        wants: Wants,
    },
    Serve,
    /// `tine serve` on this graph is to end.
    Stop,
    Command(Call),
    /// Only this is to be printed.
    Text(String),
}

/// Above and below the commands of the list; `{tine}` stands for `PROGRAM`.
const STARTS: &[(&str, &str)] = &[
    ("", "open the graph that was used last"),
    ("FOLDER", "open a graph; also: {tine} open FOLDER [--page NAME]"),
    ("tine://…", "go where this link leads: a graph, a page, a block, today, a search, the capture box"),
    ("capture", "open the quick capture box on the graph that was used last, or on GRAPH if it is named"),
    ("serve [GRAPH] [--stop]", "keep the command line ready on a graph while Tine is closed; --stop: end that"),
];
const NOTES: &str = "\
A block is named PAGE/POS~FP as a read prints it, or by its id. The graph: -g GRAPH, else TINE_GRAPH, else the one you stand in.
--rev REV: only if the page is still as it was read. --json: the answer as data.
On writes, but not on page rename: --run ID (or TINE_RUN). --author NAME (or TINE_AUTHOR, else agent) or --no-author: whose
blocks are new.
";
/// The answer as data.
pub(crate) const AS_DATA: &str = "--json";
/// The options that go with every command and have a value.
const WITH_VALUE: [&str; 4] = ["--graph", "-g", "--run", "--author"];

pub(crate) fn read(arguments: Vec<String>) -> Result<Called, String> {
    let of_commands = ALL.iter().flat_map(|entry| (entry.with_value)());
    let with_value = WITH_VALUE.iter().map(|name| (*name).to_owned()).chain(of_commands).collect();
    let mut words = Words::new(arguments, with_value);
    let as_data = words.flag(&[AS_DATA]);
    words.flag(&["--automation"]); // WebKitWebDriver appends it to the program that it starts (perf/run.py)
    words.graph = words.value(&["--graph", "-g"])?;
    if words.flag(&["--help", "-h"]) {
        return Ok(text(help()));
    }
    let debug = words.flag(&["--debug"]) || env::var_os("TINE_DEBUG").is_some_and(|v| v == "1");
    let first = words.next();
    let (graph, goal) = match first.as_deref() {
        Some("--version" | "-v" | "version") => return Ok(text(format!("{PROGRAM} {VERSION}\n"))),
        Some("open") => {
            let folder = words.next().or(words.graph.take());
            let show = words.value(&["--page"])?.map(Show::Page);
            (
                folder.map(PathBuf::from).ok_or("which graph? Name its folder.")?,
                Goal::Open { debug, wants: Wants::Window(show) },
            )
        }
        Some("capture" | "--capture") => {
            let folder = words.next().or(words.graph.take());
            match folder.or_else(|| variable("TINE_GRAPH")) {
                Some(graph) => (graph.into(), Goal::Open { debug, wants: Wants::Box }),
                None => (PathBuf::from("."), Goal::Start { debug, wants: Wants::Box }),
            }
        }
        Some("serve") => {
            let goal = if words.flag(&["--stop"]) { Goal::Stop } else { Goal::Serve };
            (graph_around(words.next().or(words.graph.take()))?, goal)
        }
        None => match graph_around(words.graph.take()) {
            Ok(graph) => (graph, Goal::Open { debug, wants: Wants::Window(None) }),
            Err(_) => (PathBuf::from("."), Goal::Start { debug, wants: Wants::Window(None) }),
        },
        Some(word) if is_tine_link(word) => {
            (PathBuf::from("."), Goal::Start { debug, wants: Wants::Link(word.to_owned()) })
        }
        Some(word) => match command(word, &mut words, as_data)? {
            Some(call) => (graph_around(words.graph.take())?, Goal::Command(call)),
            None if words.graph.is_none() && looks_like_a_folder(word) => {
                (word.into(), Goal::Open { debug, wants: Wants::Window(None) })
            }
            None => return Err(format!("there is no command `{word}`; see {PROGRAM} --help")),
        },
    };
    words.end()?;
    let graph = std::path::absolute(graph).map_err(|e| e.to_string())?;
    Ok(Called { graph, goal })
}

fn help() -> String {
    let line = |(call, says): (&str, &str)| format!("{{tine}} {call:<33} {says}\n");
    let starts = STARTS.iter().copied().map(line);
    let commands = ALL.iter().map(|entry| line((entry.call, entry.says)));
    (starts.chain(commands).collect::<String>() + NOTES).replace("{tine}", PROGRAM)
}

fn text(text: String) -> Called {
    Called { graph: PathBuf::new(), goal: Goal::Text(text) }
}

fn looks_like_a_folder(word: &str) -> bool {
    word.contains(['/', '\\', '.']) || PathBuf::from(word).is_dir()
}

/// Its name has one word, or two.
fn command(word: &str, words: &mut Words, as_data: bool) -> Result<Option<Call>, String> {
    let called: Vec<&Entry> = ALL.iter().filter(|entry| entry.name().next() == Some(word)).collect();
    let entry = match called[..] {
        [] => return Ok(None),
        [entry] if entry.name().nth(1).is_none() => entry,
        _ => {
            let names: Vec<&str> = called.iter().filter_map(|entry| entry.name().nth(1)).collect();
            let second = words.need(&format!("{word} {}", names.join(", ")))?;
            let found = called.into_iter().find(|entry| entry.name().nth(1) == Some(&second));
            found.ok_or_else(|| format!("there is no command `{word} {second}`"))?
        }
    };
    let mut beside = words.clone(); // who commands goes with new blocks and with the entry in Git
    let command = (entry.given)(words)?;
    if !entry.may_be_in_run {
        return Ok(Some(Call { command, run: None, as_data }));
    }
    words.value(&["--author"])?;
    words.flag(&["--no-author"]);
    let run = run(words)?.map(|run| Ok::<_, String>(InRun { run, agent: Agent::read("", "", &mut beside)?.0 }));
    Ok(Some(Call { command, run: run.transpose()?, as_data }))
}

fn graph_around(named: Option<String>) -> Result<PathBuf, String> {
    if let Some(graph) = named.or_else(|| variable("TINE_GRAPH")) {
        return Ok(graph.into());
    }
    let here = env::current_dir().map_err(|e| e.to_string())?;
    let found = here.ancestors().find(|folder| folder.join("logseq/config.edn").is_file());
    found.map(PathBuf::from).ok_or("which graph? Say -g GRAPH, set TINE_GRAPH, or stand in its folder.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Command;

    fn goal(line: &[&str]) -> Result<Goal, String> {
        read(["-g", "/g"].iter().chain(line).map(|w| w.to_string()).collect()).map(|c| c.goal)
    }
    fn call(line: &[&str]) -> Call {
        match goal(line) {
            Ok(Goal::Command(call)) => call,
            Ok(_) => panic!("{line:?} is no command"),
            Err(e) => panic!("{line:?}: {e}"),
        }
    }
    /// The command without its name, its fields in their order.
    fn given(line: &[&str]) -> String {
        let said = serde_json::to_string(&call(line).command).unwrap();
        said.split_once(':').unwrap().1.strip_suffix('}').unwrap().replace('"', "'")
    }

    /// Each command, with all that stands by its position and its options; some options exclude each other.
    const LINES: &[(&[&str], &[&[&str]])] = &[
        (&["status"], &[]),
        (&["doctor", "/h"], &[]),
        (&["page", "show", "A", "B"], &[]),
        (&["page", "current"], &[]),
        (&["journal", "yesterday"], &[]),
        (&["journal"], &[&["--journal=-7d"]]),
        (&["block", "show", "A/1"], &[]),
        (&["pages"], &[&["--namespace", "N"]]),
        (&["search", "a b"], &[&["--pages", "5"], &["--blocks=0"]]),
        (&["refs", "x"], &[&["--block"]]),
        (&["query", "(todo now)"], &[&["--tql"]]),
        (&["page", "create", "A"], WRITES),
        (&["page", "rename", "A", "B"], &[&["--yes"], &["--author", "bot"]]),
        (&["page", "delete", "A"], &[&["--yes"], &["--rev", "5"], WRITES[0], WRITES[1]]),
        (&["ref", "A/1"], WRITES),
        (&["embed", "A/1"], WRITES),
        (&["add", "- x"], &[&["--page", "A"], &["--rev", "5"], WRITES[0], WRITES[1]]),
        (&["add", "x"], &[&["--after", "A/1"], &["--no-author"], WRITES[1]]),
        (&["edit", "A/1", "x"], &[&["--rev", "5"], &["--overwrite"], WRITES[0], WRITES[1]]),
        (&["prop", "set", "A/1", "n", "-1"], &[&["--rev", "5"], WRITES[0], WRITES[1]]),
        (&["prop", "set", "n", "v"], &[&["--page", "A"], WRITES[0]]),
        (&["prop", "remove", "n"], &[&["--journal"], &["--rev", "5"], WRITES[0]]),
        (&["move", "A/1"], &[&["--under", "B/1"], &["--rev", "5"], WRITES[0], WRITES[1]]),
        (&["delete", "A/1"], &[&["--force"], &["--overwrite"], &["--rev", "5"], WRITES[0], WRITES[1]]),
        (&["run", "begin"], &[]),
        (&["run", "show", "7"], &[]),
        (&["run", "end", "7"], &[&["-m", "all of it"]]),
        (&["run", "revert", "7"], &[&["--author", "bot"]]),
        (&["export", "static", "/h"], &[&["--output", "/o"], &["--name", "n"], &["--all-pages"], &["--no-comments"]]),
        (
            &["export", "live", "/h"],
            &[
                &["--output", "/o"],
                &["--name", "n"],
                &["--all-pages"],
                &["--no-comments"],
                &["--attachment-limit-mib", "5"],
            ],
        ),
        (&["export", "query", "/h"], &[&["--query", "(todo now)"], &["--name", "n"], &["--force"]]),
        (&["export", "query", "/h", "((6a3f0c1e-9901-4c2b-9d5a-7e10b2c49901))"], &[&["--attachment-limit-mib", "5"]]),
        (&["export", "query", "/h"], &[&["--page", "A"]]),
    ];
    const WRITES: &[&[&str]] = &[&["--author", "bot"], &["--run", "7"]];

    /// Whatever stands between, the page named is the page meant.
    #[test]
    fn an_option_may_stand_anywhere() {
        for entry in ALL {
            let is_here =
                LINES.iter().any(|(plain, _)| entry.name().all(|word| plain[..2.min(plain.len())].contains(&word)));
            assert!(is_here, "{} has no line here", entry.call);
        }
        for (plain, options) in LINES {
            let options = [*options, &[&["--json"][..]]].concat();
            let usual = call(&[*plain, &options.concat()].concat());
            let ways = |line: Vec<&str>| assert_eq!(call(&line), usual, "{line:?}");
            for at in 0..=plain.len() {
                let (before, after) = plain.split_at(at);
                ways([before, &options.concat(), after].concat());
                // each alone, the others behind
                for one in 0..options.len() {
                    let others = [&options[..one], &options[one + 1..]].concat().concat();
                    ways([before, options[one], after, &others].concat());
                }
            }
            for option in options.iter().filter(|option| option.len() == 2) {
                let line: Vec<&str> = [*plain, &options.concat()].concat();
                let as_one = format!("{}={}", option[0], option[1]);
                let at = line.windows(2).position(|two| two == *option).unwrap();
                ways([&line[..at], &[&as_one[..]], &line[at + 2..]].concat());
            }
        }
        for line in [&["page", "delete", "A", "--yes", "--author"][..], &["page", "delete", "A", "--yes=no"]] {
            assert!(goal(line).is_err(), "{line:?}");
        }
    }

    #[test]
    fn a_text_may_begin_like_a_list() {
        assert_eq!(
            given(&["add", "- new", "--page", "a"]),
            "{'author':'agent','rev':null,'to':{'Page':{'Named':'a'}},'text':'- new'}"
        );
        assert!(given(&["add", "--page=a", "--", "--loud"]).ends_with("'text':'--loud'}"));
    }

    #[test]
    fn days_are_named_in_many_ways() {
        assert_eq!(given(&["journal"]), "{'day':{'Day':0}}");
        assert_eq!(given(&["journal", "yesterday"]), "{'day':{'Day':-1}}");
        assert_eq!(given(&["journal", "2026-12-10"]), "{'day':{'Date':{'year':2026,'month':12,'day':10}}}");
        assert_eq!(given(&["journal", "Dec 10th, 2026"]), "{'day':{'Named':'Dec 10th, 2026'}}");
        let add = given(&["add", "x", "--journal=-7d", "--no-author"]);
        assert_eq!(add, "{'author':null,'rev':null,'to':{'Page':{'Day':-7}},'text':'x'}");
    }

    #[test]
    fn how_much_is_wanted() {
        assert_eq!(given(&["search", "a b"]), "{'pages':20,'blocks':50,'text':'a b'}");
        assert_eq!(given(&["search", "--blocks=5", "a b", "--pages", "0"]), "{'pages':0,'blocks':5,'text':'a b'}");
        assert_eq!(given(&["pages", "--namespace", "Shed"]), "{'namespace':'Shed'}");
        assert_eq!(given(&["page", "show", "a", "--", "--b"]), "{'names':['a','--b']}");
        assert_eq!(given(&["query", "q", "--tql"]), "{'language':'Tine','text':'q'}");
    }

    #[test]
    fn a_property_is_of_a_block_or_a_page() {
        let set = |of: &str| format!("{{'rev':null,'of':{of},'name':'Due Date','value':'-1'}}");
        assert_eq!(given(&["prop", "set", "a/1~0", "Due Date", "-1"]), set("{'Block':'a/1~0'}"));
        assert_eq!(given(&["prop", "set", "--page", "a", "Due Date", "-1"]), set("{'Page':{'Named':'a'}}"));
        assert_eq!(given(&["prop", "set", "Due Date", "--journal=-1d", "-1"]), set("{'Page':{'Day':-1}}"));
    }

    #[test]
    fn a_write_may_belong_to_a_run() {
        let agent = |line: &[&str]| call(line).run.map(|InRun { run, agent }| run + " " + &agent);
        assert_eq!(agent(&["add", "x", "--page", "a", "--run", "7"]).unwrap(), "7 agent");
        assert_eq!(agent(&["add", "x", "--page", "a", "--run=7", "--author", "b"]).unwrap(), "7 b");
        assert_eq!(agent(&["add", "x", "--page", "a", "--run=7", "--no-author"]).unwrap(), "7 agent");
        assert_eq!(agent(&["page", "create", "a", "--author=b", "--run", "7"]).unwrap(), "7 b");
        assert_eq!(agent(&["page", "create", "a"]), None);
        // whose name a block carries that is there already is said only by the option itself
        assert!(given(&["edit", "a/1", "x"]).contains("'author':null"));
        assert!(given(&["edit", "a/1", "x", "--author", "b"]).contains("'author':'b'"));
        assert_eq!(given(&["run", "revert", "7", "--author", "b"]), "{'agent':'b','run':'7'}");
        assert_eq!(given(&["run", "end", "7", "-m", " "]), "{'summary':null,'run':'7'}");
    }

    #[test]
    fn the_graph_may_be_named_by_the_command() {
        let called = read(vec!["doctor".into(), "/h".into()]).unwrap_or_else(|e| panic!("{e}"));
        let folder = std::path::absolute("/h").unwrap();
        assert_eq!(called.graph, folder);
        assert!(matches!(called.goal, Goal::Command(Call { command: Command::Doctor(_), .. })));
        let opened = read(vec!["open".into(), "/h".into(), "--page".into(), "Guide".into()]).unwrap();
        assert_eq!(opened.graph, folder);
        assert!(
            matches!(opened.goal, Goal::Open { wants: Wants::Window(Some(Show::Page(ref p))), .. } if p == "Guide")
        );
    }

    #[test]
    fn what_is_not_understood_is_refused() {
        for line in [
            &["frobnicate"][..],
            &["page"],
            &["page", "frobnicate"],
            &["page", "show"],
            &["page", "show", "a", "--frobnicate"],
            &["page", "show", "a", "--run", "7"],
            &["page", "rename", "a"],
            &["page", "rename", "a", "b", "--rev", "0"],
            &["page", "rename", "a", "b", "--run", "7"],
            &["search"],
            &["search", "a", "--pages", "many"],
            &["add", "x"],
            &["add", "x", "--page", "a", "--under", "b"],
            &["add", "x", "--page", "a", "--author", "b", "--no-author"],
            &["edit", "a/1"],
            &["prop", "set", "a/1", "n"],
            &["prop", "remove", "a/1", "n", "x"],
            &["run"],
            &["status", "more"],
        ] {
            assert!(goal(line).is_err(), "{line:?}");
        }
    }
}
