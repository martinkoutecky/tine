//! The join of a page on examples (`docs/storage-contract.md`, "A version names one text"). `fixtures/join-cases.txt`
//! has for each its name (then a line `org` for an Org page), and, parted by `=` lines, the older text (`none`: the
//! page was begun in two places), yours, the other one and the joined page. There `y` is a block of yours, `p` the
//! other's, and `!` one that the notice leads to.
use tine_text::join::{join_page, Joined};
use tine_text::{DocBlock, Document};

const CASES: &str = include_str!("fixtures/join-cases.txt");

fn read(text: &str, org: bool) -> Document {
    if org {
        tine_text::org::parse_org(text)
    } else {
        tine_text::doc::parse(text)
    }
}

fn blocks<'a>(list: &'a [DocBlock], depth: usize, out: &mut Vec<(usize, &'a str)>) {
    for block in list {
        out.push((depth, block.raw()));
        blocks(&block.children, depth + 1, out);
    }
}

fn shown(joined: &Joined) -> String {
    let first = joined.document.pre_block.as_deref().unwrap_or_default();
    let mut all = vec![(0, first)];
    blocks(&joined.document.roots, 1, &mut all);
    assert_eq!(all.len(), joined.mine.len());
    let mut out = String::new();
    for (at, (depth, raw)) in all.into_iter().enumerate() {
        if at == 0 && raw.is_empty() {
            continue;
        }
        let look = if joined.look.contains(&at) { '!' } else { ' ' };
        let whose = if joined.mine[at].is_some() { 'y' } else { 'p' };
        let (bullet, below) = match depth {
            0 => (String::new(), String::new()),
            _ => {
                let indent = "  ".repeat(depth - 1);
                (format!("{indent}- "), format!("{indent}  "))
            }
        };
        for (n, line) in raw.split('\n').enumerate() {
            let line = match n {
                0 => format!("{look}{whose} {bullet}{line}"),
                _ => format!("   {below}{line}"),
            };
            out += line.trim_end();
            out.push('\n');
        }
    }
    out.trim_end().to_owned()
}

/// The examples that come out otherwise than listed, with LF or CRLF, and how many there are in all.
pub fn differing(cases: &str) -> (Vec<String>, usize) {
    let (mut differ, mut all) = (Vec::new(), 0);
    for case in cases.split("\n\n\n") {
        let (name, rest) = case.trim_matches('\n').split_once('\n').unwrap();
        let (org, rest) = match rest.strip_prefix("org\n") {
            Some(rest) => (true, rest),
            None => (false, rest),
        };
        // An empty text is no line at all between two `=`.
        let texts: Vec<&str> = (rest.split("\n=\n"))
            .map(|text| {
                if text == "=" {
                    ""
                } else {
                    text.trim_start_matches("=\n")
                }
            })
            .collect();
        let [old, mine, theirs, wanted] = texts[..] else {
            panic!("{name}: {} texts", texts.len());
        };
        for end in ["\n", "\r\n"] {
            let page = |text: &str| read(&text.replace('\n', end), org);
            let old = (old != "none").then(|| page(old));
            let got = shown(&join_page(old.as_ref(), &page(mine), &page(theirs)));
            if got != wanted {
                differ.push(format!(
                    "{name} ({end:?})\n{wanted}\n--- but it is\n{got}\n"
                ));
            }
        }
        all += 1;
    }
    (differ, all)
}

#[test]
fn every_example_page_is_joined_as_listed() {
    let (differ, all) = differing(CASES);
    assert_eq!(all, 70);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
