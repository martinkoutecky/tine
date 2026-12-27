//! The held faults of undoing a run, and random runs checked against what
//! really happened to each block.

use super::*;
use std::collections::BTreeMap;
use tine_text::doc::DocBlock;

fn lines(blocks: &[DocBlock], depth: usize, out: &mut Vec<String>) {
    for b in blocks {
        out.push(format!("{}{}", "\t".repeat(depth), b.raw().trim_end()));
        lines(&b.children, depth + 1, out);
    }
}

/// Undo `steps` (oldest first here) on `now`: the page's lines and the report.
fn undo(steps: &[(&str, &str)], now: &str) -> (Vec<String>, Vec<(String, &'static str)>) {
    let steps: Vec<RevertStep<'_>> = steps
        .iter()
        .rev()
        .map(|(before, after)| RevertStep { before, after })
        .collect();
    let (doc, _, kept) = undone(now, &steps);
    let mut out = Vec::new();
    lines(&doc.roots, 0, &mut out);
    (out, kept)
}

fn undone(now: &str, steps: &[RevertStep<'_>]) -> (Document, bool, Vec<(String, &'static str)>) {
    let (doc, changed, kept) = revert_doc(now, steps, Format::Md);
    let kept = kept.into_iter().map(|k| (k.text, k.reason.code()));
    (doc, changed, kept.collect())
}

fn named<'a>(kept: &'a [(String, &'static str)]) -> Vec<&'a str> {
    kept.iter().map(|(text, _)| text.as_str()).collect()
}

#[test]
fn a_rewrite_of_one_of_several_equal_blocks_is_not_undone_beside_the_users_own() {
    // N4, and the same with every one of three equal blocks.
    let (page, kept) = undo(
        &[(
            "- x\n- separator\n- x\n",
            "- x\n- separator\n- by the run\n",
        )],
        "- x\n- separator\n- entirely my own words\n",
    );
    assert_eq!(page, ["x", "separator", "entirely my own words"]);
    assert_eq!(kept, [("x".to_string(), "unclear")]);
    for at in 0..3 {
        let page_with = |text: &str| {
            let mut rows = ["x"; 3];
            rows[at] = text;
            rows.map(|row| format!("- {row}\n")).concat()
        };
        let (page, kept) = undo(
            &[("- x\n- x\n- x\n", &page_with("by the run"))],
            &page_with("entirely my own words"),
        );
        assert_eq!(page.len(), 3, "{at}: {page:?}");
        assert_eq!(page[at], "entirely my own words");
        assert_eq!(named(&kept), ["x"]);
    }
}

#[test]
fn an_untouched_rewrite_never_leaves_without_its_original() {
    let steps = [(
        "- x\n- separator\n- x\n\t- below\n",
        "- x\n- separator\n- a completely different sentence\n- agent note\n",
    )];
    let (page, kept) = undo(
        &steps,
        "- x\n- separator\n- a completely different sentence\n",
    );
    // Which of the two took the place of `x` is not known, so both sides stay
    // as they are and are named.
    assert_eq!(page, ["x", "separator", "a completely different sentence"]);
    assert_eq!(
        named(&kept),
        ["x", "below", "a completely different sentence"]
    );
    let (page, kept) = undo(&steps, steps[0].1);
    assert_eq!(page, ["x", "separator", "x", "\tbelow"]);
    assert!(kept.is_empty());
}

#[test]
fn a_heading_the_run_left_alone_is_not_named() {
    let (page, kept) = undo(
        &[(
            "- Project notes\n\t- one\n- Project notes\n\t- two\n",
            "- Project notes\n- Project notes\n\t- two\n",
        )],
        "- Project notes!\n- Project notes\n\t- two\n",
    );
    assert_eq!(page, ["Project notes!", "\tone", "Project notes", "\ttwo"]);
    assert!(kept.is_empty(), "{kept:?}");
}

#[test]
fn a_block_the_run_took_away_and_put_in_again_comes_back_once() {
    let (page, kept) = undo(
        &[
            ("- x\n- z\n- keep me\n", "- x\n- z\n"),
            (
                "- x\n- z\n",
                "- a completely different sentence\n- keep me\n- agent note\n- z\n",
            ),
        ],
        "- a completely different sentence\n- keep me\n- z\n",
    );
    assert_eq!(page, ["a completely different sentence", "z", "keep me"]);
    assert_eq!(named(&kept), ["x", "a completely different sentence"]);
}

#[test]
fn a_block_with_an_id_the_run_took_away_and_put_elsewhere_goes_back_once() {
    let (page, kept) = undo(
        &[
            ("- P\n\t- task\n\t  id:: t1\n- Q\n- x\n", "- P\n- Q\n- x\n"),
            (
                "- P\n- Q\n- x\n",
                "- P\n- Q\n\t- task\n\t  id:: t1\n- agent note\n",
            ),
        ],
        "- P\n- Q\n\t- task\n\t  id:: t1\n",
    );
    assert_eq!(page, ["P", "\ttask\nid:: t1", "Q"]);
    assert_eq!(named(&kept), ["x"]);
}

#[test]
fn a_newer_step_does_not_part_an_edit_of_an_older_one() {
    let monday = "the project deadline is Monday";
    let (page, kept) = undo(
        &[
            (
                &format!("- {monday}\n- x\n- z\n"),
                &format!("- {monday}s\n- z\n"),
            ),
            (
                &format!("- {monday}s\n- z\n"),
                &format!("- x\n- {monday}s\n- agent note\n"),
            ),
        ],
        &format!("- x\n- {monday}s\n"),
    );
    assert_eq!(page, [monday, "x"]);
    assert_eq!(named(&kept), ["z"]);
}

#[test]
fn a_moved_block_goes_home_and_its_id_stands_once() {
    let (page, kept) = undo(
        &[(
            "- P\n\t- review the project budget\n\t  id:: b1\n- Q\n- x\n",
            "- P\n\t- review the project budgets\n- Q\n\t- review the project budget\n\t  id:: b1\n- agent note\n",
        )],
        "- P\n\t- review the project budgets\n- Q\n\t- review the project budget\n\t  id:: b1\n",
    );
    assert_eq!(page, ["P", "\treview the project budget\nid:: b1", "Q"]);
    assert_eq!(named(&kept), ["x"]);
}

#[test]
fn an_old_text_the_user_put_back_is_not_put_back_again() {
    let monday = "the project deadline is Monday";
    for now in [
        format!("- {monday}\n- {monday}s\n"),
        format!("- {monday}s\n- {monday}\n"),
    ] {
        let (page, kept) = undo(
            &[(
                &format!("- {monday}\n- x\n"),
                &format!("- {monday}s\n- agent note\n"),
            )],
            &now,
        );
        assert_eq!(page, [monday]);
        assert_eq!(named(&kept), ["x"]);
    }
    // The user changed the rewrite as well: both are the user's.
    let (page, _) = undo(
        &[(&format!("- {monday}\n"), &format!("- {monday}s\n"))],
        &format!("- {monday}s, or so\n- {monday}\n"),
    );
    assert_eq!(page, [format!("{monday}s, or so"), monday.to_string()]);
    // Typed again without the id it had, it gets that back.
    let (page, _) = undo(&[("- a\n- k\n  id:: k1\n", "- a\n")], "- a\n- k\n");
    assert_eq!(page, ["a", "k\nid:: k1"]);
    // A block the run deleted and the user typed again.
    let (page, kept) = undo(&[("- a\n- k\n- b\n", "- a\n- b\n")], "- a\n- b\n- k\n");
    assert_eq!(page, ["a", "b", "k"]);
    assert!(kept.is_empty());
}

#[test]
fn a_block_an_older_step_removes_is_not_named_as_kept() {
    let (page, kept) = undo(
        &[
            ("- anchor\n- x\n", "- anchor\n- x\n- agent task\n"),
            ("- anchor\n- x\n", "- anchor\n- agent task\n- agent note\n"),
        ],
        "- anchor\n- agent task\n",
    );
    assert_eq!(page, ["anchor"]);
    assert_eq!(kept, [("x".to_string(), "unclear")]);
}

#[test]
fn an_id_follows_its_block() {
    // The user's reference put an id on the block the run had rewritten.
    let (page, kept) = undo(&[("- x\n", "- by the run\n")], "- by the run\n  id:: u1\n");
    assert_eq!(page, ["x\nid:: u1"]);
    assert!(kept.is_empty());
    // The run dropped the id; the user then edited the block.
    let (page, kept) = undo(
        &[(
            "- the quick brown fox\n  id:: f1\n",
            "- the quick brown fix\n",
        )],
        "- the quick brown fixes\n",
    );
    assert_eq!(page, ["the quick brown fixes\nid:: f1"]);
    assert_eq!(
        kept,
        [("the quick brown fixes".to_string(), "changed-since")]
    );
}

#[test]
fn a_run_block_stays_for_what_the_user_put_below_it() {
    let (page, kept) = undo(
        &[("- a\n", "- a\n- by the run\n")],
        "- a\n- by the run\n\t- mine\n",
    );
    assert_eq!(page, ["a", "by the run", "\tmine"]);
    assert_eq!(kept, [("by the run".to_string(), "no-base")]);
    // Below a rewrite the user's block stays, and the old text comes back.
    let (page, kept) = undo(&[("- x\n", "- by the run\n")], "- by the run\n\t- mine\n");
    assert_eq!(page, ["x", "\tmine"]);
    assert!(kept.is_empty());
}

#[test]
fn of_equal_blocks_the_users_own_is_the_one_that_stayed() {
    for now in ["- x\n- end\n", "- end\n- x\n"] {
        let (page, kept) = undo(&[("- a\n- x\n- end\n", "- x\n- x\n- end\n")], now);
        assert!(page.contains(&"x".to_string()), "{page:?}");
        assert_eq!(page.len(), 2, "{page:?}");
        assert_eq!(named(&kept), ["a"]);
    }
}

#[test]
fn a_block_the_user_took_over_comes_back_when_the_run_deletes_it() {
    let (page, kept) = undo(
        &[
            ("- a\n", "- a\n- added by the run\n"),
            ("- a\n- added by the run!\n", "- a\n"),
        ],
        "- a\n",
    );
    assert_eq!(page, ["a", "added by the run!"]);
    assert_eq!(named(&kept), ["added by the run!"]);
}

#[test]
fn blocks_moved_below_each_other_stay_on_the_page() {
    let (page, kept) = undo(&[("- a\n\t- b\n", "- a\n- b\n")], "- b\n\t- a\n");
    assert_eq!(page, ["b", "\ta"]);
    assert_eq!(kept, [("b".to_string(), "changed-since")]);
}

#[test]
fn a_child_whose_parent_the_user_deleted_is_named() {
    let (page, kept) = undo(&[("- a\n- P\n\t- child\n", "- a\n- P\n")], "- a\n");
    assert_eq!(page, ["a"]);
    assert_eq!(kept, [("child".to_string(), "unclear")]);
}

// --- random runs --------------------------------------------------------------

/// A block of the random page, with what really happened to it.
#[derive(Default)]
struct Real {
    text: String,
    id: Option<String>,
    /// The run's edit left the id out.
    id_dropped: bool,
    parent: usize,
    here: bool,
    /// The text the user last gave it, or it had before the run.
    old: Option<String>,
    /// The old text the user wrote over after the run had rewritten it.
    overwritten: Option<String>,
    run_touched: bool,
    /// The user put it back; they leave it at that, as no version shows more.
    put_back: bool,
    /// The run moved it: rewritten too, it reads as one deleted and one added.
    strayed: bool,
    /// The block it was below as the user last left it.
    home: usize,
    /// The user wrote it, or gave it words unlike its old ones.
    rewritten: bool,
    /// The user changed it, or deleted it, after the run touched it.
    settled_by_user: bool,
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}

struct Page {
    blocks: Vec<Real>,
    /// Document order among siblings.
    order: Vec<usize>,
    fresh: usize,
    /// Old words the run wrote again: a file does not show whose they are. An
    /// empty line is likewise nobody's.
    reused: Vec<String>,
    /// The user changed something right below a block the run touched.
    mixed: bool,
}

const WORDS: [&str; 5] = [
    "x",
    "",
    "review the project budget",
    "review the project budgets",
    "ordinary old line",
];

impl Page {
    fn wrote_again(&self, old: &str) -> bool {
        old.is_empty() || (self.reused.iter()).any(|word| word.get(..6) == old.get(..6))
    }

    fn text(&self) -> String {
        fn write(page: &Page, parent: usize, depth: usize, out: &mut String) {
            for &b in page.order.iter().filter(|&&b| page.blocks[b].here) {
                let block = &page.blocks[b];
                if block.parent != parent {
                    continue;
                }
                let tabs = "\t".repeat(depth);
                out.push_str(format!("{tabs}- {}", block.text).trim_end());
                out.push('\n');
                if let Some(id) = block.id.as_ref().filter(|_| !block.id_dropped) {
                    out.push_str(&format!("{tabs}  id:: {id}\n"));
                }
                write(page, b, depth + 1, out);
            }
        }
        let mut out = String::new();
        write(self, 0, 0, &mut out);
        out
    }

    fn below(&self, top: usize) -> Vec<usize> {
        let mut found = vec![top];
        let mut at = 0;
        while at < found.len() {
            let parent = found[at];
            found.extend(
                (1..self.blocks.len())
                    .filter(|&b| self.blocks[b].here && self.blocks[b].parent == parent),
            );
            at += 1;
        }
        found
    }

    /// Put back a block the run took away or, by the user's hand, one it rewrote.
    fn put_back(&mut self, rng: &mut Rng, run: bool, here: &[usize]) {
        let lost = |b: &Real| {
            let rewritten = b.here && !run && b.id.is_none();
            let says = b
                .old
                .as_ref()
                .is_some_and(|old| !old.is_empty() && *old != b.text);
            let deleted = !b.here && b.run_touched && !b.settled_by_user && b.old.is_some();
            deleted && b.old.as_deref() != Some("") || rewritten && says && b.run_touched
        };
        let found: Vec<usize> = (1..self.blocks.len())
            .filter(|&b| lost(&self.blocks[b]))
            .collect();
        if found.is_empty() {
            return;
        }
        let b = found[rng.below(found.len())];
        if self.blocks[b].here {
            // What the run made of it is then a block of the run's own.
            let own = self.blocks.len();
            self.blocks.push(Real {
                text: self.blocks[b].text.clone(),
                parent: self.blocks[b].parent,
                here: true,
                run_touched: true,
                ..Real::default()
            });
            for block in self.blocks.iter_mut().filter(|block| block.parent == b) {
                block.parent = own;
            }
            let at = self.order.iter().position(|&o| o == b).unwrap();
            self.order[at] = own;
            self.mixed = true;
        } else {
            self.order.retain(|&o| o != b);
        }
        let parents: Vec<usize> = here
            .iter()
            .copied()
            .filter(|&p| p != b)
            .chain([0])
            .collect();
        self.blocks[b].parent = parents[rng.below(parents.len())];
        self.mixed |= self.blocks[b].parent != 0;
        self.blocks[b].text = self.blocks[b].old.clone().unwrap();
        self.blocks[b].here = true;
        self.blocks[b].put_back |= !run;
        let at = rng.below(self.order.len() + 1);
        self.order.insert(at, b);
        if !run {
            self.blocks[b].home = self.blocks[b].parent;
        }
    }

    fn change(&mut self, rng: &mut Rng, run: bool, untouched_only: bool) {
        let here: Vec<usize> = (1..self.blocks.len())
            .filter(|&b| self.blocks[b].here && (run || !self.blocks[b].put_back))
            .filter(|&b| {
                !untouched_only || self.below(b).iter().all(|&b| !self.blocks[b].run_touched)
            })
            .collect();
        self.fresh += 1;
        let who = if run { "robot" } else { "human" };
        // Words of its own, none of them close to another's.
        let mut text = format!(
            "{who} {}",
            (self.fresh as u64 * 0x9E37_79B9).to_string().repeat(2)
        );
        if run && rng.below(4) == 0 {
            text = WORDS[rng.below(WORDS.len())].into();
            self.reused.push(text.clone());
        }
        let kind = rng.below(7);
        if kind == 5 {
            return self.put_back(rng, run, &here);
        }
        if kind == 0 || here.is_empty() {
            let parents: Vec<usize> = here.iter().copied().chain([0]).collect();
            let parent = parents[rng.below(parents.len())];
            let at = rng.below(self.order.len() + 1);
            self.order.insert(at, self.blocks.len());
            self.mixed |= !run && self.blocks[parent].run_touched;
            self.blocks.push(Real {
                old: (!run).then(|| text.clone()),
                text,
                parent,
                home: parent,
                here: true,
                run_touched: run,
                rewritten: !run,
                ..Real::default()
            });
            return;
        }
        let b = here[rng.below(here.len())];
        self.mixed |= !run && self.blocks[self.blocks[b].parent].run_touched;
        let touched = match kind {
            1 => {
                let gone = self.below(b);
                for &g in &gone {
                    self.blocks[g].here = false;
                }
                gone
            }
            2 => {
                let below = self.below(b);
                let parents: Vec<usize> = here
                    .iter()
                    .copied()
                    .chain([0])
                    .filter(|p| !below.contains(p))
                    .collect();
                self.blocks[b].parent = parents[rng.below(parents.len())];
                let mut up = self.blocks[b].parent;
                while up != 0 {
                    self.mixed |= !run && self.blocks[up].run_touched;
                    up = self.blocks[up].parent;
                }
                self.blocks[b].strayed |= run;
                if !run {
                    self.blocks[b].home = self.blocks[b].parent;
                }
                self.order.retain(|&o| o != b);
                let at = rng.below(self.order.len() + 1);
                self.order.insert(at, b);
                vec![b]
            }
            6 if !run => {
                // A reference gives the block an id.
                if self.blocks[b].id.is_none() {
                    self.blocks[b].id = Some(format!("ref-{}", self.fresh));
                    self.blocks[b].id_dropped = false;
                }
                vec![b]
            }
            _ => {
                // An edit that stays close, or a rewrite.
                let block = &mut self.blocks[b];
                if !run && block.old.as_ref().is_some_and(|old| *old != block.text) {
                    block.overwritten = block.old.clone();
                }
                block.text = if block.text.len() > 12 && rng.below(2) == 0 {
                    block.id_dropped |= run && kind == 6 && block.old.as_ref() == Some(&block.text);
                    format!("{}{}", block.text, if run { "r" } else { "h" })
                } else {
                    block.rewritten |= !run;
                    text
                };
                if !run {
                    block.old = Some(block.text.clone());
                }
                vec![b]
            }
        };
        for b in touched {
            let block = &mut self.blocks[b];
            block.run_touched |= run;
            block.settled_by_user = !run && block.run_touched;
        }
    }
}

fn ids_of(blocks: &[DocBlock], out: &mut Vec<String>) {
    for b in blocks {
        out.extend(b.property("id"));
        ids_of(&b.children, out);
    }
}

fn counts(blocks: &[DocBlock]) -> BTreeMap<String, usize> {
    fn walk(blocks: &[DocBlock], out: &mut BTreeMap<String, usize>) {
        for b in blocks {
            *out.entry(b.raw().lines().next().unwrap_or("").to_string())
                .or_default() += 1;
            walk(&b.children, out);
        }
    }
    let mut out = BTreeMap::new();
    walk(blocks, &mut out);
    out
}

#[test]
fn random_runs_keep_every_promise() {
    for seed in 1..=runs() {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        for _ in 0..4 {
            rng.below(2);
        }
        let mut page = Page {
            blocks: vec![Real::default()],
            order: Vec::new(),
            fresh: 0,
            reused: Vec::new(),
            mixed: false,
        };
        // Every other page has only blocks that can be told apart.
        let distinct = rng.below(2) == 0;
        for b in 1..=1 + rng.below(7) {
            let mut text: String = WORDS[rng.below(WORDS.len())].into();
            if distinct {
                text = format!(
                    "first {}",
                    (b as u64 * 0x7A3D_70A5 + 7).to_string().repeat(2)
                );
            }
            page.blocks.push(Real {
                old: Some(text.clone()),
                text,
                id: (rng.below(3) == 0).then(|| format!("id-{b}")),
                parent: if rng.below(2) == 0 { 0 } else { rng.below(b) },
                here: true,
                ..Real::default()
            });
            page.blocks[b].home = page.blocks[b].parent;
            page.order.push(b);
        }
        // 0: the user changes nothing; 1: only what the run never touched; 2: all.
        let user = rng.below(3);
        let first = page.text();
        let mut texts = Vec::new();
        for step in 0..1 + rng.below(3) {
            if user > 0 && step > 0 && rng.below(2) == 0 {
                page.change(&mut rng, false, user == 1);
            }
            let before = page.text();
            for _ in 0..1 + rng.below(3) {
                page.change(&mut rng, true, false);
            }
            texts.push((before, page.text()));
        }
        if user > 0 {
            for _ in 0..1 + rng.below(3) {
                page.change(&mut rng, false, user == 1);
            }
        }
        let now = page.text();
        let steps: Vec<RevertStep<'_>> = texts
            .iter()
            .rev()
            .map(|(before, after)| RevertStep { before, after })
            .collect();
        let (doc, _, kept) = undone(&now, &steps);
        let result = tine_text::doc::serialize(&doc);
        let told = format!(
            "seed {seed}\nfirst:\n{first}\nsteps:\n{texts:#?}\nnow:\n{now}\nresult:\n{result}\nkept: {kept:?}"
        );
        let names = named(&kept);
        let got = counts(&doc.roots);
        let count = |text: &str| got.get(text).copied().unwrap_or(0);

        if user == 0 {
            assert_eq!(
                doc.roots,
                parse_page(Format::Md, &first, false).0.roots,
                "{told}"
            );
            assert!(kept.is_empty(), "{told}");
        }
        // Every text of the user on the page now is still there.
        let mut theirs: BTreeMap<&str, usize> = BTreeMap::new();
        for b in page.blocks.iter().filter(|b| b.here) {
            if b.old.as_deref() == Some(&b.text) && !page.wrote_again(&b.text) {
                *theirs.entry(&b.text).or_default() += 1;
            }
        }
        for (text, n) in &theirs {
            // Unless the user had deleted what the run made of it, before the
            // run put it in again.
            let unclear = !page.reused.is_empty() && names.contains(text);
            assert!(count(text) >= *n || unclear, "{text:?} left\n{told}");
        }
        // Nothing comes back twice.
        let mut old: BTreeMap<&str, usize> = BTreeMap::new();
        for b in &page.blocks {
            if let Some(text) = &b.old {
                *old.entry(text).or_default() += 1;
            }
        }
        let strayed = page.blocks.iter().any(|b| b.strayed);
        for (text, n) in &got {
            let users = text.starts_with("human") || text.starts_with("first");
            if users && !text.ends_with('r') {
                let most = old.get(text.as_str()).copied().unwrap_or(0);
                let most = most.max(usize::from(!page.reused.is_empty() || strayed));
                assert!(*n <= most, "{text:?} twice, or back after the user\n{told}");
            }
        }
        // A block of the run leaves only when what it replaced comes back.
        for b in page
            .blocks
            .iter()
            .filter(|b| b.here && b.text.starts_with("robot"))
        {
            if let Some(old) = b.old.as_ref().filter(|old| !page.wrote_again(old)) {
                assert!(
                    count(&b.text) > 0
                        || count(old) > 0
                        || b.strayed && names.contains(&old.as_str())
                        || !page.reused.is_empty() && !names.is_empty(),
                    "{:?} left without {old:?}\n{told}",
                    b.text
                );
            }
        }
        // Each id once, and on the page while its block is.
        let mut ids = Vec::new();
        ids_of(&doc.roots, &mut ids);
        let all = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(all, ids.len(), "an id twice\n{told}");
        for b in page.blocks.iter().filter(|b| b.here) {
            // Without its id and its words nothing tells which block it was.
            let unknown = b.id_dropped && (b.rewritten || b.text.starts_with("robot"))
                || b.strayed && b.text.starts_with("robot")
                || !page.reused.is_empty() && names.contains(&b.text.as_str());
            if let Some(id) = b.id.as_ref().filter(|_| !unknown) {
                assert!(ids.contains(id), "{id} lost\n{told}");
            }
        }
        // An old text does not come back beside the user's own rewrite of it.
        for b in page.blocks.iter().filter(|b| b.here && !b.strayed) {
            let Some(old) = b.overwritten.as_ref().filter(|_| distinct && !strayed) else {
                continue;
            };
            if page.reused.is_empty() {
                assert_eq!(count(old), 0, "{old:?} back beside the rewrite\n{told}");
            }
        }
        // An old text that did not come back is named, or its rewrite is.
        for b in page.blocks.iter().filter(|b| b.run_touched) {
            let Some(old) = &b.old else { continue };
            if count(old) == 0 && !(b.settled_by_user && !b.here) && !page.wrote_again(old) {
                // A block deleted and another put in its place read as a rewrite,
                // so what the user made of the other one may be what is named.
                let made_of_it = |name: &&str| {
                    name.ends_with('h')
                        && (name.starts_with("robot") || !distinct || !page.reused.is_empty())
                };
                let told_of = names.contains(&old.as_str())
                    || names.contains(&b.text.as_str())
                    || names.iter().any(made_of_it);
                assert!(told_of, "{old:?} not named\n{told}");
            }
        }
        // Everything of the run still there is named.
        for (text, _) in got.iter().filter(|(text, _)| text.starts_with("robot")) {
            assert!(names.contains(&text.as_str()), "{text:?} not named\n{told}");
        }
        // The user changed nothing the run touched: all of it goes back.
        if user == 1 {
            // A block goes home only while its home is there to be known.
            let homeless = |b: &Real| {
                let home = &page.blocks[b.home];
                let blank = home.text.is_empty() && home.id.is_none();
                b.home != 0 && (blank || home.rewritten || !home.here && !home.run_touched)
            };
            let mut touched = page.blocks.iter().filter(|b| b.run_touched);
            let run_alone = distinct
                && page.reused.is_empty()
                && !page.mixed
                && !touched.any(|b| b.settled_by_user || homeless(b));
            if run_alone {
                assert!(
                    !got.keys().any(|text| text.starts_with("robot")),
                    "the run's text stays\n{told}"
                );
                assert!(kept.is_empty(), "named without cause\n{told}");
            }
        }
    }
}

fn runs() -> u64 {
    std::env::var("TINE_REVERT_RUNS").map_or(5_000, |n| n.parse().unwrap())
}
