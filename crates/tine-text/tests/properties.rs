//! The physical layer's properties as tests, on the repository's page
//! corpora, on the model's witnesses and on generated pages. Each test named
//! after a theorem of the block-text model
//! (`docs/block-text-model/lean/BlockText.lean`) checks that theorem's
//! statement on this crate's reader:
//!
//! - `r0`: the pieces, trailers included, concatenate to the file.
//! - `gap_total`, `gap_monotone`, `gap_strict`: a content offset maps to a file
//!   byte inside its slot; the map is monotone, strictly so on the content.
//! - `text_address_inverse`, `content_newline`: a text byte maps to itself at
//!   one file byte; a `"\n"` maps to its line's break and the next line's
//!   removed indent.
//!
//! Content equality: every slot's content is develop's `DocBlock.raw`
//! (`develop_reader`, the frozen reader).

mod develop_reader;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tine_text::{Break, Format, Owner, PageText};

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

/// The owners of `page`, in file order.
fn owners(page: &PageText<'_>) -> impl Iterator<Item = Owner> {
    std::iter::once(Owner::Preamble).chain((0..page.slots().len()).map(Owner::Slot))
}

/// R0, the map theorems and content equality, for one page.
fn check_read<'a>(text: &'a str, format: Format, seen: &mut Seen) -> Option<PageText<'a>> {
    seen.pages += 1;
    let org = format == Format::Org;
    let page = match PageText::read(text.as_bytes(), format) {
        Ok(page) => page,
        Err(refusal) => {
            seen.refused += 1;
            assert!(
                develop_reader::blocks(text, org).is_err(),
                "{refusal:?} where develop reads {text:?}"
            );
            return None;
        }
    };
    r0_holds(&page);
    // Content equality with develop, where develop gives the page an outline.
    let develop = develop_reader::blocks(text, org);
    let representable =
        (0..page.slots().len()).all(|n| page.opens_line(n) && !page.slots()[n].opaque());
    if representable {
        let ours: Vec<(u32, String)> = (0..page.slots().len())
            .map(|n| (page.slots()[n].level(), page.content(n)))
            .collect();
        assert_eq!(ours, develop.expect("develop reads it"), "{text:?}");
    } else {
        seen.mid_line += 1;
        assert!(develop.is_err(), "develop reads {text:?}");
    }
    seen.slots += page.slots().len();
    map_theorems_hold(&page);
    check_breaks_against_lsdoc(&page);
    Some(page)
}

/// R0: each owner's pieces and then its trailer pieces start where the
/// previous ended, and together they are the file. Only the last owner has a
/// trailer, and a trailer piece is an empty line.
fn r0_holds(page: &PageText<'_>) {
    let text = page.text();
    let last = match page.slots().len() {
        0 => Owner::Preamble,
        n => Owner::Slot(n - 1),
    };
    let mut at = 0;
    for owner in owners(page) {
        assert_eq!(page.range(owner).start, at, "{owner:?} of {text:?}");
        for piece in page.pieces(owner) {
            assert_eq!(piece.layout.start, at, "{text:?}");
            assert_eq!(piece.layout.end, piece.text.start);
            assert_eq!(piece.text.end, piece.brk.start);
            assert_eq!(&text[piece.brk.clone()], piece.kind.as_str(), "{text:?}");
            assert!(!text[piece.text.clone()].contains(['\n', '\r']), "{text:?}");
            at = piece.brk.end;
        }
        if owner == last {
            assert_eq!(page.read_end(), at, "{text:?}");
        }
        for piece in page.trailer(owner) {
            assert_eq!(owner, last, "{text:?}");
            assert_eq!(piece.layout.start, at, "{text:?}");
            assert!(piece.layout.is_empty() && piece.text.is_empty(), "{text:?}");
            assert_eq!(&text[piece.brk.clone()], piece.kind.as_str(), "{text:?}");
            at = piece.brk.end;
        }
        assert_eq!(page.range(owner).end, at, "{owner:?} of {text:?}");
    }
    assert_eq!(at, text.len(), "{text:?}");
}

/// Slot `n`'s gaps: the file byte of every content offset, and two past the
/// end (which clamp to the end).
fn gaps(page: &PageText<'_>, n: usize) -> Vec<usize> {
    let map = page.content_map(Owner::Slot(n));
    (0..=map.len() + 2).map(|at| map.to_file(at)).collect()
}

/// `gap_total`: every gap of a slot is inside the slot's bytes.
fn gap_total_holds(page: &PageText<'_>) {
    for n in 0..page.slots().len() {
        let range = page.range(Owner::Slot(n));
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
/// premise, that the slot is what the lexer reads, holds for every slot read
/// from bytes, which is the only way to make one.
fn gap_strict_holds(page: &PageText<'_>) {
    for n in 0..page.slots().len() {
        let len = page.content_map(Owner::Slot(n)).len();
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
        let content = page.content(n);
        let map = page.content_map(Owner::Slot(n));
        let gaps = gaps(page, n);
        for (i, byte) in content.bytes().enumerate().filter(|(_, b)| *b != b'\n') {
            assert_eq!(text[gaps[i]], byte, "{:?}", page.text());
            assert_eq!(map.to_content(gaps[i]), i);
            assert_eq!(
                gaps[..=content.len()]
                    .iter()
                    .filter(|g| **g == gaps[i])
                    .count(),
                1
            );
        }
        // From the file side: every byte of the slot has an offset, and a text
        // byte's offset maps back to it.
        let pieces: Vec<_> = map.pieces().collect();
        for file in page.range(Owner::Slot(n)) {
            let at = map.to_content(file);
            assert!(at <= content.len());
            if pieces.iter().any(|(_, p)| p.text.contains(&file)) {
                assert_eq!(map.to_file(at), file, "{:?}", page.text());
            }
        }
    }
}

/// `content_newline`: a `"\n"` of the content spans exactly its line's
/// break and the next line's removed indent, and that break is a real one.
fn content_newline_holds(page: &PageText<'_>) {
    let text = page.text();
    for n in 0..page.slots().len() {
        let map = page.content_map(Owner::Slot(n));
        let pieces: Vec<_> = map.pieces().collect();
        for pair in pieces.windows(2) {
            let ((at, piece), (_, next)) = (&pair[0], &pair[1]);
            let i = at + piece.text.len();
            assert_eq!(page.content(n).as_bytes()[i], b'\n');
            assert!(matches!(piece.kind, Break::Lf | Break::CrLf | Break::Cr));
            let expected = format!("{}{}", &text[piece.brk.clone()], &text[next.layout.clone()]);
            assert_eq!(
                &text[map.to_file(i)..map.to_file(i + 1)],
                expected,
                "{text:?}"
            );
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
fn check_breaks_against_lsdoc(page: &PageText<'_>) {
    let org = page.format() == Format::Org;
    use tine_text::bound::{quote_depth_within, SOURCE_QUOTE_DEPTH_MAX};
    if !quote_depth_within(page.text(), SOURCE_QUOTE_DEPTH_MAX) {
        return;
    }
    let Ok(outline) = lsdoc::parse_outline(page.text(), if org { "org" } else { "md" }) else {
        return;
    };
    let lines: Vec<_> = (0..page.line_count()).map(|i| page.line(i).0).collect();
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
        let ours: Vec<_> = page
            .slots()
            .iter()
            .map(|s| (s.start(), s.level()))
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
/// graph (`kalem/logseq-org`), the Guide, and the tine-core, tine-store and
/// tine-graph-features fixtures.
fn corpus_files() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in [
        "src/fixtures",
        "src/mock",
        "samples",
        "scripts/fixtures",
        "crates/tine-guide/src/templates",
        "crates/tine-core/src/query/fixtures",
        "crates/tine-core/tests",
        "crates/tine-store/tests",
        "crates/tine-graph-features/tests",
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
        let bytes = std::fs::read(path).unwrap();
        let Ok(text) = std::str::from_utf8(&bytes) else {
            let refusal = PageText::read(&bytes, format_of(path)).unwrap_err();
            assert_eq!(refusal, tine_text::Refusal::NotUtf8);
            not_utf8 += 1;
            continue;
        };
        check_read(text, format_of(path), &mut seen);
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

/// Mid-line headers: an outline header that starts inside a physical line opens a
/// slot there; the line's first bytes stay with the owner before it. Develop
/// refuses both pages (shown as page text).
#[test]
fn h2_headers_mid_line_open_slots_inside_the_line() {
    let text = ":PROPERTIES:\n:key: value\n:END: # Kept\nnext:: property\n";
    let page = check_read(text, Format::Markdown, &mut Seen::default()).unwrap();
    assert_eq!(page.slots().len(), 1);
    assert!(!page.opens_line(0));
    assert_eq!(page.content(0), " # Kept\nnext:: property");
    let last = page.pieces(Owner::Preamble).last().unwrap();
    assert_eq!((&text[last.text], last.kind), (":END:", Break::Continues));

    let text = "- $$x$$ # #+BEGIN_NOTE\r\nx\r\n#+END_NOTE";
    let page = check_read(text, Format::Markdown, &mut Seen::default()).unwrap();
    let slots: Vec<_> = (0..2)
        .map(|n| (page.slots()[n].level(), page.content(n)))
        .collect();
    assert_eq!(
        slots,
        [
            (1, "$$x$$".to_string()),
            (2, " # #+BEGIN_NOTE\nx\n#+END_NOTE".to_string())
        ]
    );
    assert!(develop_reader::blocks(text, false).is_err());
}

/// Lines end at LF, CRLF and every other CR, and the LF form has the same
/// lines (tine-core's `physical_lines` specimens, which this replaces).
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
        let lf = tine_text::lf_form(text);
        let lf_lines: Vec<&str> = lf.split_inclusive('\n').collect();
        assert_eq!(page.line_count(), lf_lines.len(), "{text:?}");
        for (i, lf_line) in lf_lines.iter().enumerate() {
            let (range, brk) = page.line(i);
            assert_eq!(&text[range.start..brk], lf_line.trim_end_matches('\n'));
            assert_eq!(range.end == brk, !lf_line.ends_with('\n'), "{text:?}");
        }
    }
}

/// Org does not read a file's final empty lines; Markdown does not read a
/// file that is one empty line. Those lines are the last owner's trailer.
#[test]
fn the_trailer_is_what_the_reader_does_not_read() {
    let trailer = |text: &'static [u8], format| {
        let page = PageText::read(text, format).unwrap();
        let last = page
            .slots()
            .len()
            .checked_sub(1)
            .map_or(Owner::Preamble, Owner::Slot);
        let pieces: Vec<_> = page.trailer(last).map(|p| (p.range(), p.kind)).collect();
        (page.read_end(), pieces)
    };
    let page = PageText::read(b"* a\nb\n\r\n\n", Format::Org).unwrap();
    assert_eq!(page.content(0), "a\nb");
    assert_eq!(page.range(Owner::Slot(0)), 0..9);
    assert_eq!(
        trailer(b"* a\nb\n\r\n\n", Format::Org),
        (6, vec![(6..8, Break::CrLf), (8..9, Break::Lf)])
    );
    let page = PageText::read(b"- a\nb\n\n", Format::Markdown).unwrap();
    assert_eq!(page.content(0), "a\nb\n");
    assert_eq!(trailer(b"- a\nb\n\n", Format::Markdown), (7, vec![]));
    assert_eq!(
        trailer(b"\r\n", Format::Markdown),
        (0, vec![(0..2, Break::CrLf)])
    );
    // Final breaks of mixed kinds are all the last slot's.
    assert_eq!(
        trailer(b"* T\r\n\n\r", Format::Org),
        (5, vec![(5..6, Break::Lf), (6..7, Break::Cr)])
    );
}

#[test]
fn develops_refusals_are_kept() {
    let deep = format!("- {}x\n", "> ".repeat(200));
    assert_eq!(
        PageText::read(deep.as_bytes(), Format::Markdown).unwrap_err(),
        tine_text::Refusal::Unowned
    );
    assert_eq!(
        PageText::read(b"- \xff\n", Format::Markdown).unwrap_err(),
        tine_text::Refusal::NotUtf8
    );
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
        if let Ok(page) = PageText::read_text(text, *format) {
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
    let read = |text: &'static str, format| PageText::read(text.as_bytes(), format).unwrap();
    // Each content line keeps its own break; content joins them with LF.
    let (a, b) = (
        "- T\r\n  old\n  tail\r\n- Next\n",
        "- T\n  old\r\n  tail\r\n- Next\n",
    );
    for text in [a, b] {
        let page = check_read(text, md, &mut Seen::default()).unwrap();
        assert_eq!(page.content(0), "T\nold\ntail");
    }
    let kinds = |text| {
        read(text, md)
            .pieces(Owner::Slot(0))
            .map(|p| p.kind)
            .collect::<Vec<_>>()
    };
    assert_eq!(kinds(a), [Break::CrLf, Break::Lf, Break::CrLf]);
    assert_eq!(kinds(b), [Break::Lf, Break::CrLf, Break::CrLf]);
    // A continuation's indent is removed whatever the line's break.
    assert_eq!(read("- a\n\t- bc\r\n\t  d\r", md).content(1), "bc\nd");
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
        assert_eq!(read(text, format).content(0), "éö", "{text:?}");
    }
    // `* T\n\n`: one content row and one trailer row.
    let page = read("* T\n\n", org);
    assert_eq!(page.content(0), "T");
    let trailer: Vec<_> = (page.trailer(Owner::Slot(0)))
        .map(|p| (p.range(), p.kind))
        .collect();
    assert_eq!(trailer, [(4..5, Break::Lf)]);
    // Three real break kinds and a nonempty last row in one slot.
    let mixed = "- A\n B\r C\r\n D";
    let lexed: Vec<Break> = tine_text::lines(mixed).map(|(_, brk)| brk).collect();
    assert_eq!(lexed, [Break::Lf, Break::Cr, Break::CrLf, Break::Eof]);
    let page = read(mixed, md);
    assert_eq!(page.content(0), "A\nB\nC\nD");
    let map = page.content_map(Owner::Slot(0));
    assert_eq!([3, 4, 5, 6].map(|i| map.to_file(i)), [6, 8, 9, 12]);
    // An empty file has no lines.
    assert_eq!(read("", org).line_count(), 0);
    // A header cut into a line body: its first row has no removed prefix.
    let page = read(":PROPERTIES:\n:key: value\n:END: # Kept\n", md);
    assert!(!page.opens_line(0));
    let first = page.pieces(Owner::Slot(0)).next().unwrap();
    assert_eq!(first.layout.start, page.slots()[0].start());
    r0_holds(&page);
    // `-#xH` is no header; `- #xH` is one.
    assert_eq!(read("-#xH\n", md).slots().len(), 0);
    assert_eq!(read("- #xH\n", md).slots().len(), 1);
    // A bare CR inside a header's first line breaks it.
    for (format, header, first) in [(org, "* a", "a"), (md, "- a", "a"), (md, "# a", "# a")] {
        for tail in ["\rb\n", "\rb\nc\n"] {
            let text = format!("{header}{tail}");
            let page = PageText::read(text.as_bytes(), format).unwrap();
            assert!(
                page.content(0).starts_with(&format!("{first}\nb")),
                "{text:?}"
            );
        }
    }
}
