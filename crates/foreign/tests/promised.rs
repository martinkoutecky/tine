//! What a user is promised when another program writes his page: from `spec/12-files-and-safety.md`, `situations.md` and
//! Q7 to Q20 in `questions.md`, not from the code. Written cases first, then runs by chance, then proof that both can fail.
//!
//! A failing case prints its story; a failing run by chance prints the smallest one it can find and how to repeat it.
//! `TIMES=20` makes twenty times as many runs by chance. `CASE=S017` runs only the cases whose name holds this;
//! `SEED=123` with the name of a test by chance runs this one and prints it whole, and the smallest like it.

#[allow(unreachable_pub)]
mod careless;
#[allow(unreachable_pub)]
mod chance;
#[allow(unreachable_pub)]
mod desk;

use acts::Told;
use chance::{Between, Counted, Run, Words, long_run, side_by_side};
use desk::*;
use foreign::{adopt, take_in};
use page::{Kind, read};
use rules::{Change, Edit, Letters, Place, Spot, Stamp, Stamps};
use std::collections::{BTreeMap, BTreeSet, HashSet};

type Adopt = fn(&[std::sync::Arc<rules::Block>], &[std::sync::Arc<rules::Block>]) -> Row;

// --- two changes of one text

/// The page was `was`. I make it `mine`, another program that had read `was` writes `theirs`. Then `after` stands there.
///
/// Each is tried with my words typed anew or changed letter by letter; before my text is saved and after; and eleven
/// minutes after, when what stands in his file stands. Then all of it turned round: what was his is mine.
struct Meeting {
    name: &'static str,
    was: &'static str,
    mine: &'static str,
    theirs: &'static str,
    after: &'static str,
    /// If the two sides changed places; `after` if it is the same.
    turned: Option<&'static str>,
    news: News,
}
/// What the user is told.
#[derive(Clone, Copy, PartialEq, Eq)]
enum News {
    Quiet,
    TwoWordings,
    Stays,
}
use News::*;

const fn meeting(
    name: &'static str,
    [was, mine, theirs]: [&'static str; 3],
    after: &'static str,
    turned: Option<&'static str>,
    news: News,
) -> Meeting {
    Meeting { name, was, mine, theirs, after, turned, news }
}

#[rustfmt::skip]
const MEETINGS: &[Meeting] = &[
    // different places: "Both changes are there; no notice"
    meeting("S001 he appends a block while I write a sentence",
        ["- order seeds", "- order seeds and pots today", "- order seeds⏎- water the figs"],
        "- order seeds and pots today⏎- water the figs", None, Quiet),
    meeting("S002 different words of one line",
        ["- call Vera about the lease on Monday", "- call Vera about the lease on Tuesday", "- call Vera about the contract on Monday"],
        "- call Vera about the contract on Tuesday", None, Quiet),
    meeting("S002 words that touch",
        ["- buy red apples today", "- buy green apples today", "- buy red pears today"],
        "- buy green pears today", None, Quiet),
    meeting("S002 words of a script without blanks",
        ["- 私は犬が好き", "- 私は猫が好き", "- 僕は犬が好き"],
        "- 僕は猫が好き", None, Quiet),
    meeting("ch12 both write at the end of one line",
        ["- a b", "- a b mine", "- a b his"],
        "- a b mine his", Some("- a b his mine"), Quiet),
    meeting("ch12 both put a block in the same place",
        ["- a⏎- z", "- a⏎- mine⏎- z", "- a⏎- his⏎- z"],
        "- a⏎- mine⏎- his⏎- z", Some("- a⏎- his⏎- mine⏎- z"), Quiet),
    meeting("ch12 different lines of one block",
        ["- list⏎  one⏎  two", "- list⏎  one more⏎  two", "- list⏎  one⏎  two less"],
        "- list⏎  one more⏎  two less", None, Quiet),
    meeting("ch12 I take a word away, he changes another",
        ["- one two three", "- one three", "- one two four"],
        "- one four", None, Quiet),
    meeting("S008 he puts my block under another",
        ["- Trip⏎- book ferry", "- Trip⏎- book ferry on Friday", "- Trip⏎⇥- book ferry"],
        "- Trip⏎⇥- book ferry on Friday", None, Quiet),
    meeting("ch12 he moves the block I write in",
        ["- a one⏎- b two⏎- c three", "- a one⏎- b two more⏎- c three", "- b two⏎- a one⏎- c three"],
        "- b two more⏎- a one⏎- c three", None, Quiet),
    meeting("S035 he folds the block above mine",
        ["- Kitchen⏎⇥- paint it", "- Kitchen⏎⇥- tile it", "- Kitchen⏎  collapsed:: true⏎⇥- paint it"],
        "- Kitchen⏎  collapsed:: true⏎⇥- tile it", None, Quiet),
    meeting("S133 he rewords the line at whose end I write",
        ["- trip to", "- trip to 日本", "- journey to"],
        "- journey to 日本", None, Quiet),
    meeting("ch12 a sign of four bytes changes beside my words",
        ["- ok 👍", "- ok 👍 yes", "- ok 👎"],
        "- ok 👎 yes", None, Quiet),
    meeting("T7 he joins two blocks, and both change the same word",
        ["- a one⏎- b two⏎- z", "- a mine⏎- b two⏎- z", "- a his b two⏎- z"],
        "- a mine⏎- a his⏎- b two⏎- z", Some("- a his b two⏎- a mine⏎- z"), TwoWordings),
    meeting("T7 both put another line in the place of one",
        ["- call Vera⏎- z", "- buy milk⏎- z", "- pay rent⏎- z"],
        "- buy milk⏎- pay rent⏎- z", Some("- pay rent⏎- buy milk⏎- z"), TwoWordings),
    meeting("T7 both take the same word away",
        ["- one two three", "- one three", "- one three"],
        "- one three", None, Quiet),
    meeting("ch12 he joins two blocks, I write in the second",
        ["- a one⏎- b two⏎- z", "- a one⏎- b two more⏎- z", "- a one b two⏎- z"],
        "- a one b two more⏎- z", None, Quiet),
    meeting("S007 he splits the block I write in",
        ["- alpha beta gamma delta", "- alpha beta gamma delta epsilon", "- alpha beta⏎- gamma delta"],
        "- alpha beta⏎- gamma delta epsilon", None, Quiet),
    meeting("ch12 he changes many blocks, I one",
        ["- a1⏎- b1⏎- c1⏎- d1", "- a1⏎- b1⏎- c1⏎- d1 mine", "- a1 x⏎- n⏎- c1 y⏎- d1"],
        "- a1 x⏎- n⏎- c1 y⏎- d1 mine", None, Quiet),
    meeting("ch04 a block with an id stays the same when he rewords it",
        ["- ask Ida⏎  id:: 6a1f0c1e-0000-4000-8000-000000000001", "- ask Ida soon⏎  id:: 6a1f0c1e-0000-4000-8000-000000000001", "- phone Ida⏎  id:: 6a1f0c1e-0000-4000-8000-000000000001"],
        "- phone Ida soon⏎  id:: 6a1f0c1e-0000-4000-8000-000000000001", None, Quiet),

    // the same on both sides: once (D6, Q14)
    meeting("Q14 both write the same words",
        ["- a b", "- a b c", "- a b c"], "- a b c", None, Quiet),
    meeting("Q14 both change a word alike",
        ["- the lease now", "- the contract now", "- the contract now"], "- the contract now", None, Quiet),
    meeting("Q14 both write the same block",
        ["- a⏎- z", "- a⏎- new one⏎- z", "- a⏎- new one⏎- z"], "- a⏎- new one⏎- z", None, Quiet),
    meeting("Q14 both write the same block, he one more",
        ["- a⏎- z", "- a⏎- new one⏎- z", "- a⏎- new one⏎- his⏎- z"], "- a⏎- new one⏎- his⏎- z", None, Quiet),
    meeting("D6 both remove the same block",
        ["- a⏎- b⏎- z", "- a⏎- z", "- a⏎- z"], "- a⏎- z", None, Quiet),

    // removed here, or there, and not changed on the other side
    meeting("ch12 I removed a block, he adds one elsewhere",
        ["- a⏎- gone soon", "- a", "- a⏎- gone soon⏎- x"], "- a⏎- x", None, Quiet),
    meeting("ch12 I removed two blocks, he changes a third",
        ["- a⏎- b⏎- c⏎- d", "- a⏎- d", "- a⏎- b⏎- c⏎- d his"], "- a⏎- d his", None, Quiet),

    // the same word: "Both wordings stand on the page, yours first and the other right under it, and a notice says so"
    meeting("S003 we change the same word",
        ["- DOING write report⏎- z", "- DONE write report⏎- z", "- CANCELED write report⏎- z"],
        "- DONE write report⏎- CANCELED write report⏎- z", Some("- CANCELED write report⏎- DONE write report⏎- z"), TwoWordings),
    meeting("S003 the word is the whole line",
        ["- pack⏎- z", "- pick⏎- z", "- peck⏎- z"],
        "- pick⏎- peck⏎- z", Some("- peck⏎- pick⏎- z"), TwoWordings),
    meeting("S003 the last block of the page",
        ["- we pack 1", "- we pick 1", "- we peck 2"],
        "- we pick 1⏎- we peck 2", Some("- we peck 2⏎- we pick 1"), TwoWordings),
    meeting("S003 both write on at the same word",
        ["- the pot here", "- the pots here", "- the potter here"],
        "- the pots here⏎- the potter here", Some("- the potter here⏎- the pots here"), TwoWordings),
    meeting("S003 both add to the same word, v to v3 and v4",
        ["- ship v now", "- ship v3 now", "- ship v4 now"],
        "- ship v3 now⏎- ship v4 now", Some("- ship v4 now⏎- ship v3 now"), TwoWordings),
    meeting("S003 the last word, v2 to v3 and v4",
        ["- ship v2", "- ship v3", "- ship v4"],
        "- ship v3⏎- ship v4", Some("- ship v4⏎- ship v3"), TwoWordings),
    meeting("S003 the first word, LATER to DONE and CANCELED",
        ["- LATER write report", "- DONE write report", "- CANCELED write report"],
        "- DONE write report⏎- CANCELED write report", Some("- CANCELED write report⏎- DONE write report"), TwoWordings),
    meeting("S003 letters of more than one byte that begin alike",
        ["- the cafe opens", "- the café opens", "- the cafè opens"],
        "- the café opens⏎- the cafè opens", Some("- the cafè opens⏎- the café opens"), TwoWordings),
    meeting("S004 with an id and a child",
        ["- ship v2⏎  id:: 6a1f0c1e-0000-4000-8000-000000000001⏎⇥- notes", "- ship v3⏎  id:: 6a1f0c1e-0000-4000-8000-000000000001⏎⇥- notes", "- ship v4⏎  id:: 6a1f0c1e-0000-4000-8000-000000000001⏎⇥- notes"],
        "- ship v3⏎  id:: 6a1f0c1e-0000-4000-8000-000000000001⏎⇥- notes⏎- ship v4",
        Some("- ship v4⏎  id:: 6a1f0c1e-0000-4000-8000-000000000001⏎⇥- notes⏎- ship v3"), TwoWordings),
    meeting("S003 in a child, and he adds a block elsewhere",
        ["- p⏎⇥- on Monday we go⏎- z", "- p⏎⇥- on Friday we go⏎- z", "- p⏎⇥- on Sunday we go⏎- z⏎- his"],
        "- p⏎⇥- on Friday we go⏎⇥- on Sunday we go⏎- z⏎- his",
        Some("- p⏎⇥- on Sunday we go⏎⇥- on Friday we go⏎- z⏎- his"), TwoWordings),

    // removed there, changed here: "The block stays, and you are told"
    meeting("S010 the block I changed is deleted elsewhere",
        ["- draft intro⏎- z", "- draft intro properly⏎- z", "- z"],
        "- draft intro properly⏎- z", None, Stays),
    meeting("S010 it is the only block",
        ["- draft intro", "- draft intro properly", ""],
        "- draft intro properly", None, Stays),
    meeting("S011 a child under a block the other deletes",
        ["- old idea⏎- z", "- old idea⏎⇥- but it would work⏎- z", "- z"],
        "- old idea⏎⇥- but it would work⏎- z", None, Stays),
    meeting("S011 a grandchild: all it stands under stays, the rest goes",
        ["- p⏎⇥- q⏎⇥- r⏎- z", "- p⏎⇥- q⏎⇥⇥- new⏎⇥- r⏎- z", "- z"],
        "- p⏎⇥- q⏎⇥⇥- new⏎- z", None, Stays),
    meeting("S009 a block with an id goes to another page while I write in it",
        ["- fix gate⏎  id:: 6a1f0c1e-0000-4000-8000-000000000002⏎- z", "- fix gate soon⏎  id:: 6a1f0c1e-0000-4000-8000-000000000002⏎- z", "- z"],
        "- fix gate soon⏎  id:: 6a1f0c1e-0000-4000-8000-000000000002⏎- z", None, Stays),

    // a new page: "It holds both texts, yours first"
    meeting("S012 the file had one empty bullet",
        ["- ", "- stones", "- benches"], "- stones⏎- benches", Some("- benches⏎- stones"), Quiet),
    meeting("S012 an empty bullet of a longer page",
        ["- a⏎- ", "- a⏎- stones", "- a⏎- benches"], "- a⏎- stones⏎- benches", Some("- a⏎- benches⏎- stones"), Quiet),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum When {
    BeforeISave,
    AfterISaved,
    LongAfter,
}

impl Meeting {
    fn ways(&self) -> Vec<(String, TurnedRound, When, Typing)> {
        let mut all = Vec::new();
        for turned in [false, true] {
            for when in [When::BeforeISave, When::AfterISaved, When::LongAfter] {
                for typing in [Typing::Words, Typing::Letters] {
                    let how = format!("{}{when:?}, my {typing:?}", if turned { "turned round, " } else { "" });
                    all.push((how, turned, when, typing));
                }
            }
        }
        all
    }

    fn go(&self, take_in: TakeIn, turned: TurnedRound, when: When, typing: Typing) -> Result<(), (Fault, Vec<String>)> {
        let (mine, theirs) = if turned { (self.theirs, self.mine) } else { (self.mine, self.theirs) };
        let after = self.turned.filter(|_| turned).unwrap_or(self.after);
        let mut story = Story::new(take_in, typing).file(self.was).mine(mine);
        if when != When::BeforeISave {
            story = story.save();
        }
        if when == When::LongAfter {
            // chapter 12, the exceptions: what was read more than ten minutes ago; Q20: "later his stands"
            return story.wait(11).theirs(theirs).page(theirs).quiet().end();
        }
        let mut story = story.theirs(theirs).page(after);
        let old = self.old_lines(theirs, after);
        if when == When::AfterISaved && !old.is_empty() {
            for line in old.iter().filter(|l| words_of(l).iter().all(|w| !words_of(after).contains(w))) {
                story = story.kept(&words_of(line).iter().map(String::as_str).collect::<Vec<_>>());
            }
            story = story.but_for_what_is_old();
        } else {
            story = story.nothing_kept();
        }
        match self.news {
            Quiet => story.quiet(),
            TwoWordings => story.two_wordings(1),
            Stays => story.stays(),
        }
        .end()
    }
}
type TurnedRound = bool;

impl Meeting {
    /// Lines of his file that stand there as they were, and that I have removed or changed. Once that is saved, he may have
    /// written them anew, and his file can't show it; so what is gone whole is kept, and the user is told (Q24, D8). A line
    /// in which he has changed something that is on the page is none: "different words of one block ... no notice".
    fn old_lines(&self, theirs: &str, after: &str) -> Vec<String> {
        let lines = |t: &str| t.split('⏎').map(|l| l.trim_start_matches('⇥').to_owned()).collect::<Vec<_>>();
        let (was, after) = (lines(self.was), words_of(after));
        let is_old = |l: &String| was.contains(l) && words_of(l).iter().any(|w| !after.contains(w));
        lines(theirs).into_iter().filter(is_old).collect()
    }
}

// --- stories of more than one step

/// Steps one after the other, and what must be seen between them. After the first fault the rest is passed over.
struct Story {
    desk: Desk,
    fault: Option<Fault>,
}

impl Story {
    fn new(take_in: TakeIn, typing: Typing) -> Self {
        Story { desk: Desk::new(take_in, typing), fault: None }
    }
    fn end(self) -> Result<(), (Fault, Vec<String>)> {
        let log = self.desk.log;
        self.fault.map_or(Ok(()), |f| Err((f, log)))
    }
    fn then(mut self, step: impl FnOnce(&mut Desk) -> Result<(), Fault>) -> Self {
        if self.fault.is_none() {
            self.fault = step(&mut self.desk).err();
        }
        self
    }
    fn file(self, text: &str) -> Self {
        self.then(|d| {
            d.open(&file(text));
            Ok(())
        })
    }
    fn mine(self, text: &str) -> Self {
        self.then(|d| {
            d.write(&file(text));
            Ok(())
        })
    }
    fn i_do(self, change: impl FnOnce(&rules::Pages, &mut Stamps) -> Edit) -> Self {
        self.then(|d| {
            d.mine(change);
            Ok(())
        })
    }
    /// A line comes from another page, behind the last block.
    fn carried(self, line: &str) -> Self {
        self.then(|d| {
            let block = d.page().blocks().count().saturating_sub(1);
            d.carry(Act { what: What::New, block, word: 0 }, line);
            Ok(())
        })
    }
    fn save(self) -> Self {
        self.then(|d| {
            d.save();
            Ok(())
        })
    }
    fn wait(self, minutes: u64) -> Self {
        self.then(|d| {
            d.wait(minutes);
            Ok(())
        })
    }
    fn restart(self) -> Self {
        self.then(|d| {
            d.restart();
            Ok(())
        })
    }
    fn theirs(self, text: &str) -> Self {
        self.then(|d| d.theirs(&file(text), None))
    }
    /// Somebody can tell which version its writer had read (a Git pull; the store, of what it swapped out).
    fn theirs_from(self, version: usize, text: &str) -> Self {
        self.then(|d| d.theirs(&file(text), Some(version)))
    }

    // what must be seen

    fn page(self, wanted: &str) -> Self {
        self.one_of(&[wanted])
    }
    fn one_of(self, wanted: &[&str]) -> Self {
        self.then(|d| {
            let row = |t: &str| says(&read(file(t).as_bytes(), Kind::Markdown, &mut Stamps::of(99)).row);
            let there = says(&standing(d.page()));
            if wanted.iter().any(|w| row(w) == there) {
                Ok(())
            } else {
                fault("page", format!("wanted {}", wanted.join(" or ")))
            }
        })
    }
    /// That an old line of his was kept is told, and is looked at elsewhere.
    fn but_for_what_is_old(self) -> Self {
        self.then(|d| {
            d.told.retain(|t| !matches!(t, Told::Kept { .. }));
            Ok(())
        })
    }
    fn holds_once(self, pieces: &[&str]) -> Self {
        self.then(|d| {
            let shown = d.shown();
            match pieces.iter().find(|p| shown.matches(*p).count() != 1) {
                Some(p) => fault("page", format!("wanted {p:?} there once")),
                None => Ok(()),
            }
        })
    }
    fn quiet(self) -> Self {
        self.then(|d| {
            // that words were put back need not be hidden (D6)
            let loud: Vec<&Told> = d.told.iter().filter(|t| !matches!(t, Told::PutBack { .. })).collect();
            if loud.is_empty() { Ok(()) } else { fault("news", format!("nothing is to be told, but {loud:?}")) }
        })
    }
    fn two_wordings(self, n: usize) -> Self {
        self.then(|d| {
            let told = d.told.iter().filter(|t| matches!(t, Told::TwoWordings { .. })).count();
            if told == n { Ok(()) } else { fault("news", format!("wanted {n} times two wordings, told {:?}", d.told)) }
        })
    }
    fn stays(self) -> Self {
        self.then(|d| {
            let told = d.told.iter().any(|t| matches!(t, Told::Stayed { .. }));
            let two = d.told.iter().any(|t| matches!(t, Told::TwoWordings { .. }));
            if told && !two { Ok(()) } else { fault("news", format!("a block stayed, told {:?}", d.told)) }
        })
    }
    /// These words went to the kept texts, and a line says so.
    fn kept(self, words: &[&str]) -> Self {
        self.then(|d| match words.iter().find(|w| !d.kept.iter().any(|k| words_of(k).iter().any(|x| x == *w))) {
            Some(w) => fault("kept", format!("wanted {w:?} in the kept texts, which are {:?}", d.kept)),
            None => Ok(()),
        })
    }
    fn nothing_kept(self) -> Self {
        self.then(|d| if d.kept.is_empty() { Ok(()) } else { fault("kept", format!("kept {:?}", d.kept)) })
    }
}

type Told_ = (&'static str, fn(Story) -> Story);

#[rustfmt::skip]
const STORIES: &[Told_] = &[
    // a stale copy, or a wish to go back
    ("S017 a stale copy drops my newest sentence", |s| s
        .file("- plan: paint").mine("- plan: paint the fence").save().wait(3)
        .theirs("- plan: paint⏎- buy brush")
        .page("- plan: paint the fence⏎- buy brush").quiet().nothing_kept()),
    ("S017 I had saved several times since he read", |s| s
        .file("- plan: paint").mine("- plan: paint the").save().wait(1).mine("- plan: paint the long").save().wait(1)
        .mine("- plan: paint the long fence").save().wait(1)
        .theirs("- plan: paint⏎- buy brush")
        .page("- plan: paint the long fence⏎- buy brush").quiet().nothing_kept()),
    ("S017 part of it is not saved yet", |s| s
        .file("- plan: paint").mine("- plan: paint the fence").save().wait(1).mine("- plan: paint the fence today")
        .theirs("- plan: paint⏎- buy brush")
        .page("- plan: paint the fence today⏎- buy brush").quiet().nothing_kept()),
    ("S017 with a block I had removed", |s| s
        .file("- a⏎- gone⏎- z").mine("- a⏎- z").save().wait(1).mine("- a⏎- z⏎- more").save()
        .theirs("- a⏎- gone⏎- z⏎- his")
        .page("- a⏎- z⏎- more⏎- his").kept(&["gone"])),
    ("S018 the same old text once, and again", |s| s
        .file("- plan: paint").mine("- plan: paint the fence").save().wait(2)
        .theirs("- plan: paint").page("- plan: paint the fence").nothing_kept().save().wait(1)
        .theirs("- plan: paint").page("- plan: paint").kept(&["the", "fence"])),
    // the second time counts only over a file of mine: else he has gone back on his own change
    ("D7 he adds a line and takes it back before I have saved", |s| s
        .file("- a⏎- b").mine("- a mine⏎- b").theirs("- a⏎- b⏎- x").page("- a mine⏎- b⏎- x")
        .theirs("- a⏎- b⏎- x⏎- y").page("- a mine⏎- b⏎- x⏎- y")
        .theirs("- a⏎- b⏎- x").page("- a mine⏎- b⏎- x").nothing_kept()),
    ("D7 the same, and I have removed a line that he still has", |s| s
        .file("- a⏎- b⏎- c").mine("- a⏎- c").theirs("- a⏎- b⏎- c⏎- x").page("- a⏎- c⏎- x")
        .theirs("- a⏎- b⏎- c⏎- x⏎- y").page("- a⏎- c⏎- x⏎- y")
        .theirs("- a⏎- b⏎- c⏎- x").page("- a⏎- c⏎- x").nothing_kept()),
    ("D7 he adds a line to the old copy that he still has, and takes it back", |s| s
        .file("- a⏎- b").mine("- a mine⏎- b").theirs("- a⏎- b⏎- x").page("- a mine⏎- b⏎- x").save()
        .theirs("- a⏎- b⏎- x⏎- y").page("- a mine⏎- b⏎- x⏎- y")
        // word for word a text that I had written over, so he has not read mine; but what is his own he can take away
        .theirs("- a⏎- b⏎- x").page("- a mine⏎- b⏎- x").nothing_kept().save()
        .theirs("- a⏎- b⏎- x").page("- a⏎- b⏎- x").kept(&["mine"])),
    ("S019 I restore with Git twice, and a third time", |s| s
        .file("- a⏎- b").mine("- a⏎- b⏎- tonight: ferment").save().wait(3)
        .theirs("- a⏎- b").page("- a⏎- b⏎- tonight: ferment").nothing_kept().save()
        .theirs("- a⏎- b").page("- a⏎- b").kept(&["tonight", "ferment"]).save()
        .theirs("- a⏎- b").page("- a⏎- b").quiet().nothing_kept()),
    ("S019 Tine is started between the first time and the second: it takes a third", |s| s
        .file("- a⏎- b").mine("- a⏎- b⏎- tonight: ferment").save().wait(3)
        .theirs("- a⏎- b").page("- a⏎- b⏎- tonight: ferment").nothing_kept().save().restart()
        .theirs("- a⏎- b").page("- a⏎- b⏎- tonight: ferment").nothing_kept().save()
        .theirs("- a⏎- b").page("- a⏎- b").kept(&["tonight", "ferment"])),
    // three minutes for each round, so what I typed is older than ten minutes at the end (D8 alone would not keep it)
    ("D13 a program that never takes my line in has its way after five rounds", |s| {
        let s = s.file("- a⏎- log 0").mine("- a⏎- log 0⏎- mine").save();
        let round = |s: Story, n| s.wait(3).theirs(&format!("- a⏎- log {n}")).page(&format!("- a⏎- log {n}⏎- mine")).save();
        (1..=5).fold(s, round).wait(3).theirs("- a⏎- log 6").page("- a⏎- log 6").kept(&["mine"])
    }),
    ("D13 I touch the page in between, and it counts anew", |s| {
        let s = s.file("- a⏎- log 0").mine("- a⏎- log 0⏎- mine").save();
        let round = |s: Story, n| s.wait(3).theirs(&format!("- a⏎- log {n}")).page(&format!("- a⏎- log {n}⏎- mine")).save();
        let s = (1..=5).fold(s, round).mine("- a⏎- log 5⏎- mine too").save();
        s.wait(3).theirs("- a⏎- log 6").page("- a⏎- log 6⏎- mine too").nothing_kept()
    }),
    ("S019 his wording comes a second time, without mine", |s| s
        .file("- ship v2").mine("- ship v3").save()
        .theirs("- ship v4").page("- ship v3⏎- ship v4").two_wordings(1).nothing_kept().save()
        .theirs("- ship v4").page("- ship v4").kept(&["v3"])),
    ("A restored prefix of the word I extended is still there (twins 64)", |s| s
        .file("- ž").mine("- ž2𝒳").save().theirs("- ž").page("- ž2𝒳")),
    ("A restored suffix of the word I extended is still there (twins 4515)", |s| s
        .file("- x").mine("- ž10x").save().theirs("- x").page("- ž10x")),
    ("S018 an old text comes while I have half a word saved and the whole on the page", |s| s
        .file("- ship v2").mine("- ship v").save().mine("- ship v3")
        // his line is old: it stood there before my change, and that was saved (D8)
        .theirs("- ship v2").page("- ship v3").kept(&["v2"])),
    ("T6 he deletes a block of mine that he may not have read, after I had half a word saved", |s| s
        .file("- ship v2").mine("- ship v").save().mine("- ship v3⏎- more").save()
        .theirs("- more").page("- ship v3⏎- more").nothing_kept().save()
        .theirs("- more").page("- more").kept(&["v3"])),
    ("T6 he takes his line away, and I have erased a word that I had typed with the others", |s| s
        .file("- s4z").mine("").save().mine("- s1z⏎⇥- s2z").save().theirs("- s1z⏎⇥- s2z⏎- e169z")
        .mine("- s1z⏎⇥- ⏎- e169z").save()
        .theirs("- s1z⏎⇥- ").page("- s1z⏎⇥- ")),
    ("T6 he takes away his line that I had moved here while I typed", |s| s
        .file("- s1z⏎- s3z").mine("- s1z⏎- q169z⏎- s3z").carried("e895z").save()
        .mine("- q169z⏎- s1z⏎- s3z⏎- e895z")
        .theirs("- s1z⏎- q169z⏎- s3z").page("- q169z⏎- s1z⏎- s3z⏎- e895z")),
    ("T6 another device began the day by the same template, and has not seen the task carried here", |s| s
        .file("- plan").mine("- plan⏎- Morning").carried("TODO call Vera").save()
        .theirs("- plan⏎- Morning⏎- his").page("- plan⏎- Morning⏎- TODO call Vera⏎- his")),
    ("T6 he has a word of his own that I had typed too, and I have erased one since", |s| s
        .file("- plan").mine("- plan⏎- call Vera").save().mine("- plan⏎- call Vera⏎- milk⏎- eggs").save()
        .mine("- plan⏎- call Vera⏎- milk").save()
        .theirs("- plan⏎- milk⏎- bread").holds_once(&["call Vera", "milk", "bread"])),
    ("T6 the line moved here is one that he has not seen", |s| s
        .file("- s1z").mine("- s1z⏎- mine").save().carried("e895z").save()
        .theirs("- s1z⏎- mine⏎- his").page("- s1z⏎- mine⏎- e895z⏎- his")),
    ("T6 an older copy lacks what an agent wrote since, and what I wrote: he is told of the agent's line", |s| s
        .file("- a").mine("- a⏎- plan").save().theirs("- a⏎- plan⏎- agent").mine("- a⏎- plan⏎- agent⏎- Morning").save()
        .theirs("- a⏎- plan⏎- his").one_of(&["- a⏎- plan⏎- his⏎- Morning", "- a⏎- plan⏎- Morning⏎- his"]).kept(&["agent"])),
    ("T6 the same, and he shows one of two lines that I wrote since", |s| s
        .file("- a").mine("- a⏎- plan").save().theirs("- a⏎- plan⏎- agent")
        .mine("- a⏎- plan⏎- agent⏎- Morning⏎- call mom").save()
        .theirs("- a⏎- plan⏎- Morning⏎- his").page("- a⏎- plan⏎- Morning⏎- call mom⏎- his").kept(&["agent"])),
    ("T6 an agent wrote beside a line carried here, and an older copy has neither", |s| s
        .file("- plan").carried("TODO call Vera").save().theirs("- plan⏎- TODO call Vera⏎- agent")
        .theirs("- plan⏎- his").page("- plan⏎- TODO call Vera⏎- his").kept(&["agent"])),
    ("T6 he has read all and takes the agent's line away", |s| s
        .file("- a").theirs("- a⏎- agent").mine("- a⏎- agent⏎- plan").save()
        .theirs("- a⏎- plan").page("- a⏎- plan").quiet().nothing_kept()),
    ("D8 he takes a line away that I had carried here, after he has written beside it", |s| s
        .file("- plan").carried("TODO call Vera").save().theirs("- plan⏎- TODO call Vera⏎- his")
        .theirs("- plan⏎- his").page("- plan⏎- his").kept(&["Vera"])),
    ("S019 what I removed comes back the second time, too", |s| s
        .file("- a⏎- b⏎- c").mine("- a⏎- c⏎- new").save().wait(3)
        .theirs("- a⏎- b⏎- c").page("- a⏎- c⏎- new").kept(&["b"]).save()
        .theirs("- a⏎- b⏎- c").page("- a⏎- b⏎- c").kept(&["new"])),
    ("Q9 what I typed between the first time and the second stays", |s| s
        .file("- plan: paint").mine("- plan: paint the fence").save().wait(2)
        .theirs("- plan: paint").save().mine("- plan: paint the fence⏎- call Vera").save()
        .theirs("- plan: paint").page("- plan: paint⏎- call Vera").kept(&["fence"])),
    ("S024 my last save but one comes back", |s| s
        .file("- x").mine("- tea").save().mine("- tea and honey").save()
        .theirs("- tea").page("- tea and honey").quiet().nothing_kept()),
    ("S024 a save comes back in which stood what I have since removed", |s| s
        .file("- a").mine("- a⏎- secret 9942").save().mine("- a").save().mine("- a⏎- b").save()
        .theirs("- a⏎- secret 9942").page("- a⏎- b").kept(&["secret", "9942"])),

    ("T7 he removes a block from which I took a word just now", |s| s
        .file("- draft of intro⏎- z").mine("- draft intro⏎- z")
        .theirs("- z").page("- draft intro⏎- z").stays().nothing_kept()),
    ("T6 the same, and it was saved: nothing in it shows that he had not read it", |s| s
        .file("- draft of intro⏎- z").mine("- draft intro⏎- z").save()
        .theirs("- z").page("- z").nothing_kept()),
    ("T7 I removed a line, and he shortens it", |s| s
        .file("- a⏎- call Eva tomorrow⏎- z").mine("- a⏎- z").save()
        .theirs("- a⏎- call Eva⏎- z").page("- a⏎- call Eva⏎- z").nothing_kept()),

    // a line I removed, and he writes it anew (Q24): on the page; where the file could as well be a stale copy, kept and
    // told the first time, and there the second time
    ("ch12 he writes the line I deleted anew, at another place", |s| s
        .file("- milk⏎- a⏎- b").mine("- a⏎- b").save().wait(1)
        .theirs("- a⏎- b⏎- milk").page("- a⏎- b⏎- milk")),
    ("ch12 the same, at another place under a block", |s| s
        .file("- milk⏎- a⏎- b").mine("- a⏎- b").save().wait(1)
        .theirs("- a⏎⇥- milk⏎- b").page("- a⏎⇥- milk⏎- b")),
    ("ch12 the same, and I had typed the line myself", |s| s
        .file("- a⏎- b").mine("- milk⏎- a⏎- b").save().wait(1).mine("- a⏎- b").save().wait(1)
        .theirs("- a⏎- b⏎- milk").page("- a⏎- b⏎- milk")),
    ("ch12 he writes the line I deleted anew, at the same place", |s| s
        .file("- a⏎- milk⏎- b").mine("- a⏎- b").save().wait(1)
        .theirs("- a⏎- milk⏎- b").page("- a⏎- b").kept(&["milk"]).save()
        .theirs("- a⏎- milk⏎- b").page("- a⏎- milk⏎- b")),
    ("ch12 the same, and I had typed the line myself, at the same place", |s| s
        .file("- a⏎- b").mine("- a⏎- milk⏎- b").save().wait(1).mine("- a⏎- b").save().wait(1)
        .theirs("- a⏎- milk⏎- b").page("- a⏎- b").kept(&["milk"]).save()
        .theirs("- a⏎- milk⏎- b").page("- a⏎- milk⏎- b")),
    ("ch12 he writes the line I deleted anew, and a block beside it", |s| s
        .file("- a⏎- milk⏎- b").mine("- a⏎- b").save().wait(1)
        .theirs("- a⏎- milk⏎- b⏎- bread").page("- a⏎- b⏎- bread").kept(&["milk"]).save()
        .theirs("- a⏎- milk⏎- b⏎- bread").page("- a⏎- milk⏎- b⏎- bread")),
    ("ch12 he writes the line I deleted anew, and a word elsewhere", |s| s
        .file("- a⏎- milk⏎- b").mine("- a⏎- b").save().wait(1)
        .theirs("- a⏎- milk⏎- b now").page("- a⏎- b now").kept(&["milk"]).save()
        .theirs("- a⏎- milk⏎- b now").page("- a⏎- milk⏎- b now")),
    ("ch12 he writes the line I deleted anew, and shows what I wrote later", |s| s
        .file("- a⏎- milk⏎- b").mine("- a⏎- b").save().mine("- a⏎- b⏎- call Vera").save().wait(1)
        .theirs("- a⏎- milk⏎- b⏎- call Vera").page("- a⏎- milk⏎- b⏎- call Vera")),
    ("ch12 he writes the line I deleted eleven minutes ago anew", |s| s
        .file("- a⏎- milk⏎- b").mine("- a⏎- b").save().wait(11)
        .theirs("- a⏎- milk⏎- b").page("- a⏎- milk⏎- b").quiet().nothing_kept()),

    // he had read what I wrote, and the file shows it
    ("ch12 he drops a sentence and shows what I wrote later", |s| s
        .file("- plan: paint").mine("- plan: paint the fence").save().mine("- plan: paint the fence⏎- then rest").save().wait(2)
        .theirs("- plan: paint⏎- then rest").page("- plan: paint⏎- then rest").kept(&["the", "fence"])),
    ("ch12 the same after eleven minutes: nothing is kept", |s| s
        .file("- plan: paint").mine("- plan: paint the fence").save().mine("- plan: paint the fence⏎- then rest").save().wait(11)
        .theirs("- plan: paint⏎- then rest").page("- plan: paint⏎- then rest").quiet().nothing_kept()),
    ("Q20 he changes my word, and shows what I wrote later", |s| s
        .file("- pack⏎- z").mine("- pick⏎- z").save().mine("- pick⏎- z⏎- call Vera").save()
        .theirs("- peck⏎- z⏎- call Vera").page("- peck⏎- z⏎- call Vera").kept(&["pick"])),
    ("Q20 he changes one of two things I saved at once", |s| s
        .file("- pack⏎- z").mine("- pick⏎- z⏎- call Vera").save()
        .theirs("- peck⏎- z⏎- call Vera").page("- pick⏎- peck⏎- z⏎- call Vera").two_wordings(1).nothing_kept()),
    ("S054 he changes my very word within ten minutes", |s| s
        .file("- call Vera").mine("- call Ivo").save().wait(5)
        .theirs("- call Ana").page("- call Ivo⏎- call Ana").two_wordings(1).nothing_kept()),
    ("S054 he changes my very word after ten minutes", |s| s
        .file("- call Vera").mine("- call Ivo").save().wait(11)
        .theirs("- call Ana").page("- call Ana").quiet().nothing_kept()),
    ("S054 the same after a crash and a start", |s| s
        .file("- call Vera⏎- z").mine("- call Ivo⏎- z").save().restart().wait(5)
        .theirs("- call Ana⏎- z").page("- call Ivo⏎- call Ana⏎- z").two_wordings(1).nothing_kept()),
    ("S102 he writes on after my word", |s| s
        .file("- draft").mine("- final").save()
        .theirs("- final (approved)").page("- final (approved)").quiet().nothing_kept()),
    ("T6 a part of what I saved at once is missing", |s| s
        .file("- start").mine("- start⏎- check the mail⏎- call Vera").save()
        .theirs("- start⏎- check the mail⏎- buy stamps")
        .page("- start⏎- check the mail⏎- call Vera⏎- buy stamps").quiet().nothing_kept()),
    ("git: he is known to have read my last version", |s| s
        .file("- plan: paint").mine("- plan: paint the fence").save()
        .theirs_from(1, "- plan: paint").page("- plan: paint").kept(&["the", "fence"])),
    ("git: he is known to have read the one before", |s| s
        .file("- call Vera").mine("- call Vera soon").save()
        .theirs_from(0, "- call Ana").page("- call Ana soon").quiet().nothing_kept()),
    ("git: he had read my word and changed it", |s| s
        .file("- call Vera").mine("- call Ivo").save()
        .theirs_from(1, "- call Ana").page("- call Ana").kept(&["Ivo"])),

    // several foreign versions
    ("S020 two programs before Tine has looked", |s| s
        .file("- a⏎- b").mine("- a1⏎- b")
        .theirs("- a⏎- b1").page("- a1⏎- b1").quiet()
        .theirs("- a⏎- b1⏎- c").page("- a1⏎- b1⏎- c").quiet().nothing_kept()),
    ("Q7 an agent changes what it had written itself", |s| s
        .file("- q").theirs("- q⏎- sum: one two three").mine("- q mine⏎- sum: one two three").save()
        .theirs("- q⏎- sum: four five").page("- q mine⏎- sum: four five").quiet().nothing_kept()),
    ("Q7 a second program drops what a first one wrote", |s| s
        .file("- a").theirs("- a⏎- from the phone").theirs("- a").page("- a").quiet().nothing_kept()),
    ("T7 what a sync took away and brings again is back", |s| s
        .file("- a⏎- b").theirs("- a").page("- a").mine("- a mine").save()
        .theirs("- a⏎- b").page("- a mine⏎- b").quiet().nothing_kept()),
    ("T7 the same with a start of Tine between", |s| s
        .file("- a⏎- b").theirs("- a").page("- a").mine("- a mine").save().restart()
        .theirs("- a⏎- b").page("- a mine⏎- b").quiet().nothing_kept()),
    ("S021 a long delivery stops halfway and goes on", |s| s
        .file("- a⏎- b⏎- c⏎- d").mine("- a⏎- b mine⏎- c⏎- d")
        .theirs("- a").holds_once(&["- a\n", "- b mine"])
        .theirs("- a⏎- b⏎- c⏎- d⏎- e")
        // the piece was believed, so the pause was longer than five seconds (D9; after a shorter one `take_in` is given
        // the whole file only). Chapter 12 excepts such pauses: b may then stand there as he wrote it, too
        .one_of(&["- a⏎- b mine⏎- c⏎- d⏎- e", "- a⏎- b mine⏎- b⏎- c⏎- d⏎- e"]).nothing_kept()),
    ("S022 a logger never pauses while I type", |s| (1..30).fold(s.file("- lab⏎- log 0"), |s, n| {
        let mine = "- lab".to_owned() + &(1..=n).map(|i| format!(" w{i}")).collect::<String>();
        let log = |to: usize| (0..=to).map(|i| format!("⏎- log {i}")).collect::<String>();
        let s = s.mine(&(mine.clone() + &log(n - 1)));
        let s = if n % 3 == 0 { s.save() } else { s };
        // he only ever appends to what the file holds
        let at_file = (n / 3 * 3).min(n);
        let in_file = "- lab".to_owned() + &(1..=at_file).map(|i| format!(" w{i}")).collect::<String>();
        s.theirs(&(in_file + &log(n))).page(&(mine + &log(n))).quiet().nothing_kept()
    })),
    ("S196 six agents and I begin one page", |s| (1..7).fold(s.mine("- mine"), |s, n| {
        let all = |to: usize| (1..=to).map(|i| format!("- run {i}")).collect::<Vec<_>>().join("⏎");
        s.theirs(&all(n)).page(&("- mine⏎".to_owned() + &all(n))).quiet()
    })),

    // a page without a file
    ("S012 we both begin the page", |s| s
        .mine("- stones").theirs("- benches").page("- stones⏎- benches").quiet().nothing_kept()),
    ("S012 mine was saved, he had seen no file", |s| s
        .mine("- stones").save().theirs("- benches").page("- stones⏎- benches").quiet().nothing_kept()),
    ("S012 we both begin it with the same words", |s| s
        .mine("- stones").theirs("- stones⏎- benches").page("- stones⏎- benches").quiet().nothing_kept()),
    ("S121 I type before the file is read", |s| s
        .mine("- morning").theirs("- from train⏎⇥- more").page("- morning⏎- from train⏎⇥- more").quiet().nothing_kept()),
    ("ch12 a page appears that I never touched", |s| s
        .theirs("title:: Roof⏎⏎- a⏎⇥- b").page("title:: Roof⏎⏎- a⏎⇥- b").quiet().nothing_kept()),

    // the head
    ("S013 we both change a page property", |s| s
        .file("tags:: draft⏎title:: Roof⏎⏎- body").mine("tags:: final⏎title:: Roof⏎⏎- body")
        .theirs("tags:: urgent⏎title:: Roof⏎⏎- body⏎- more")
        .then(|d| {
            let row = says(&standing(d.page()));
            let is_right = row.len() == 4 && row[0].1 == "tags:: final\ntitle:: Roof"
                && row[1..3] == [(0, "body".to_owned()), (0, "more".to_owned())]
                && row[3].0 == 0 && row[3].1.contains("urgent");
            if is_right { Ok(()) } else { fault("page", "wanted my head, then body, more, and his wording as the last bullet") }
        }).two_wordings(1).nothing_kept()),
    ("S013 we change different page properties", |s| s
        .file("tags:: draft⏎icon:: x⏎⏎- body").mine("tags:: final⏎icon:: x⏎⏎- body")
        .theirs("tags:: draft⏎icon:: y⏎⏎- body").page("tags:: final⏎icon:: y⏎⏎- body").quiet().nothing_kept()),
    ("ch12 he gives the page a head while I write", |s| s
        .file("- a").mine("- a b").theirs("tags:: x⏎⏎- a").page("tags:: x⏎⏎- a b").quiet().nothing_kept()),
    ("ch12 he takes the head away while I write", |s| s
        .file("tags:: x⏎⏎- a").mine("tags:: x⏎⏎- a b").theirs("- a").page("- a b").quiet().nothing_kept()),

    // twins
    // T7: what he writes elsewhere with a few words of a line he took away is new; what I did to mine is not done to his
    ("T7 I tick a task, he takes it away and writes another elsewhere", |s| s
        .file("- TODO bread⏎- eggs⏎- ham").mine("- DONE bread⏎- eggs⏎- ham").save()
        .theirs("- eggs⏎- TODO milk⏎- ham").page("- DONE bread⏎- eggs⏎- TODO milk⏎- ham")),
    ("T7 I write in a line, he takes it away and writes another with half of its words elsewhere", |s| s
        .file("- call Vera about bread⏎- eggs⏎- ham").mine("- call Vera about rye bread⏎- eggs⏎- ham").save()
        .theirs("- eggs⏎- call Vera tomorrow evening⏎- ham")
        .page("- call Vera about rye bread⏎- eggs⏎- call Vera tomorrow evening⏎- ham")),
    ("T7 I take a property away, he removes the block and writes a new one with the same line", |s| s
        .file("- Eva⏎  tags:: shop⏎- eggs⏎- ham").mine("- Eva⏎- eggs⏎- ham")
        .theirs("- eggs⏎- ham⏎- Ivo⏎  tags:: shop").page("- Eva⏎- eggs⏎- ham⏎- Ivo⏎  tags:: shop")),
    ("S005 another TODO call is put above mine", |s| s
        .file("- TODO call⏎- TODO call⏎- TODO call").theirs("- TODO call⏎- TODO call⏎- TODO call⏎- TODO call")
        .mine("- TODO call⏎- TODO call⏎- TODO call Ivo⏎- TODO call")
        .theirs("- TODO call⏎- TODO call⏎- TODO call⏎- TODO call⏎- z")
        .page("- TODO call⏎- TODO call⏎- TODO call Ivo⏎- TODO call⏎- z").quiet()),
    ("S005 and my word was typed before", |s| s
        .file("- TODO call⏎- TODO call⏎- TODO call").mine("- TODO call⏎- TODO call Ivo⏎- TODO call")
        .theirs("- TODO call⏎- TODO call⏎- TODO call⏎- TODO call")
        .page("- TODO call⏎- TODO call⏎- TODO call Ivo⏎- TODO call").quiet().nothing_kept()),
    ("S005 the block I was in is the same block", |s| s
        .file("- TODO call⏎- TODO call⏎- TODO call").then(|d| {
            let second = d.page().blocks().nth(1).expect("there").id;
            d.theirs(&file("- TODO call⏎- TODO call⏎- TODO call⏎- TODO call"), None)?;
            let third = d.page().blocks().nth(2).expect("there").id;
            if second == third { Ok(()) } else { fault("place", "the block that was second is not the third now") }
        })),

    // splits, joins, and moves of mine
    ("S007 I split a block, he writes at its end", |s| s
        .file("- alpha beta gamma delta").i_do(split_behind("alpha beta"))
        .theirs("- alpha beta gamma delta epsilon").page("- alpha beta⏎- gamma delta epsilon").quiet().nothing_kept()),
    ("S007 I had split it and saved", |s| s
        .file("- alpha beta gamma delta").i_do(split_behind("alpha beta")).save()
        .theirs("- alpha beta gamma delta epsilon").page("- alpha beta⏎- gamma delta epsilon").quiet().nothing_kept()),
    ("S007 I had split it and saved, and Tine is started again", |s| s
        .file("- alpha beta gamma delta").i_do(split_behind("alpha beta")).save().restart()
        .theirs("- alpha beta gamma delta epsilon").page("- alpha beta⏎- gamma delta epsilon").quiet().nothing_kept()),
    ("S007 he splits, and changes a word that I changed", |s| s
        .file("- alpha beta gamma delta").mine("- alpha mine gamma delta")
        .theirs("- alpha his⏎- gamma delta").holds_once(&["mine", "his", "gamma", "delta"]).two_wordings(1).nothing_kept()),
    ("S043 a block I moved to another page is changed in the file it came from", |s| s
        .file("- a⏎⇥- a1⏎- z").i_do(|pages, _| {
            let a = pages.get(PAGE).expect("there").blocks().next().expect("there").id;
            let place = Place { page: OTHER, under: None, after: None };
            Edit(vec![Change::Move { page: PAGE, roots: vec![a], place }])
        })
        .theirs("- a⏎⇥- a1 synced⏎- z").then(|d| {
            let there = |page| words_of(&outline(&standing(d.pages.get(page).expect("there"))));
            let (here, other) = (there(PAGE), there(OTHER));
            let all: Vec<_> = here.iter().chain(&other).collect();
            if !all.iter().any(|w| *w == "synced") {
                return fault("page", "what he wrote is on neither page");
            }
            if other.contains(&"a".to_owned()) && other.contains(&"a1".to_owned()) && here.contains(&"z".to_owned()) {
                return Ok(());
            }
            fault("page", format!("something is missing; the other page has {other:?}"))
        })),
    ("S043 the moved block is as it was, and he adds another", |s| s
        .file("- a⏎⇥- a1⏎- z").i_do(|pages, _| {
            let a = pages.get(PAGE).expect("there").blocks().next().expect("there").id;
            let place = Place { page: OTHER, under: None, after: None };
            Edit(vec![Change::Move { page: PAGE, roots: vec![a], place }])
        })
        .theirs("- a⏎⇥- a1⏎- z⏎- new").page("- z⏎- new").quiet().nothing_kept()),

    // a wish that was made before his version came, and carried out after it: it names letters of the old word
    ("T7 I erase a word while he puts another with some of its letters in its place", |s| s
        .file("- a⏎- e895z").then(|d| meanwhile(d, "- a⏎- e685z", |page| erased(page, "e895z")))
        .page("- a⏎- e685z").quiet().nothing_kept()),
    ("T7 I erase the end of a word while he puts another with some of its letters in its place", |s| s
        .file("- a⏎- e895z b").then(|d| meanwhile(d, "- a⏎- e685z b", |page| erased(page, "95z")))
        .page("- a⏎- e685z b").quiet().nothing_kept()),
    ("T7 I write behind a word while he puts a longer one in its place", |s| s
        .file("- a⏎- order b").then(|d| meanwhile(d, "- a⏎- orders b", |page| typed_behind(page, "order", " mine")))
        .page("- a⏎- orders mine b").quiet().nothing_kept()),

    // he shows my newest word, but not all that I saved with it
    ("T6 he takes away a block of mine and leaves the word I finished in the same save", |s| s
        .file("- a⏎- b⏎- c").mine("- a⏎- ⏎- b⏎- c").save().mine("- a⏎- q5⏎- b⏎- c").save()
        .mine("- moved⏎- a⏎- q580z⏎- b⏎- c").save()
        .theirs("- a⏎- q580z⏎- b⏎- c").page("- moved⏎- a⏎- q580z⏎- b⏎- c").nothing_kept()),
    ("T6 the same with blanks round the word", |s| s
        .file("- a⏎- b⏎- c").mine("- a⏎-  ⏎- b⏎- c").save().mine("- a⏎-  q5⏎- b⏎- c").save()
        .mine("- moved⏎- a⏎-  q580z ⏎- b⏎- c").save()
        .theirs("- a⏎-  q580z ⏎- b⏎- c").page("- moved⏎- a⏎-  q580z ⏎- b⏎- c").nothing_kept()),
    ("T7 an empty block with a blank in it is nobody's: both write into it", |s| s
        .file("- a⏎-  ⏎- c").mine("- a⏎-  mine ⏎- c")
        .theirs("- a⏎-  his ⏎- c").page("- a⏎-  mine ⏎-  his ⏎- c").quiet().nothing_kept()),
    ("T7 the block with a blank in which I write stays the same block, and so do my letters", |s| s
        .file("- a⏎-  ⏎- c").mine("- a⏎-  mine⏎- c").then(|d| {
            let mine = |d: &Desk| -> Option<(rules::BlockId, Vec<Stamp>)> {
                let block = d.page().blocks().find(|b| b.text().contains("mine"))?;
                Some((block.id, letters(block).into_iter().map(|l| l.0).collect()))
            };
            let before = mine(d);
            d.theirs(&file("- a⏎-  his⏎- c"), None)?;
            if mine(d) == before { Ok(()) } else { fault("place", "my word stands in another block, or is another") }
        }).page("- a⏎-  mine⏎-  his⏎- c")),
    ("T7 he takes away the line in which I write; what stands in its place is my own line above it", |s| s
        .file("- a⏎- his").mine("- a⏎- line⏎- his p").save().mine("- a⏎- line⏎- his p306")
        .theirs("- a⏎- line").page("- a⏎- line⏎- his p306").stays().nothing_kept()),
    ("T7 the same with my line below it", |s| s
        .file("- a⏎- his⏎- z").mine("- a⏎- his p⏎- line⏎- z").save().mine("- a⏎- his p306⏎- line⏎- z")
        .theirs("- a⏎- line⏎- z").page("- a⏎- his p306⏎- line⏎- z").stays().nothing_kept()),
    ("T6 the same in a line that has words", |s| s
        .file("- a⏎- b⏎- c").mine("- a q5⏎- b⏎- c").save()
        .mine("- moved⏎- a q580z⏎- b⏎- c").save()
        .theirs("- a q580z⏎- b⏎- c").page("- moved⏎- a q580z⏎- b⏎- c").nothing_kept()),

    // removing what the other changed
    ("ch12 I take away the word he changes", |s| s
        .file("- one two three").mine("- one three").theirs("- one zwei three")
        .page("- one zwei three").nothing_kept()),
    ("ch12 he takes away the word I change", |s| s
        .file("- one two three").mine("- one zwei three").theirs("- one three")
        .page("- one zwei three").nothing_kept()),

    // Tine saves in the middle of my word, so a version holds half of it
    ("S003 v2, v, v3 with a save at each, and he makes it v4", |s| s
        .file("- ship v2").mine("- ship v").save().mine("- ship v3").save()
        .theirs("- ship v4").page("- ship v3⏎- ship v4").two_wordings(1).nothing_kept()),
    ("S003 v2, v, v3 with one save, and he makes it v4", |s| s
        .file("- ship v2").mine("- ship v").save().mine("- ship v3")
        .theirs("- ship v4").page("- ship v3⏎- ship v4").two_wordings(1).nothing_kept()),
    ("S003 I took LATER away, a save, then DONE; he makes it CANCELED", |s| s
        .file("- LATER write report").mine("- write report").save().mine("- DONE write report").save()
        .theirs("- CANCELED write report")
        // the version he read may be the one without a word there; then two have put one in at the same place
        .one_of(&["- DONE write report⏎- CANCELED write report", "- DONE CANCELED write report"]).nothing_kept()),
    ("S003 LATER, NOW, DONE with a save at each, and he makes it CANCELED", |s| s
        .file("- LATER write report").mine("- NOW write report").save().mine("- DONE write report").save()
        .theirs("- CANCELED write report")
        .page("- DONE write report⏎- CANCELED write report").two_wordings(1).nothing_kept()),
    ("S003 the same, and what I did last is not saved", |s| s
        .file("- LATER write report").mine("- NOW write report").save().mine("- DONE write report")
        .theirs("- CANCELED write report")
        .page("- DONE write report⏎- CANCELED write report").two_wordings(1).nothing_kept()),

    // two wordings, and on
    ("S003 two pairs of wordings at once", |s| s
        .file("- we pack⏎- z⏎- we go").mine("- we pick⏎- z⏎- we run").theirs("- we peck⏎- z⏎- we sit")
        .page("- we pick⏎- we peck⏎- z⏎- we run⏎- we sit").two_wordings(2).nothing_kept()),
    ("S003 I go on typing, and his file comes with one block more", |s| s
        .file("- DOING write report").mine("- DONE write report").theirs("- CANCELED write report")
        .mine("- DONE write report today⏎- CANCELED write report").save()
        .theirs("- CANCELED write report⏎- his")
        .page("- DONE write report today⏎- CANCELED write report⏎- his").nothing_kept()),
    ("ch12 I delete the wording I do not want, and it stays away", |s| s
        .file("- DOING it").mine("- DONE it").theirs("- CANCELED it").save()
        .mine("- DONE it").save().theirs("- DONE it⏎- his").page("- DONE it⏎- his").quiet().nothing_kept()),
];

/// His version comes between a wish of mine and its being carried out.
fn meanwhile(d: &mut Desk, theirs: &str, wish: impl FnOnce(&rules::Page) -> Change) -> Result<(), Fault> {
    let wish = wish(d.page());
    d.theirs(&file(theirs), None)?;
    d.mine(|_, _| Edit(vec![wish]));
    Ok(())
}
fn letters_of(page: &rules::Page, word: &str) -> Letters {
    let block = page.blocks().find(|b| b.text().contains(word)).expect("there");
    let at = block.text().find(word).expect("there");
    Letters { page: PAGE, block: block.id, runs: block.letters(at..at + word.len()) }
}
fn erased(page: &rules::Page, word: &str) -> Change {
    Change::Erase { letters: letters_of(page, word) }
}
fn typed_behind(page: &rules::Page, word: &str, text: &str) -> Change {
    let Letters { page, block, runs } = letters_of(page, word);
    let spot = Spot { page, block, behind: runs.last().map(|r| r.last()) };
    Change::Type { spot, first: Stamp::new(8, 1), text: text.into() }
}

/// Enter behind these words; the blank after them goes.
fn split_behind(words: &'static str) -> impl FnOnce(&rules::Pages, &mut Stamps) -> Edit {
    move |pages, stamps| {
        let page = pages.get(PAGE).expect("there");
        let block = page.blocks().find(|b| b.text().starts_with(words)).expect("there").clone();
        let place = page.place_of(page.position(block.id).expect("there"));
        let at = words.len();
        let (new, first) = (stamps.block(), stamps.one());
        let fresh = rules::Fresh { id: new, depth: 0, text: String::new(), first };
        let part = |r| Letters { page: PAGE, block: block.id, runs: block.letters(r) };
        Edit(vec![
            Change::Erase { letters: part(at..at + 1) },
            Change::Put { place: Place { after: Some(block.id), ..place }, blocks: vec![fresh] },
            Change::Take {
                letters: part(at + 1..block.text().len()),
                to: Spot { page: PAGE, block: new, behind: None },
            },
        ])
    }
}

// --- the written cases

/// Cases that the code does not keep yet, and why they may stand for now. One that is right must go from here.
#[rustfmt::skip]
const OPEN_CASES: &[(&str, &str)] = &[
];

/// The same for the runs by chance: the test, the rule, in how many runs at most (of the usual number), and why. The bounds
/// are a fifth above what was measured when a changed word had new letters only (T7), and with twenty times the runs, by which
/// the rarest showed: lower them when the code gets better, never raise one. In none of these is a text gone: whatever stood in
/// the file, his and mine, stands in the history (D11; `any_time` in `sim/whole` shows it). So a rare wrong place may stand
/// here, and no rule comes in for it (19).
/// Of the long runs each kind (one file, a sync, an agent) may have as many; lost, mixed, doubled are words of all three.
#[rustfmt::skip]
const OPEN_BY_CHANCE: &[(&str, &str, u64, &str)] = &[
    ("by_chance_each_word_once", "again", 8, "the same file once more puts blocks elsewhere; no caller asks this"),
    ("by_chance_each_word_once", "doubled", 173, "a word that he moved and I split off stands at both places"),
    ("by_chance_each_word_once", "mine", 15, "a word is taken for read in a version he can't have read"),
    ("by_chance_each_word_once", "mixed", 5, "after half a word of mine was saved, letters of two words come together or a second wording is made"),
    ("by_chance_each_word_once", "order", 3, "a line nobody touched stands twice, after half a word was saved"),
    ("by_chance_each_word_once", "place", 4, "a block that he joined to another has new letters: the cursor is lost"),
    ("by_chance_each_word_once", "silent", 18, "an old line of his comes in a second text and is not told"),
    ("by_chance_each_word_once", "stale", 8, "an old text after a start of Tine: what is on the page is taken for what I removed"),
    ("by_chance_each_word_once", "theirs", 4, "an older version is nearer to his text; the line goes to the kept texts (agreed)"),
    ("by_chance_each_word_once", "kept", 1, "a word is told as gone that stands in another line too"),
    ("by_chance_each_word_once", "told", 1, "a line gets a second wording, and of the first there is only what he had taken off"),
    ("by_chance_each_word_once", "twice", 1, "b, gone, b, gone: it is not known any more that he had written the empty text before"),
    ("by_chance_with_lines_from_elsewhere", "again", 5, "see each_word_once"),
    ("by_chance_with_lines_from_elsewhere", "doubled", 62, "see each_word_once"),
    ("by_chance_with_lines_from_elsewhere", "lost", 3, "he wrote one text twice (D7), then takes away a line moved here: the versions from before are not handed over"),
    ("by_chance_with_lines_from_elsewhere", "mine", 18, "each is kept: a word that both write alike proves that he had read what came with it"),
    ("by_chance_with_lines_from_elsewhere", "mixed", 4, "see each_word_once"),
    ("by_chance_with_lines_from_elsewhere", "order", 14, "see each_word_once"),
    ("by_chance_with_lines_from_elsewhere", "place", 12, "see each_word_once"),
    ("by_chance_with_lines_from_elsewhere", "silent", 12, "see each_word_once"),
    ("by_chance_with_lines_from_elsewhere", "stale", 5, "see each_word_once"),
    ("by_chance_with_lines_from_elsewhere", "kept", 1, "a line of his that he took off is kept whole, also the word of it that stands in another line"),
    ("by_chance_with_lines_from_elsewhere", "theirs", 2, "see each_word_once"),
    ("by_chance_with_lines_from_elsewhere", "told", 2, "see each_word_once"),
    ("by_chance_with_an_agent", "again", 2, "see each_word_once"),
    ("by_chance_with_an_agent", "agents", 48, "a text that came twice, or one that shows all we had put in: nothing says that he had read less"),
    ("by_chance_with_an_agent", "doubled", 60, "see each_word_once"),
    ("by_chance_with_an_agent", "lost", 3, "see lines_from_elsewhere"),
    ("by_chance_with_an_agent", "mine", 95, "each is kept: as in lines_from_elsewhere, or an empty file of another program, which counts as being written"),
    ("by_chance_with_an_agent", "mixed", 4, "see each_word_once"),
    ("by_chance_with_an_agent", "order", 12, "see each_word_once"),
    ("by_chance_with_an_agent", "place", 20, "see each_word_once"),
    ("by_chance_with_an_agent", "silent", 6, "he writes an older wording of a line that I have changed: mine stays, the older one is in the history, and nothing says that it came"),
    ("by_chance_with_an_agent", "stale", 1, "see each_word_once: what I had removed is there again, beside all of mine"),
    ("by_chance_with_an_agent", "kept", 1, "see lines_from_elsewhere"),
    ("by_chance_with_an_agent", "theirs", 2, "see each_word_once"),
    ("by_chance_with_an_agent", "told", 1, "see each_word_once"),
    ("by_chance_back_and_forth", "doubled", 60, "see each_word_once"),
    ("by_chance_back_and_forth", "glued", 1, "of a line of his, when an older text is put back, whole words stay that he has no more: no word is lost or run together"),
    ("by_chance_back_and_forth", "place", 1, "he adds a word to a line of mine and changes what is beside it: my word stands there with new letters, only the cursor is lost"),
    ("by_chance_back_and_forth", "theirs", 1, "an older text of his is put back: all lines are there, two in another order"),
    ("by_chance_with_twins", "again", 5, "the same file once more puts blocks elsewhere; no caller asks this"),
    ("by_chance_with_twins", "doubled", 30, "by whole words: a line that he moved and changed; the model of the design leaves 26 in 10,000 (REPAIR.md)"),
    ("by_chance_with_twins", "mine", 7, "see each_word_once"),
    ("by_chance_with_twins", "mixed", 2, "after half a word of mine was saved, letters of two words come together or a second wording is made"),
    ("by_chance_with_twins", "order", 2, "see each_word_once"),
    ("by_chance_with_twins", "place", 3, "see each_word_once"),
    ("by_chance_with_twins", "silent", 3, "see each_word_once"),
    ("by_chance_with_twins", "stale", 7, "an old text after a start of Tine: what is on the page is taken for what I removed"),
    ("by_chance_with_twins", "theirs", 2, "see each_word_once"),
    ("by_chance_with_twins", "told", 1, "a line gets a second wording, and of the first there is only what he had taken off"),
    ("by_chance_with_twins", "twice", 1, "b, gone, b, gone: it is not known any more that he had written the empty text before"),
    ("by_chance_with_three_words", "again", 3, "the same file once more puts blocks elsewhere; no caller asks this"),
    ("by_chance_with_three_words", "stale", 4, "an old text after a start of Tine: what is on the page is taken for what I removed"),
    ("by_chance_with_three_words", "stamps", 1, "a letter stands twice among twins"),
    ("by_chance_with_three_words", "told", 1, "a line gets a second wording, and of the first there is only what he had taken off"),
    ("by_chance_with_three_words", "twice", 1, "b, gone, b, gone: it is not known any more that he had written the empty text before"),
    ("long_runs_come_to_rest", "place", 1, "T7: a line he moved is his if only half of its words are the old ones"),
    ("long_runs_come_to_rest", "doubled", 26, "a word that one device removed and the other wrote beside; Q19 bears 43 of 31,000"),
    ("long_runs_come_to_rest", "rest", 1, "two devices with old copies write in turn; the authority ends that after some rounds (D13)"),
];

/// Name of the case, how it was run, what was wrong.
type Failure = (String, String, Fault, Vec<String>);

fn written_cases(take_in: TakeIn) -> Vec<Failure> {
    let only = std::env::var("CASE").unwrap_or_default();
    let mut failures = Vec::new();
    for m in MEETINGS.iter().filter(|m| m.name.contains(&only)) {
        for (how, turned, when, typing) in m.ways() {
            if let Err((fault, log)) = m.go(take_in, turned, when, typing) {
                failures.push((m.name.to_owned(), how, fault, log));
            }
        }
    }
    for (name, story) in STORIES.iter().filter(|s| s.0.contains(&only)) {
        for typing in [Typing::Words, Typing::Letters] {
            if let Err((fault, log)) = story(Story::new(take_in, typing)).end() {
                failures.push(((*name).to_owned(), format!("my {typing:?}"), fault, log));
            }
        }
    }
    failures
}

fn told((name, how, fault, log): &Failure) -> String {
    format!("\n{name}   ({how})\n    {}\n  {}: {}\n", log.join("\n    "), fault.rule, fault.what)
}

#[test]
fn every_written_case() {
    quietly();
    let failures = written_cases(take_in);
    let open = |name: &str| OPEN_CASES.iter().find(|o| o.0 == name);
    let names: BTreeSet<&str> = failures.iter().map(|f| f.0.as_str()).filter(|n| open(n).is_none()).collect();
    let mut shown = BTreeSet::new();
    let mut text: String = failures.iter().filter(|f| names.contains(&*f.0) && shown.insert(&f.0)).map(told).collect();
    if std::env::var("CASE").is_err() {
        for (name, why) in OPEN_CASES {
            println!("open: {name}: {why}");
            if !failures.iter().any(|f| f.0 == *name) {
                text += &format!("\n{name:?} is right now: take it off OPEN_CASES\n");
            }
        }
    } else {
        failures.iter().filter(|f| open(&f.0).is_some()).for_each(|f| println!("(open) {}", told(f)));
    }
    let all = MEETINGS.len() + STORIES.len();
    assert!(text.is_empty(), "{text}\n{} of {all} cases failed: {names:#?}", names.len());
}

/// S006: "I notice nothing; my typing is saved ..., no second wording, no notice."
#[test]
fn s006_only_the_look_of_the_file_changes() {
    quietly();
    let line = |i: usize| format!("{}- block {i} of many", ["", "⇥", "⇥⇥"][i % 3]);
    let tabs = file(&(0..300).map(line).collect::<Vec<_>>().join("⏎"));
    let blanks = tabs.replace('\t', "  ").replace('\n', "\r\n");
    let mut desk = Desk::new(take_in, Typing::Words);
    desk.open(&tabs);
    let mine = tabs.replace("block 150 of many", "block 150 of many and mine");
    desk.write(&mine);
    let before = desk.shown();
    desk.theirs(&blanks, None).unwrap_or_else(|f| panic!("{}: {}", f.rule, f.what));
    assert_eq!(desk.shown(), before);
    assert!(desk.told.is_empty() && desk.kept.is_empty());
}

/// S021: a page of 2,000 blocks and all versions that ten minutes of typing leave (19, "Cost": some 240). The limit is
/// far above the budget (0.2 s, beside); it only catches what would never end.
#[test]
fn a_long_page_and_many_versions() {
    a_long_page(false);
}

/// The same, while a third program writes into it as often; an old copy, that has nothing of all this, takes only its words away.
#[test]
fn a_long_page_that_another_program_writes_too() {
    a_long_page(true);
}

fn a_long_page(has_another: bool) {
    quietly();
    let line = |i: usize| format!("{}- block {i} has some words {}", ["", "\t", "\t\t"][i % 3], i * 7);
    let text = |mine: &str| {
        (0..2000).map(|i| if i == 1000 { format!("{}{mine}\n", line(i)) } else { line(i) + "\n" }).collect::<String>()
    };
    let mut desk = Desk::new(take_in, Typing::Words);
    desk.open(&text(""));
    let mut mine = String::new();
    let rounds = if has_another { 15 } else { 120 };
    for n in 0..rounds {
        mine += &format!(" w{n}");
        let word = format!(" w{n}");
        desk.mine(|pages, stamps| {
            let block = pages.get(PAGE).unwrap().blocks().nth(1000).unwrap().clone();
            let spot = Spot { page: PAGE, block: block.id, behind: block.behind(block.text().len()) };
            Edit(vec![Change::Type { spot, first: stamps.take(word.len()).first, text: word }])
        });
        desk.save();
        if has_another {
            let theirs = desk.shown().replace("block 1500 ", &format!("block 1500 +{n} "));
            desk.theirs(&theirs, None).unwrap_or_else(|f| panic!("{}: {}", f.rule, f.what));
        }
    }
    let his = text("").replace("block 3 has", "block 3 had") + "- one more\n";
    let start = std::time::Instant::now();
    desk.theirs(&his, None).unwrap_or_else(|f| panic!("{}: {}", f.rule, f.what));
    let took = start.elapsed();
    let wanted = text(&mine).replace("block 3 has", "block 3 had") + "- one more\n";
    assert!(desk.shown() == wanted, "the page is not the file and my words on it");
    println!("2000 blocks, {rounds} versions of ours, others {has_another}: {took:?}");
    assert!(took.as_secs() < 20, "it took {took:?}");
}

// --- two devices

/// S029: "it comes to rest, both wordings once each and not four or eight copies, both devices showing the same"; S030.
#[test]
fn s029_s030_two_devices_come_to_rest() {
    quietly();
    for (was, a, b, wanted) in [
        ("- list", "- list milk", "- list bread", &["list", "milk", "bread"][..]),
        ("- a⏎- b", "- a one⏎- b", "- a⏎- b two", &["a", "one", "b", "two"]),
        ("- we pack it", "- we pick it", "- we peck it", &["pick", "peck"]),
        ("- a", "- a⏎- laptop", "- a⏎- phone", &["a", "laptop", "phone"]),
    ] {
        let mut devices = [a, b].map(|text| {
            let mut desk = Desk::new(take_in, Typing::Words);
            desk.open(&file(was));
            desk.write(&file(text));
            desk
        });
        let mut on_the_wire = String::new();
        for turn in 0..10 {
            let desk = &mut devices[turn % 2];
            if turn > 0 {
                desk.theirs(&on_the_wire, None)
                    .unwrap_or_else(|f| panic!("{was}: {} {}: {}", desk.log.join("\n"), f.rule, f.what));
            }
            desk.save();
            on_the_wire = desk.shown();
        }
        let [laptop, phone] = devices.map(|d| d.shown());
        assert_eq!(laptop, phone, "{was}");
        for w in wanted {
            assert_eq!(words_of(&laptop).iter().filter(|x| x == w).count(), 1, "{w} in {laptop}");
        }
    }
}

/// S030: "no letter lost, the block not multiplied without end ... and the file comes to rest".
#[test]
fn s030_two_tines_type_in_one_block_by_turns() {
    quietly();
    let mut file_ = file("- list:");
    let mut devices = [0, 1].map(|_| {
        let mut desk = Desk::new(take_in, Typing::Words);
        desk.open(&file_);
        desk
    });
    let mut blocks_of = [0, 1].map(|n: usize| devices[n].page().blocks().next().unwrap().id);
    for turn in 0..12 {
        let (n, letter) = (turn % 2, ["a", "b"][turn % 2]);
        let desk = &mut devices[n];
        let id = blocks_of[n];
        desk.mine(|pages, stamps| {
            let block = pages.get(PAGE).unwrap().block(id).unwrap().clone();
            let spot = Spot { page: PAGE, block: id, behind: block.behind(block.text().len()) };
            Edit(vec![Change::Type { spot, first: stamps.one(), text: letter.to_owned() }])
        });
        desk.theirs(&file_, None).unwrap_or_else(|f| panic!("{}: {}\n{}", f.rule, f.what, desk.log.join("\n")));
        desk.save();
        file_ = desk.shown();
        if desk.page().block(id).is_none_or(|b| !b.is_here()) {
            blocks_of[n] = desk.page().blocks().next().unwrap().id;
        }
    }
    for turn in 0..8 {
        let desk = &mut devices[turn % 2];
        desk.theirs(&file_, None).unwrap_or_else(|f| panic!("{}: {}\n{}", f.rule, f.what, desk.log.join("\n")));
        desk.save();
        file_ = desk.shown();
    }
    let [one, two] = devices.map(|d| (d.shown(), d.log.join("\n")));
    assert_eq!(one.0, two.0, "both show the same\n{}\n\n{}", one.1, two.1);
    let count = |c: char| one.0.matches(c).count();
    assert!(count('a') >= 6 && count('b') >= 6, "a letter is lost: {}\n{}", one.0, one.1);
    assert!(one.0.lines().count() <= 2, "more than two wordings: {}\n{}", one.0, one.1);
}

// --- by chance

fn times() -> u64 {
    std::env::var("TIMES").ok().and_then(|t| t.parse().ok()).unwrap_or(1)
}

/// The first failing seed of each rule, with how many failed.
fn failing(take_in: TakeIn, kind: impl Fn(u64) -> Run + Sync, runs: u64) -> BTreeMap<&'static str, (u64, u64)> {
    let parts = side_by_side(runs, |seeds| {
        let mut found: BTreeMap<&'static str, (u64, u64)> = BTreeMap::new();
        for seed in seeds {
            if let Some(fault) = kind(seed).go(take_in).fault {
                found.entry(fault.rule).or_insert((seed, 0)).1 += 1;
            }
        }
        found
    });
    let mut all: BTreeMap<&'static str, (u64, u64)> = BTreeMap::new();
    for (rule, (seed, n)) in parts.into_iter().flatten() {
        let there = all.entry(rule).or_insert((seed, 0));
        *there = (there.0.min(seed), there.1 + n);
    }
    all
}

fn by_chance(test: &str, kind: impl Fn(u64) -> Run + Sync, runs: u64) {
    quietly();
    let story = |run: &Run| {
        let went = run.go(take_in);
        let wrong = went.fault.map_or("nothing is wrong".to_owned(), |f| format!("{}: {}", f.rule, f.what));
        format!("    {}\n  {wrong}\n", went.log.join("\n    "))
    };
    if let Some(seed) = std::env::var("SEED").ok().and_then(|s| s.parse().ok()) {
        let run = kind(seed);
        println!("{}", story(&run));
        if let Some(fault) = run.go(take_in).fault {
            println!("the smallest like it:\n{}", story(&run.smallest(take_in, fault.rule)));
        }
        return;
    }
    let runs = runs * times();
    let found = failing(take_in, &kind, runs);
    let mut text = String::new();
    for (rule, (seed, n)) in &found {
        if let Some((_, _, most, why)) = OPEN_BY_CHANCE.iter().find(|o| (o.0, o.1) == (test, *rule)) {
            println!("open: {rule}: {n} of {runs} runs, at most {}, SEED={seed}: {why}", most * times());
            if *n <= most * times() {
                continue;
            }
        }
        let small = kind(*seed).smallest(take_in, rule);
        text += &format!("\n{rule}: {n} of {runs} runs. The smallest like seed {seed}:\n{}", story(&small));
        text += &format!("  whole: SEED={seed} cargo test -p foreign --test promised {test} -- --nocapture\n");
    }
    assert!(text.is_empty(), "{text}");
}

#[test]
fn by_chance_each_word_once() {
    by_chance("by_chance_each_word_once", |seed| Run::by_chance(Words::Unique, seed), 60_000);
}

#[test]
fn by_chance_with_lines_from_elsewhere() {
    by_chance("by_chance_with_lines_from_elsewhere", Run::with_lines_from_elsewhere, 15_000);
}

#[test]
fn by_chance_with_an_agent() {
    by_chance("by_chance_with_an_agent", Run::with_an_agent, 15_000);
}

#[test]
fn by_chance_back_and_forth() {
    by_chance("by_chance_back_and_forth", Run::back_and_forth, 30_000);
}

#[test]
fn by_chance_with_twins() {
    by_chance("by_chance_with_twins", |seed| Run::by_chance(Words::Twins, seed), 30_000);
}

#[test]
fn by_chance_with_three_words() {
    by_chance("by_chance_with_three_words", |seed| Run::by_chance(Words::Few, seed), 30_000);
}

/// Q19: "Let the long random runs count both and fail when they become more frequent than now": 10 of 31,000 words mixed
/// or run together, 1 lost without a copy; `design/00`: 43 stood twice, and all runs came to rest.
#[test]
fn long_runs_come_to_rest() {
    quietly();
    let runs = 2_000 * times();
    let mut all = Counted::default();
    let mut broken_text = String::new();
    for between in [Between::OneFile, Between::Sync, Between::Agent] {
        if let Some(seed) = std::env::var("SEED").ok().and_then(|s| s.parse().ok()) {
            let log = match long_run(take_in, between, seed) {
                Ok(counted) => counted.examples.into_values().map(|e| e.1.join("\n")).collect(),
                Err((fault, log)) => format!("{}\n{}: {}", log.join("\n"), fault.rule, fault.what),
            };
            println!("{between:?}, seed {seed}\n{log}\n");
            continue;
        }
        /// How many runs broke a rule, and the shortest.
        type Broken = BTreeMap<&'static str, (u64, u64, String, usize)>;
        let parts = side_by_side(runs, |seeds| {
            let (mut counted, mut broken) = (Counted::default(), Broken::new());
            for seed in seeds {
                match long_run(take_in, between, seed) {
                    Ok(c) => counted.add(c),
                    Err((fault, log)) => {
                        let story = format!("{}\n{}: {}", log.join("\n"), fault.rule, fault.what);
                        let one = broken.entry(fault.rule).or_insert((0, seed, story.clone(), log.len()));
                        one.0 += 1;
                        if log.len() < one.3 {
                            (one.1, one.2, one.3) = (seed, story, log.len());
                        }
                    }
                }
            }
            (counted, broken)
        });
        let (mut counted, mut broken) = (Counted::default(), Broken::new());
        for (c, b) in parts {
            counted.add(c);
            for (rule, one) in b {
                let there = broken.entry(rule).or_insert((0, one.1, one.2.clone(), one.3));
                there.0 += one.0;
                if one.3 < there.3 {
                    (there.1, there.2, there.3) = (one.1, one.2, one.3);
                }
            }
        }
        for (rule, (n, seed, story, _)) in broken {
            let test = "long_runs_come_to_rest";
            if let Some((_, _, most, why)) = OPEN_BY_CHANCE.iter().find(|o| (o.0, o.1) == (test, rule)) {
                println!(
                    "open: {between:?}, {rule}: {n} of {runs} runs, at most {}, SEED={seed}: {why}",
                    most * times()
                );
                if n <= most * times() {
                    continue;
                }
            }
            broken_text += &format!("\n{between:?}, {rule}: {n} of {runs} runs. The shortest, SEED={seed}:\n{story}\n");
        }
        let Counted { runs, typed, lost, off_but_kept, mixed, doubled, .. } = counted;
        println!(
            "{between:?}: {runs} runs, {typed} words, {lost} lost, {off_but_kept} off but kept, {mixed} mixed, {doubled} twice"
        );
        all.add(counted);
    }
    // As often as in the model, and some room for chance: three times the root of what is expected, and one.
    let most = |of_31_000: f64| {
        let expected = all.typed as f64 * of_31_000 / 31_000.0;
        (expected + 3.0 * expected.sqrt() + 1.0) as usize
    };
    let found = [("lost", all.lost, most(1.0)), ("mixed", all.mixed, most(10.0)), ("doubled", all.doubled, most(43.0))];
    let mut text = broken_text;
    for (kind, n, most) in found.into_iter().filter(|f| f.1 > f.2) {
        let test = "long_runs_come_to_rest";
        if let Some((_, _, most, why)) = OPEN_BY_CHANCE.iter().find(|o| (o.0, o.1) == (test, kind)) {
            println!("open: {kind}: {n} of {} words, at most {} are borne: {why}", all.typed, most * times());
            if n as u64 <= most * times() {
                continue;
            }
        }
        let (seed, log) = &all.examples[kind];
        text += &format!(
            "\n{kind}: {n} of {} words, at most {most} are borne. The shortest, SEED={seed}:\n{}\n",
            all.typed,
            log.join("\n")
        );
    }
    assert!(text.is_empty(), "{text}");
}

// --- adopt

/// R1: "A block and a letter keep theirs through ... the taking in of a foreign version."
fn adopted(adopt: Adopt, before: &Row, new: &Row, strict: bool) -> Result<(), Fault> {
    let row = adopt(before, new);
    if says(&row) != says(new) {
        return fault("base", format!("the row became {}", brief(&outline(&row))));
    }
    let (mut ids, mut stamps) = (HashSet::new(), HashSet::<Stamp>::new());
    if !row.iter().all(|b| ids.insert(b.id)) || !row.iter().flat_map(|b| letters(b)).all(|l| stamps.insert(l.0)) {
        return fault("stamps", "a block or a letter is there twice");
    }
    let of = |row: &Row| -> std::collections::HashMap<Stamp, u8> { row.iter().flat_map(|b| letters(b)).collect() };
    let old = of(before);
    if of(&row).iter().any(|(s, c)| old.get(s).is_some_and(|o| o != c)) {
        return fault("stamps", "a letter has become another");
    }
    if strict {
        for b in &before[1..] {
            let same = |r: &Row| r[1..].iter().filter(|x| x.text() == b.text()).cloned().collect::<Vec<_>>();
            if let ([_], [now]) = (&same(before)[..], &same(&row)[..])
                && !b.text().is_empty()
                && (now.id != b.id || letters(now) != letters(b))
            {
                return fault("same", format!("{:?} stands in both and is not the same block", b.text()));
            }
        }
    }
    Ok(())
}

const ADOPTIONS: &[(&str, &str, &str)] = &[
    ("nothing changed", "- a b⏎⇥- c", "- a b⏎⇥- c"),
    ("a block more", "- a⏎- b", "- a⏎- x⏎- b"),
    ("a block less", "- a⏎- b⏎- c", "- a⏎- c"),
    ("a block moved", "- a one⏎- b two⏎- c three", "- b two⏎- a one⏎- c three"),
    ("a word changed beside", "- a one⏎- b two", "- a uno⏎- b two"),
    ("twins", "- a⏎- a", "- a⏎- a⏎- a"),
    ("under another", "- a⏎- b", "- a⏎⇥- b"),
];

fn all_adoptions(adopt: Adopt) -> Vec<(String, Fault)> {
    let mut stamps = Stamps::of(1);
    let mut row = |text: &str| read(file(text).as_bytes(), Kind::Markdown, &mut stamps).row;
    let mut failed = Vec::new();
    for (name, before, new) in ADOPTIONS {
        if let Err(f) = adopted(adopt, &row(before), &row(new), true) {
            failed.push(((*name).to_owned(), f));
        }
        if let Err(f) = adopted(adopt, &row(new), &row(before), true) {
            failed.push((format!("{name}, turned round"), f));
        }
    }
    // a word changed in a line: the line is the same block, and its other words the same letters
    let (before, new) = (row("- call Vera now⏎- z"), row("- call Ana now⏎- z"));
    let after = adopt(&before, &new);
    if after[1].id != before[1].id || letters(&after[1])[..5] != letters(&before[1])[..5] {
        failed
            .push(("one word of a line".to_owned(), Fault { rule: "same", what: "the line is another block".into() }));
    }
    failed
}

#[test]
fn adopt_keeps_blocks_and_letters() {
    let failed = all_adoptions(adopt);
    assert!(failed.is_empty(), "{failed:#?}");
}

// --- the tests can fail

/// Each rule and each written case must have been broken by one of the careless ones; what none of them breaks is named.
/// For a case only what it wants itself counts, not what holds of every text (`pure`, `base`, `again`) and not a panic.
#[test]
fn careless_ones_are_caught() {
    quietly();
    let mut by_case: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut by_rule: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut lines = Vec::new();
    for (i, (name, take_in)) in careless::ALL.iter().enumerate() {
        let failures = written_cases(*take_in);
        let own = |f: &&Failure| !["pure", "base", "again", "panic"].contains(&f.2.rule);
        let cases: BTreeSet<&String> = failures.iter().filter(own).map(|f| &f.0).collect();
        for case in &cases {
            by_case.entry((*case).clone()).or_default().push(i);
        }
        let mut rules: BTreeSet<String> = failures.iter().map(|f| format!("{} (written)", f.2.rule)).collect();
        for words in [Words::Unique, Words::Twins, Words::Few] {
            rules.extend(
                failing(*take_in, |seed| Run::by_chance(words, seed), 1_500)
                    .into_keys()
                    .map(|r| format!("{r} ({words:?})")),
            );
        }
        for (name, kind) in [("Agent", Run::with_an_agent as fn(u64) -> Run), ("Back", Run::back_and_forth)] {
            rules.extend(failing(*take_in, kind, 1_500).into_keys().map(|r| format!("{r} ({name})")));
        }
        let mut long = Counted::default();
        for seed in 0..60 {
            for between in [Between::OneFile, Between::Sync, Between::Agent] {
                match long_run(*take_in, between, seed) {
                    Ok(counted) => long.add(counted),
                    Err((fault, _)) => drop(rules.insert(format!("{} (long)", fault.rule))),
                }
            }
        }
        let counts = [("lost", long.lost), ("mixed", long.mixed), ("doubled", long.doubled)];
        rules.extend(counts.iter().filter(|c| c.1 > 0).map(|c| format!("{} (long)", c.0)));
        lines.push(format!(
            "{i}  {name}: {} of {} cases; {}",
            cases.len(),
            MEETINGS.len() + STORIES.len(),
            rules.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
        assert!(!failures.is_empty(), "no written case catches {name:?}");
        for rule in rules {
            by_rule.entry(rule).or_default().push(i);
        }
    }
    println!("{}\n", lines.join("\n"));
    for (rule, by) in &by_rule {
        println!("{rule:<24} {by:?}");
    }
    let names = MEETINGS.iter().map(|m| m.name).chain(STORIES.iter().map(|s| s.0));
    let never: Vec<&str> = names.filter(|n| !by_case.contains_key(*n)).collect();
    println!("\ncases that no careless one fails: {never:#?}");
    let wanted = [
        "pure", "base", "stamps", "told", "place", "stale", "again", "mine", "lost", "kept", "theirs", "mixed",
        "glued", "agents", "doubled", "order", "twice", "silent", "rest", "page", "news",
    ];
    let unseen: Vec<&&str> =
        wanted.iter().filter(|r| !by_rule.keys().any(|k| k.split(' ').next() == Some(**r))).collect();
    assert!(unseen.is_empty(), "rules that nobody has seen fail: {unseen:?}");
    assert!(never.is_empty(), "cases that nobody has seen fail: {never:?}");

    for (name, adopt) in careless::ADOPTERS {
        assert!(!all_adoptions(*adopt).is_empty(), "nothing catches the adopter {name:?}");
    }
}

/// A `take_in` that panics is one fault among others and need not print each time.
fn quietly() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let usual = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let in_tests = info.location().is_some_and(|l| l.file().contains("foreign/tests"));
            if in_tests {
                usual(info);
            }
        }));
    });
}

#[test]
fn landed_history_distinguishes_spaces_inside_a_string() {
    let then = "- ```python\n  s = \"\"\"first \n  second\"\"\"\n  ```\n";
    let now = then.replace("first ", "first");
    let comparison = foreign::beside(then, &now);
    assert!(comparison.iter().any(|part| matches!(part, acts::Compared::Other { .. })), "{comparison:?}");
}
