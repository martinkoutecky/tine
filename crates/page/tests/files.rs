//! P1 to P3 on every example file: a file comes back as it was, and one changed block changes only its own lines.
use page::{Kind, Look, Read, look_of, read, write};
use rules::{Block, BlockId, Page, PageId, Stamp, Stamps};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn files_in(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_in(&path, found);
        } else if path.is_file() && Kind::of(path.to_str().unwrap()).is_some() && !path.ends_with("README.md") {
            found.push(path);
        }
    }
}

fn examples() -> Vec<(String, Vec<u8>, Kind)> {
    let mut found = Vec::new();
    files_in(&fixtures(), &mut found);
    found.sort();
    assert!(found.len() > 150, "{}", found.len());
    let example =
        |p: PathBuf| (p.display().to_string(), std::fs::read(&p).unwrap(), Kind::of(p.to_str().unwrap()).unwrap());
    found.into_iter().map(example).collect()
}

fn page_of(name: &str, row: Vec<Arc<Block>>) -> Page {
    Page::of(PageId(Stamp::new(0, 1)), name.to_owned(), name, row)
}

fn as_read(name: &str, bytes: &[u8], kind: Kind) -> (Page, Read) {
    let read = read(bytes, kind, &mut Stamps::of(1));
    (page_of(name, read.row.clone()), read)
}

fn says(row: &[Arc<Block>]) -> Vec<(u16, String)> {
    row.iter().map(|b| (b.depth, b.text().to_owned())).collect()
}

/// Writes the page and looks whether it is read as what was written (P3).
fn written(name: &str, page: &Page, look: &Look) -> Vec<u8> {
    let written = write(page, look, &mut Stamps::of(3)).unwrap_or_else(|b| panic!("{name}: {b:?} cannot be written"));
    let again = read(&written.bytes, look.kind(), &mut Stamps::of(2));
    let source = String::from_utf8_lossy(&written.bytes);
    assert_eq!(says(&again.row), says(&written.row), "{name} would be read otherwise:\n{source}");
    written.bytes
}

#[test]
fn every_file_comes_back_as_it_was() {
    for (name, bytes, kind) in examples() {
        let (page, read) = as_read(&name, &bytes, kind);
        assert_eq!(read.read_only, None, "{name}");
        assert_eq!(
            String::from_utf8_lossy(&written(&name, &page, &read.look)),
            String::from_utf8_lossy(&bytes),
            "{name}"
        );
        let look = look_of(&bytes, page.row(), &Look::new(kind));
        assert_eq!(written(&name, &page, &look), bytes, "{name}");
    }
}

#[test]
fn one_word_more_changes_one_line() {
    for (name, bytes, kind) in examples() {
        let (page, read) = as_read(&name, &bytes, kind);
        for (i, block) in page.row().iter().enumerate().filter(|(_, b)| !b.text().is_empty()) {
            let line = block.text().lines().count() / 2;
            let at = block.text().split_inclusive('\n').take(line + 1).map(str::len).sum::<usize>();
            let at = at - usize::from(block.text()[..at].ends_with('\n'));
            let text = format!("{}x{}", &block.text()[..at], &block.text()[at..]);
            let mut row = page.row().to_vec();
            row[i] = Arc::new(Block::new(block.id, block.depth, text, Stamp::new(4, 0)));
            let changed = written(&name, &page_of(&name, row), &read.look);
            let (old, new): (Vec<_>, Vec<_>) = (lines(&bytes), lines(&changed));
            let same_before = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
            let same_after = old[same_before..]
                .iter()
                .rev()
                .zip(new[same_before..].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            // an opening fence may get its closing line, a head its blank line
            assert!(old.len() - same_before - same_after <= 1, "{name}, {:?}: {old:?}\n{new:?}", block.text());
        }
    }
}

/// Another program writes the file; the page keeps its blocks, and all he wrote keeps its form.
#[test]
fn the_form_of_a_foreign_version_hangs_on_the_blocks_of_the_page() {
    let (page, read) = as_read("a.md", b"- a\nlazy\n-   b\n", Kind::Markdown);
    let now = b"- a\nlazy\n-   b\n     more\n";
    let his = as_read("a.md", now, Kind::Markdown).0;
    let b = Block::new(page.row()[2].id, 0, his.row()[2].text().to_owned(), Stamp::new(5, 0));
    let stands = vec![page.row()[0].clone(), page.row()[1].clone(), Arc::new(b)];
    let look = look_of(now, &stands, &read.look);
    assert_eq!(written("a.md", &page_of("a.md", stands.clone()), &look), now);
    let new = Arc::new(Block::new(BlockId(Stamp::new(9, 0)), 0, "new".to_owned(), Stamp::new(9, 1)));
    let after = [&stands[..], &[new]].concat();
    assert_eq!(
        String::from_utf8(written("a.md", &page_of("a.md", after), &look)).unwrap(),
        "- a\nlazy\n-   b\n     more\n- new\n"
    );
    // the words are the same, so his form counts
    let look = look_of(b"- a\n  lazy\n-   b\n", page.row(), &read.look);
    assert_eq!(written("a.md", &page, &look), b"- a\n  lazy\n-   b\n");
    // what I had changed and he has not touched knows its older form
    let look = look_of(now, &stands, &read.look);
    assert_eq!(written("a.md", &page, &look), b"- a\nlazy\n-   b\n");
}

fn lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes).split_inclusive('\n').map(str::to_owned).collect()
}

#[test]
fn a_new_block_is_written_after_the_habits_of_the_file() {
    let cases = [
        ("a.md", "- a\n    - b\n", 2, "- a\n    - b\n        - new\n"),
        ("a.md", "- a\n\t- b", 1, "- a\n\t- b\n\t- new"),
        ("a.md", "- a\r\n- b\r\n", 0, "- a\r\n- b\r\n- new\r\n"),
        ("a.md", "", 0, "- new\n"),
        ("a.md", "title:: T\n", 0, "title:: T\n\n- new\n"),
        ("a.md", "title:: T\n\n- a\n\n\n", 0, "title:: T\n\n- a\n- new\n\n\n"),
        ("a.org", "* a\n** b\n", 2, "* a\n** b\n*** new\n"),
        ("a.org", "* a\n", 0, "* a\n* new\n"),
    ];
    for (name, before, depth, after) in cases {
        let (page, read) = as_read(name, before.as_bytes(), Kind::of(name).unwrap());
        let mut row = page.row().to_vec();
        row.push(Arc::new(Block::new(BlockId(Stamp::new(9, 0)), depth, "new".to_owned(), Stamp::new(9, 1))));
        assert_eq!(String::from_utf8(written(name, &page_of(name, row), &read.look)).unwrap(), after);
    }
}

#[test]
fn a_block_of_several_lines_and_an_empty_one() {
    let (page, read) = as_read("a.md", b"- a\n\t- b\n", Kind::Markdown);
    let mut row = page.row().to_vec();
    let new = |n, text: &str| Arc::new(Block::new(BlockId(Stamp::new(9, n)), 1, text.to_owned(), Stamp::new(9, n + 1)));
    row.extend([new(0, "one\ntwo\n\n  four"), new(100, ""), new(200, "end")]);
    let made = String::from_utf8(written("a.md", &page_of("a.md", row), &read.look)).unwrap();
    assert_eq!(made, "- a\n\t- b\n\t- one\n\t  two\n\n\t    four\n\t-\n\t- end\n");
}

/// What is typed in one block, and how the page is then read.
#[test]
fn a_half_typed_block_is_saved_as_it_will_be_read() {
    let cases = [
        ("a\n- milk", "a\n  milk\n  under\nlast\n"),
        ("a\n- milk\n- eggs", "a\n  milk\n  eggs\n  under\nlast\n"),
        ("a\n\n\n", "a\n  under\nlast\n"),
        ("- a", "- a\n  under\nlast\n"),
        ("```\ncode", "```\ncode\n  under\nlast\n"),
    ];
    for (typed, shown) in cases {
        let (page, read) = as_read("a.md", b"- x\n\t- under\n- last\n", Kind::Markdown);
        let mut row = page.row().to_vec();
        row[1] = Arc::new(Block::new(row[1].id, 0, typed.to_owned(), Stamp::new(9, 0)));
        let page = page_of("a.md", row);
        let done = write(&page, &read.look, &mut Stamps::of(3)).unwrap();
        written("a.md", &page, &read.look);
        let row = done.row[1..].iter().map(|b| format!("{}{}\n", "  ".repeat(b.depth.into()), b.text()));
        assert_eq!(row.collect::<String>(), shown, "{typed:?}");
    }
}

#[test]
fn an_opened_fence_does_not_swallow_the_next_block() {
    let (page, read) = as_read("a.md", b"- x\n- ```\n  code\n  ```\n- last\n", Kind::Markdown);
    let mut row = page.row().to_vec();
    row[1] = Arc::new(Block::new(row[1].id, 0, "```js\nlet".to_owned(), Stamp::new(9, 0)));
    let page = page_of("a.md", row);
    let done = write(&page, &read.look, &mut Stamps::of(3)).unwrap();
    assert_eq!(says(&done.row)[1..], [(0, "```js\nlet\n```".into()), (0, "```\ncode\n```".into()), (0, "last".into())]);
    assert_eq!(done.closing.0.len(), 1, "the page is to get the line, too");
}

/// The same row of numbers each time.
struct Chance(u64);
impl Chance {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (self.0 >> 33) as usize % n
    }
    fn of<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

const PIECES: [&str; 40] = [
    "word",
    "two words",
    " ",
    "  ",
    "\t",
    "\t\t",
    "- ",
    "-",
    "* ",
    "** ",
    "+ ",
    "1. ",
    "# ",
    "## H",
    "```",
    "```js",
    "~~~",
    "~~~~",
    "$$",
    "#+BEGIN_QUOTE",
    "#+END_QUOTE",
    "#+BEGIN_SRC",
    "#+END_SRC",
    "<!--",
    "-->",
    "id:: x",
    "collapsed:: true",
    ":LOGBOOK:",
    ":END:",
    ":PROPERTIES:",
    "TODO ",
    "> ",
    "| a | b |",
    "|--|--|",
    "<div>",
    "</div>",
    "\\begin{x}",
    "\\end{x}",
    "---",
    A_SIGN,
];
/// Stands for any of `sim_signs`.
const A_SIGN: &str = "é";

fn by_chance(chance: &mut Chance, lines: usize, ends: &[&str]) -> String {
    let mut text = String::new();
    for _ in 0..lines {
        for _ in 0..chance.below(4) {
            text.push_str(match chance.of(&PIECES) {
                A_SIGN => sim_signs::sample(chance.below(sim_signs::SAMPLES.len())),
                piece => piece,
            });
        }
        text.push_str(chance.of(ends));
    }
    text
}

#[test]
fn files_by_chance_come_back_and_can_be_changed() {
    let (mut refused, mut runs) = (0, 0);
    for seed in 0..4000 {
        let mut chance = Chance(seed);
        let name = ["a.md", "a.md", "a.org"][chance.below(3)];
        let ends: &[&str] = if chance.below(4) == 0 { &["\n", "\r\n"] } else { &["\n"] };
        let count = chance.below(14);
        let source = by_chance(&mut chance, count, ends);
        let (page, read) = as_read(name, source.as_bytes(), Kind::of(name).unwrap());
        if read.read_only.is_some() {
            continue;
        }
        assert_eq!(String::from_utf8(written(name, &page, &read.look)).unwrap(), source);
        let mut row = page.row().to_vec();
        if row.len() > 1 {
            let i = 1 + chance.below(row.len() - 1);
            let count = 1 + chance.below(3);
            let text = by_chance(&mut chance, count, &["\n"]);
            row[i] =
                Arc::new(Block::new(row[i].id, row[i].depth, text.trim_end_matches('\n').to_owned(), Stamp::new(9, 0)));
        }
        let page = page_of(name, row);
        runs += 1;
        match write(&page, &read.look, &mut Stamps::of(3)) {
            Ok(_) => drop(written(name, &page, &read.look)),
            Err(_) => refused += 1,
        }
    }
    assert!(refused * 400 < runs, "{refused} of {runs} not to be written");
}

/// Else the quote would take the next heading, and the page could not be written at all.
#[test]
fn a_quote_in_org_ends_before_the_next_block() {
    for text in [
        "* > a\n\n* b\n",
        "* a\n> b\nc\n\n** d\n",
        "* > a\n> \n\n\n* b\n",
        "* > a\n> \n\n\n* DOING \n:PROPERTIES:\n:p: 1\n:END:\n",
        "* a\n#+BEGIN_SRC\n> b\n#+END_SRC\n* c\n",
    ] {
        let mut stamps = Stamps::of(1);
        let row = read(text.as_bytes(), Kind::Org, &mut stamps).row;
        let page = Page::of(PageId(Stamp::new(0, 1)), "a".into(), "pages/a.org", row);
        let written = write(&page, &Look::new(Kind::Org), &mut stamps).expect("it can be written");
        assert_eq!(String::from_utf8(written.bytes).unwrap(), text);
    }
}
