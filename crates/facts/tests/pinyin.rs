//! Chinese names found by Pinyin: the cases of `fixtures/pinyin/names.json`, hostile input, and a slow form of the rules.
use facts::pinyin::Sound;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::str::Chars;
use std::time::{Duration, Instant};

const TABLE: &str = include_str!("../src/pinyin.txt");

fn place(typed: &str, name: &str) -> Option<Range<usize>> {
    Sound::typed(typed)?.place_in(name)
}

fn words<'a>(typed: &str, name: &'a str) -> Option<&'a str> {
    place(typed, name).map(|at| &name[at])
}

/// Each sign and its syllables.
fn signs() -> BTreeMap<char, Vec<&'static str>> {
    let mut signs: BTreeMap<char, Vec<&str>> = BTreeMap::new();
    for line in TABLE.lines() {
        let (syllable, all) = line.split_once(' ').expect("a syllable, a blank, the signs");
        all.chars().for_each(|sign| signs.entry(sign).or_default().push(syllable));
    }
    signs
}

// The cases.

#[derive(Debug)]
enum Json {
    Text(String),
    Number(usize),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// As much of JSON as the cases are written in; anything else fails.
fn json(text: &mut Chars) -> Json {
    let first = text.find(|c| !c.is_whitespace() && !matches!(c, ',' | ':')).expect("a value");
    let closes = |text: &Chars, end: char| {
        let mut rest = text.clone();
        rest.find(|c| !c.is_whitespace() && *c != ',') == Some(end)
    };
    match first {
        '"' => Json::Text(text.take_while(|c| *c != '"').inspect(|c| assert_ne!(*c, '\\')).collect()),
        '[' => {
            let mut all = Vec::new();
            while !closes(text, ']') {
                all.push(json(text));
            }
            text.find(|c| *c == ']');
            Json::List(all)
        }
        '{' => {
            let mut all = Vec::new();
            while !closes(text, '}') {
                let Json::Text(key) = json(text) else { panic!("a key") };
                all.push((key, json(text)));
            }
            text.find(|c| *c == '}');
            Json::Object(all)
        }
        digit => {
            let mut number = digit.to_digit(10).expect("a digit") as usize;
            while let Some(next) = text.clone().next().and_then(|c| c.to_digit(10)) {
                number = number * 10 + next as usize;
                text.next();
            }
            Json::Number(number)
        }
    }
}

impl Json {
    fn get(&self, key: &str) -> &Json {
        let Json::Object(all) = self else { panic!("no object: {self:?}") };
        &all.iter().find(|(k, _)| k == key).unwrap_or_else(|| panic!("no {key}")).1
    }

    fn text(&self) -> &str {
        let Json::Text(text) = self else { panic!("no text: {self:?}") };
        text
    }
}

#[test]
fn every_case() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/pinyin/names.json");
    let file = std::fs::read_to_string(path).expect("the cases");
    let Json::List(cases) = json(&mut file.chars()) else { panic!("a list of cases") };
    let (mut names_asked, mut failed) = (0, Vec::new());
    for case in &cases {
        let typed = case.get("typed").text();
        let sound = Sound::typed(typed);
        let (Json::List(names), Json::Object(found)) = (case.get("names"), case.get("found")) else {
            panic!("{case:?}")
        };
        let mut met = 0;
        for name in names.iter().map(Json::text) {
            let expected = found.iter().find(|(k, _)| k == name).map(|(_, hit)| {
                met += 1;
                let Json::Number(from) = hit.get("from") else { panic!("from") };
                (*from, hit.get("place").text())
            });
            let got = sound.as_ref().and_then(|s| s.place_in(name)).map(|at| (at.start, &name[at]));
            if got != expected {
                failed.push(format!("{typed:?} in {name:?}: {got:?}, not {expected:?}"));
            }
            names_asked += 1;
        }
        assert_eq!(met, found.len(), "a name under found that is none of the names: {case:?}");
    }
    println!("{} cases, {names_asked} names, {} wrong", cases.len(), failed.len());
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    // none was left out by the reading
    assert_eq!(cases.len(), file.matches("\"about\"").count());
    assert_eq!((cases.len(), names_asked), (133, 783));
}

// Empty and odd input, borders, limits.

#[test]
fn nothing_typed_and_nothing_named() {
    for typed in ["", " ", " \u{3000}\t ", "'", "-", " - ' ", "---", "1", "中", "に", "!?"] {
        assert!(Sound::typed(typed).is_none(), "{typed:?}");
    }
    let sound = Sound::typed("z").expect("a letter");
    for name in ["", " ", "---", "z", "Zhong", "《》", "\u{301}", "\u{301}\u{301}"] {
        assert_eq!(sound.place_in(name), None, "{name:?}");
    }
}

#[test]
fn places_are_borders_of_characters() {
    for (typed, name, expected) in [
        ("cafehy", "Cafe\u{301}会议", Some("Cafe\u{301}会议")),
        ("hyc", "会议Cafe\u{301}", Some("会议C")),
        ("cafe", "会Cafe\u{301}", None),
        ("hcafe", "会Cafe\u{301}!", Some("会Cafe\u{301}")),
        ("teriah", "Cafe\u{301}teria会", None),
        ("hy", "👨\u{200d}👩\u{200d}👧会议👨\u{200d}👩", Some("会议")),
        ("hy", "会👨\u{200d}👩\u{200d}👧议", Some("会👨\u{200d}👩\u{200d}👧议")),
        ("az", "𩽾中", Some("𩽾中")),
        ("𠀀z", "𠀀中", Some("𠀀中")),
        ("huiが", "会か\u{3099}", Some("会か\u{3099}")),
        ("huiか", "会か\u{3099}", None),
        ("zg", "中\u{301}国\u{301}", Some("中\u{301}国\u{301}")),
        ("zg", "\u{301}中国", Some("中国")),
        ("tine hui", "Ｔｉｎｅ　会议", Some("Ｔｉｎｅ　会")),
        ("ＺＧ", "中国", Some("中国")),
        ("xi’an", "先 西安", Some("西安")),
        ("zh'g", "中国", Some("中国")),
        ("zho'", "中国", None),
        ("lü", "路绿", Some("路")),
        ("lv", "路绿", Some("绿")),
    ] {
        assert_eq!(words(typed, name), expected, "{typed:?} in {name:?}");
    }
    let parts =
        ["中", "国", "é", "e\u{301}", "\u{301}", "\u{3099}", "か", "👨\u{200d}👩", "𩽾", "𠀀", "İ", "Ａ", " ", "-"];
    let typed = ["z", "g", "zg", "e", "a", "ez", "ze", "i", "iz", "か", "が", "かz", "𠀀g", "az", "zha", "a g"];
    let mut random = Random(7);
    let mut found = 0;
    for _ in 0..20_000 {
        let name: String = (0..random.below(8)).map(|_| *random.one(&parts)).collect();
        let typed = *random.one(&typed);
        if let Some(at) = place(typed, &name) {
            assert!(!at.is_empty() && name.get(at.clone()).is_some(), "{typed:?} in {name:?}: {at:?}");
            found += 1;
        }
    }
    assert!(found > 1000, "{found}");
}

#[test]
fn as_long_as_it_may_be() {
    for typed in ["z".repeat(100), format!("  {}  ", "z".repeat(100)), "z'".repeat(50), "ü".repeat(100)] {
        assert!(Sound::typed(&typed).is_some(), "{typed:?}");
    }
    for typed in ["z".repeat(101), "z ".repeat(51), "İ".repeat(100), "z".repeat(1_000_000)] {
        assert!(Sound::typed(&typed).is_none(), "{} characters", typed.chars().count());
    }
    assert_eq!(place(&"z".repeat(100), &"中".repeat(100)), Some(0..300));
    assert_eq!(place(&"z".repeat(100), &"中".repeat(99)), None);
    assert_eq!(place(&"İ".repeat(63), "中"), None);
    assert_eq!(place("z", &"中".repeat(1000)), Some(0..3));
    assert_eq!(place("z", &"中".repeat(1001)), None);
    assert_eq!(place("z", &format!("中{}", "\u{301}".repeat(999))), Some(0..3 + 2 * 999));
}

/// The best of three, so that another program's turn doesn't count.
fn timed<T>(mut work: impl FnMut() -> T) -> (T, Duration) {
    let once = |work: &mut dyn FnMut() -> T| {
        let start = Instant::now();
        (work(), start.elapsed())
    };
    let mut best = once(&mut work);
    for _ in 0..2 {
        let next = once(&mut work);
        if next.1 < best.1 {
            best = next;
        }
    }
    best
}

#[test]
fn hostile_names_on_a_small_stack() {
    let run = || {
        let limit = Duration::from_millis(if cfg!(debug_assertions) { 100 } else { 5 });
        let often = |part: &str, times: usize| part.repeat(times);
        for (typed, name, found) in [
            (often("xh", 50), often("行", 1000), true),
            (often("x", 99) + "q", often("行", 1000), false),
            (often("xing", 25), often("行", 1000), true),
            (often("h", 99) + "q", often("行-", 500), false),
            (often("z", 100), often("中\u{301}", 500), true),
            (often("a", 99) + "z", often("a ", 499) + "中", true),
            (often("z", 100), often("-", 999) + "中", false),
            (often("z", 100), format!("中{}", often("-", 999)), false),
        ] {
            let sound = Sound::typed(&typed).expect("typed");
            let (got, time) = timed(|| sound.place_in(&name));
            println!("{:.8}… ({}) in {:.4}…: {time:?}", typed, typed.len(), name);
            assert_eq!(got.is_some(), found, "{typed} in {name:.20}");
            assert!(time < limit, "{typed} in {name:.20}: {time:?}");
        }
    };
    std::thread::Builder::new().stack_size(1 << 20).spawn(run).expect("a thread").join().expect("no failure");
}

/// Run alone (`-- --exact ten_thousand_names --nocapture`), its first time includes the making of the table.
#[test]
fn ten_thousand_names() {
    let all: Vec<char> = signs().into_keys().collect();
    let mut random = Random(3);
    let anything: Vec<String> = (0..10_000).map(|_| (0..20).map(|_| *random.one(&all)).collect()).collect();
    // signs of several readings, and every name fits from its start on
    let fitting = vec!["行".repeat(20); 10_000];
    for (typed, names, expected) in [("zgrmghgd", anything, 0), ("xhxhxhxh", fitting, 10_000)] {
        let sound = Sound::typed(typed).expect("letters");
        let ask = || names.iter().filter(|name| sound.place_in(name).is_some()).count();
        let start = Instant::now();
        let found = ask();
        let first = start.elapsed();
        let (_, later) = timed(ask);
        println!("10,000 names of 20 signs, {typed}, {found} found: first {first:?}, later {later:?}");
        assert_eq!(found, expected);
        // the first time shares the machine with the other tests
        if !cfg!(debug_assertions) {
            assert!(later < Duration::from_millis(30), "{later:?}");
        }
    }
}

// The table.

#[test]
fn the_table_is_whole() {
    let mut syllables = BTreeSet::new();
    for line in TABLE.lines() {
        let (syllable, all) = line.split_once(' ').expect("a syllable, a blank, the signs");
        assert!(syllables.insert(syllable), "{syllable} twice");
        assert!(!syllable.is_empty() && syllable.chars().all(|c| c.is_ascii_lowercase() || c == 'ü'), "{syllable}");
        assert_eq!(all.chars().collect::<BTreeSet<_>>().len(), all.chars().count(), "a sign twice under {syllable}");
    }
    let signs = signs();
    assert_eq!((syllables.len(), signs.len()), (414, 21_195));
    assert!(signs.values().all(|readings| readings.len() <= 4));
    // the program has read it all: each sign by each of its readings
    for syllable in syllables {
        let sound = Sound::typed(&syllable.replace('ü', "v")).expect("letters");
        for (sign, _) in signs.iter().filter(|(_, readings)| readings.contains(&syllable)) {
            assert_eq!(sound.place_in(&sign.to_string()), Some(0..sign.len_utf8()), "{sign} by {syllable}");
        }
    }
}

// The rules once more, slow and simple.

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn one<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len())]
    }
}

struct Slow {
    signs: BTreeMap<char, Vec<&'static str>>,
}

impl Slow {
    fn closes(c: char) -> bool {
        matches!(c, ' ' | '\'' | '-')
    }

    /// The name from `i` on, what was typed from `j` on, in a place that began at `start`: where can it end?
    fn ends(
        &self,
        (name, start): (&[char], usize),
        i: usize,
        typed: &[char],
        at: (usize, bool),
        out: &mut BTreeSet<usize>,
    ) {
        let (mut j, met) = at;
        while j < typed.len() && Self::closes(typed[j]) {
            j += 1;
        }
        if j == typed.len() {
            if met {
                out.insert(i);
            }
            return;
        }
        let Some(c) = name.get(i).copied() else { return };
        if !c.is_alphanumeric() && i > start {
            self.ends((name, start), i + 1, typed, (j, met), out);
        }
        if typed[j] == c.to_ascii_lowercase() {
            self.ends((name, start), i + 1, typed, (j + 1, met), out);
        }
        for syllable in self.signs.get(&c).into_iter().flatten() {
            for spelled in [syllable.replace('ü', "u"), syllable.replace('ü', "v")] {
                let spelled: Vec<char> = spelled.chars().collect();
                let two = matches!(spelled[..], ['z' | 'c' | 's', 'h', ..]);
                for form in [&spelled[..1], &spelled[..if two { 2 } else { 1 }], &spelled[..]] {
                    if typed[j..].starts_with(form) {
                        self.ends((name, start), i + 1, typed, (j + form.len(), true), out);
                    }
                }
                if spelled.len() > typed.len() - j && spelled.starts_with(&typed[j..]) {
                    out.insert(i + 1);
                }
            }
        }
    }

    fn place(&self, typed: &str, name: &str) -> Option<Range<usize>> {
        let typed: Vec<char> = typed.trim().replace('ü', "u").chars().collect();
        if !typed.iter().any(char::is_ascii_lowercase) {
            return None;
        }
        let chars: Vec<char> = name.chars().collect();
        let byte = |i: usize| chars[..i].iter().map(|c| c.len_utf8()).sum();
        for start in 0..chars.len() {
            let c = chars[start];
            let sign = |c: char| self.signs.contains_key(&c);
            let first_of_a_word = start == 0 || !chars[start - 1].is_alphanumeric() || sign(chars[start - 1]);
            if !(sign(c) || (c.is_alphanumeric() && first_of_a_word)) {
                continue;
            }
            let mut ends = BTreeSet::new();
            self.ends((&chars, start), start, &typed, (0, false), &mut ends);
            if let Some(end) = ends.first() {
                return Some(byte(start)..byte(*end));
            }
        }
        None
    }

    /// What somebody might type who means a piece of this name, and gets some of it wrong.
    fn meant(&self, random: &mut Random, name: &str) -> String {
        let mut typed = String::new();
        let chars: Vec<char> = name.chars().collect();
        let from = random.below(chars.len().max(1));
        for c in chars.iter().skip(from) {
            match self.signs.get(c) {
                Some(syllables) if random.below(8) > 0 => {
                    let syllable: Vec<char> = random.one(syllables).chars().collect();
                    let letters = match random.below(4) {
                        0 => 1,
                        1 => 2.min(syllable.len()),
                        2 => 1 + random.below(syllable.len()),
                        _ => syllable.len(),
                    };
                    for c in &syllable[..letters] {
                        typed.push(if *c == 'ü' { *random.one(&['ü', 'u', 'v']) } else { *c });
                    }
                }
                _ if c.is_alphanumeric() || random.below(3) == 0 => typed.push(c.to_ascii_lowercase()),
                _ => {}
            }
            if random.below(6) == 0 {
                typed.push(*random.one(&[' ', '\'', '-']));
            }
            if random.below(5) == 0 {
                break;
            }
        }
        typed
    }
}

#[test]
fn as_the_slow_rules_say() {
    let slow = Slow { signs: signs() };
    let parts =
        ['中', '国', '重', '行', '长', '绿', '女', '西', '安', '先', 'x', 'a', 'z', 'H', 'n', 'v', '2', ' ', '-', '+'];
    let keys: Vec<char> = "zhongguxialvücne'- +2中行".chars().collect();
    let mut random = Random(0x5eed);
    let (mut found, mut none) = (0, 0);
    for _ in 0..200_000 {
        let name: String = (0..random.below(8)).map(|_| *random.one(&parts)).collect();
        let typed: String = if random.below(3) == 0 {
            (0..random.below(7)).map(|_| *random.one(&keys)).collect()
        } else {
            slow.meant(&mut random, &name)
        };
        let expected = slow.place(&typed, &name);
        assert_eq!(place(&typed, &name), expected, "{typed:?} in {name:?}");
        *(if expected.is_some() { &mut found } else { &mut none }) += 1;
    }
    println!("200,000 pairs: {found} found, {none} not");
    assert!(found > 50_000 && none > 50_000);
}
