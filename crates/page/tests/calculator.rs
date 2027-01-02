//! The calculator: Logseq's answers (fixtures), the reasons with their places, and texts that mean harm.
use page::{Beside, NoResult, calculate};
use serde::Deserialize;
use std::time::{Duration, Instant};

#[derive(Debug, Deserialize)]
struct Case {
    #[serde(default)]
    about: String,
    lines: Vec<String>,
    results: Vec<Option<Expected>>,
}

/// What a fixture expects beside a line; `null` is nothing.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Expected {
    Result(String),
    Marked { error: bool },
}

fn cases(file: &str, count: usize) -> Vec<Case> {
    let path = format!("{}/../../fixtures/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let cases: Vec<Case> = serde_json::from_str(&text).unwrap();
    assert_eq!(cases.len(), count, "{file}: every case is run");
    cases
}

fn run(file: &str, count: usize) {
    let mut wrong = Vec::new();
    for case in cases(file, count) {
        // each line with its end, so that an empty last one is a line
        let code: String = case.lines.iter().map(|line| format!("{line}\n")).collect();
        let found = calculate(&code);
        assert_eq!(case.results.len(), case.lines.len(), "{case:?}");
        let as_expected = found.len() == case.results.len()
            && case.results.iter().zip(&found).all(|(expected, found)| match (expected, found) {
                (None, Beside::Nothing) => true,
                (Some(Expected::Result(a)), Beside::Result(b)) => a == b,
                (Some(Expected::Marked { error }), Beside::Marked(_)) => *error,
                _ => false,
            });
        if !as_expected {
            wrong.push(format!("{code:?}\n  expected {:?}\n  found    {found:?}", case.results));
        }
    }
    println!("{file}: {} of {count} cases pass", count - wrong.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_cases_of_formulas() {
    run("formulas/calculator.json", 17);
}

#[test]
fn the_cases_of_the_calculator() {
    run("calculator/lines.json", 229);
}

fn marked(why: NoResult) -> Beside {
    Beside::Marked(why)
}

fn result(text: &str) -> Beside {
    Beside::Result(text.to_owned())
}

/// What stands beside the last line.
fn last(code: &str) -> Beside {
    calculate(code).pop().unwrap()
}

#[test]
fn each_reason_with_its_place() {
    let cases = [
        ("částka = 1\nčástka + x", NoResult::NoSuchName(11..12)),
        ("  žluť * 2", NoResult::NoSuchName(2..8)),
        ("1 + € # no", NoResult::NotRead(4..7)),
        ("částka ?  ", NoResult::NotRead(9..10)),
        ("1 +", NoResult::NotRead(3..3)),
        ("(1 + 2  # open", NoResult::NotRead(6..6)),
        ("1 + 2)", NoResult::NotRead(5..6)),
        // no commas behind a point, nor in `2 1/2`: Logseq reads neither
        ("1.000,5", NoResult::NotRead(5..7)),
        ("3,5", NoResult::Comma(Some("3.5".into()))),
        ("2 * 0,125", NoResult::Comma(Some("0.125".into()))),
        ("1000,000", NoResult::Comma(Some("1000.000".into()))),
        ("1,5,3", NoResult::Comma(None)),
        ("3,5.2", NoResult::Comma(None)),
        ("1,000 1/2", NoResult::NotRead(6..9)),
        ("foo(2)", NoResult::NotRead(3..6)),
        ("3!!", NoResult::NotRead(2..3)),
        ("a = a", NoResult::NoSuchName(4..5)),
        ("last", NoResult::NoSuchName(0..4)),
        ("rent = 5 +\n# so\nrent * 2", NoResult::NamedInVain("rent".into(), 1)),
        ("a = 1\nb = 3,5\na + last", NoResult::NamedInVain("last".into(), 2)),
        (": hex", NoResult::NotRead(1..5)),
        (" :hexx", NoResult::NotRead(2..6)),
        (":format money", NoResult::NotRead(8..13)),
        (":format fix", NoResult::NotRead(11..11)),
        (":format norm 0", NoResult::NotRead(13..14)),
        (":hex 5", NoResult::NotRead(5..6)),
        (":format fix 101", NoResult::TooLarge),
        (":format frac 99999999999999999999", NoResult::TooLarge),
        ("PI = 3", NoResult::Fixed),
        ("E = E", NoResult::Fixed),
        ("1 / 0", NoResult::NoNumber),
        ("sqrt(-1)", NoResult::NoNumber),
        ("254!", NoResult::NoNumber),
        ("0 ^ -1", NoResult::NoNumber),
        ("ln(10 ^ 400)", NoResult::NoNumber),
        ("10 ^ 10000", NoResult::TooLarge),
    ];
    for (code, why) in cases {
        assert_eq!(last(code), marked(why), "{code:?}");
    }
}

#[test]
fn what_the_cases_leave_open() {
    let cases = [
        ("10 ^ 9999", "1e+9999"),
        ("10 ^ 9999 / 10 ^ 9999", "1"),
        ("10 ^ -9999 * 10 ^ 10", "0"),
        ("1 ^ 999999999999", "1"),
        ("(-1) ^ 999999999999", "-1"),
        ("0 ^ 999999999999", "0"),
        ("0e999999999", "0"),
        ("1,000.5 + 5 %", "1000.55"),
        ("0x.8 + 0b1.", "1.5"),
        ("\u{a0}2\u{a0}+\u{a0}2", "4"),
        ("2 ^ -3 ^ 2", "0.001953125"),
        ("-sqrt(4) ^ 2", "-4"),
        ("3 ! + 1", "7"),
        ("2 1/3", "2.33333333333333333333"),
        (":format sci\n2 ^ 100", "1.267650600228229401496703205376e+30"),
        (":format sci 25\n2 ^ 100", "1.2676506002282294014967032e+30"),
        (":format sci 2\n0", "0.00e+0"),
        (":format fix 0\n-0.5", "-1"),
        (":format fix 2\n-0.001", "-1.00e-3"),
        (":format fix 2\n999.995", "1000.00"),
        (":hex\n-0.000000000000000000000000000001", "0x0"),
        (":oct\n0.99999999999999999999999999", "0o1"),
        (":format improper\n-7.25", "-29/4"),
        (":format imp\n-7.25", "-29/4"),
        (":format fractions\n19/20 + 1 1/20", "2"),
        // the digits of `norm` stay for what `frac` can't show as a fraction
        (":format norm 3\n:format frac\nPI", "3.14"),
        (":format frac\n2.00000000000000000000001", "2"),
        (":format frac 7\nPI", "3.14159265358979323846"),
        // zero has no sign, however it came about
        (":format frac\n-0.000000000000000000000001", "0"),
        (":format fix 2\n-0", "0.00"),
        ("  :hex\n255", "0xff"),
        ("x = 5\n:hex\nx", "0x5"),
        ("e\u{301} = 2\ne\u{301} + 1", "3"),
        ("हिन्दी = 2\nहिन्दी + 1", "3"),
        ("x = 1\nx = 2\n1/0\nx + last", "4"),
    ];
    for (code, expected) in cases {
        assert_eq!(last(code), result(expected), "{code:?}");
    }
}

#[test]
fn lines_and_their_ends() {
    assert_eq!(calculate(""), []);
    assert_eq!(calculate("\n"), [Beside::Nothing]);
    assert_eq!(calculate("\n\n"), [Beside::Nothing, Beside::Nothing]);
    assert_eq!(calculate("1"), [result("1")]);
    assert_eq!(calculate("1\n2"), [result("1"), result("2")]);
    assert_eq!(calculate("1\r\n\r\n:hex\r\nlast\r\n"), [result("1"), Beside::Nothing, result("0x1"), result("0x1")]);
    assert_eq!(calculate("1 +\r\n"), [marked(NoResult::NotRead(3..3))]);
}

#[test]
fn a_thousand_sums_from_life_are_all_answered() {
    let cases = cases("calculator/lines.json", 229);
    let sums: Vec<&String> = cases.iter().filter(|c| c.about == "sums from life").flat_map(|c| &c.lines).collect();
    assert!(!sums.is_empty());
    let code: String = sums.iter().cycle().take(1_000).map(|line| format!("{line}\n")).collect();
    let start = Instant::now();
    let found = calculate(&code);
    println!("1,000 sums from life: {:?}", start.elapsed());
    assert_eq!(found.len(), 1_000);
    for (line, beside) in code.lines().zip(&found) {
        assert!(!matches!(beside, Beside::Marked(_)), "{line}: {beside:?}");
    }
}

/// The most memory this process has had so far, in MB; only Linux says.
fn peak() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"))?;
    line.split_whitespace().next()?.parse().ok().map(|kb: u64| kb / 1024)
}

/// Runs one text by the clock and prints what it took.
fn timed(name: &str, code: &str) -> Vec<Beside> {
    let start = Instant::now();
    let found = calculate(code);
    let took = start.elapsed();
    let answered = found.iter().filter(|b| matches!(b, Beside::Result(_))).count();
    let bytes: usize = found.iter().map(|b| if let Beside::Result(r) = b { r.len() } else { 0 }).sum();
    let (lines, peak) = (found.len(), peak());
    println!("{took:>10.1?} {answered:>5} of {lines:>5} answered, {bytes:>8} bytes, peak {peak:?} MB  {name}");
    assert_eq!(found.len(), code.split_terminator('\n').count(), "{name}");
    let limit = Duration::from_millis(if cfg!(debug_assertions) { 5_000 } else { 200 });
    assert!(took < limit, "{name}: {took:?}");
    found
}

/// A first line, then one line again and again, 5,000 lines in all.
fn many(first: &str, line: &str) -> String {
    format!("{first}\n{}", format!("{line}\n").repeat(4_999))
}

fn hostile() {
    for (code, why) in [
        ("(".repeat(10_000), NoResult::TooLarge),
        ("-(".repeat(5_000), NoResult::TooLarge),
        ("9^9^9^9".into(), NoResult::TooLarge),
        ("1e999999999".into(), NoResult::TooLarge),
        ("1e999999999 + 1".into(), NoResult::TooLarge),
        ("1e-999999999 + 1".into(), NoResult::TooLarge),
        ("1e99999999999999999999999999".into(), NoResult::TooLarge),
        ("1e-99999999999999999999999999%".into(), NoResult::NotRead(29..30)),
        ("2^-999999999".into(), NoResult::TooLarge),
        ("10^10000".into(), NoResult::TooLarge),
        ("253!^100".into(), NoResult::NotRead(4..8)),
        ("(253!)^100".into(), NoResult::TooLarge),
        ("3!!".into(), NoResult::NotRead(2..3)),
        ("1".repeat(10_001), NoResult::TooLarge),
    ] {
        let name: String = code.chars().take(40).collect();
        assert_eq!(timed(&name, &code), [marked(why)], "{name}");
    }
    let deep = [
        format!("{}1{}", "(".repeat(249), ")".repeat(249)),
        format!("{}1{}", "-(".repeat(166), ")".repeat(166)),
        format!("{}1{}", "sqrt(".repeat(166), ")".repeat(166)),
        format!("{}1", "1^".repeat(249)),
        format!("{}1", "-1^".repeat(166)),
    ];
    for code in &deep {
        assert!(matches!(timed(&code[..12], code)[..], [Beside::Result(_)]), "{code}");
    }
    let texts = [
        ("squares a name", many("x = 2", "x = x * x")),
        ("253!", many("253!", "253!")),
        ("7^11000 / 3^11000", many("0", "7^11000 / 3^11000")),
        ("frac, PI/3", many(":format frac 1000000000", "PI/3")),
        ("bin, 2^30000", many(":bin", "2^30000")),
        ("hex, a long number shown again", many("x = 10^9999", ":hex")),
        ("a long number shown again", many("x = 10^9999 - 1", ":dec")),
        ("a long number over 3", many("x = 10^9999 - 1", "x / 3")),
        ("a long number times 1", many("x = 10^9999 - 1", "x * 1")),
        ("a long number copied", many("x = 10^9999 - 1", "y = x")),
        ("root of a long number", many("x = 10^9999 - 1", "sqrt(x)")),
        ("sin of a long number", many("x = 10^300 / 7", "sin(x)")),
        ("frac of a long number", many(":format frac 18446744073709551615", "(10^9000+1)/7^20")),
        ("frac of a long fraction", many(":format frac 18446744073709551615", "1 / 3^9000 + 1/7")),
        ("long fraction", many("x = 0.5^9999", "x + 1")),
        ("places that fall away", many("x = 0.5^9999", "x-x+2^30000*.5")),
        ("fix 100", many(":format fix 100", "10^20 / 7")),
        ("a long literal", many("0", &"9".repeat(19))),
        ("9,999 digits read", format!("{}\n", "9".repeat(9_999)).repeat(10)),
        ("0x, 9,000 digits read", format!("0x{}\n", "f".repeat(9_000)).repeat(11)),
        ("500 parts on 5,000 lines", many("1", &"1^".repeat(9))),
        ("500 parts", format!("{}1\n", "2*".repeat(249)).repeat(200)),
        ("mortgages", many("r = 4.9% / 12", "r/(1-(1+r)^-360)")),
    ];
    for (name, code) in &texts {
        assert!(code.len() <= 100_000 && code.lines().count() <= 5_000, "{name} is within the limits");
        timed(name, code);
    }
    // every name its own long number
    let names: String = (1..4_000).map(|i| format!("v{i} = v{} - 1\n", i - 1)).collect();
    timed("a long number under every name", &format!("v0 = 10^9999\n{names}"));

    for (name, code) in
        [("10 MB", format!("{}\n", "1".repeat(999)).repeat(10_000)), ("10 MB in one line", "(".repeat(10_000_000))]
    {
        assert!(timed(name, &code).iter().all(|b| *b == marked(NoResult::TooLarge)), "{name}");
    }
    // ten million lines ask for ten million answers: their 320 MB is what that costs, so only the marks are checked
    let ends = calculate(&"\n".repeat(10_000_000));
    assert_eq!(ends.len(), 10_000_000);
    assert!(ends.iter().all(|b| *b == marked(NoResult::TooLarge)));
    let characters: Vec<String> = (0..=0xffff).filter_map(char::from_u32).map(|c| format!("{c}\n")).collect();
    assert!(timed("all characters at once", &characters.concat()).iter().all(|b| *b == marked(NoResult::TooLarge)));
    for (i, chunk) in characters.chunks(5_000).enumerate() {
        timed(&format!("characters, part {i}"), &chunk.concat());
        timed(
            &format!("characters behind a sum, part {i}"),
            &chunk.iter().map(|c| format!("1 {c}")).collect::<String>(),
        );
    }
}

#[test]
fn texts_that_mean_harm() {
    std::thread::Builder::new().stack_size(1 << 20).spawn(hostile).unwrap().join().unwrap();
}

#[test]
fn texts_put_together_at_random() {
    const PIECES: &[&str] = &[
        "1",
        "2",
        "0",
        "10",
        "253",
        "99999",
        ".",
        ",",
        "%",
        "0x",
        "0b",
        "0o",
        "f",
        "e",
        "2 1/2",
        "1e999",
        "1e-999",
        " ",
        "  ",
        "+",
        "-",
        "*",
        "/",
        "mod",
        "^",
        "!",
        "(",
        ")",
        "=",
        "#",
        "\r",
        "\n",
        "\t",
        "x",
        "y",
        "_",
        "č",
        "€",
        "last",
        "PI",
        "E",
        "sqrt(",
        "abs(",
        "ln(",
        "log(",
        "exp(",
        "sin(",
        "acos(",
        "tan(",
        ":",
        "hex",
        "bin",
        "oct",
        "dec",
        "format ",
        "fmt ",
        "fix ",
        "sci ",
        "norm ",
        "frac ",
        "improper ",
        "\n:",
        "\nx = ",
        "\u{301}",
    ];
    // xorshift, from a fixed seed
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut below = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let (mut answered, mut slowest) = (0usize, Duration::ZERO);
    for _ in 0..200_000 {
        let code: String = (0..1 + below(24)).map(|_| PIECES[below(PIECES.len())]).collect();
        let start = Instant::now();
        let found = calculate(&code);
        slowest = slowest.max(start.elapsed());
        assert_eq!(found.len(), code.split_terminator('\n').count(), "{code:?}");
        answered += found.iter().filter(|b| matches!(b, Beside::Result(_))).count();
    }
    println!("200,000 random texts: {answered} results, the slowest text {slowest:?}");
    assert!(answered > 5_000, "the pieces make sums too");
}
