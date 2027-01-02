//! Hidden lines against the same words without any: whatever is done to the words, and whatever of it is undone, the
//! words are the same letters in both, and each hidden line is whole and in its order.
use super::law::{Chance, Made};
use super::small::Graph;
use acts::{Back, Cursor, Fold, Outcome, What};
use page::{Kind, closing, meaning, on_page, opened, read};
use rules::{
    Block, BlockId, Change, Edit, Fate, Fresh, Letters, Page, PageId, Pages, Place, Run, Spot, Stamp, Stamps, apply,
};
use std::collections::BTreeMap;
use std::sync::Arc;

const PAGE: PageId = PageId(Stamp::new(0, 1));
const ONE: BlockId = BlockId(Stamp::new(0, 2));
const TWO: BlockId = BlockId(Stamp::new(0, 3));

/// A block of these lines, those that begin with `/` hidden; and the block of the others alone, with the same letters. What is
/// hidden before all words has its line end behind it.
fn both(id: BlockId, lines: &[&str], stamps: &mut Stamps) -> [Block; 2] {
    let text = lines.join("\n");
    let all = Block::new(id, 0, text.clone(), stamps.take(text.len() + 1).first);
    let (mut hidden, mut at) = (vec![], 0);
    for line in lines {
        let end = at + line.len();
        if line.starts_with('/') {
            let is_first = hidden.iter().map(std::ops::Range::len).sum::<usize>() == at;
            hidden.push(if is_first { at..(end + 1).min(text.len()) } else { at - 1..end });
        }
        at = end + 1;
    }
    let with = all.hiding(&hidden);
    let words = Block::of(id, 0, with.text().to_owned(), with.letters(0..with.text().len()));
    [with, words]
}

fn pages(blocks: Vec<Block>) -> Pages {
    let head = Block::new(BlockId(Stamp::new(0, 9)), 0, String::new(), Stamp::new(0, 9));
    let row = std::iter::once(head).chain(blocks).map(Arc::new).collect();
    let mut pages = Pages::default();
    pages.put(Arc::new(Page::of(PAGE, "a".into(), Kind::Markdown, row)));
    pages
}
fn block(pages: &Pages, id: BlockId) -> &Block {
    pages.get(PAGE).unwrap().block(id).unwrap()
}
fn hidden(block: &Block) -> Vec<String> {
    let lines = block.stretches().iter().filter_map(|s| match &s.fate {
        Fate::Hidden(text) => Some(text.trim().split('\n').map(str::to_owned).collect::<Vec<_>>()),
        _ => None,
    });
    lines.flatten().collect()
}

/// Something that is done to the words of a block.
fn act(chance: &mut Chance, words: &Pages, stamps: &mut Stamps) -> (&'static str, Edit) {
    let id = *chance.of(&[ONE, TWO]);
    let here = block(words, id);
    let points: Vec<usize> = (0..=here.text().len()).collect();
    let (a, b) = (*chance.of(&points), *chance.of(&points));
    let letters = |runs: Vec<Run>| Letters { page: PAGE, block: id, runs };
    match chance.of(&[0, 1, 2, 3, 4]) {
        0 | 1 => {
            let text = chance.of(&["X", "\n", "Y\nZ"]).to_string();
            let spot = Spot { page: PAGE, block: id, behind: here.behind(a) };
            ("type", Edit(vec![Change::Type { spot, first: stamps.take(text.len()).first, text }]))
        }
        2 => ("erase", Edit(vec![Change::Erase { letters: letters(here.letters(a.min(b)..a.max(b))) }])),
        3 => {
            let new = stamps.block();
            let place = Place { page: PAGE, under: None, after: Some(id) };
            let to = Spot { page: PAGE, block: new, behind: None };
            let tail = Change::Take { letters: letters(here.all_behind(here.behind(a))), to };
            ("split", Edit(vec![Change::Put { place, blocks: vec![Fresh::empty(new)] }, tail]))
        }
        _ => {
            let other = if id == ONE { TWO } else { ONE };
            let end = block(words, other).text().len();
            let to = Spot { page: PAGE, block: other, behind: block(words, other).behind(end) };
            ("join", Edit(vec![Change::Take { letters: letters(here.letters(0..here.text().len())), to }]))
        }
    }
}

#[test]
fn no_act_on_words_reaches_a_hidden_line() {
    for round in 1..=4000 {
        let mut chance = Chance(0x9e37_79b9_7f4a_7c15 ^ round);
        (0..3).for_each(|_| _ = chance.is(2));
        let mut stamps = Stamps::given(Run::new(Stamp::new(0, 100), 100_000));
        let [with, words]: [Vec<Block>; 2] = {
            let of = |id| {
                let n = *chance.of(&[1, 2, 3, 4, 5]);
                let lines: Vec<&str> =
                    (0..n).map(|_| *chance.of(&["", "ab", "c", "de f", "/s", "/tu", "/v w"])).collect();
                both(id, &lines, &mut stamps)
            };
            let [[a, b], [c, d]] = [ONE, TWO].map(of);
            [vec![a, c], vec![b, d]]
        };
        let (mut with, mut words) = (pages(with), pages(words));
        let lines = [ONE, TWO].map(|id| hidden(block(&with, id)));
        let was = [ONE, TWO].map(|id| block(&words, id).text().to_owned());
        let mut steps = vec![];
        let is_right = |with: &Pages, words: &Pages, steps: &[(&str, Back, Back)]| {
            for (id, lines) in [ONE, TWO].into_iter().zip(&lines) {
                let (one, other) = (block(with, id), block(words, id));
                let letter_by_letter =
                    |runs: Vec<Run>| runs.iter().flat_map(|r| (0..r.len).map(|i| r.first.plus(i))).collect::<Vec<_>>();
                let all = |b: &Block| (b.text().to_owned(), letter_by_letter(b.letters(0..b.text().len())));
                let names: Vec<&str> = steps.iter().map(|s| s.0).collect();
                assert_eq!(all(one), all(other), "round {round}, {names:?}: {:?}", one.stretches());
                assert_eq!(hidden(one), *lines, "round {round}, {names:?}: {:?}", one.stretches());
            }
        };
        is_right(&with, &words, &steps);
        let mut typed = Stamps::of(3);
        for _ in 0..4 {
            let (name, edit) = act(&mut chance, &words, &mut typed);
            steps.push((name, Back::of(&with, &edit), Back::of(&words, &edit)));
            (with, words) = (apply(&with, &edit), apply(&words, &edit));
            is_right(&with, &words, &steps);
        }
        while let Some((name, one, other)) = steps.pop() {
            assert_eq!(one.stands(&with), other.stands(&words), "round {round}: Undo of {name}");
            (with, words) = (apply(&with, &one.reverse(&with)), apply(&words, &other.reverse(&words)));
            is_right(&with, &words, &steps);
        }
        assert_eq!([ONE, TWO].map(|id| block(&with, id).text().to_owned()), was, "round {round}");
    }
}

/// What a page hides of a file's text stands in it again letter for letter when the file is written. Meanwhile nothing is left that
/// should be hidden, and the block says the same.
#[test]
fn a_block_with_its_hidden_lines_is_what_the_file_says() {
    for (round, kind) in (1..=1500).flat_map(|n| [(n, Kind::Markdown), (n, Kind::Org)]) {
        let mut made = Made { chance: Chance(0x9e37_79b9_7f4a_7c15 ^ round), kind, count: 0, ids: vec![] };
        let text = made.page(kind);
        let row = read(text.as_bytes(), kind, &mut Stamps::of(1)).row;
        let page = Page::of(PAGE, "a".into(), kind, on_page(&row, kind, page::Quiet::USUAL));
        for (was, now) in row.iter().zip(page.row()) {
            assert_eq!(closing(PAGE, now, kind, page::Quiet::USUAL, None), None, "round {round}: {:?}", was.text());
            let says = |block: &Block| -> BTreeMap<_, _> {
                meaning(block, kind).values().map(|p| (p.name.clone(), p.value.trim().to_owned())).collect()
            };
            assert_eq!(says(now), says(was), "round {round}: {:?}", was.text());
            let whole = opened(now, kind, &mut Stamps::of(77));
            assert_eq!(whole.text(), was.text(), "round {round}: {:?}", now.stretches());
            assert_eq!(whole.letters(0..whole.text().len()), was.letters(0..was.text().len()), "round {round}");
        }
    }
}

/// What an act writes for the program alone is not what somebody is writing, also where the cursor stands at the block's beginning.
#[test]
fn with_the_cursor_at_the_beginning_hidden_lines_stay_unseen() {
    let id = "id:: 66000000-0000-4000-8000-000000000001";
    for (source, words) in [("- \n\t- under\n".to_owned(), ""), (format!("- {id}\n  word\n\t- under\n"), "word")] {
        let mut g = Graph::of(&source);
        let block = |g: &Graph| g.pages.get(g.page).unwrap().row()[1].clone();
        let row = block(&g).id;
        let mut wish = g.wish(What::Fold(Fold::one(g.page, row, true)));
        wish.given.cursor = Cursor::At(Spot { page: g.page, block: row, behind: None });
        g.takes(&wish);
        assert_eq!(block(&g).text(), words, "{:?}", block(&g).whole_text());
        assert!(block(&g).whole_text().contains("collapsed:: true"));
    }
}

/// Who presses Enter before a block whose first line is hidden, and writes on letter by letter, tears that line nowhere.
#[test]
fn enter_before_a_hidden_first_line() {
    const ID: &str = "id:: 64f1c1a2-0000-4000-8000-000000000001";
    let sources = [
        ("pages/6.md", "- plain\n- HIDDEN\n- tail\n", "- plain\n-\n- be\n  HIDDEN\n- tail\n"),
        ("pages/6.md", "- top\n- HIDDEN\n  the words\n- tail\n", "- top\n-\n- HIDDEN\n  bethe words\n- tail\n"),
    ];
    for (path, source, wanted) in sources {
        for hidden in [ID, "created-at:: 17", "my-feeling:: glad"] {
            let mut g = Graph::at(path, &source.replace("HIDDEN", hidden));
            g.hides([page::PropertyName::of("my-feeling")].into_iter());
            let block = g.pages.get(PAGE).unwrap().row()[2].id;
            let mut spot = Spot { page: PAGE, block, behind: None };
            for step in ["Enter", "b", "e"] {
                let mut wish = g.wish(match step {
                    "Enter" => What::Enter(acts::Enter { spot }),
                    _ => What::Type(acts::Type { spot, text: step.into(), instead_of: None }),
                });
                wish.given.cursor = Cursor::At(spot);
                let Outcome::Edited(edited) = g.outcome(&wish) else { panic!("{step}") };
                g.make(edited);
                if let Cursor::At(at) = g.cursor.clone() {
                    spot = at;
                }
                let seen: Vec<_> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.text().to_owned()).collect();
                assert!(seen.iter().all(|text| !text.contains("::")), "{step}: {seen:?}");
            }
            assert_eq!(g.text(), wanted.replace("HIDDEN", hidden));
        }
    }
}

/// As a window does it: it says where its cursor is, and keeps it where the act says nothing else.
fn does_at_cursor(g: &mut Graph, what: What) {
    let cursor = g.cursor.clone();
    let mut wish = g.wish(what);
    wish.given.cursor = cursor.clone();
    g.takes(&wish);
    if g.cursor == Cursor::Stays {
        g.cursor = cursor;
    }
}

/// A block of which nothing is seen becomes a task, by a key or by the menu of `/`, or gets a priority, or is a heading: what
/// is written next are its words, and the hidden line stays whole.
#[test]
fn a_sign_before_a_hidden_line() {
    let types = |g: &mut Graph, text: &str| {
        let Cursor::At(spot) = g.cursor.clone() else { panic!("no cursor") };
        does_at_cursor(g, What::Type(acts::Type { spot, text: text.into(), instead_of: None }));
    };
    type Gives = fn(Vec<BlockId>) -> What;
    let signs: [(&str, Gives); 3] = [
        ("TODO", |blocks| What::SetState(acts::SetState { page: PAGE, blocks, state: Some(page::State::Todo) })),
        ("[#A]", |blocks| {
            What::SetPriority(acts::SetPriority { page: PAGE, blocks, priority: Some(page::Priority::A) })
        }),
        ("##", |blocks| {
            What::SetHeading(acts::SetHeading { page: PAGE, blocks, heading: Some(page::Heading::Level(2)) })
        }),
    ];
    let lines = ["id:: 64f1c1a2-0000-4000-8000-000000000001", "created-at:: 17"];
    for (hidden, source) in lines.iter().flat_map(|l| [(l, "- a\n-\n  HIDDEN\n- b\n"), (l, "- a\n- HIDDEN\n- b\n")]) {
        for ((sign, gives), by_menu) in signs.iter().flat_map(|s| [(s, false), (s, true)]) {
            let mut g = Graph::at("pages/6.md", &source.replace("HIDDEN", hidden));
            let block = g.pages.get(PAGE).unwrap().row()[2].id;
            g.cursor = Cursor::At(Spot { page: PAGE, block, behind: None });
            if by_menu {
                types(&mut g, "/sign");
                let runs = g.pages.get(PAGE).unwrap().row()[2].letters(0.."/sign".len());
                let letters = Letters { page: PAGE, block, runs };
                does_at_cursor(&mut g, What::Instead(acts::Instead { letters, then: Box::new(gives(vec![block])) }));
            } else {
                does_at_cursor(&mut g, gives(vec![block]));
            }
            types(&mut g, "zz");
            let is = format!("- a\n- {sign} zz\n  {hidden}\n- b\n");
            assert_eq!(g.text(), is, "{source:?}, by the menu: {by_menu}");
        }
    }
}
