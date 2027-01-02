//! A block that stands where another says `{{embed ((id))}}`: W14.
mod small;
use acts::*;
use near::{Caret, Ends, RowState};
use page::Source;
use rules::{BlockId, Change, PageId, Place};
use small::*;

const SOURCE: &str = "- s\n  id:: x\n\t- t\n\t\t- u\n- z\n";
const HOLDER: &str = "- a\n- {{embed ((x))}}\n\t- own\n- b\n";
/// Of the holding page, with the embed.
const BOTH: &str = "- a\n- *s\n\t- *t\n\t\t- *u\n\t- own\n- b\n";

/// The core answers what the window seeks, and it hears the pages it then needs, until it needs nothing more.
fn settles(core: &Core, me: &mut Screen) {
    let mut had: Vec<PageId> = vec![];
    loop {
        let sought = me.near.sought();
        let is_all = sought.is_empty();
        for source in sought {
            let id = match source {
                Source::Block(id) => id,
                Source::Page(name) => {
                    // in truth a name without a file has a page too
                    if let Some(page) = core.pages.iter().find(|p| p.name == name).map(|p| p.id) {
                        me.hear(News::Named { name, page });
                    }
                    continue;
                }
            };
            let named = format!("id:: {id}");
            let has = |b: &&std::sync::Arc<rules::Block>| b.whole_text().lines().any(|l| l == named);
            let at = core.pages.iter().find_map(|p| Some((p.id, p.blocks().find(has)?.id)));
            me.hear(News::BlockIs { id, at });
        }
        let new: Vec<PageId> = me.near.pages().into_iter().filter(|p| !had.contains(p)).collect();
        if new.is_empty() && is_all {
            return;
        }
        had.extend(&new);
        new.iter().for_each(|p| me.hear(core.page(*p)));
    }
}
/// The first page is on the screen.
fn window(sources: &[&str]) -> (Core, Screen) {
    let core = Core::of(sources);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    settles(&core, &mut me);
    (core, me)
}
/// All rows, those of embeds with a star.
fn shows(me: &Screen) -> String {
    let line = |r: &near::Row| {
        let sign = match r.state {
            RowState::Removed => "x",
            _ if r.folded => "+",
            _ => "-",
        };
        let star = if r.section == 1 { "" } else { "*" };
        let caret = me.caret.filter(|c| (c.section, c.block) == (r.section, r.block));
        let mut text = r.text.clone();
        if let Some(caret) = caret {
            text.insert(text.char_indices().nth(caret.at).map_or(text.len(), |c| c.0), '|');
        }
        let ends = r.ends.map(|e| format!(" {e:?}")).unwrap_or_default();
        format!("{}{sign} {star}{text}{ends}\n", "\t".repeat(r.depth.into()))
    };
    me.rows[&1].iter().map(line).collect()
}
fn row(me: &Screen, text: &str) -> Caret {
    let at = text.find('|').unwrap();
    let row = me.rows[&1].iter().find(|r| r.text == text.replace('|', "")).unwrap_or_else(|| panic!("{}", shows(me)));
    Caret { section: row.section, block: row.block, at }
}
fn arrives(core: &mut Core, from: &mut Screen, others: &mut [&mut Screen]) {
    for news in from.sends(core) {
        from.hear(news.clone());
        others.iter_mut().for_each(|o| o.hear(news.clone()));
    }
}
fn holder(core: &Core) -> BlockId {
    core.pages.get(PAGE).unwrap().blocks().find(|b| b.text().contains("embed")).unwrap().id
}
fn whole(row: &near::Row) -> (u32, BlockId) {
    row.holder.map_or((row.section, row.block), |h| (h.section, h.block))
}
/// As the column does it: what is done by a row's bullet is done to the block that has the bullet.
fn bullet(me: &mut Screen, text: &str, what: impl Fn(PageId, BlockId) -> What) {
    let row = row(me, &format!("{text}|"));
    let (section, block) =
        whole(me.rows[&1].iter().find(|r| (r.section, r.block) == (row.section, row.block)).unwrap());
    let page = me.near.page(section).unwrap().page;
    let done = me.near.wish(what(page, block), Expects::Nothing, Some(section), &[], now());
    me.done(done);
}

#[test]
fn it_stands_in_the_place_of_the_text() {
    let (_, me) = window(&[HOLDER, SOURCE]);
    assert_eq!(shows(&me), BOTH);
    let embeds = me.near.embeds();
    assert_eq!(embeds.iter().map(|e| (e.within, e.page.page)).collect::<Vec<_>>(), [(1, OTHER)]);
    let (_, me) = window(&["- a {{embed ((x))}} b\n\t- own\n", SOURCE]);
    assert_eq!(
        shows(&me),
        "- a {{embed ((x))}} b\n\t- *s\n\t\t- *t\n\t\t\t- *u\n\t- own\n",
        "among other words: under them"
    );
}

#[test]
fn what_is_written_goes_to_the_source() {
    let (mut core, mut me) = window(&[HOLDER, SOURCE]);
    let mut you = Screen::of(&core, YOU, &[OTHER]);
    me.goes(Some(row(&me, "s|")));
    me.writes("1");
    assert!(me.last.rows.is_empty(), "what the screen has is not drawn again");
    me.enters();
    me.writes("n");
    assert_eq!(shows(&me), "- a\n- *s1\n\t- *n|\n\t- *t\n\t\t- *u\n\t- own\n- b\n", "Enter at its end makes a child");
    arrives(&mut core, &mut me, &mut [&mut you]);
    assert_eq!(you.shows(), "- s1\n\t- n\n\t- t\n\t\t- u\n- z\n");
    assert!(core.visible(PAGE).contains("{{embed ((x))}}"));
    you.goes(Some(you.at("t|")));
    you.writes("2");
    arrives(&mut core, &mut you, &mut [&mut me]);
    assert_eq!(shows(&me), "- a\n- *s1\n\t- *n|\n\t- *t2\n\t\t- *u\n\t- own\n- b\n");
}

/// Fold, delete and move by the bullet change the page that holds the embed, never the source (chapter 04).
#[test]
fn its_bullet_is_the_holders() {
    let (mut core, mut me) = window(&[HOLDER, SOURCE]);
    let before = core.text(OTHER);
    me.goes(Some(row(&me, "u|")));
    bullet(&mut me, "s", |page, block| What::Fold(Fold::one(page, block, true)));
    assert_eq!(shows(&me), "- a\n+ *s|\n- b\n");
    bullet(&mut me, "s", |page, block| What::Fold(Fold::one(page, block, false)));
    assert_eq!(shows(&me), BOTH.replace("*s", "*s|"));
    me.goes(Some(row(&me, "u|")));
    bullet(&mut me, "s", |page, block| What::Indent(Indent { page, blocks: vec![block] }));
    assert_eq!(shows(&me), "- a\n\t- *s\n\t\t- *t\n\t\t\t- *u|\n\t\t- own\n- b\n");
    let (on, all) = (holder(&core), core.pages.get(PAGE).unwrap().clone());
    let own = all.blocks().find(|b| b.text() == "own").unwrap().id;
    let seen = me.near.seen(1, &[on, own]);
    bullet(&mut me, "s", |page, _| What::Delete(Delete { page, blocks: seen.clone(), unseen: false }));
    assert_eq!(shows(&me), "- a|\n- b\n");
    arrives(&mut core, &mut me, &mut []);
    assert_eq!((core.visible(PAGE).as_str(), core.text(OTHER)), ("a\nb\n", before));
    assert_eq!(me.near.embeds(), []);
    assert_eq!(me.near.pages(), [PAGE, OTHER], "an Undo may come next");
    me.writes("1");
    assert_eq!(me.near.pages(), [PAGE], "the source is let go");
}

#[test]
fn its_text_shows_only_when_asked_for() {
    let (core, mut me) = window(&[HOLDER, SOURCE]);
    let done = me.near.open_embed(1, holder(&core), now());
    me.done(done);
    assert_eq!(shows(&me), "- a\n- |{{embed ((x))}}\n\t- *s\n\t\t- *t\n\t\t\t- *u\n\t- own\n- b\n");
    me.goes(Some(row(&me, "a|")));
    assert_eq!(shows(&me), BOTH.replace("- a", "- a|"));
}

/// An act that would leave the cursor in the text goes on into what is shown.
#[test]
fn an_act_puts_the_cursor_into_the_embed() {
    let (_, mut me) = window(&["- a\n- {{embed ((x))}}\n\t- own\n", SOURCE]);
    me.goes(Some(row(&me, "own|")));
    let block = me.caret.unwrap().block;
    me.wishes(What::Delete(Delete { page: PAGE, blocks: me.near.seen(1, &[block]), unseen: false }));
    assert_eq!(shows(&me), "- a\n- *s|\n\t- *t\n\t\t- *u\n");
}

/// The cursor is in an embed while the block that holds it, or one over that, is folded: Undo brings it back to its letter
/// there, and Redo out of it again. What is typed next must not go into the text that names the embed.
#[test]
fn undo_of_a_fold_brings_the_cursor_back_into_the_embed() {
    for named in ["((x))", "[[p2]]"] {
        for over in [false, true] {
            let (mut core, mut me) = window(&[&format!("- p\n\t- {{{{embed {named}}}}}\n"), SOURCE]);
            let before = core.pages.get(PAGE).unwrap().clone();
            let block = before.blocks().nth(usize::from(!over)).unwrap().id;
            me.goes(Some(row(&me, "t|")));
            let done = me.near.wish(What::Fold(Fold::one(PAGE, block, true)), Expects::Nothing, Some(1), &[], now());
            let Cursor::At(at) = done.submit[0].wish.given.cursor.clone() else { panic!() };
            me.done(done);
            arrives(&mut core, &mut me, &mut []);
            assert!(shows(&me).contains('|') && !shows(&me).contains("t|"), "{}", shows(&me));
            let folded = core.pages.get(PAGE).unwrap().clone();
            for (whole, cursor, is_back) in [(before, Cursor::At(at), true), (folded, Cursor::Stays, false)] {
                if over && !is_back {
                    continue; // there the core says where the cursor was left
                }
                me.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())));
                core.revision += 1;
                let answers = Answers::Wish { sender: ME, number: me.near.last_number() };
                let edit = rules::Edit(vec![Change::Wake { page: PAGE, blocks: vec![block], letters: vec![] }]);
                let (revision, whole) = (core.revision, vec![whole]);
                let (from, because_of, told) = (Who::Me, None, vec![]);
                me.hear(News::Accepted(Accepted { revision, answers, from, because_of, edit, whole, cursor, told }));
                assert_eq!(shows(&me).contains("*t|"), is_back, "{}", shows(&me));
                assert!(me.caret.is_some());
            }
        }
    }
}

/// The embed was deleted with the cursor in it, and its page let go: Undo brings the cursor back to its letter there.
#[test]
fn undo_of_a_deletion_brings_the_cursor_back_into_the_embed() {
    for (named, is_late) in [("((x))", false), ("[[p2]]", false), ("((x))", true), ("[[p2]]", true)] {
        let (mut core, mut me) = window(&[&format!("- p\n- {{{{embed {named}}}}}\n- q\n"), SOURCE]);
        let whole = core.pages.get(PAGE).unwrap().clone();
        let block = holder(&core);
        me.goes(Some(row(&me, "t|")));
        let blocks = me.near.seen(1, &[block]);
        let what = What::Delete(Delete { page: PAGE, blocks, unseen: false });
        let done = me.near.wish(what, Expects::Nothing, Some(1), &[], now());
        let Cursor::At(at) = done.submit[0].wish.given.cursor.clone() else { panic!() };
        me.done(done);
        arrives(&mut core, &mut me, &mut []);
        assert!(!shows(&me).contains('*'), "{}", shows(&me));
        settles(&core, &mut me);
        assert!(me.near.pages().contains(&OTHER), "held for an Undo");
        if is_late {
            me.goes(Some(row(&me, "p|")));
            me.writes("1");
            arrives(&mut core, &mut me, &mut []);
            assert_eq!(me.near.pages(), [PAGE], "the source is let go");
        }
        me.wishes(What::OfCore(OfCore::Undo(UndoWhich::default())));
        core.revision += 1;
        core.pages.put(whole.clone());
        let answers = Answers::Wish { sender: ME, number: me.near.last_number() };
        let edit = rules::Edit(vec![Change::Wake { page: PAGE, blocks: vec![block], letters: vec![] }]);
        let (revision, from, cursor) = (core.revision, Who::Me, Cursor::At(at));
        let (because_of, told, whole) = (None, vec![], vec![whole]);
        me.hear(News::Accepted(Accepted { revision, answers, from, because_of, edit, whole, cursor, told }));
        if is_late {
            settles(&core, &mut me);
        }
        assert!(shows(&me).contains("*t|"), "{}", shows(&me));
    }
}

#[test]
fn where_it_ends() {
    let (_, me) = window(&["- s\n  id:: x\n\t- {{embed ((x))}}\n", ""]);
    assert_eq!(shows(&me), "- s\n\t- *s\n\t\t- *{{embed ((x))}} InItself\n");
    let (_, me) = window(&["- {{embed ((nobody))}}\n"]);
    assert_eq!(shows(&me), "- {{embed ((nobody))}} Gone\n");
    let core = Core::of(&[HOLDER, SOURCE]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    assert_eq!(me.rows[&1][1].ends, Some(Ends::Waiting));
    assert_eq!((me.near.sought(), me.near.sought()), (vec![Source::Block("x".into())], vec![]), "asked once");
    let many: String = (1..9).map(|n| format!("- n{n}\n  id:: n{n}\n\t- {{{{embed ((n{}))}}}}\n", n + 1)).collect();
    let (_, me) = window(&["- {{embed ((n1))}}\n", &many]);
    assert!(shows(&me).ends_with("\t\t\t\t- *n5\n\t\t\t\t\t- *{{embed ((n6))}} TooDeep\n"), "{}", shows(&me));
}

/// All of the page stands under the block that names it, whose words stay; its first row is a row like any other.
#[test]
fn a_whole_page() {
    let (mut core, mut me) = window(&["- a\n- {{embed [[p2]]}}\n\t- own\n- b\n", "title:: x\n\n- s\n\t- t\n- z\n"]);
    let before = "- a\n- {{embed [[p2]]}}\n\t- *title:: x\n\t- *s\n\t\t- *t\n\t- *z\n\t- own\n- b\n";
    assert_eq!(shows(&me), before);
    assert!(me.rows[&1].iter().all(|r| r.holder.is_none()));
    me.goes(Some(row(&me, "s|")));
    me.enters();
    me.writes("n");
    bullet(&mut me, "z", |page, block| What::Indent(Indent { page, blocks: vec![block] }));
    let first = row(&me, "s|").block;
    bullet(&mut me, "s", |page, _| What::Fold(Fold::one(page, first, true)));
    arrives(&mut core, &mut me, &mut []);
    assert_eq!(core.text(OTHER), "s/collapsed:: true\n\tn\n\tt\n\tz\n");
    assert_eq!(core.visible(PAGE), "a\n{{embed [[p2]]}}\nown\nb\n");
    let on = holder(&core);
    let own = me.near.seen(1, &[on]);
    bullet(&mut me, "{{embed [[p2]]}}", |page, _| What::Delete(Delete { page, blocks: own.clone(), unseen: false }));
    arrives(&mut core, &mut me, &mut []);
    assert!(core.text(OTHER).starts_with("s/"), "the source stays");
    me.writes("1");
    assert_eq!(me.near.pages(), [PAGE], "the source is let go");
}

/// A folded embed has under it what it shows when it is open: the source's blocks and the holder's own.
#[test]
fn a_folded_embed_says_how_many_are_under_it() {
    let (mut core, mut me) = window(&["- a\n- {{embed ((x))}}\n\t- own\n- {{embed [[p2]]}}\n- b\n", SOURCE]);
    let hidden = |me: &Screen| me.rows[&1].iter().map(|r| r.hidden).filter(|n| *n > 0).collect::<Vec<_>>();
    assert!(hidden(&me).is_empty());
    for text in ["s", "{{embed [[p2]]}}"] {
        bullet(&mut me, text, |page, block| What::Fold(Fold::one(page, block, true)));
    }
    arrives(&mut core, &mut me, &mut []);
    assert_eq!(hidden(&me), [3, 4]);
    let holder = holder(&core);
    me.comes_to(holder);
    assert_eq!(hidden(&me), [3, 4], "also while one writes in it");
    let mut you = Screen::of(&core, YOU, &[OTHER]);
    you.goes_to_the_end();
    you.enters();
    you.writes("n");
    arrives(&mut core, &mut you, &mut [&mut me]);
    let all = core.pages.get(OTHER).unwrap().blocks().count() as u32;
    assert!(all > 4);
    assert_eq!(hidden(&me), [3, all], "the source has more now");
}

/// Its first letter makes the first block, as on the page itself (W7).
#[test]
fn a_page_without_a_block() {
    let (mut core, mut me) = window(&["- {{embed [[p2]]}}\n", ""]);
    assert_eq!(shows(&me), "- {{embed [[p2]]}}\n\t- *\n");
    let at = me.rows[&1][1].clone();
    me.goes(Some(Caret { section: at.section, block: at.block, at: 0 }));
    me.writes("n");
    arrives(&mut core, &mut me, &mut []);
    assert_eq!(core.visible(OTHER), "n\n");
}

#[test]
fn a_page_in_itself() {
    let (_, me) = window(&["- a\n- {{embed [[p1]]}}\n"]);
    assert_eq!(shows(&me), "- a\n- {{embed [[p1]]}} InItself\n");
    let (_, me) = window(&["- {{embed [[p2]]}}\n", "- s\n  id:: x\n\t- {{embed [[p1]]}}\n\t- {{embed ((x))}}\n"]);
    let ends = "- {{embed [[p2]]}}\n\t- *s\n\t\t- *{{embed [[p1]]}} InItself\n\t\t- *s\n";
    let again = "\t\t\t- *{{embed [[p1]]}} InItself\n\t\t\t- *{{embed ((x))}} InItself\n";
    assert_eq!(shows(&me), format!("{ends}{again}"));
}

/// Each of twenty blocks embeds all the others: all that could be shown would never end.
#[test]
fn it_ends_however_they_embed_each_other() {
    let all: String = (0..20).map(|n| format!("- {{{{embed ((e{n}))}}}}\n")).collect();
    let each = |n: usize| format!("- e{n}\n  id:: e{n}\n{}", all.replace("- ", "\t- "));
    let (_, me) = window(&[&all, &(0..20).map(each).collect::<String>()]);
    assert!(me.rows[&1].len() < 5_000, "{}", me.rows[&1].len());
}

/// The source goes to another page, and is removed, while the cursor is in it.
#[test]
fn the_source_moves_and_goes() {
    let (mut core, mut me) = window(&[HOLDER, SOURCE, "- o\n"]);
    let third = PageId(rules::Stamp::new(0, 3));
    let mut you = Screen::of(&core, YOU, &[OTHER, third]);
    me.goes(Some(row(&me, "t|")));
    let blocks = vec![you.block("s")];
    let to = Place { page: third, under: None, after: None };
    you.wishes(What::Move(Move { page: OTHER, blocks, to }));
    arrives(&mut core, &mut you, &mut [&mut me]);
    settles(&core, &mut me);
    assert_eq!(shows(&me), BOTH.replace("*t", "*t|"));
    me.writes("1");
    arrives(&mut core, &mut me, &mut [&mut you]);
    assert!(core.text(third).contains("\tt1\n"));
    let there: Vec<BlockId> = you.near.rows(2).iter().take(3).map(|r| r.block).collect();
    you.wishes(What::Delete(Delete { page: third, blocks: you.near.seen(2, &there), unseen: false }));
    arrives(&mut core, &mut you, &mut [&mut me]);
    assert_eq!(shows(&me), "- a\n- {{embed ((x))}} Gone\n\tx *t1|\n\t- own\n- b\n");
    me.goes(None);
    assert_eq!(shows(&me), "- a\n- {{embed ((x))}} Gone\n\t- own\n- b\n");
}

/// Somebody else deletes the embed while a word is composed in it, and writes in the block: the row stays as the keyboard
/// has it, and the word goes to the source.
#[test]
fn the_embed_goes_while_one_composes_in_it() {
    let (mut core, mut me) = window(&[HOLDER, SOURCE]);
    let mut you = Screen::of(&core, YOU, &[PAGE]);
    let at = row(&me, "t|");
    me.goes(Some(at));
    me.near.hold(at.section, at.block);
    let blocks: Vec<BlockId> = you.near.rows(1)[1..3].iter().map(|r| r.block).collect();
    you.wishes(What::Delete(Delete { page: PAGE, blocks: you.near.seen(1, &blocks), unseen: false }));
    let mut other = Screen::of(&core, Sender { log: 1, count: 3 }, &[OTHER]);
    let there = other.rows[&1][1].block;
    other.types(Caret { section: 1, block: there, at: 0 }, 0, "X");
    arrives(&mut core, &mut other, &mut [&mut me, &mut you]);
    arrives(&mut core, &mut you, &mut [&mut me]);
    assert_eq!(shows(&me), "- a\n- b\n\tx *t|\n");
    me.writes("ě");
    let shown = me.near.release();
    me.draw(shown);
    assert_eq!(shows(&me), "- a\n- b\n\tx *Xtě|\n");
    me.goes(None);
    assert_eq!(shows(&me), "- a\n- b\n");
    arrives(&mut core, &mut me, &mut []);
    assert!(core.text(OTHER).contains("Xtě\n"));
}

/// The same block twice on the screen: the letters come in both, the cursor is in one, and it alone waits for the composing.
#[test]
fn twice_on_the_screen() {
    let (_, mut me) = window(&["- s\n  id:: x\n\t- t\n- {{embed ((x))}}\n"]);
    let rows = me.rows[&1].clone();
    assert_eq!(shows(&me), "- s\n\t- t\n- *s\n\t- *t\n");
    let inner = Caret { section: rows[3].section, block: rows[3].block, at: 1 };
    me.goes(Some(inner));
    me.near.hold(inner.section, inner.block);
    me.writes("e");
    assert_eq!(shows(&me), "- s\n\t- te\n- *s\n\t- *te|\n");
}

/// Hidden with all embeds in it.
#[test]
fn a_section_goes_with_all_in_it() {
    let (_, mut me) = window(&[HOLDER, SOURCE]);
    me.goes(Some(row(&me, "t|")));
    me.goes(None);
    me.near.hide(1);
    assert_eq!(me.near.pages(), []);
}

/// By chance: two windows, one with embeds, write, fold, move and delete; what the screen has is always what near thinks,
/// and at the end both windows and the core agree.
#[test]
fn by_chance() {
    for seed in 0..400u64 {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut dice = move |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as usize % n
        };
        let (mut core, mut me) = window(&[
            "- a\n- {{embed ((x))}}\n\t- own\n- c {{embed ((y))}}\n- {{embed [[p2]]}}\n- {{embed ((x))}}\n",
            "- s\n  id:: x\n\t- t\n\t\t- {{embed ((y))}}\n\t- v\n- y\n  id:: y\n\t- w\n\t- {{embed ((x))}}\n- {{embed [[p1]]}}\n",
        ]);
        let mut you = Screen::of(&core, YOU, &[PAGE, OTHER]);
        for _ in 0..30 {
            let mine = dice(3) > 0;
            let who = if mine { &mut me } else { &mut you };
            let rows: Vec<near::Row> = who.rows.values().flatten().cloned().collect();
            if rows.is_empty() {
                continue;
            }
            let on = &rows[dice(rows.len())];
            let (section, block) = whole(on);
            let (page, blocks) = (who.near.page(section).unwrap().page, vec![block]);
            let what = match dice(9) {
                0..=2 => {
                    who.goes(Some(Caret { section: on.section, block: on.block, at: dice(on.text.len() + 1) }));
                    None
                }
                3 | 4 => {
                    if who.caret.is_some() {
                        who.writes("é");
                    }
                    None
                }
                5 => Some(What::Fold(Fold::one(page, block, dice(2) == 0))),
                6 => Some(What::Indent(Indent { page, blocks })),
                7 => Some(What::Outdent(Outdent { page, blocks })),
                _ => {
                    if who.caret.is_some() && dice(3) > 0 {
                        who.enters();
                        None
                    } else {
                        Some(What::Delete(Delete { page, blocks: who.near.seen(section, &blocks), unseen: false }))
                    }
                }
            };
            if let Some(what) = what {
                let done = who.near.wish(what, Expects::Nothing, Some(section), &[], now());
                who.done(done);
            }
            if dice(4) == 0 {
                arrives(&mut core, &mut you, &mut [&mut me]);
            }
            if dice(4) == 0 {
                arrives(&mut core, &mut me, &mut [&mut you]);
                settles(&core, &mut me);
            }
        }
        arrives(&mut core, &mut you, &mut [&mut me]);
        arrives(&mut core, &mut me, &mut [&mut you]);
        me.goes(None);
        you.goes(None);
        arrives(&mut core, &mut you, &mut [&mut me]);
        arrives(&mut core, &mut me, &mut [&mut you]);
        settles(&core, &mut me);
        let mut fresh = Screen::of(&core, Sender { log: 1, count: 9 }, &[PAGE]);
        settles(&core, &mut fresh);
        assert_eq!(shows(&me), shows(&fresh), "seed {seed}");
        let wanted: Vec<near::Row> = Screen::of(&core, Sender { log: 1, count: 10 }, &[OTHER]).rows[&1].clone();
        let same = |r: &near::Row| (r.text.clone(), r.depth, r.folded);
        assert_eq!(you.rows[&2].iter().map(same).collect::<Vec<_>>(), wanted.iter().map(same).collect::<Vec<_>>());
    }
}

/// The same block embedded twice, also twice in one text: each says under which row it stands, and as which of that text.
#[test]
fn each_says_where_it_stands() {
    let (_, me) = window(&["- {{embed ((x))}} {{embed ((x))}}\n- {{embed ((x))}}\n", SOURCE]);
    let blocks: Vec<BlockId> =
        me.near.rows(1).iter().filter(|r| r.section == 1 || r.holder.is_some()).map(|r| whole(r).1).collect();
    let mut all: Vec<_> = me.near.embeds().iter().map(|e| (e.holder.section, e.holder.block, e.nth)).collect();
    all.sort_by_key(|(_, block, nth)| (blocks.iter().position(|b| b == block), *nth));
    let [first, second] = [blocks[0], *blocks.last().unwrap()];
    assert_ne!(first, second);
    assert_eq!(all, [(1, first, Some(0)), (1, first, Some(1)), (1, second, Some(0))]);
}

/// What answers a query stands under its row, as rows of the pages they come from.
#[test]
fn put_under_a_row() {
    let (mut core, mut me) = window(&["- a\n- q\n\t- own\n- b\n", SOURCE]);
    let block = |core: &Core, text: &str| {
        let page = core.pages.iter().find(|p| p.id == OTHER).unwrap();
        page.blocks().find(|b| b.text().starts_with(text)).unwrap().id
    };
    let (s, z) = (block(&core, "s"), block(&core, "z"));
    let q = row(&me, "q|").block;
    let puts = |me: &mut Screen, core: &Core, blocks: &[BlockId]| -> Vec<u32> {
        let parts: Vec<u32> = blocks.iter().map(|b| me.near.show_block(OTHER, *b)).collect();
        let shown = me.near.put_under(1, q, Some(&parts));
        me.draw(shown);
        settles(core, me);
        parts
    };
    let parts = puts(&mut me, &core, &[z, s]);
    let all = "- a\n- q\n\t- *z\n\t- *s\n\t\t- *t\n\t\t\t- *u\n\t- own\n- b\n";
    assert_eq!(shows(&me), all);
    assert!(me.near.embeds().iter().all(|e| e.told == Some(e.section) && e.within == 1));
    assert!(me.near.embeds().iter().all(|e| (e.holder.section, e.holder.block, e.nth) == (1, q, None)));
    // in another order, and one alone
    let shown = me.near.put_under(1, q, Some(&[parts[1], parts[0]]));
    me.draw(shown);
    assert_eq!(shows(&me), "- a\n- q\n\t- *s\n\t\t- *t\n\t\t\t- *u\n\t- *z\n\t- own\n- b\n");
    let shown = me.near.put_under(1, q, Some(&[parts[1]]));
    me.near.hide(parts[0]);
    me.draw(shown);
    assert_eq!(shows(&me), all.replace("\t- *z\n", ""));
    // what is written there goes to its page
    me.goes(Some(row(&me, "t|")));
    me.writes("1");
    arrives(&mut core, &mut me, &mut []);
    assert!(core.text(OTHER).contains("\tt1\n"));
    // folding one there is only for looking; folding the row hides its own blocks and not these
    let there = row(&me, "s|");
    let shown = me.near.fold_here(there.section, &[there.block], &[], now()).shown;
    me.draw(shown);
    me.goes(None);
    let folds = |me: &mut Screen, folded| bullet(me, "q", |page, block| What::Fold(Fold::one(page, block, folded)));
    folds(&mut me, true);
    assert_eq!(shows(&me), "- a\n+ q\n\t+ *s\n- b\n");
    folds(&mut me, false);
    // the row goes, and they with it
    let own = me.near.seen(1, &[q]);
    me.wishes(What::Delete(Delete { page: PAGE, blocks: own, unseen: false }));
    assert_eq!(shows(&me), "- a\n- b\n");
    me.near.hide(1);
    assert!(me.near.page(parts[1]).is_none());
}

/// A row that has a query tells it, also one in what was put under a row.
#[test]
fn queries_in_rows() {
    let query = "{{query (task TODO)}}";
    let (core, mut me) =
        window(&[&format!("- a\n- {query}\n  id:: 1\n- see {query} here\n\t- c\n"), &format!("- {query}\n")]);
    let told: Vec<_> = me.near.queries(1).into_iter().map(|q| (q.query.part, q.is_all, q.folded, q.block)).collect();
    let [(all, true, false, block), (part, false, false, other)] = told.as_slice() else { panic!("{told:?}") };
    assert_eq!((all, part), (&(0..21), &(4..25)));
    let there = me.near.show(OTHER);
    let shown = me.near.put_under(1, *block, Some(&[there]));
    me.draw(shown);
    settles(&core, &mut me);
    let sections: Vec<_> = me.near.queries(1).into_iter().map(|q| q.section).collect();
    assert_eq!(sections, [1, there, 1]);
    // it has an arrow, also with nothing but a box under it
    let shown = me.near.put_under(1, *other, Some(&[]));
    me.draw(shown);
    let has = |me: &Screen, b: &BlockId| me.near.rows(1).iter().any(|r| r.block == *b && r.has_children);
    assert!(has(&me, block) && has(&me, other));
    me.wishes(What::Fold(Fold::one(PAGE, *block, true)));
    assert!(me.near.queries(1)[0].folded);
    let shown = me.near.put_under(1, *block, None);
    me.draw(shown);
    assert!(!has(&me, block));
}

/// With other macros a row looks different although it says the same.
#[test]
fn rows_with_macros_are_drawn_again() {
    let (_, mut me) = window(&["- a {{poem x}}\n- b\n- {{poem y}}\n", SOURCE]);
    let mut settings = page::Settings::default();
    let again = |me: &mut Screen, settings: &page::Settings| -> Vec<(usize, usize)> {
        me.near.hear(News::Settings(settings.clone().into())).rows.iter().map(|r| (r.at, r.gone)).collect()
    };
    assert_eq!(again(&mut me, &settings), []);
    settings.macros = [("poem".to_owned(), "a rose $1".to_owned())].into_iter().collect();
    assert_eq!(again(&mut me, &settings), [(0, 1), (2, 1)]);
}

/// What is under its first row is the source's, whether the cursor is there or the block that holds it is chosen: for sorting.
#[test]
fn what_stands_under_it_is_the_sources() {
    let named = |me: &Screen, section, block| -> Vec<(PageId, Vec<String>)> {
        let all = me.near.children(section, &[block]);
        all.into_iter().map(|c| (c.page, c.children.into_iter().map(|c| c.name).collect())).collect()
    };
    let source = "- s\n  id:: x\n  collapsed:: true\n\t- TODO [[t]]\n\t\t- u\n\t-\n\t- r\n- z\n";
    let (core, me) = window(&[HOLDER, source]);
    let theirs = vec![(OTHER, vec!["t".to_owned(), String::new(), "r".to_owned()])];
    let first = row(&me, "s|");
    assert_eq!(named(&me, first.section, first.block), theirs);
    assert_eq!(named(&me, 1, holder(&core)), theirs);
    assert_eq!(named(&me, 1, row(&me, "a|").block), [(PAGE, vec![])]);
    let twice = me.near.children(1, &[holder(&core), holder(&core)]);
    assert_eq!(twice.len(), 1);
    let (core, me) = window(&["- a {{embed ((x))}} b\n\t- own\n", source]);
    assert_eq!(
        named(&me, 1, holder(&core)),
        [(PAGE, vec!["own".to_owned()])],
        "among other words it has a row of its own"
    );
    let (core, me) = window(&["- {{embed ((y))}}\n", "- {{embed ((x))}}\n  id:: y\n\t- own\n", source]);
    let third = me.near.children(1, &[holder(&core)]);
    assert_eq!(third[0].children.len(), 3, "an embed of an embed: {}", shows(&me));
}

#[test]
fn the_queries_follow_the_words_typed_and_accepted() {
    let (mut core, mut me) = window(&["- first\n- {{query (task TODO)}\n- last\n", SOURCE]);
    me.goes(Some(me.at("{{query (task TODO)}|")));
    assert!(me.near.queries(1).is_empty());
    me.writes("}");
    let query = me.near.queries(1);
    assert_eq!(query.len(), 1);
    me.types(me.at("{{query (task |TODO)}}"), 18, "DONE");
    let changed = me.near.queries(1);
    assert_ne!(query, changed);
    for one in me.sends(&mut core) {
        me.hear(one);
        assert_eq!(me.near.queries(1), changed);
    }
    me.types(me.at("|{{query (task DONE)}}"), 1, "");
    assert!(me.near.queries(1).is_empty());
}
