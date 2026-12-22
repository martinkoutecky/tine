//! The physical layer's properties as tests, on the repository's page
//! corpora, on the model's witnesses and on generated pages. Each test named
//! after a theorem of the block-text model
//! (`docs/block-text-model/lean/BlockText.lean`) checks that theorem's
//! statement on this crate's reader:
//!
//! - `r0`: the lines, trailer included, concatenate to the file.
//! - `gap_total`, `gap_monotone`, `gap_strict`: a content offset maps to a file
//!   byte inside its block; the map is monotone, strictly so on the content.
//! - `text_address_inverse`, `content_newline`: a text byte maps to itself at
//!   one file byte; a `"\n"` maps to its line's break and the next line's
//!   removed indent.
//!
//! Content equality: every block's content is develop's `DocBlock.raw`
//! (`develop_reader`, the frozen reader).

#[path = "develop_reader.rs"]
mod develop_reader;

use crate::{lf_form, Format, Layout, Refusal};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A page's layout with the text it was read from.
#[derive(Debug)]
struct PageText<'a> {
    text: &'a str,
    layout: Layout,
}

impl std::ops::Deref for PageText<'_> {
    type Target = Layout;
    fn deref(&self) -> &Layout {
        &self.layout
    }
}

impl<'a> PageText<'a> {
    fn preamble_only(text: &'a str, format: Format) -> Self {
        let layout = Layout::preamble_only(text, format);
        Self { text, layout }
    }
    fn text(&self) -> &'a str {
        self.text
    }
    fn content(&self, lines: Range<usize>) -> String {
        self.layout.content(self.text, lines)
    }
}

/// What one page check covered.
#[derive(Default, Debug)]
struct Seen {
    pages: usize,
    slots: usize,
    refused: usize,
    mid_line: usize,
}

fn format_of(path: &Path) -> Format {
    match path.extension().and_then(|e| e.to_str()) {
        Some("org") => Format::Org,
        _ => Format::Markdown,
    }
}

fn read(text: &str, format: Format) -> Result<PageText<'_>, Refusal> {
    Layout::read(text, &lf_form(text), format).map(|layout| PageText { text, layout })
}

/// Block `n`'s content.
fn content(page: &PageText<'_>, n: usize) -> String {
    page.content(page.block(n))
}

/// Line `i`'s break.
fn brk<'a>(page: &PageText<'a>, i: usize) -> &'a str {
    &page.text()[page.end(i)..page.line(i).end]
}

/// The file bytes of `lines`.
fn bytes(page: &PageText<'_>, lines: Range<usize>) -> Range<usize> {
    page.line(lines.start).start..page.line(lines.end - 1).end
}

/// The lines of the preamble, then of each block.
fn owners(page: &PageText<'_>) -> Vec<Range<usize>> {
    let pre = page.slots().first().map_or(page.read_lines(), |s| s.line);
    let blocks = (0..page.slots().len()).map(|n| page.block(n));
    std::iter::once(0..pre).chain(blocks).collect()
}

/// R0, the map theorems and content equality, for one page.
fn check_read<'a>(text: &'a str, format: Format, seen: &mut Seen) -> Option<PageText<'a>> {
    seen.pages += 1;
    let org = format == Format::Org;
    let page = match read(text, format) {
        Ok(page) => page,
        Err(refusal) => {
            seen.refused += 1;
            seen.mid_line += usize::from(refusal == Refusal::SharedLine);
            assert!(
                develop_reader::blocks(text, org).is_err(),
                "{refusal:?} where develop reads {text:?}"
            );
            return None;
        }
    };
    r0_holds(&page);
    // Content equality with develop.
    let ours: Vec<(u32, String)> = (0..page.slots().len())
        .map(|n| (page.slots()[n].level, content(&page, n)))
        .collect();
    let develop = develop_reader::blocks(text, org);
    assert_eq!(ours, develop.expect("develop reads it"), "{text:?}");
    seen.slots += page.slots().len();
    map_theorems_hold(&page);
    check_breaks_against_lsdoc(&page, format);
    Some(page)
}

/// R0: the owners' lines and then the trailer's start where the previous
/// ended, and together they are the file. A line's text has no break and
/// follows what was removed; only the last line has no break; a trailer line
/// is an empty line.
fn r0_holds(page: &PageText<'_>) {
    let text = page.text();
    let mut at = 0;
    for owner in owners(page) {
        for i in owner {
            assert_eq!(page.line(i).start, at, "{text:?}");
            assert_eq!(page.payload(i).start, page.line(i).start + page.removed(i));
            assert_eq!(page.payload(i).end, page.end(i));
            assert!(!text[page.payload(i)].contains(['\n', '\r']), "{text:?}");
            at = page.line(i).end;
        }
    }
    assert_eq!(page.read_end(), at, "{text:?}");
    for i in page.read_lines()..page.lines().end {
        assert_eq!(page.line(i).start, at, "{text:?}");
        assert!(
            page.payload(i).is_empty() && page.removed(i) == 0,
            "{text:?}"
        );
        at = page.line(i).end;
    }
    for i in page.lines() {
        let last = i + 1 == page.lines().end;
        assert!(matches!(brk(page, i), "\n" | "\r\n" | "\r") || last && brk(page, i).is_empty());
    }
    assert_eq!(at, text.len(), "{text:?}");
}

/// Block `n`'s gaps: the file byte of every content offset, and two past the
/// end (which clamp to the end).
fn gaps(page: &PageText<'_>, n: usize) -> Vec<usize> {
    let len = content(page, n).len();
    (0..=len + 2)
        .map(|at| page.to_file(page.block(n), at))
        .collect()
}

/// `gap_total`: every gap of a block is inside the block's bytes.
fn gap_total_holds(page: &PageText<'_>) {
    for n in 0..page.slots().len() {
        let range = bytes(page, page.block(n));
        for gap in gaps(page, n) {
            assert!(range.start <= gap && gap <= range.end, "{:?}", page.text());
        }
    }
}

/// `gap_monotone`: a later offset never maps to an earlier byte.
fn gap_monotone_holds(page: &PageText<'_>) {
    for n in 0..page.slots().len() {
        assert!(
            gaps(page, n).windows(2).all(|w| w[0] <= w[1]),
            "{:?}",
            page.text()
        );
    }
}

/// `gap_strict`: on the content's offsets the map is strictly increasing. Its
/// premise, that the block is what the lexer reads, holds for every block read
/// from text, which is the only way to make one.
fn gap_strict_holds(page: &PageText<'_>) {
    for n in 0..page.slots().len() {
        let len = content(page, n).len();
        let gaps = gaps(page, n);
        assert!(
            gaps[..=len].windows(2).all(|w| w[0] < w[1]),
            "{:?}",
            page.text()
        );
    }
}

/// `text_address_inverse`: a text byte of the content is the file byte at its
/// gap, and no other offset has that gap.
fn text_address_inverse_holds(page: &PageText<'_>) {
    let text = page.text().as_bytes();
    for n in 0..page.slots().len() {
        let content = content(page, n);
        let gaps = gaps(page, n);
        for (i, byte) in content.bytes().enumerate().filter(|(_, b)| *b != b'\n') {
            assert_eq!(text[gaps[i]], byte, "{:?}", page.text());
            assert_eq!(
                gaps[..=content.len()]
                    .iter()
                    .filter(|g| **g == gaps[i])
                    .count(),
                1
            );
        }
    }
}

/// `content_newline`: a `"\n"` of the content spans exactly its line's
/// break and the next line's removed indent, and that break is a real one.
fn content_newline_holds(page: &PageText<'_>) {
    let text = page.text();
    for n in 0..page.slots().len() {
        let lines = page.block(n);
        let content = content(page, n);
        for j in lines.start..lines.end - 1 {
            let i = page.offset(j) + page.payload(j).len();
            assert_eq!(content.as_bytes()[i], b'\n');
            assert!(!brk(page, j).is_empty(), "{text:?}");
            let next = page.line(j + 1).start..page.payload(j + 1).start;
            let expected = format!("{}{}", brk(page, j), &text[next]);
            let (from, to) = (
                page.to_file(lines.clone(), i),
                page.to_file(lines.clone(), i + 1),
            );
            assert_eq!(&text[from..to], expected, "{text:?}");
        }
    }
}

/// Every map theorem, for one page.
fn map_theorems_hold(page: &PageText<'_>) {
    gap_total_holds(page);
    gap_monotone_holds(page);
    gap_strict_holds(page);
    text_address_inverse_holds(page);
    content_newline_holds(page);
}

/// lsdoc's own scan of the file (not its LF form) ends each header line where
/// this crate ends that physical line: the break kinds agree.
fn check_breaks_against_lsdoc(page: &PageText<'_>, format: Format) {
    let org = format == Format::Org;
    use crate::bound::{quote_depth_within, SOURCE_QUOTE_DEPTH_MAX};
    if !quote_depth_within(page.text(), SOURCE_QUOTE_DEPTH_MAX) {
        return;
    }
    let Ok(outline) = lsdoc::parse_outline(page.text(), if org { "org" } else { "md" }) else {
        return;
    };
    let lines: Vec<_> = page.lines().map(|i| page.line(i)).collect();
    let crlf: String = page
        .text()
        .split("\r\n")
        .map(|part| part.replace('\r', "\n"))
        .collect::<Vec<_>>()
        .join("\r\n");
    if let Ok(crlf) = lsdoc::parse_outline(&crlf, if org { "org" } else { "md" }) {
        let native: Vec<_> = crlf
            .headers
            .iter()
            .map(|h| (h.header_start, h.level))
            .collect();
        let ours: Vec<_> = (0..page.slots().len())
            .map(|n| (page.block_start(n).unwrap(), page.slots()[n].level))
            .collect();
        assert_eq!(native, ours, "outline of the CRLF text {crlf:?}");
    }
    for header in outline.headers {
        let i = lines.partition_point(|l| l.start <= header.line.start) - 1;
        assert_eq!(
            lines[i],
            header.line.start..header.line.end,
            "{:?}",
            page.text()
        );
    }
}

/// Deterministic xorshift64*.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
    fn word(&mut self) -> String {
        let len = 1 + self.below(6);
        (0..len)
            .map(|_| (b'a' + self.below(26) as u8) as char)
            .collect()
    }
}

/// A generated page: random nesting, LF/CRLF/CR breaks, tabs and spaces,
/// blank and whitespace-only lines, headers mid-line, a missing final break.
fn generate(rng: &mut Rng) -> (String, Format) {
    let format = if rng.below(2) == 0 {
        Format::Markdown
    } else {
        Format::Org
    };
    let page_break = rng.pick(&["\n", "\r\n", "\r", ""]);
    let mut out = String::new();
    let lines = 1 + rng.below(12);
    for i in 0..lines {
        let indent: String = (0..rng.below(4))
            .map(|_| rng.pick(&["  ", "\t", " "]))
            .collect();
        let words = format!("{} {}", rng.word(), rng.word());
        let line = match rng.below(17) {
            0..=3 => format!("{indent}{}{words}", rng.pick(&["- ", "-", "-\t", "-  "])),
            4 => format!("{}{words}", rng.pick(&["# ", "## ", "  # "])),
            5 | 6 => format!("{} {words}", rng.pick(&["*", "**", "***"])),
            7 => format!("{indent}{words}"),
            8 => rng.pick(&["", " ", "\t ", "  "]).to_string(),
            9 => format!(
                "{indent}{}",
                rng.pick(&["```", "```js", "#+BEGIN_QUOTE", "#+END_QUOTE"])
            ),
            10 => format!(
                "{indent}{}",
                rng.pick(&["a:: b", ":PROPERTIES:", ":END:", ":id: x", "id:: y"])
            ),
            11 => format!(
                "{}",
                rng.pick(&[
                    ":END: # Kept",
                    "- $$x$$ # #+BEGIN_NOTE",
                    "x # y",
                    "#+END_NOTE"
                ])
            ),
            12 => format!("{indent}> {words}"),
            13 => format!("{indent}- TODO {words}"),
            14 => format!(
                "{indent}{}",
                rng.pick(&["$$", "#+BEGIN_SRC", "#+END_SRC", "---"])
            ),
            // Bare headers: the marker, then content or nothing.
            15 => format!(
                "{indent}{}",
                rng.pick(&["-", "-\t", "-# H", "-## H", "*", "**", "*\x0cT", "-\tT"])
            ),
            _ => format!("{indent}{} {words}", rng.pick(&["1.", "+", "|"])),
        };
        out.push_str(&line);
        let brk = match page_break {
            "" => rng.pick(&["\n", "\r\n", "\r"]),
            brk => brk,
        };
        if i + 1 < lines || rng.below(3) > 0 {
            out.push_str(brk);
        }
    }
    (out, format)
}

#[test]
fn generated_pages() {
    let started = std::time::Instant::now();
    let mut rng = Rng(0x7469_6e65_7465_7874);
    let mut seen = Seen::default();
    for _ in 0..20_000 {
        let (text, format) = generate(&mut rng);
        check_read(&text, format, &mut seen);
    }
    println!("generated: {seen:?} in {:?}", started.elapsed());
    assert_eq!(seen.pages, 20_000);
    assert!(seen.mid_line > 100, "{seen:?}");
}

/// The repository's page corpora: the kitchen-sink and mock graphs, the Org
/// graph (`kalem/logseq-org`), the Guide, and the tine-index, tine-store and
/// tine-graph-features and tine-render fixtures.
fn corpus_files() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in [
        "src/fixtures",
        "src/mock",
        "samples",
        "scripts/fixtures",
        "crates/tine-ops/src/guide/templates",
        "crates/tine-index/src/query/fixtures",
        "crates/tine-index/tests",
        "crates/tine-store/tests",
        "crates/tine-graph-features/tests",
        "crates/tine-render/tests",
    ] {
        walk(&root.join(dir), &mut files);
    }
    files.sort();
    files
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, out);
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("md" | "org")
        ) {
            out.push(path);
        }
    }
}

#[test]
fn repository_corpora() {
    let mut seen = Seen::default();
    let files = corpus_files();
    let org = files.iter().filter(|f| format_of(f) == Format::Org).count();
    assert!(
        files.len() > 200 && org > 15,
        "{} files, {org} org",
        files.len()
    );
    let mut not_utf8 = 0;
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            not_utf8 += 1;
            continue;
        };
        check_read(&text, format_of(path), &mut seen);
    }
    println!(
        "corpora: {} files, {not_utf8} not UTF-8, {seen:?}",
        files.len()
    );
    assert!(seen.slots > 2_000, "{seen:?}");
}

/// A private corpus: R0 and content equality over every page
/// under `TINE_TEXT_CORPUS`. Never run on a lane.
#[test]
#[ignore = "needs TINE_TEXT_CORPUS"]
fn private_corpus() {
    let dir = std::env::var("TINE_TEXT_CORPUS").expect("TINE_TEXT_CORPUS");
    let mut files = Vec::new();
    walk(Path::new(&dir), &mut files);
    let mut seen = Seen::default();
    for path in &files {
        if let Ok(text) = std::fs::read_to_string(path) {
            check_read(&text, format_of(path), &mut seen);
        }
    }
    println!("private corpus: {} files, {seen:?}", files.len());
    assert!(!files.is_empty());
}

/// Mid-line headers: an outline header that starts inside a physical line, or
/// a second header on one line, refuses the page, as develop refuses both
/// (shown as page text).
#[test]
fn h2_headers_mid_line_refuse_the_page() {
    for text in [
        ":PROPERTIES:\n:key: value\n:END: # Kept\nnext:: property\n",
        "- $$x$$ # #+BEGIN_NOTE\r\nx\r\n#+END_NOTE",
    ] {
        let mut seen = Seen::default();
        assert!(check_read(text, Format::Markdown, &mut seen).is_none());
        assert_eq!(seen.mid_line, 1, "{text:?}");
        assert!(develop_reader::blocks(text, false).is_err());
    }
}

/// Lines end at LF, CRLF and every other CR, and the LF form has the same
/// lines (tine-index's `physical_lines` specimens, which this replaces).
#[test]
fn lines_end_where_the_lf_form_ends_them() {
    for text in [
        "",
        "a",
        "a\n",
        "a\r",
        "a\r\n",
        "a\rb\nc\r\nd",
        "\r\r\n",
        "\n\r",
        "\r\n\r\n",
        "a\r\rb",
        "- x\r  y\r- z",
    ] {
        let page = PageText::preamble_only(text, Format::Markdown);
        let lf = lf_form(text);
        let lf_lines: Vec<&str> = lf.split_inclusive('\n').collect();
        assert_eq!(page.lines().len(), lf_lines.len(), "{text:?}");
        for (i, lf_line) in lf_lines.iter().enumerate() {
            let (range, brk) = (page.line(i), page.end(i));
            assert_eq!(&text[range.start..brk], lf_line.trim_end_matches('\n'));
            assert_eq!(range.end == brk, !lf_line.ends_with('\n'), "{text:?}");
        }
    }
}

/// Org does not read a file's final empty lines; Markdown does not read a
/// file that is one empty line. Those lines are the trailer.
#[test]
fn the_trailer_is_what_the_reader_does_not_read() {
    let trailer = |text: &'static str, format| {
        let page = read(text, format).unwrap();
        let lines: Vec<_> = (page.read_lines()..page.lines().end)
            .map(|i| (page.line(i), brk(&page, i)))
            .collect();
        (page.read_end(), lines)
    };
    let page = read("* a\nb\n\r\n\n", Format::Org).unwrap();
    assert_eq!(content(&page, 0), "a\nb");
    assert_eq!(bytes(&page, page.block(0)), 0..6);
    assert_eq!(
        trailer("* a\nb\n\r\n\n", Format::Org),
        (6, vec![(6..8, "\r\n"), (8..9, "\n")])
    );
    let page = read("- a\nb\n\n", Format::Markdown).unwrap();
    assert_eq!(content(&page, 0), "a\nb\n");
    assert_eq!(trailer("- a\nb\n\n", Format::Markdown), (7, vec![]));
    assert_eq!(trailer("\r\n", Format::Markdown), (0, vec![(0..2, "\r\n")]));
    // Final breaks of mixed kinds are all the trailer's.
    assert_eq!(
        trailer("* T\r\n\n\r", Format::Org),
        (5, vec![(5..6, "\n"), (6..7, "\r")])
    );
}

#[test]
fn develops_refusals_are_kept() {
    let deep = format!("- {}x\n", "> ".repeat(200));
    assert_eq!(read(&deep, Format::Markdown).unwrap_err(), Refusal::Unowned);
}

/// The pages every theorem test runs on: generated pages, then every UTF-8
/// page of the repository's corpora. Read once per test process.
fn cases() -> &'static [(String, Format)] {
    static CASES: OnceLock<Vec<(String, Format)>> = OnceLock::new();
    CASES.get_or_init(|| {
        let mut rng = Rng(0x6c65_616e_2d62_7478);
        let mut cases: Vec<_> = (0..4_000).map(|_| generate(&mut rng)).collect();
        for path in corpus_files() {
            if let Ok(text) = std::fs::read_to_string(&path) {
                cases.push((text, format_of(&path)));
            }
        }
        cases
    })
}

/// Run `check` on every page of [`cases`] that has a physical layer, with a
/// generator; returns how many pages it ran on.
fn on_cases(mut check: impl FnMut(&PageText<'_>, &mut Rng)) -> usize {
    let mut rng = Rng(0x7468_656f_7265_6d73);
    let mut pages = 0;
    for (text, format) in cases() {
        if let Ok(page) = read(text, *format) {
            pages += 1;
            check(&page, &mut rng);
        }
    }
    assert!(pages > 3_000, "{pages} pages");
    pages
}

#[test]
fn r0() {
    on_cases(|page, _| r0_holds(page));
}

#[test]
fn gap_total() {
    on_cases(|page, _| gap_total_holds(page));
}

#[test]
fn gap_monotone() {
    on_cases(|page, _| gap_monotone_holds(page));
}

#[test]
fn gap_strict() {
    on_cases(|page, _| gap_strict_holds(page));
}

#[test]
fn text_address_inverse() {
    on_cases(|page, _| text_address_inverse_holds(page));
}

#[test]
fn content_newline() {
    on_cases(|page, _| content_newline_holds(page));
}

/// The reader's answers on mixed breaks, bare CRs, multibyte content, a
/// trailer row, an empty file and a header cut into a line body.
#[test]
fn reader_witnesses() {
    let md = Format::Markdown;
    let org = Format::Org;
    let ok = |text: &'static str, format| read(text, format).unwrap();
    // Each content line keeps its own break; content joins them with LF.
    let (a, b) = (
        "- T\r\n  old\n  tail\r\n- Next\n",
        "- T\n  old\r\n  tail\r\n- Next\n",
    );
    for text in [a, b] {
        let page = check_read(text, md, &mut Seen::default()).unwrap();
        assert_eq!(content(&page, 0), "T\nold\ntail");
    }
    let kinds = |text| {
        let page = ok(text, md);
        page.block(0).map(|i| brk(&page, i)).collect::<Vec<_>>()
    };
    assert_eq!(kinds(a), ["\r\n", "\n", "\r\n"]);
    assert_eq!(kinds(b), ["\n", "\r\n", "\r\n"]);
    // A continuation's indent is removed whatever the line's break.
    assert_eq!(content(&ok("- a\n\t- bc\r\n\t  d\r", md), 1), "bc\nd");
    // Multibyte content under each header and ending.
    for (format, text) in [
        (md, "- éö\n"),
        (md, "- éö\r\n"),
        (md, "- éö\r"),
        (md, "- éö"),
        (org, "* éö\n"),
        (org, "* éö\r\n"),
        (org, "* éö\r"),
        (org, "* éö"),
    ] {
        assert_eq!(content(&ok(text, format), 0), "éö", "{text:?}");
    }
    // `* T\n\n`: one content row and one trailer row.
    let page = ok("* T\n\n", org);
    assert_eq!(content(&page, 0), "T");
    assert_eq!((page.read_lines(), page.lines().end), (1, 2));
    assert_eq!((page.line(1), brk(&page, 1)), (4..5, "\n"));
    // Three real break kinds and a nonempty last row in one block.
    let mixed = "- A\n B\r C\r\n D";
    let page = ok(mixed, md);
    let breaks: Vec<_> = page.lines().map(|i| brk(&page, i)).collect();
    assert_eq!(breaks, ["\n", "\r", "\r\n", ""]);
    assert_eq!(content(&page, 0), "A\nB\nC\nD");
    assert_eq!(
        [3, 4, 5, 6].map(|i| page.to_file(page.block(0), i)),
        [6, 8, 9, 12]
    );
    // An empty file has no lines.
    assert_eq!(ok("", org).lines().len(), 0);
    // A header cut into a line body refuses the page.
    let text = ":PROPERTIES:\n:key: value\n:END: # Kept\n";
    assert_eq!(read(text, md).unwrap_err(), Refusal::SharedLine);
    // `-#xH` is no header; `- #xH` is one.
    assert_eq!(ok("-#xH\n", md).slots().len(), 0);
    assert_eq!(ok("- #xH\n", md).slots().len(), 1);
    // A bare CR inside a header's first line breaks it.
    for (format, header, first) in [(org, "* a", "a"), (md, "- a", "a"), (md, "# a", "# a")] {
        for tail in ["\rb\n", "\rb\nc\n"] {
            let text = format!("{header}{tail}");
            let page = read(&text, format).unwrap();
            assert!(
                content(&page, 0).starts_with(&format!("{first}\nb")),
                "{text:?}"
            );
        }
    }
}
