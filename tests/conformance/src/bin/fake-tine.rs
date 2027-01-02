//! A stand-in for `tine` that proves the runner: it answers a few cases of `cases.json` rightly and a few wrongly
//! (`tests/selftest.rs` says which).

use std::process::exit;

const ID: &str = "6a3f0c1e-0041-4c2b-9d5a-7e10b2c40041";

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut graph = String::new();
    if args.first().is_some_and(|a| a == "-g") {
        graph = args.remove(1);
        args.remove(0);
    }
    let line = args.join(" ");
    let proof = format!("{graph}/pages/Proof.md");
    let append = |text: &str| {
        let mut content = std::fs::read_to_string(&proof).unwrap();
        content.push_str(text);
        std::fs::write(&proof, content).unwrap();
    };
    let page = format!(
        "# Proof\nid pages/Proof.md rev 12ab\n1~aa one\n   id:: {ID}\n  1.1~bb child\n2~cc TODO two\n3~dd same\n4~dd same\n"
    );
    match line.as_str() {
        // Right.
        "page show Proof" => print!("{page}"),
        // Wrong: the page under the wrong heading.
        "page show proof" => print!("{}", page.replacen("# Proof", "# proof", 1)),
        // Right.
        l if l == format!("ref {ID}") => println!("(({ID}))"),
        // Wrong: the text is right, but the file is rewritten.
        l if l == format!("embed {ID}") => {
            println!("{{{{embed (({ID}))}}}}");
            append("\n");
        }
        // Wrong: says it wrote, and wrote no author.
        "add new --page Proof" => {
            append("- new\n");
            println!("written Proof rev 34cd");
        }
        // Right.
        "add new --page Proof --no-author" => {
            append("- new\n");
            println!("written Proof rev 34cd");
        }
        // Wrong: the right file, but another file too.
        "add later --journal=2026-12-10 --no-author" => {
            std::fs::write(format!("{graph}/journals/2026_12_10.md"), "- journal line\n- later\n").unwrap();
            std::fs::write(format!("{graph}/pages/Stray.md"), "- stray\n").unwrap();
            println!("written Dec 10th, 2026 rev 34cd");
        }
        // Right.
        "frobnicate" => exit(2),
        // Wrong: exit code.
        "page show Nothing here" => {
            eprintln!("tine: not-found: no such page");
            exit(1)
        }
        // Wrong: a field of the JSON.
        "--json page show Proof" => println!(
            r#"{{"schema":"tine.cli/1","kind":"page","id":"pages/Proof.md","page":{{"name":"Proof","kind":"page","format":"org"}}}}"#
        ),
        // Right.
        "--json refs Proof" => println!(
            r#"{{"schema":"tine.cli/1","kind":"refs","target":"Proof","block":false,"groups":[{{"page":"Shed","more":1}}]}}"#
        ),
        // Wrong: a page is missing from the list.
        "--json pages" => {
            println!(r#"{{"schema":"tine.cli/1","kind":"pages","pages":[{{"name":"Proof"}},{{"name":"Shed"}}]}}"#)
        }
        _ => {
            eprintln!("fake: does not know `{line}`");
            exit(70)
        }
    }
}
