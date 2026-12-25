//! Which keys a page changed outside keeps ([`page_parse::follow_ids`]).
use super::page_parse::follow_ids;
use super::*;

fn doc(text: &str) -> Document {
    tine_text::doc::parse(text)
}
fn flat(blocks: &[DocBlock], out: &mut Vec<(String, String, String)>) {
    for b in blocks {
        out.push((
            b.uuid.to_string(),
            b.raw().to_string(),
            format!("{:?}", shape(b)),
        ));
        flat(&b.children, out);
    }
}
fn shape(b: &DocBlock) -> Vec<String> {
    let mut all = vec![b.raw().to_string(), b.children.len().to_string()];
    b.children.iter().for_each(|c| all.extend(shape(c)));
    all
}
fn lines(d: &Document) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    flat(&d.roots, &mut out);
    out
}
fn keyed(text: &str) -> Document {
    let mut d = doc(text);
    assign_doc_runtime_ids(&mut d.roots, "pages/p.md");
    d
}
fn followed(was: &Document, text: &str) -> Document {
    let mut d = doc(text);
    follow_ids(&mut d, Some(was));
    assign_doc_runtime_ids(&mut d.roots, "pages/p.md");
    d
}
/// For each block of `now`, the line of `was` it is.
fn from(was: &str, now: &str) -> Vec<Option<usize>> {
    let was = keyed(was);
    let old = lines(&was);
    (lines(&followed(&was, now)).iter())
        .map(|(key, ..)| old.iter().position(|(k, ..)| k == key))
        .collect()
}

#[test]
fn a_block_proven_there_keeps_its_key_and_no_other_gets_it() {
    // A twin that went away or came: nobody knows which one is left.
    assert_eq!(
        from("- x\n- q\n- x\n", "- q\n- x\n- z\n"),
        [Some(1), None, None]
    );
    assert_eq!(
        from(
            "- x\n\t- a\n- x\n\t- b\n",
            "- x\n\t- new\n- x\n\t- a\n- x\n\t- b\n"
        ),
        [None, None, None, Some(1), None, Some(3)]
    );
    // Twins with other children, swapped.
    assert_eq!(
        from("- x\n\t- a\n- x\n\t- b\n", "- x\n\t- b\n- x\n\t- a\n"),
        [None, Some(3), None, Some(1)]
    );
    // Two parents, each with an equal child, change places; the same without children.
    assert_eq!(
        from("- P\n\t- x\n- Q\n\t- x\n", "- Q\n\t- x\n- P\n\t- x\n"),
        [Some(2), Some(3), Some(0), Some(1)]
    );
    assert_eq!(
        from("- P\n- x\n- Q\n- x\n", "- Q\n- x\n- P\n- x\n"),
        [Some(2), None, Some(0), None]
    );
    // Equal lines above and below what changed.
    assert_eq!(
        from("- x\n- a\n- b\n- x\n", "- x\n- b\n- new\n- a\n- x\n"),
        [Some(0), Some(2), None, Some(1), Some(3)]
    );
    // Two empty bullets, a line above them.
    assert_eq!(
        from("- a\n-\n-\n", "- a2\n- n\n-\n-\n"),
        [None, None, Some(1), Some(2)]
    );
    // Blocks rewritten in their places.
    assert_eq!(
        from("- a\n- b\n- c\n", "- a2\n- b2\n- c\n"),
        [Some(0), Some(1), Some(2)]
    );
    assert_eq!(
        from("- x\n- a\n- x\n", "- x\n- b\n- x\n"),
        [Some(0), Some(1), Some(2)]
    );
    // Another block's id in the same place.
    assert_eq!(
        from(
            "- a\n  id:: 6a3b0c1e-1111-4111-8111-111111111111\n- c\n",
            "- a\n  id:: 6a3b0c1e-1111-4111-8111-222222222222\n- c\n"
        ),
        [None, Some(1)]
    );
}

/// The five cases a check of the rule found: each block keeps its own key or gets a new one.
#[test]
fn what_tells_two_blocks_apart_counts() {
    // Equal parents swapped across a line that stays: what stands under them says so.
    assert_eq!(
        from(
            "- N\n\t- a\n- D\n- N\n\t- b\n",
            "- N\n\t- b\n- D\n- N\n\t- a\n"
        ),
        [None, Some(4), Some(2), None, Some(1)]
    );
    // A child that went to the page itself, or under a block that is known, says nothing.
    assert_eq!(
        from(
            "- N\n\t- a\n- D\n- N\n\t- b\n",
            "- N\n- D\n\t- a\n- N\n\t- b\n"
        ),
        [Some(0), Some(2), Some(1), Some(3), Some(4)]
    );
    // Swapped parents, both rewritten: the children say so.
    assert_eq!(
        from(
            "- TODO A\n\t- a1\n- TODO B\n\t- b1\n",
            "- DONE B\n\t- b1\n- DONE A\n\t- a1\n"
        ),
        [None, Some(3), None, Some(1)]
    );
    // The same one level further down, below equal children.
    assert_eq!(
        from(
            "- A\n\t- c\n\t\t- a1\n- B\n\t- c\n\t\t- b1\n",
            "- B2\n\t- c\n\t\t- b1\n- A2\n\t- c\n\t\t- a1\n"
        ),
        [None, None, Some(5), None, None, Some(2)]
    );
    // An `id::` that stands elsewhere now, twice.
    assert_eq!(
        from(
            "- p\n  id:: z1\n- k\n",
            "- q\n- k\n- r\n  id:: z1\n- s\n  id:: Z1\n"
        ),
        [None, Some(1), None, None]
    );
    // A block in its place got its first `id::`, and one was written in capitals.
    assert_eq!(
        from("- p\n- q\n  id:: ab\n", "- p\n  id:: z1\n- r\n  id:: AB\n"),
        [Some(0), Some(1)]
    );
    // A merge: the first bullet becomes the page header, its aliases joined or not; a block is appended.
    let there = "- alias:: x\n- a [[Old]]\n- b [[Old]]\n";
    for header in ["alias:: x", "alias:: x, Old"] {
        let merged = format!("{header}\n\n- a [[New]]\n- b [[New]]\n- o1\n");
        assert_eq!(from(there, &merged), [None, None, None], "{header}");
        let alone = format!("{header}\n\n- a [[New]]\n- b [[New]]\n");
        assert_eq!(from(there, &alone), [Some(1), Some(2)], "{header}");
    }
    // The other way: the text before the first bullet becomes a bullet.
    assert_eq!(
        from("intro\n\n- a\n- b\n", "- intro\n- a2\n- b2\n- o1\n"),
        [None, None, None, None]
    );
    assert_eq!(
        from("intro\n\n- a\n- b\n", "- intro\n- a2\n- b2\n"),
        [None, Some(0), Some(1)]
    );
    // Page properties that came with a rewritten block.
    assert_eq!(
        from("- TODO a\n- TODO b\n", "tags:: x\n\n- DONE a\n- DONE b\n"),
        [Some(0), Some(1)]
    );
    // A blank bullet, a repeated line and one that stands elsewhere, between rewritten ones.
    assert_eq!(
        from(
            "- a [[Old]]\n-\n- b [[Old]]\n- ---\n- c [[Old]]\n- z\n- ---\n",
            "- a [[New]]\n-\n- b [[New]]\n- ---\n- c [[New]]\n- z\n- ---\n"
        ),
        (0..7).map(Some).collect::<Vec<_>>()
    );
    // A twin went, another moved, a new line came: no caret goes to the new one.
    assert_eq!(
        from("- x\n- x\n- z\n", "- new\n- z\n- x\n"),
        [None, Some(2), None]
    );
}

/// A page whose blocks know who they are, which no text says.
#[derive(Clone, Default)]
struct Page {
    header: String,
    /// Who, how deep, text.
    blocks: Vec<(usize, usize, String)>,
}

struct Program {
    seed: u64,
    fresh: usize,
}

impl Program {
    fn roll(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        ((self.seed >> 8) % n as u64) as usize
    }
    fn new(&mut self) -> usize {
        self.fresh += 1;
        self.fresh
    }
    fn raw(&mut self) -> String {
        let fresh = self.new();
        match self.roll(12) {
            0 | 1 => String::new(),
            2 => ["x", "y"][self.roll(2)].into(),
            3 => "---".into(),
            4 => "[[Old]]".into(),
            5 | 6 => format!("a{fresh} [[Old]]"),
            7 => format!("i{fresh}\nid:: {}", ["z1", "z2", "Z1"][self.roll(3)]),
            8 => "k:: v".into(),
            _ => format!("w{fresh}"),
        }
    }
    fn page(&mut self) -> Page {
        let mut page = Page::default();
        page.header = ["", "", "intro [[Old]]", "alias:: x"][self.roll(4)].into();
        let mut depth = 0;
        for _ in 0..1 + self.roll(6) {
            page.blocks.push((self.new(), depth, self.raw()));
            depth = self.roll(depth + 2).min(3);
        }
        page
    }
    /// The block at `at` with all under it.
    fn tree(page: &Page, at: usize) -> std::ops::Range<usize> {
        let deeper = |b: &&(usize, usize, String)| b.1 > page.blocks[at].1;
        at..at + 1 + page.blocks[at + 1..].iter().take_while(deeper).count()
    }
    fn rename(page: &mut Page) {
        page.header = page.header.replace("Old", "New");
        page.blocks
            .iter_mut()
            .for_each(|b| b.2 = b.2.replace("Old", "New"));
    }
    fn merge(&mut self, page: &mut Page) {
        Self::rename(page);
        if page.header.starts_with("intro") {
            let header = std::mem::take(&mut page.header);
            page.blocks.insert(0, (self.new(), 0, header));
        } else if page.header.is_empty()
            && page.blocks[0].2 == "k:: v"
            && Self::tree(page, 0).len() == 1
        {
            page.blocks.remove(0);
            page.header = ["k:: v", "k:: v\nalias:: Old"][self.roll(2)].into();
        }
        for _ in 0..self.roll(3) {
            page.blocks
                .push((self.new(), 0, self.raw().replace("Old", "New")));
        }
    }
    fn change(&mut self, page: &mut Page) {
        let at = self.roll(page.blocks.len());
        let tree = Self::tree(page, at);
        match self.roll(7) {
            0 => page
                .blocks
                .insert(at, (self.new(), page.blocks[at].1, self.raw())),
            1 if tree.len() < page.blocks.len() => drop(page.blocks.drain(tree)),
            2 if tree.len() < page.blocks.len() => {
                let moved: Vec<_> = page.blocks.drain(tree).collect();
                let to = self.roll(page.blocks.len() + 1);
                let depth = page.blocks.get(to).map_or(0, |b| b.1);
                let up = moved[0].1;
                let moved = moved.into_iter().map(|b| (b.0, b.1 - up + depth, b.2));
                page.blocks.splice(to..to, moved);
            }
            3 if page
                .blocks
                .get(tree.end)
                .is_some_and(|b| b.1 == page.blocks[at].1) =>
            {
                let next = Self::tree(page, tree.end);
                page.blocks[tree.start..next.end].rotate_left(tree.len());
            }
            // With a block further down, across what stands between them.
            4 => {
                let deep = page.blocks[at].1;
                let beside = (tree.end..page.blocks.len())
                    .take_while(|to| page.blocks[*to].1 >= deep)
                    .filter(|to| page.blocks[*to].1 == deep);
                if let Some(to) = beside.last() {
                    let (other, len) = (Self::tree(page, to), tree.len());
                    let (all, between) = (tree.start..other.end, to - tree.end);
                    page.blocks[all.clone()].rotate_left(len);
                    page.blocks[all.start..all.end - len].rotate_left(between);
                }
            }
            _ => page.blocks[at].2 = self.raw(),
        }
        let mut allowed = 0;
        for block in &mut page.blocks {
            block.1 = block.1.min(allowed);
            allowed = block.1 + 1;
        }
    }
}

fn text(page: &Page) -> String {
    let mut out = String::new();
    if !page.header.is_empty() {
        out = format!("{}\n\n", page.header);
    }
    for (_, depth, raw) in &page.blocks {
        let tabs = "\t".repeat(*depth);
        for (i, line) in raw.split('\n').enumerate() {
            out += &format!("{tabs}{} {line}\n", if i == 0 { "-" } else { " " });
        }
    }
    out.replace("- \n", "-\n")
}

fn stands(page: &Page, raw: &str) -> bool {
    page.blocks.iter().any(|b| b.2 == raw) || !raw.is_empty() && page.header == raw
}

/// What a block is called: its `id::`, or its text.
fn name(raw: &str) -> String {
    let id = raw.split_once("id:: ").map(|(_, id)| id.to_lowercase());
    id.unwrap_or_else(|| raw.to_owned())
}
/// Whether a text names one block alone, here and there.
fn named(was: &Page, now: &Page, raw: &str) -> bool {
    let once = |page: &Page| {
        let texts = page.blocks.iter().map(|b| &b.2).chain([&page.header]);
        texts.filter(|text| name(text) == name(raw)).count() == 1
    };
    !raw.is_empty() && once(was) && once(now)
}
fn parent(page: &Page, at: usize) -> Option<usize> {
    (0..at)
        .rev()
        .find(|p| page.blocks[*p].1 < page.blocks[at].1)
}

/// Whether the texts, or where the program put the lines under them, say that block `old` of `was` is not block
/// `new` of `now`, which got its key. `from`: the line of `was` whose key a line of `now` has.
fn told_apart(was: &Page, old: usize, now: &Page, new: usize, from: &[Option<usize>]) -> bool {
    let (a, b) = (&was.blocks[old].2, &now.blocks[new].2);
    if a != b {
        let ids = a.contains("id:: ") && b.contains("id:: ") && name(a) != name(b);
        if ids || stands(now, a) || stands(was, b) {
            return true;
        }
    }
    let (over, under) = (Program::tree(was, old), Program::tree(now, new));
    if named(was, now, a) && name(a) == name(b)
        || under
            .clone()
            .skip(1)
            .any(|at| from[at].is_some_and(|o| over.contains(&o) && o != old))
    {
        return false;
    }
    // The one line called `raw` was taken from under a block to stand under another, which nobody knows.
    let place = |page: &Page, who: usize| page.blocks.iter().position(|b| b.0 == who);
    // Whether the known lines under `q` of `here` all stand `within` the other page; if some do not, they say nothing.
    let whole = |here: &Page, q: usize, there: &Page, within: &std::ops::Range<usize>| {
        let known = Program::tree(here, q).filter(|at| named(was, now, &here.blocks[*at].2));
        let mut to = known.filter_map(|at| place(there, here.blocks[at].0));
        to.all(|to| within.contains(&to))
    };
    let knows = |at: usize| {
        named(was, now, &now.blocks[at].2)
            || from[at].is_some_and(|o| was.blocks[o].0 == now.blocks[at].0)
    };
    let gone = over.clone().skip(1).any(|x| {
        let to = place(now, was.blocks[x].0).filter(|to| now.blocks[*to].2 == was.blocks[x].2);
        named(was, now, &was.blocks[x].2)
            && to
                .and_then(|to| parent(now, to))
                .is_some_and(|q| !knows(q) && whole(now, q, was, &over))
    });
    let came = under.clone().skip(1).any(|x| {
        let was_at = place(was, now.blocks[x].0).filter(|o| was.blocks[*o].2 == now.blocks[x].2);
        named(was, now, &now.blocks[x].2)
            && was_at.and_then(|o| parent(was, o)).is_some_and(|q| {
                let kept = place(now, was.blocks[q].0).is_some_and(|q| knows(q));
                !kept && !named(was, now, &was.blocks[q].2) && whole(was, q, now, &under)
            })
    });
    gone || came
}

/// Outside programs that insert, delete, move, swap, rewrite and repeat lines, a rename and a merge.
#[test]
fn random_changes_never_give_a_key_to_a_block_that_can_be_told_apart() {
    let mut p = Program {
        seed: 0x2545_f491_4f6c_dd1d,
        fresh: 0,
    };
    let mut wrong = [0; 4];
    let rounds = std::env::var("TINE_KEY_ROUNDS").map_or(4_000, |n| n.parse().unwrap());
    for round in 0..rounds {
        let was = p.page();
        let mut now = was.clone();
        let what = round % 4;
        match what {
            // Every line rewritten in its place, or only its names.
            0 => {
                for at in 0..now.blocks.len() {
                    if p.roll(2) == 0 && !now.blocks[at].2.contains("id::") {
                        now.blocks[at].2 = format!("n{}", p.new());
                    }
                }
            }
            1 => Program::rename(&mut now),
            2 => p.merge(&mut now),
            _ => {
                for _ in 0..1 + p.roll(4) {
                    p.change(&mut now);
                }
                if p.roll(3) == 0 {
                    Program::rename(&mut now);
                }
            }
        }
        let (one, two) = (text(&was), text(&now));
        let old = keyed(&one);
        let (old, new) = (lines(&old), lines(&followed(&old, &two)));
        assert_eq!((old.len(), new.len()), (was.blocks.len(), now.blocks.len()));
        let keys: HashSet<_> = new.iter().map(|l| &l.0).collect();
        assert_eq!(keys.len(), new.len(), "one key, two blocks\n{one}\n{two}");
        let kept: Vec<_> = (new.iter())
            .map(|line| old.iter().position(|o| o.0 == line.0))
            .collect();
        for (n, line) in new.iter().enumerate() {
            let from = kept[n];
            if let Some(o) = from.filter(|o| was.blocks[*o].0 != now.blocks[n].0) {
                assert!(
                    !told_apart(&was, o, &now, n, &kept),
                    "{:?} got the key of {:?}\n{one}\n{two}",
                    now.blocks[n].2,
                    was.blocks[o].2
                );
                wrong[what] += usize::from(was.blocks[o].2 != now.blocks[n].2);
            }
            // A line rewritten in its place, or only renamed, is the line it was; but nothing
            // says so of one whose old text still stands, nor of one under such a line.
            if what == 0 && from != Some(n) {
                let mut over = Some(n);
                while over.is_some_and(|at| !stands(&now, &was.blocks[at].2)) {
                    let at = over.unwrap();
                    over = (0..at).rev().find(|p| now.blocks[*p].1 < now.blocks[at].1);
                }
                assert!(over.is_some(), "{:?} lost its key\n{one}\n{two}", line.1);
            }
            assert!(what != 1 || from == Some(n), "{:?}\n{one}\n{two}", line.1);
        }
    }
    // Only where one change took a line, rewrote its neighbour and brought a line.
    assert_eq!(wrong[..3], [0, 0, 0]);
    println!("a line another came in the place of: {}", wrong[3]);
}

/// A whole build of the index keys a text as a first load; a block another one took its text from has that very key.
#[test]
fn a_rebuilt_index_gives_no_key_to_two_blocks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pages/P.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "- p\n- q\n- p2\n").unwrap();
    let graph = Graph::open(dir.path());
    let read = || graph.with_pages(|pages| pages.iter().next().unwrap().1.as_ref().clone());
    let mut doc = read();
    // Typed in Tine: `p` becomes `q`, `q` becomes `z`.
    doc.roots[0].set_raw("q");
    doc.roots[1].set_raw("z");
    let ours = b"- q\n- z\n- p2\n";
    std::fs::write(&path, ours).unwrap();
    graph.transaction_publish_page(&path, Some(ours), Some(&doc), false);
    graph.invalidate_cache();
    std::fs::write(&path, "- p\n- q\n- p2\n").unwrap();
    let (was, now) = (lines(&doc), lines(&read()));
    let from: Vec<_> = now
        .iter()
        .map(|(key, ..)| was.iter().position(|(k, ..)| k == key))
        .collect();
    assert_eq!(from, [None, Some(0), Some(2)]);
    assert_eq!(now.iter().map(|l| &l.0).collect::<HashSet<_>>().len(), 3);
}

/// `--ignored --nocapture`: what the keys of a page of 10,000 blocks cost.
#[test]
#[ignore]
fn cost_of_ten_thousand_blocks() {
    let page = |top: &str| {
        let mut text = String::from(top);
        for i in 0..2_500 {
            text += &format!("- block {i} with some words\n\t- child {i} [[a]]\n\t- same\n\t-\n");
        }
        text
    };
    let (one, two) = (page(""), page("- new\n"));
    let ms = |f: &mut dyn FnMut()| {
        let mut all: Vec<_> = (0..9)
            .map(|_| {
                let t = std::time::Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        all.sort_by(f64::total_cmp);
        all[4]
    };
    let was = keyed(&one);
    println!("parse            {:.2} ms", ms(&mut || drop(doc(&two))));
    let fresh = doc(&two);
    println!("clone            {:.2} ms", ms(&mut || drop(fresh.clone())));
    println!(
        "clone+keys       {:.2} ms",
        ms(&mut || {
            let mut d = fresh.clone();
            assign_doc_runtime_ids(&mut d.roots, "pages/p.md");
        })
    );
    // The publication reads every block's properties too, once; `follow_ids` is only the first to ask.
    println!(
        "clone+properties {:.2} ms",
        ms(&mut || page_parse::prime_projections(&fresh.clone()))
    );
    println!(
        "clone+keep_ids   {:.2} ms",
        ms(&mut || {
            let mut d = fresh.clone();
            page_parse::keep_ids(&mut d, Some(&was));
        })
    );
    println!(
        "clone+follow_ids {:.2} ms",
        ms(&mut || {
            let mut d = fresh.clone();
            follow_ids(&mut d, Some(&was));
        })
    );
    let kept = lines(&followed(&was, &two))
        .iter()
        .filter(|l| lines(&was).len() > 0 && was_has(&was, &l.0))
        .count();
    println!("kept {kept} of 10000");
}
fn was_has(was: &Document, key: &str) -> bool {
    thread_local!(static K: std::cell::RefCell<HashSet<String>> = Default::default());
    K.with(|k| {
        let mut k = k.borrow_mut();
        if k.is_empty() {
            k.extend(lines(was).into_iter().map(|l| l.0));
        }
        k.contains(key)
    })
}
