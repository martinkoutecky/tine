//! One block, one key: sequences of outside changes, own saves, moves between pages, deletions, rebuilds and
//! restarts. A key names one block, one block has one key, and every answer names the keys the page read gives.
use super::*;
use crate::{Depth, OpenOptions, Purpose, Store, WatchMode};
use std::collections::{BTreeMap, BTreeSet};
use tine_index::model::BlockDto;
use tine_names::{FileId, PageId};
use tine_text::authored::AuthoredId;

const ID: &str = "6a3b0c1e-1111-4111-8111-11111111111a";
const PAGES: [&str; 3] = ["pages/A.md", "pages/P.md", "pages/Q.md"];

/// Page file, key, text and folded `id::` of a block.
type Row = (String, String, String, Option<String>);

struct World {
    dir: PathBuf,
    store: Store,
    held: HashSet<String>,
}

fn open(dir: &Path) -> Store {
    let options = OpenOptions {
        watch: WatchMode::Poll,
        launch_checkpoint: Some(dir.join("cp.bin")),
        ..Default::default()
    };
    let store = Store::open(&dir.join("graph"), options).unwrap().0;
    store.view(Purpose::Lookup).unwrap();
    store.stop_watcher_for_tests();
    store
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn dto_block(raw: &str) -> BlockDto {
    BlockDto {
        id: new_id(),
        raw: raw.into(),
        ..Default::default()
    }
}

impl World {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = crate::test_support::fresh_dir("tine-one-key-");
        for area in ["pages", "journals", "logseq"] {
            std::fs::create_dir_all(dir.join("graph").join(area)).unwrap();
        }
        for (rel, text) in files {
            std::fs::write(dir.join("graph").join(rel), text).unwrap();
        }
        let store = open(&dir);
        World {
            dir,
            store,
            held: HashSet::new(),
        }
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.store.graph.root.join(rel)
    }
    fn text(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.path(rel)).ok()
    }
    fn land(&self, rel: &str, bytes: Option<&[u8]>, own: Option<Option<&Document>>) {
        let writing = self.store.writing();
        writing
            .land_held(
                rel,
                FileId::from(rel.to_owned()),
                bytes.map(Arc::from),
                own,
                None,
                own.map(|_| 0),
            )
            .unwrap();
    }
    /// Another program leaves `text` (none: no file) at `rel`.
    fn outside(&self, rel: &str, text: Option<&str>) {
        match text {
            Some(text) => std::fs::write(self.path(rel), text).unwrap(),
            None => drop(std::fs::remove_file(self.path(rel))),
        }
        if self.held.contains(rel) {
            self.land(rel, text.map(str::as_bytes), None);
        } else {
            self.store.refresh(Depth::Bytes).unwrap();
        }
    }
    fn dto(&self, rel: &str) -> PageDto {
        self.store.page(&PageId::from(rel)).unwrap().doc
    }
    /// Tine saves `dto`.
    fn save(&self, rel: &str, dto: &PageDto) {
        let path = self.path(rel);
        let old = self.text(rel);
        let (bytes, (doc, _)) = self
            .store
            .graph
            .prepare_page_bytes(dto, &path, old.as_deref(), crate::TypedOn::Old(None))
            .unwrap();
        std::fs::write(&path, &bytes).unwrap();
        self.land(rel, Some(&bytes), Some(Some(&doc)));
    }
    fn delete(&self, rel: &str) {
        drop(std::fs::remove_file(self.path(rel)));
        self.land(rel, None, Some(None));
    }
    fn hold(&mut self, rel: &str) {
        let writing = self.store.writing();
        self.store.graph.held.spellings().spell(rel, rel);
        writing.hold_current(rel.into());
        drop(writing);
        self.held.insert(rel.into());
    }
    fn release(&mut self, rel: &str) {
        self.store.writing().release(Some(rel));
        self.held.remove(rel);
        self.store.refresh(Depth::Bytes).unwrap();
    }
    fn restart(self) -> Self {
        for rel in &self.held {
            self.store.writing().release(Some(rel));
        }
        self.store.refresh(Depth::Bytes).unwrap();
        self.store.view(Purpose::Lookup).unwrap();
        self.store.write_checkpoint_now();
        self.store.close();
        let World { dir, .. } = self;
        let store = open(&dir);
        World {
            dir,
            store,
            held: HashSet::new(),
        }
    }
    fn rows(&self) -> Vec<Row> {
        fn walk(rel: &str, blocks: &[DocBlock], out: &mut Vec<Row>) {
            for b in blocks {
                let id = AuthoredId::of_doc_block(b).map(|id| id.folded_key());
                out.push((rel.into(), b.uuid.to_string(), b.raw().into(), id));
                walk(rel, &b.children, out);
            }
        }
        let view = self.store.view(Purpose::Lookup).unwrap();
        let mut out = Vec::new();
        for (_, (entry, doc)) in view.graph.pages.slots() {
            walk(entry.rel_path_str(), &doc.roots, &mut out);
        }
        out
    }
    fn keys(&self, rel: &str) -> Vec<(String, String)> {
        (self.rows().into_iter())
            .filter(|row| row.0 == rel)
            .map(|row| (row.2, row.1))
            .collect()
    }
}

fn flat(blocks: &[BlockDto], out: &mut Vec<(String, String)>) {
    for b in blocks {
        out.push((b.id.clone(), b.raw.clone()));
        flat(&b.children, out);
    }
}

/// One key per block, and the page read, the index, the queries, the backlinks and the referrers name the same ones.
fn faults(world: &World) -> Vec<String> {
    let mut wrong = Vec::new();
    let rows = world.rows();
    let mut by_key: BTreeMap<&str, &Row> = BTreeMap::new();
    for row in &rows {
        if let Some(other) = by_key.insert(&row.1, row) {
            wrong.push(format!("one key, two blocks: {other:?} and {row:?}"));
        }
    }
    for rel in PAGES {
        if world.text(rel).is_none() {
            continue;
        }
        let mut read = Vec::new();
        flat(&world.dto(rel).blocks, &mut read);
        let row: Vec<_> = (world.keys(rel).into_iter())
            .map(|(raw, key)| (key, raw))
            .collect();
        if read != row {
            wrong.push(format!("{rel}: the read gives {read:?}, the index {row:?}"));
        }
    }
    let view = world.store.view(Purpose::Lookup).unwrap();
    let graph = &view.graph;
    let named = |wrong: &mut Vec<String>, what: &str, groups: &[RefGroup], want: Vec<&str>| {
        let mut got = Vec::new();
        for block in groups.iter().flat_map(|group| &group.blocks) {
            match by_key.get(block.id.as_str()) {
                Some(row) if row.2 == block.raw => got.push(block.id.as_str()),
                other => wrong.push(format!(
                    "{what} names {} {:?}; there: {other:?}",
                    block.id, block.raw
                )),
            }
        }
        let (got, want): (BTreeSet<&str>, BTreeSet<&str>) =
            (got.into_iter().collect(), want.into_iter().collect());
        // A query lists a match under another match with its parent, so it may name fewer.
        if !got.is_subset(&want) || got.is_empty() != want.is_empty() {
            wrong.push(format!("{what} gives {got:?}, expected {want:?}"));
        }
    };
    let holding = |part: &str| -> Vec<&str> {
        let part = part.to_lowercase();
        (rows.iter())
            .filter(|row| row.2.to_lowercase().contains(&part))
            .map(|row| row.1.as_str())
            .collect()
    };
    let todo = graph.run_query_bounded("(task TODO)", 10_000, 1 << 24);
    named(&mut wrong, "the query", &todo.groups, holding("TODO "));
    let links = graph.backlinks_bounded("L", 10_000, 1 << 24);
    named(&mut wrong, "the backlinks", &links.groups, holding("[[L]]"));
    for id in [ID.to_owned(), ID.to_uppercase()] {
        let groups = view.block_referrers(&id).unwrap();
        named(
            &mut wrong,
            &format!("the referrers of {id}"),
            &groups,
            holding(&format!("(({ID}))")),
        );
        let own: Vec<&str> = (rows.iter())
            .filter(|row| row.3.as_deref() == Some(ID))
            .map(|row| row.1.as_str())
            .collect();
        let found = view.blocks(&[id.clone()], true).unwrap().remove(0);
        let found = found.map(|group| group.blocks[0].id.clone());
        if found.is_some() != !own.is_empty()
            || found
                .as_ref()
                .is_some_and(|key| !own.contains(&key.as_str()))
        {
            wrong.push(format!("{id} resolves to {found:?}, there are {own:?}"));
        }
    }
    for row in &rows {
        let page = graph
            .block_owner_page(&row.1, true)
            .map(|(_, (entry, _))| entry.rel_path_str());
        if page != Some(row.0.as_str()) {
            wrong.push(format!("the block index has {row:?} on {page:?}"));
        }
    }
    wrong
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 8) as usize % n
    }
    fn raw(&mut self) -> String {
        let id = |up: bool| if up { ID.to_uppercase() } else { ID.into() };
        match self.roll(14) {
            0 | 1 => String::new(),
            2..=4 => "x".into(),
            5 | 6 => "y".into(),
            7 => "z".into(),
            8 | 9 => "TODO t".into(),
            10 => "TODO u [[L]]".into(),
            11 => "v [[L]]".into(),
            12 => format!("r (({}))", id(self.roll(2) == 0)),
            _ => format!("w{}\nid:: {}", self.roll(2), id(self.roll(2) == 0)),
        }
    }
    /// An outline as (depth, text).
    fn page(&mut self) -> Vec<(usize, String)> {
        let (mut out, mut depth) = (Vec::new(), 0);
        for _ in 0..1 + self.roll(5) {
            out.push((depth, self.raw()));
            depth = self.roll(depth + 2).min(3);
        }
        out
    }
    fn change(&mut self, page: &mut Vec<(usize, String)>) {
        for _ in 0..1 + self.roll(2) {
            let at = self.roll(page.len() + 1);
            match self.roll(4) {
                0 => page.insert(at, (page.get(at).map_or(0, |l| l.0), self.raw())),
                1 if page.len() > 1 && at < page.len() => drop(page.remove(at)),
                2 if at < page.len() => {
                    let line = page.remove(at);
                    page.insert(self.roll(page.len() + 1), line);
                }
                _ if at < page.len() => page[at].1 = self.raw(),
                _ => {}
            }
            let mut allowed = 0;
            for line in page.iter_mut() {
                line.0 = line.0.min(allowed);
                allowed = line.0 + 1;
            }
        }
    }
}

fn written(page: &[(usize, String)]) -> String {
    let mut out = String::new();
    for (depth, raw) in page {
        let tabs = "\t".repeat(*depth);
        for (i, line) in raw.split('\n').enumerate() {
            out += &format!("{tabs}{} {line}\n", if i == 0 { "-" } else { " " });
        }
    }
    out.replace("- \n", "-\n")
}

fn outline(blocks: &[BlockDto], depth: usize, out: &mut Vec<(usize, String)>) {
    for b in blocks {
        out.push((depth, b.raw.clone()));
        outline(&b.children, depth + 1, out);
    }
}

/// The ids and unique texts of `rel` with their keys.
fn proven(rows: &[Row], rel: &str) -> HashMap<String, String> {
    let mut seen: HashMap<String, Vec<String>> = HashMap::new();
    for row in rows.iter().filter(|row| row.0 == rel) {
        let name = row
            .3
            .as_ref()
            .map_or(format!("text {}", row.2), |id| format!("id {id}"));
        seen.entry(name).or_default().push(row.1.clone());
    }
    (seen.into_iter())
        .filter(|(name, keys)| {
            keys.len() == 1 && !name["text".len().min(name.len())..].trim().is_empty()
        })
        .map(|(name, mut keys)| (name, keys.remove(0)))
        .collect()
}

#[test]
fn random_sequences_hold_one_key_per_block_and_one_block_per_key() {
    let mut bad: Vec<String> = Vec::new();
    for seed in 1..=150u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let first: Vec<(&str, String)> = PAGES
            .iter()
            .map(|rel| (*rel, written(&dice.page())))
            .collect();
        let files: Vec<(&str, &str)> = first
            .iter()
            .map(|(rel, text)| (*rel, text.as_str()))
            .collect();
        let mut world = World::new(&files);
        let mut history: HashMap<&str, Vec<String>> = first
            .iter()
            .map(|(rel, text)| (*rel, vec![text.clone()]))
            .collect();
        // The texts of the block each key names, also when it is gone: a block
        // typed anew here and set back by another program is still that block.
        let mut texts: HashMap<String, Vec<(String, Option<String>)>> = HashMap::new();
        let mut log: Vec<String> = first.iter().map(|f| format!("{f:?}")).collect();
        'steps: for _ in 0..16 {
            let before = world.rows();
            for row in &before {
                let had = texts.entry(row.1.clone()).or_default();
                had.push((row.2.clone(), row.3.clone()));
            }
            let (rel, to) = (PAGES[dice.roll(3)], PAGES[dice.roll(3)]);
            let there = world.text(rel).is_some();
            let (mut own, mut kept) = (false, true);
            match dice.roll(13) {
                0..=3 if there => {
                    let mut page = Vec::new();
                    outline(&world.dto(rel).blocks, 0, &mut page);
                    if page.is_empty() {
                        page = dice.page();
                    }
                    dice.change(&mut page);
                    let cold = dice.roll(4) == 0;
                    if cold {
                        world.store.graph.invalidate_cache();
                    }
                    log.push(format!("outside {rel} cold={cold} {:?}", written(&page)));
                    world.outside(rel, Some(&written(&page)));
                    if cold {
                        // Only a publication rebuilds a dropped index.
                        world.store.refresh(Depth::Rebuild).unwrap();
                    }
                }
                4 | 5 => {
                    let old = &history[rel];
                    let text = old[dice.roll(old.len())].clone();
                    kept = there;
                    log.push(format!("older text {rel} {text:?}"));
                    world.outside(rel, Some(&text));
                }
                6 => {
                    log.push(format!("outside delete {rel}"));
                    world.outside(rel, None);
                }
                7 if there => {
                    own = true;
                    let mut dto = world.dto(rel);
                    let at = dice.roll(dto.blocks.len() + 1);
                    match dto.blocks.get_mut(at) {
                        Some(block) if dice.roll(2) == 0 => block.raw = dice.raw(),
                        _ => dto.blocks.insert(at, dto_block(&dice.raw())),
                    }
                    log.push(format!("own edit {rel} at {at}"));
                    world.save(rel, &dto);
                }
                8 | 9 if there && rel != to && world.text(to).is_some() => {
                    own = true;
                    let (mut from, mut into) = (world.dto(rel), world.dto(to));
                    if from.blocks.is_empty() {
                        continue;
                    }
                    let block = from.blocks.remove(dice.roll(from.blocks.len()));
                    log.push(format!("own move {:?} {rel} -> {to}", block.raw));
                    into.blocks.insert(dice.roll(into.blocks.len() + 1), block);
                    if dice.roll(2) == 0 {
                        world.save(rel, &from);
                        world.save(to, &into);
                    } else {
                        world.save(to, &into);
                        world.save(rel, &from);
                    }
                }
                10 => {
                    log.push("rebuild".into());
                    if dice.roll(2) == 0 {
                        world.store.graph.invalidate_cache();
                    }
                    world.store.refresh(Depth::Rebuild).unwrap();
                }
                11 => {
                    if world.held.contains(rel) {
                        log.push(format!("release {rel}"));
                        world.release(rel);
                    } else if there {
                        log.push(format!("hold {rel}"));
                        world.hold(rel);
                    }
                }
                12 if dice.roll(2) == 0 => {
                    log.push("restart".into());
                    world = world.restart();
                    texts.clear();
                    kept = false;
                    own = true;
                }
                12 if there => {
                    log.push(format!("own delete {rel}"));
                    world.delete(rel);
                    own = true;
                }
                _ => continue,
            }
            let now = world.rows();
            let mut wrong = faults(&world);
            for rel in PAGES {
                if let Some(text) = world.text(rel) {
                    history.get_mut(rel).unwrap().push(text);
                }
            }
            if !own {
                for row in &now {
                    let Some(had) = texts.get(&row.1) else {
                        continue;
                    };
                    let its = |(raw, id): &(String, Option<String>)| {
                        *raw == row.2 || (id.is_some() && *id == row.3)
                    };
                    // Another program's text in its place: neither text stands in the other page.
                    let stood =
                        |rows: &[Row], raw: &str| rows.iter().any(|r| r.0 == row.0 && r.2 == raw);
                    let (raw, id) = had.last().unwrap();
                    let in_place = !(stood(&now, raw) || stood(&before, &row.2))
                        && (id.is_none() || row.3.is_none())
                        && before.iter().all(|b| b.1 != row.1 || b.0 == row.0);
                    if !had.iter().any(its) && !in_place {
                        wrong.push(format!("a key of {had:?} went to {row:?}"));
                    }
                }
                if kept {
                    for page in PAGES {
                        let (was, is) = (proven(&before, page), proven(&now, page));
                        for (name, key) in &was {
                            if is.get(name).is_some_and(|now| now != key) {
                                wrong.push(format!("{page}: {name:?} is there and lost its key"));
                            }
                        }
                    }
                }
            }
            if !wrong.is_empty() {
                bad.push(format!(
                    "seed {seed}\n  {}\n  => {}",
                    log.join("\n  "),
                    wrong.join("\n  => ")
                ));
                break 'steps;
            }
        }
        world.store.close();
    }
    bad.sort_by_key(String::len);
    let some: Vec<_> = bad.iter().take(6).cloned().collect();
    assert!(
        bad.is_empty(),
        "{} of 150 seeds\n{}",
        bad.len(),
        some.join("\n\n")
    );
}

/// `b` goes from P to Q; Q is saved first, and before P is, another program writes P.
#[test]
fn a_page_changed_outside_between_the_two_saves_of_a_move() {
    let world = World::new(&[("pages/P.md", "- a\n- b\n- c\n"), ("pages/Q.md", "- q\n")]);
    let (mut from, mut into) = (world.dto("pages/P.md"), world.dto("pages/Q.md"));
    into.blocks.push(from.blocks.remove(1));
    world.save("pages/Q.md", &into);
    world.outside("pages/P.md", Some("- a\n- b\n- c\n- d\n"));
    assert_eq!(faults(&world), Vec::<String>::new());
}

/// All blocks of P go to Q, P is deleted, and its file comes back from outside. `edited`: P had an own edit before.
fn deleted_and_back(edited: bool) -> Vec<String> {
    let world = World::new(&[("pages/P.md", "- a\n- b\n"), ("pages/Q.md", "- q\n")]);
    if edited {
        let mut dto = world.dto("pages/P.md");
        dto.blocks.insert(0, dto_block("typed"));
        world.save("pages/P.md", &dto);
    }
    let (from, mut into) = (world.dto("pages/P.md"), world.dto("pages/Q.md"));
    into.blocks.extend(from.blocks);
    world.save("pages/Q.md", &into);
    let text = world.text("pages/P.md").unwrap();
    world.delete("pages/P.md");
    let mut wrong = faults(&world);
    world.outside("pages/P.md", Some(&text));
    wrong.extend(faults(&world));
    wrong
}

#[test]
fn a_page_whose_blocks_moved_away_with_its_deletion_comes_back() {
    assert_eq!(deleted_and_back(false), Vec::<String>::new());
}

#[test]
fn an_edited_page_whose_blocks_moved_away_with_its_deletion_comes_back() {
    assert_eq!(deleted_and_back(true), Vec::<String>::new());
}

/// Typed and undone in Tine: the file goes and comes back unchanged, as when nothing was typed.
#[test]
fn a_file_that_goes_and_comes_back_after_an_undone_edit_keeps_its_keys() {
    let mut kept = Vec::new();
    for typed in [0, 1, 2] {
        let world = World::new(&[("pages/P.md", "- a\n- b\n")]);
        let first = world.dto("pages/P.md");
        if typed > 0 {
            let mut dto = first.clone();
            dto.blocks.insert(0, dto_block("typed"));
            world.save("pages/P.md", &dto);
        }
        if typed > 1 {
            world.save("pages/P.md", &first);
        }
        let was = world.keys("pages/P.md");
        let text = world.text("pages/P.md").unwrap();
        world.outside("pages/P.md", None);
        world.outside("pages/P.md", Some(&text));
        kept.push((typed, was == world.keys("pages/P.md")));
    }
    assert_eq!(kept, [(0, true), (1, true), (2, true)]);
}

/// Resolve, referrers, embeds, the published-bytes check and a query, whichever side is in capitals.
#[test]
fn an_id_names_its_block_in_every_case_through_every_door() {
    let up = ID.to_uppercase();
    for (there, named) in [(ID, &*up), (&*up, ID)] {
        let text = format!("- t\n  id:: {there}\n");
        let refer = format!("- see (({named}))\n- {{{{embed (({named}))}}}}\n");
        let world = World::new(&[("pages/P.md", &text), ("pages/Q.md", &refer)]);
        let view = world.store.view(Purpose::Lookup).unwrap();
        let key = world.keys("pages/P.md")[0].1.clone();
        for ask in [ID, &*up] {
            let found = view
                .blocks(&[ask.to_owned()], true)
                .unwrap()
                .remove(0)
                .unwrap();
            assert_eq!(found.blocks[0].id, key, "{there} asked as {ask}");
            let rows: usize = (view.block_referrers(ask).unwrap().iter())
                .map(|g| g.blocks.len())
                .sum();
            assert_eq!(rows, 2, "{there} asked as {ask}");
            let seam = world.store.host_seam();
            assert!(seam.bytes_hold_block_id(&PageId::from("pages/P.md"), text.as_bytes(), ask));
            let query = format!("(property id {ask})");
            let groups = view.graph.run_query_bounded(&query, 100, 1 << 20).groups;
            assert_eq!(
                groups.iter().map(|g| g.blocks.len()).sum::<usize>(),
                1,
                "{query} over {there}"
            );
        }
        world.store.close();
    }
}

/// A block's twin on another page keeps its own key when both files change at once.
#[test]
fn two_pages_swapped_outside_share_no_key() {
    let world = World::new(&[("pages/P.md", "- a\n- b\n"), ("pages/Q.md", "- c\n- d\n")]);
    std::fs::write(world.path("pages/P.md"), "- c\n- d\n").unwrap();
    world.outside("pages/Q.md", Some("- a\n- b\n"));
    assert_eq!(faults(&world), Vec::<String>::new());
    std::fs::write(world.path("pages/P.md"), "- a\n- b\n").unwrap();
    world.outside("pages/Q.md", Some("- c\n- d\n"));
    assert_eq!(faults(&world), Vec::<String>::new());
}

/// An ordinary change of another writer in a 1 MB page, while the user typed in another block of it: the join itself. What
/// comes with it is printed: the two texts are read, and the text to save is made as for every save.
#[test]
#[ignore = "a time of the released build: cargo test --release"]
fn a_large_page_is_joined_in_time() {
    assert!(!cfg!(debug_assertions), "run with --release");
    let block = |i: usize| {
        let words = "a few words with a [[Link]] and a #tag, ".repeat(2);
        format!("{}- block {i} {words}\n", "\t".repeat(i % 4))
    };
    let old: String = (0..10_800).map(block).collect();
    assert!(old.len() > 1_000_000, "{}", old.len());
    let mine = old.replacen("- block 5000 a few", "- block 5000 only a few", 1);
    let theirs = old.replacen("- block 9000 a", "- block 9000 or a", 1) + "- appended\n";
    let world = World::new(&[("pages/a.md", &theirs)]);
    let page = PageId::from("pages/a.md");
    let read = |text: &str| parse_page(Format::Md, text, false).0;
    let typed = read(&mine);
    let median = |run: &dyn Fn()| {
        let mut times = [(); 11].map(|()| {
            let start = tine_base::clock::Instant::now();
            run();
            start.elapsed()
        });
        times.sort();
        times[5]
    };
    let whole = median(&|| {
        let (text, _, twice) = (world.store.host_seam())
            .join_page(&page, Some(old.as_bytes()), &typed, theirs.as_bytes())
            .unwrap();
        assert!(text.contains("- block 5000 only a few"));
        assert!(text.ends_with("- appended\n") && twice.is_empty());
    });
    let reading = median(&|| drop((read(&old), read(&theirs))));
    let texts = (read(&old), read(&theirs));
    let join = median(&|| drop(tine_text::join::join_page(Some(&texts.0), &typed, &texts.1)));
    println!("{join:?} the join, {reading:?} both texts read, {whole:?} with the text to save");
    assert!(join < std::time::Duration::from_millis(50));
}
