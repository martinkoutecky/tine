//! What the join did on many pages, told in numbers to the proved rule: `scripts/check-join.sh` runs this and
//! `docs/block-text-model/lean/Check.lean`, which computes each page again and compares.
use super::*;
use std::cell::RefCell;
use std::io::Write;
use tine_base::format::Format;

/// Two texts of three, what the diff of the words chose for each side, and whether the parser refused the result.
struct Words {
    told: Vec<i64>,
    refused: bool,
}

#[derive(Default)]
struct Seen {
    names: HashMap<String, i64>,
    scripts: Vec<Vec<i64>>,
    words: Vec<Words>,
    /// The words went together, and the parser is asked next.
    asked: bool,
    /// The parser refused where the rule has nothing for it: such a page is left out, and counted.
    outside: bool,
    out: Vec<i64>,
}

thread_local!(static SEEN: RefCell<Option<Seen>> = const { RefCell::new(None) });

fn seen(f: impl FnOnce(&mut Seen)) {
    SEEN.with_borrow_mut(|s| {
        if let Some(s) = s {
            f(s);
        }
    });
}

impl Seen {
    fn name(&mut self, word: &str) -> i64 {
        let next = 2 * (self.names.len() as i64 + 1);
        *self.names.entry(word.to_owned()).or_insert(next) + i64::from(!is_word(word))
    }

    fn list(&mut self, words: &[&str], out: &mut Vec<i64>) {
        out.push(words.len() as i64);
        out.extend(words.iter().map(|w| self.name(w)));
    }

    fn block(&mut self, depth: usize, leaf: &Leaf, out: &mut Vec<i64>) {
        let parts = leaf.parts();
        let id = parts.id.as_ref().filter(|_| !leaf.first);
        out.extend([depth as i64, id.map_or(0, |id| self.name(id))]);
        out.push(parts.once.len() as i64);
        for (thing, said) in &parts.once {
            out.extend([self.name(&format!("{thing:?}")), self.name(&said.value)]);
        }
        self.list(&leaf.words(), out);
    }
}

pub(super) fn script(script: &Script) {
    let one = |s: &Step| [s.ins.len() as i64, i64::from(s.now.is_some())];
    seen(|s| s.scripts.push(script.steps.iter().flat_map(one).collect()));
}

/// `kept`: the pairs of equal words of the old text and each new one, with both ends as the last.
pub(super) fn words(texts: [&[&str]; 3], kept: [&[(usize, usize)]; 2], went: bool) {
    seen(|s| {
        let mut told = Vec::new();
        texts.iter().for_each(|t| s.list(t, &mut told));
        for pairs in kept {
            let (mut is, mut at) = (vec![0; 2 * texts[0].len()], 0);
            for (o, n) in &pairs[..pairs.len() - 1] {
                (is[2 * o], is[2 * o + 1], at) = ((n - at) as i64, 1, n + 1);
            }
            told.extend(is);
        }
        let refused = false;
        s.words.push(Words { told, refused });
        s.asked = went;
    });
}

/// Whether the parser reads a block with the changes as one that says them.
pub(super) fn parser(reads: bool) {
    seen(|s| {
        match s.words.last_mut().filter(|_| s.asked) {
            Some(words) => words.refused = !reads,
            None => s.outside |= !reads,
        }
        s.asked = false;
    });
}

pub(super) fn page(org: bool, first: &str, blocks: &[Out]) {
    seen(|s| {
        let mut out = vec![blocks.len() as i64];
        s.block(0, &Leaf::new(first, org, true), &mut out);
        for b in blocks {
            s.block(b.depth, &Leaf::new(&b.raw, org, false), &mut out);
        }
        s.out = out;
    });
}

/// One line for the rule: the pages, what the diff chose, the page that was made. None: the parser refused.
fn told(old: Option<&Document>, mine: &Document, theirs: &Document) -> Option<String> {
    SEEN.set(Some(Seen::default()));
    let joined = join_page(old, mine, theirs);
    let mut s = SEEN.take().unwrap();
    each_word_stands(old, mine, theirs, &joined);
    if s.outside {
        return None;
    }
    let mut line = vec![i64::from(old.is_none())];
    let scripts = if old.is_some() { 2 } else { 1 };
    let mut blocks = 0;
    for page in [old, Some(mine), Some(theirs)].into_iter().flatten() {
        let flat = flat(page, page.org);
        if line.len() == 1 {
            blocks = flat.len();
        }
        line.push(flat.len() as i64);
        let first = page.pre_block.clone().unwrap_or_default();
        s.block(0, &Leaf::new(&first, page.org, true), &mut line);
        flat.iter().for_each(|(d, l)| s.block(*d, l, &mut line));
    }
    let none = vec![0; 2 * blocks];
    for at in 0..scripts {
        line.extend(s.scripts.get(at).unwrap_or(&none));
    }
    for words in &s.words {
        line.push(1 + i64::from(words.refused));
        line.extend(&words.told);
    }
    line.push(0);
    line.extend(&s.out);
    let line: Vec<_> = line.iter().map(i64::to_string).collect();
    Some(line.join(" "))
}

/// Asked of the page itself, not of the rule: each word that one side wrote stands, and no `id::` twice.
fn each_word_stands(old: Option<&Document>, mine: &Document, theirs: &Document, joined: &Joined) {
    let words = |page: &Document| {
        let mut words = HashSet::new();
        let first = page.pre_block.clone().unwrap_or_default();
        let mut all = flat(page, page.org);
        all.push((0, Leaf::new(&first, page.org, true)));
        for (_, leaf) in &all {
            words.extend(
                leaf.words()
                    .into_iter()
                    .filter(|w| is_word(w))
                    .map(str::to_owned),
            );
        }
        words
    };
    let (before, now) = (old.map(words).unwrap_or_default(), words(&joined.document));
    for side in [mine, theirs] {
        let lost: Vec<_> = words(side)
            .difference(&before)
            .filter(|w| !now.contains(*w))
            .cloned()
            .collect();
        assert!(
            lost.is_empty(),
            "{lost:?}\n{old:#?}\n{mine:#?}\n{theirs:#?}\n{:#?}",
            joined.document
        );
    }
    let mut ids = HashSet::new();
    for (_, leaf) in flat(&joined.document, mine.org) {
        if let Some(id) = &leaf.parts().id {
            assert!(
                ids.insert(id.clone()),
                "{id} twice\n{old:#?}\n{mine:#?}\n{theirs:#?}"
            );
        }
    }
    let count = ids_and_blocks(&joined.document);
    assert_eq!((joined.mine.len(), joined.theirs.len()), (count, count));
}

fn ids_and_blocks(page: &Document) -> usize {
    flat(page, page.org).len()
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn to(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn one<'a, T>(&mut self, l: &'a [T]) -> &'a T {
        &l[self.to(l.len())]
    }
}

/// A block to be written: its things that stand once by the names below, and the lines of its text.
#[derive(Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Made {
    depth: usize,
    id: Option<String>,
    once: Vec<(&'static str, String)>,
    text: String,
}

const DATES: [&str; 2] = ["SCHEDULED", "DEADLINE"];

/// The page as a file, read by the real parser.
fn file(first: &Made, blocks: &[Made], org: bool, end: &str) -> Document {
    let mut out = String::new();
    let property = |k: &str, v: &str, first: bool| match (org, first) {
        (true, true) => format!("#+{k}: {v}\n"),
        (true, false) => format!(":{k}: {v}\n"),
        (false, _) => format!("{k}:: {v}\n"),
    };
    first
        .once
        .iter()
        .for_each(|(k, v)| out += &property(k, v, true));
    if !first.text.is_empty() {
        out += &(first.text.clone() + "\n");
    }
    for b in blocks {
        let get = |k: &str| b.once.iter().find(|(key, _)| *key == k).map(|(_, v)| v);
        let state = get("state").map_or(String::new(), |v| format!("{v} "));
        let priority = get("priority").map_or(String::new(), |v| format!("[#{v}] "));
        let mut lines = b.text.split('\n');
        let mut raw = format!("{state}{priority}{}\n", lines.next().unwrap());
        for (k, v) in b.once.iter().filter(|(k, _)| DATES.contains(k)) {
            raw += &format!("{k}: <{v}>\n");
        }
        let own = |k: &&str| !DATES.contains(k) && *k != "state" && *k != "priority";
        let mut properties: Vec<_> = (b.once.iter().filter(|(k, _)| own(k)))
            .map(|(k, v)| property(k, v, false))
            .collect();
        properties.extend(b.id.iter().map(|id| property("id", id, false)));
        if org && !properties.is_empty() {
            raw += &format!(":PROPERTIES:\n{}:END:\n", properties.concat());
        } else {
            raw += &properties.concat();
        }
        lines.for_each(|l| raw += &format!("{l}\n"));
        let (bullet, indent) = if org {
            ("*".repeat(b.depth) + " ", String::new())
        } else {
            let tabs = "\t".repeat(b.depth - 1);
            (tabs.clone() + "- ", tabs + "  ")
        };
        out += &(bullet
            + &raw
                .trim_end_matches('\n')
                .replace('\n', &format!("\n{indent}"))
            + "\n");
    }
    let format = if org { Format::Org } else { Format::Md };
    let page = crate::doc::parse_page(format, &out.replace('\n', end), false).0;
    let read = flat(&page, org);
    assert_eq!(read.len(), blocks.len(), "{out}");
    for ((depth, leaf), made) in read.iter().zip(blocks) {
        let is = (*depth, leaf.parts().once.len(), leaf.parts().id.as_ref());
        assert_eq!(
            is,
            (made.depth, made.once.len(), made.id.as_ref()),
            "{:?} in\n{out}",
            leaf.raw
        );
    }
    page
}

fn block(depth: usize, text: &str) -> Made {
    let text = text.to_owned();
    Made {
        depth,
        text,
        ..Made::default()
    }
}

fn things(list: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    list.iter().map(|(k, v)| (*k, (*v).to_owned())).collect()
}

/// Every old page of up to three blocks of few texts, and what one step makes of it.
fn small() -> Vec<(Vec<Made>, Vec<Vec<Made>>)> {
    let mut olds: Vec<Vec<Made>> = vec![vec![]];
    for _ in 0..3 {
        for page in olds.clone() {
            for depth in 1..=page.last().map_or(1, |b: &Made| b.depth + 1) {
                for text in ["", "a b", "a c", "b"] {
                    olds.push([page.clone(), vec![block(depth, text)]].concat());
                }
            }
        }
    }
    let two = [("state", "TODO"), ("owner", "x")];
    let full = |page: &Vec<Made>| {
        let one = |b: &Made| Made {
            once: things(&two),
            ..b.clone()
        };
        page.iter().map(one).collect::<Vec<_>>()
    };
    let short = olds.iter().filter(|p| (1..3).contains(&p.len()));
    olds.extend(short.map(full).collect::<Vec<_>>());
    olds.sort();
    olds.dedup();
    let near = |page: &[Made]| {
        let mut out = vec![page.to_vec()];
        for at in 0..=page.len() {
            for depth in 1..=at.checked_sub(1).map_or(1, |p| page[p].depth + 1) {
                for (text, id) in [("", None), ("a b", None), ("n", Some("i"))] {
                    let new = Made {
                        id: id.map(str::to_owned),
                        ..block(depth, text)
                    };
                    out.push([&page[..at], &[new], &page[at..]].concat());
                }
            }
        }
        for at in 0..page.len() {
            let change = |f: &dyn Fn(&mut Made)| {
                let mut p = page.to_vec();
                f(&mut p[at]);
                p
            };
            let less = [&page[..at], &page[at + 1..]].concat();
            for to in 0..=less.len() {
                out.push([&less[..to], &page[at..=at], &less[to..]].concat());
            }
            out.push(less);
            for text in ["", "a b", "x b", "a b n", "b"] {
                out.push(change(&|b| b.text = text.into()));
                out.push(change(&|b| {
                    let (id, once) = (Some("i".into()), things(&[("state", "DONE")]));
                    *b = Made {
                        depth: b.depth,
                        id,
                        once,
                        text: text.into(),
                    };
                }));
            }
            let sets: [&[_]; 3] = [
                &[("owner", "x")],
                &[("state", "TODO"), ("owner", "y")],
                &[
                    ("state", "DONE"),
                    ("SCHEDULED", "2026-01-05 Mon"),
                    ("owner", "y"),
                    ("tags", "x"),
                ],
            ];
            sets.iter()
                .for_each(|set| out.push(change(&|b| b.once = things(set))));
            out.push(change(&|b| b.depth = (b.depth - 1).max(1)));
            out.push(change(&|b| b.depth += 1));
        }
        // Only pages that a file can hold.
        let whole = |p: &Vec<Made>| {
            (0..p.len()).all(|i| p[i].depth <= i.checked_sub(1).map_or(1, |i| p[i].depth + 1))
        };
        out.retain(whole);
        out.sort();
        out.dedup();
        out
    };
    olds.into_iter()
        .map(|old| (old.clone(), near(&old)))
        .collect()
}

/// The text before the first bullet with all ways to change it.
fn firsts() -> Vec<Made> {
    let mut out = Vec::new();
    for text in ["", "a b", "x b", "a b n", "a c"] {
        for once in [&[][..], &[("title", "p")], &[("title", "q"), ("tags", "x")]] {
            out.push(Made {
                once: things(once),
                ..block(0, text)
            });
        }
    }
    out
}

const FEW: [&str; 6] = ["foo", "bar", "baz", "call", "petr", "plan"];
const ODD: [&str; 12] = [
    "přítel",
    "👩‍👩‍👧",
    "你好世界",
    "مرحبا",
    "e\u{301}clair",
    "[[Big Red Book]]",
    "((64f0-11))",
    "`a b`",
    "**bold**",
    "#tag",
    "שלום",
    "x\ny",
];

fn word(r: &mut Rng) -> String {
    match r.to(4) {
        0 => (*r.one(&ODD)).to_owned(),
        1 => format!("w{}", r.to(9999)),
        _ => (*r.one(&FEW)).to_owned(),
    }
}

fn change_text(r: &mut Rng, text: &mut String) {
    let blanks = text
        .char_indices()
        .filter(|(_, c)| *c == ' ')
        .map(|(i, _)| i);
    let cuts: Vec<usize> = blanks.chain([text.len()]).collect();
    let (cut, word) = (*r.one(&cuts), word(r));
    match r.to(3) {
        0 => text.insert_str(cut, &format!(" {word}")),
        1 => text.push_str(&format!(" {word}")),
        _ => {
            let start = text[..cut].rfind(' ').map_or(0, |i| i + 1);
            text.replace_range(start..cut, [&word, ""][r.to(2)]);
        }
    }
    *text = text.trim().to_owned();
}

/// One thing that a block, or the text before the first bullet, has once: set, changed or removed.
fn change_once(r: &mut Rng, b: &mut Made) {
    let first = b.depth == 0;
    let key = if first {
        *r.one(&["title", "tags", "icon"])
    } else {
        *r.one(&[
            "state",
            "priority",
            "SCHEDULED",
            "DEADLINE",
            "owner",
            "tags",
            "kind",
        ])
    };
    let value = match key {
        "state" => *r.one(&["TODO", "DONE", "LATER"]),
        "SCHEDULED" | "DEADLINE" => {
            *r.one(&["2026-01-05 Mon", "2026-01-06 Tue", "2026-01-07 Wed 10:00"])
        }
        _ => *r.one(&["A", "B", "C"]),
    };
    match (b.once.iter().position(|(k, _)| *k == key), r.to(3)) {
        (Some(at), 0) => drop(b.once.remove(at)),
        (Some(at), _) => b.once[at].1 = value.to_owned(),
        (None, _) => b
            .once
            .insert(r.to(b.once.len() + 1), (key, value.to_owned())),
    }
}

fn below(page: &[Made], at: usize) -> usize {
    at + 1
        + page[at + 1..]
            .iter()
            .take_while(|b| b.depth > page[at].depth)
            .count()
}

/// One edit as a user or a program makes it.
fn edit(r: &mut Rng, page: &mut Vec<Made>, near: Option<usize>) {
    let len = page.len();
    let at = match near {
        Some(n) => (n + r.to(3)).min(len.saturating_sub(1)),
        None => r.to(len),
    };
    match if len == 0 { 0 } else { r.to(12) } {
        0 | 1 => {
            let depth = page.get(at).map_or(1, |b| b.depth + r.to(2));
            let to = if len == 0 {
                0
            } else {
                [at + 1, below(page, at)][r.to(2)]
            };
            let most = to.checked_sub(1).map_or(1, |p| page[p].depth + 1);
            let depth = depth.max(page.get(to).map_or(1, |b| b.depth)).min(most);
            let text = if r.to(6) == 0 {
                String::new()
            } else {
                format!("{} {}", word(r), word(r))
            };
            page.insert(to, block(depth, &text));
            if r.to(4) == 0 {
                page.insert(to + 1, block(depth + 1, &word(r)));
            }
        }
        2..=5 => change_text(r, &mut page[at].text),
        6 | 7 => change_once(r, &mut page[at]),
        8 => drop(page.drain(at..below(page, at))),
        9 => {
            // Moved with all below it.
            let tree: Vec<Made> = page.drain(at..below(page, at)).collect();
            let to = r.to(page.len() + 1);
            let (depth, was) = (page.get(to).map_or(1, |b| b.depth), tree[0].depth);
            page.splice(
                to..to,
                tree.into_iter().map(|b| Made {
                    depth: b.depth - was + depth,
                    ..b
                }),
            );
        }
        10 => {
            let to = below(page, at);
            if at > 0 && page[at - 1].depth >= page[at].depth {
                page[at..to].iter_mut().for_each(|b| b.depth += 1);
            } else if page[at].depth > 1 && page.get(to).is_none_or(|b| b.depth < page[at].depth) {
                page[at..to].iter_mut().for_each(|b| b.depth -= 1);
            }
        }
        _ => {
            page[at].id = page[at]
                .id
                .take()
                .is_none()
                .then(|| format!("id{}", r.next() % 100_000_000))
        }
    }
}

fn random_page(r: &mut Rng) -> (Made, Vec<Made>) {
    let size = [3, 8, 30, 120][r.to(4)];
    let mut page: Vec<Made> = Vec::new();
    for _ in 0..r.to(size) + 1 {
        let depth = 1 + r.to(page.last().map_or(1, |b| (b.depth + 1).min(5)));
        let text: Vec<_> = (0..r.to(7)).map(|_| word(r)).collect();
        let mut b = block(depth, text.join(" ").trim());
        (0..r.to(4)).for_each(|_| change_once(r, &mut b));
        page.push(b);
    }
    let mut first = block(0, "");
    for _ in 0..r.to(4) {
        change_first(r, &mut first);
    }
    (first, page)
}

fn change_first(r: &mut Rng, first: &mut Made) {
    match r.to(3) {
        0 => change_once(r, first),
        1 if r.to(3) == 0 => first.text.clear(),
        _ => change_text(r, &mut first.text),
    }
}

type Pages = (Option<Document>, Document, Document);

fn random_pages(r: &mut Rng) -> Pages {
    let (first, old) = random_page(r);
    let (org, end) = (r.to(2) == 0, ["\n", "\r\n"][r.to(2)]);
    let near = (r.to(2) == 0).then(|| r.to(old.len()));
    // Both sides also at the same few blocks.
    let same: Vec<usize> = (0..1 + r.to(3)).map(|_| r.to(old.len())).collect();
    let side = |r: &mut Rng| {
        let (mut first, mut page) = (first.clone(), old.clone());
        for _ in 0..1 + r.to(6) {
            edit(r, &mut page, near);
        }
        for at in &same {
            if let Some(b) = page.get_mut(*at).filter(|_| r.to(3) > 0) {
                change_once(r, b);
            }
        }
        (0..r.to(3)).for_each(|_| change_first(r, &mut first));
        file(&first, &page, org, end)
    };
    let (mine, theirs) = (side(r), side(r));
    let old = (r.to(4) > 0).then(|| file(&first, &old, org, end));
    (old, mine, theirs)
}

#[test]
fn every_word_of_both_sides_stands_on_random_pages() {
    let mut r = Rng(1);
    let mut refused = 0;
    for _ in 0..600 {
        let (old, mine, theirs) = random_pages(&mut r);
        refused += usize::from(told(old.as_ref(), &mine, &theirs).is_none());
    }
    assert!(refused < 6, "the parser refused {refused} of 600 pages");
}

/// Writes `$JOIN_CASES.<part>`, one of `$JOIN_PARTS` files, for the comparison with the rule.
#[test]
#[ignore = "run by scripts/check-join.sh"]
fn write_the_cases() {
    let to = std::env::var("JOIN_CASES").expect("the files to write");
    let number = |name: &str, or| std::env::var(name).map_or(or, |n| n.parse::<usize>().unwrap());
    let (parts, every, random) = (
        number("JOIN_PARTS", 4),
        number("JOIN_EVERY", 40),
        number("JOIN_RANDOM", 20_000),
    );
    std::thread::scope(|scope| {
        for part in 0..parts {
            let to = &to;
            scope.spawn(move || {
                let file_of = std::fs::File::create(format!("{to}.{part}")).unwrap();
                let mut out = std::io::BufWriter::new(file_of);
                let (mut n, mut wrote, mut refused) = (0, 0, 0);
                let mut write = |line: Option<String>| match line {
                    Some(line) => {
                        wrote += 1;
                        writeln!(out, "{line}").unwrap();
                    }
                    None => refused += 1,
                };
                let mut mine_to_do = |all: bool| {
                    n += 1;
                    n % parts == part && (all || n / parts % every == 0)
                };
                let none = Made::default();
                for (old, sides) in small() {
                    let org = mine_to_do(true);
                    let read = |p: &Vec<Made>| file(&none, p, org, "\n");
                    let (old, sides) = (read(&old), sides.iter().map(read).collect::<Vec<_>>());
                    for m in &sides {
                        for t in &sides {
                            if mine_to_do(sides.len() < 30) {
                                write(told(Some(&old), m, t));
                                if org {
                                    write(told(None, m, t));
                                }
                            }
                        }
                    }
                }
                let lists = [
                    vec![],
                    vec![block(1, "a b")],
                    vec![block(1, "n"), block(1, "a b")],
                ];
                for (o, m, t) in (firsts().iter())
                    .flat_map(|o| firsts().into_iter().map(move |m| (o, m)))
                    .flat_map(|(o, m)| firsts().into_iter().map(move |t| (o, m.clone(), t)))
                {
                    for k in (0..27).step_by(5) {
                        if mine_to_do(false) {
                            let org = k % 2 == 1;
                            let of = |first: &Made, l: usize| file(first, &lists[l], org, "\n");
                            let (o, m, t) = (of(o, k % 3), of(&m, k / 3 % 3), of(&t, k / 9));
                            write(told(Some(&o), &m, &t));
                            write(told(None, &m, &t));
                        }
                    }
                }
                let mut r = Rng(part as u64 + 1000);
                for _ in 0..random / parts {
                    let (old, mine, theirs) = random_pages(&mut r);
                    write(told(old.as_ref(), &mine, &theirs));
                }
                println!("part {part}: {wrote} cases, {refused} refused by the parser");
            });
        }
    });
}
