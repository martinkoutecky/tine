//! The join of the crate against the rule proved in Lean, and a search for lost text. `scripts/check-join.sh` runs it.
mod blocks;
mod emit;
mod search;
#[path = "@TREE@/crates/tine-text/tests/join_cases.rs"]
mod join_cases;

use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let num = |i: usize, d: usize| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(d);
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    match args[1].as_str() {
        // How many of the example pages come out otherwise; the test `join_cases` of the crate says which.
        "cases" => {
            let all = std::fs::read_to_string(&args[2]).unwrap();
            let differ = join_cases::differing(&all).0.len();
            writeln!(out, "{differ}").unwrap();
        }
        "search" => search::run(num(2, 1) as u64, num(3, 5000), args.get(4).map(|s| s.as_str())),
        "small" => emit::small(num(2, 0), num(3, 1), &mut out),
        "random" => emit::random(num(2, 1) as u64, num(3, 1000), &mut out),
        _ => panic!("cases, search, small, random"),
    }
}
