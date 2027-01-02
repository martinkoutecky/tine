//! What nobody sees says the same as if it stood in the text, and comes back into the file where it was (P9).
use page::{
    Answer, Directory, GivenId, Kind, LinksLost, Settings, card_of, head_to_be, links_in, meaning, on_page, opened,
    read,
};
use rules::{Block, BlockId, Change, Edit, Letters, Page, PageId, Pages, Spot, Stamp, Stamps, apply};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PAGE: PageId = PageId(Stamp::new(0, 1));
/// Lines that programs keep for themselves, in every form in which a file can have them.
const KEPT: [(&str, Kind); 12] = [
    ("---\nid: 5f713e91-8a3c-4b04-a33a-c39482428e2d\n---\n\n- a\n", Kind::Markdown),
    ("---\nid: 5f713e91-8a3c-4b04-a33a-c39482428e2d\n---\nwords\n\n- a\n", Kind::Markdown),
    ("---\nid: 5f713e91-8a3c-4b04-a33a-c39482428e2d\ntitle: T\n---\nwords\n\n- a\n", Kind::Markdown),
    ("---\ntitle: T\ncollapsed: true\nicon: x\nid: 5f713e91-8a3c-4b04-a33a-c39482428e2d\n---\n\n- a\n", Kind::Markdown),
    ("---\nid: \"5f713e91-8a3c-4b04-a33a-c39482428e2d\"\ncreated-at: 1:: 2\n---\n\n- a\n", Kind::Markdown),
    ("id:: 5f713e91-8a3c-4b04-a33a-c39482428e2d\ntitle:: T\n\n- a\n", Kind::Markdown),
    ("id: 5f713e91-8a3c-4b04-a33a-c39482428e2d\n\n- a\n", Kind::Markdown),
    (
        "- a\n  id:: 5f713e91-8a3c-4b04-a33a-c39482428e2d\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:\n  words\n",
        Kind::Markdown,
    ),
    ("#+ID: 5f713e91-8a3c-4b04-a33a-c39482428e2d\n#+TITLE: T\n\n* a\n", Kind::Org),
    (":PROPERTIES:\n:ID: 5f713e91-8a3c-4b04-a33a-c39482428e2d\n:END:\n#+TITLE: T\n\n* a\n", Kind::Org),
    (":PROPERTIES:\n:ID: 5f713e91-8a3c-4b04-a33a-c39482428e2d\n:icon: x\n:END:\nwords\n\n* a\n", Kind::Org),
    ("* a\n:PROPERTIES:\n:ID: 5f713e91-8a3c-4b04-a33a-c39482428e2d\n:collapsed: true\n:END:\n", Kind::Org),
];

fn files_in(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_in(&path, found);
        } else if Kind::of(path.to_str().unwrap()).is_some() {
            found.push(path);
        }
    }
}

/// What a block says beside its words, in the order of the names.
fn says(block: &Block, kind: Kind) -> Vec<String> {
    let said = meaning(block, kind);
    let mut all: Vec<String> =
        said.property_lines().iter().map(|p| format!("{}={}", p.name.as_page(), p.value)).collect();
    all.extend(said.clocks.iter().map(|c| format!("clock {:?}", c.runs)));
    all.extend(links_in(block, kind, &Settings::default().properties).iter().map(|l| format!("link {}", l.name)));
    all.sort();
    all
}

#[test]
fn hidden_lines_say_what_they_said() {
    let mut files = vec![];
    files_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures"), &mut files);
    let of_files = files.iter().map(|p| (std::fs::read(p).unwrap(), Kind::of(p.to_str().unwrap()).unwrap()));
    let mut hides = 0;
    for (source, kind) in KEPT.iter().map(|(text, kind)| (text.as_bytes().to_vec(), *kind)).chain(of_files) {
        let row = read(&source, kind, &mut Stamps::of(1)).row;
        for (was, now) in row.iter().zip(on_page(&row, kind, page::Quiet::USUAL)) {
            hides += usize::from(now.hides_any());
            assert_eq!(says(&now, kind), says(was, kind), "of {:?}", was.text());
            assert_eq!(opened(&now, kind, &mut Stamps::of(2)).text(), was.text());
        }
    }
    assert!(hides > 50, "{hides}");
}

/// Wherever one writes in the words, the program's own lines are still said in the file, and are no words there.
#[test]
fn what_is_written_beside_them_takes_nothing_from_them() {
    for (source, kind) in KEPT {
        let row = read(source.as_bytes(), kind, &mut Stamps::of(1)).row;
        for (i, (was, now)) in
            row.iter().zip(on_page(&row, kind, page::Quiet::USUAL)).enumerate().filter(|(_, (_, now))| now.hides_any())
        {
            let kept = |block: &Block| {
                let said = meaning(block, kind);
                let all = said.property_lines().iter().filter(|p| p.name.is_bookkeeping());
                all.map(|p| format!("{}={}", p.name.as_page(), p.value)).collect::<Vec<_>>()
            };
            for (at, _) in now.text().char_indices().chain([(now.text().len(), ' ')]) {
                for typed in ["x", "\n"] {
                    let head = Arc::new(Block::new(BlockId(Stamp::new(0, 0)), 0, String::new(), Stamp::new(0, 0)));
                    let all = if i == 0 { vec![now.clone()] } else { vec![head, now.clone()] };
                    let mut pages = Pages::default();
                    pages.put(Arc::new(Page::of(PAGE, "a".into(), kind, all)));
                    let spot = Spot { page: PAGE, block: now.id, behind: now.behind(at) };
                    let edit = Edit(vec![Change::Type { spot, first: Stamps::of(3).one(), text: typed.into() }]);
                    let after = apply(&pages, &edit).get(PAGE).unwrap().row().last().unwrap().clone();
                    let (mut had, mut has) = (kept(was), kept(&opened(&after, kind, &mut Stamps::of(2))));
                    had.sort();
                    has.sort();
                    let file = opened(&after, kind, &mut Stamps::of(2)).text().to_owned();
                    // who writes between the lines `---` may make them words of his, as on any page
                    let end = now.text().rfind("---").map_or(0, |at| at + "---".len());
                    if at <= end && i == 0 && !now.text().is_empty() && has.is_empty() {
                        assert!(file.contains("\nid: "), "{file:?}");
                        continue;
                    }
                    assert_eq!(has, had, "{typed:?} at {at} of {:?} in {source:?}: {file:?}", now.text());
                }
            }
        }
    }
}

fn page_of(source: &str) -> Page {
    let found = read(source.as_bytes(), Kind::Markdown, &mut Stamps::of(1));
    Page::of(PAGE, "a".into(), "pages/a.md", on_page(&found.row, Kind::Markdown, page::Quiet::USUAL))
}

/// Of a block that has no words any more its id still says which it is.
#[test]
fn references_lead_to_a_block_whose_words_are_gone() {
    let id = GivenId::of("5f713e91-8a3c-4b04-a33a-c39482428e2d");
    let page =
        page_of("- a\n  id:: 5f713e91-8a3c-4b04-a33a-c39482428e2d\n- see ((5f713e91-8a3c-4b04-a33a-c39482428e2d))\n");
    let mut pages = Pages::default();
    pages.put(Arc::new(page.clone()));
    let first = page.blocks().next().unwrap();
    let letters = Letters { page: PAGE, block: first.id, runs: first.letters(0..first.text().len()) };
    let pages = apply(&pages, &Edit(vec![Change::Erase { letters }]));
    let after = pages.get(PAGE).unwrap();
    assert_eq!(after.block(first.id).unwrap().text(), "");
    let mut directory = Directory::new(&Settings::default());
    directory.read(&page, card_of(&page));
    assert_eq!(directory.links_lost([(&page, &**after)]), Answer::Is(LinksLost::default()));
    directory.change(&page, after);
    assert_eq!(directory.who_has(&id, &pages), Answer::Is(Some((PAGE, first.id))));
}

/// A head of which one sees nothing is still one: a first block of properties stays a block, as when the file is read.
#[test]
fn a_hidden_head_is_a_head() {
    assert_eq!(head_to_be(&page_of("created-at:: 17\n\n- mood:: x\n")), None);
    assert_eq!(head_to_be(&page_of("-\n- mood:: x\n")), None);
}
