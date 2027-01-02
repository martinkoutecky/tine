//! Hidden lines when both write at once: we do one thing in Tine, another program adds one line, one word or one property.
use super::device::Device;

/// A block as Logseq and Tine write it: its first line, what is hidden and seen behind it, its other lines.
#[derive(Clone, Default)]
struct Said {
    title: String,
    own: Vec<String>,
    record: Option<Vec<String>>,
    rest: Vec<String>,
    under: Vec<String>,
}

impl Said {
    fn file(&self) -> String {
        let record = self.record.iter().flat_map(|r| [vec![":LOGBOOK:".into()], r.clone(), vec![":END:".into()]]);
        let lines = self.own.iter().cloned().chain(record.flatten()).chain(self.rest.clone());
        let more: String = lines.map(|l| format!("  {l}\n")).collect();
        let below: String = self.under.iter().map(|u| format!("\t- {u}\n")).collect();
        format!("- {}\n{more}{below}", self.title)
    }
}

const ID: &str = "id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
const FOLD: &str = "collapsed:: true";
const HOURS: &str = "CLOCK: [2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 15:30:05] =>  01:00:00";

type Way = (&'static str, fn(&mut Said));
/// What one does in Tine, and what the other program adds.
const WAYS: [Way; 10] = [
    ("a word behind the last", |b| b.title += " more"),
    ("a word before the first", |b| b.title = b.title.replacen("water", "please water", 1)),
    ("the last word goes", |b| b.title = b.title.rsplit_once(' ').unwrap().0.into()),
    ("fold or unfold", |b| match b.own.iter().position(|o| o == FOLD) {
        Some(i) => drop(b.own.remove(i)),
        None => b.own.push(FOLD.into()),
    }),
    ("an id", |b| {
        if !b.own.iter().any(|o| o == ID) {
            b.own.push(ID.into());
        }
    }),
    ("a property", |b| b.own.push("price:: 5".into())),
    ("a property first", |b| b.own.insert(0, "size:: big".into())),
    ("hours", |b| b.record.get_or_insert_default().insert(0, HOURS.into())),
    ("a line", |b| b.rest.push("a new line".into())),
    ("a block under it", |b| b.under.push("under".into())),
];

/// The lines that are the block's own, in the files of both and in what is joined of them: each as somebody wrote it, and once.
fn faults(ours: &str, his: &str, is: &str) -> Vec<String> {
    const SIGNS: [&str; 4] = ["::", "CLOCK", ":END:", ":LOGBOOK:"];
    let own = |text: &str| -> Vec<String> {
        let lines = text.lines().map(str::trim).filter(|l| SIGNS.iter().any(|s| l.contains(s)));
        lines.map(str::to_owned).collect()
    };
    let (ours, his, is) = (own(ours), own(his), own(is));
    let count = |line: &String, all: &[String]| all.iter().filter(|l| *l == line).count();
    let mut faults = vec![];
    for line in &is {
        match count(line, &ours).max(count(line, &his)) {
            0 => faults.push(format!("nobody wrote {line:?}")),
            most if count(line, &is) > most => faults.push(format!("more than once: {line:?}")),
            _ => {}
        }
    }
    let both = ours.iter().filter(|l| his.contains(l) && !is.contains(l));
    faults.extend(both.map(|line| format!("it is gone: {line:?}")));
    faults
}

#[test]
fn a_line_of_the_blocks_own_stays_one_when_both_write() {
    let mut wrong = vec![];
    for n in 0..32 {
        let has = |bit: u32| n >> bit & 1 == 1;
        let own = [(has(0), ID), (has(1), FOLD), (has(2), "mood:: calm")];
        let base = Said {
            title: "water the figs".into(),
            own: own.into_iter().filter(|o| o.0).map(|o| o.1.to_owned()).collect(),
            record: has(3).then(|| vec!["CLOCK: [2026-07-01 Wed 09:00:00]".to_owned()]),
            rest: if has(4) { vec!["second line".into()] } else { vec![] },
            under: vec![],
        };
        for ((mine, we), (his, he), starts_again) in
            WAYS.iter().flat_map(|a| WAYS.iter().flat_map(move |b| [(a, b, false), (a, b, true)]))
        {
            let (mut ours, mut theirs) = (base.clone(), base.clone());
            we(&mut ours);
            he(&mut theirs);
            let [base, ours, theirs] = [&base, &ours, &theirs].map(Said::file);
            let mut tine = Device::of(1, &base);
            tine.edit(&ours);
            if starts_again {
                tine.starts_again();
            }
            tine.finds(&theirs);
            let is = tine.save();
            let faults = faults(&ours, &theirs, &is);
            if !faults.is_empty() {
                wrong
                    .push(format!("we: {mine}, he: {his}: {faults:?}\n  {base:?}\n  {ours:?}\n  {theirs:?}\n  {is:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} times\n{}", wrong.len(), wrong.join("\n"));
}
