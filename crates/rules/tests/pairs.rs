//! Two who do not know of each other: all pairs of edits on small pages in both orders, and long rows of edits by
//! chance, each made on a page as it was a while ago. What a *wish* does then is tested in `acts`.
mod small;
use rules::{BlockId, Change, Edit, Fate, Fresh, Letters, Page, Pages, Place, Run, Spot, Stamps, apply};
use small::*;
use std::sync::Arc;

const SMALL: [&str; 7] = ["", "ab", "ab\ncd\nef", "ab\n  cd\nef", "ab\n  cd\n    ef", "ab\n  \n  cd", "\na"];

/// Every edit that can be made on what stands on the page.
fn edits(page: &Page, stamps: &mut Stamps) -> Vec<Edit> {
    let mut found = Vec::new();
    let never = stamps.block();
    let mut typed = |spot, stamps: &mut Stamps| {
        let text = if spot == (Spot { page: page.id, block: never, behind: None }) { "uv" } else { "xy" };
        found.push(Edit(vec![Change::Type { spot, first: stamps.take(2).first, text: text.to_owned() }]));
    };
    typed(Spot { page: page.id, block: never, behind: None }, stamps);
    for block in page.blocks() {
        for at in 0..=block.text().len() {
            typed(Spot { page: page.id, block: block.id, behind: block.behind(at) }, stamps);
        }
    }
    let places = |b: Option<BlockId>| {
        [Place { page: page.id, under: None, after: b }, Place { page: page.id, under: b, after: None }]
    };
    for (n, block) in page.blocks().enumerate() {
        let (id, len) = (block.id, block.text().len());
        let start = |block| Spot { page: page.id, block, behind: None };
        let letters = |part| Letters { page: page.id, block: id, runs: block.letters(part) };
        for at in 0..=len {
            let new = Fresh { id: stamps.block(), depth: 0, text: String::new(), first: stamps.one() };
            let to = start(new.id);
            let put = Change::Put { place: places(Some(id))[0], blocks: vec![new] };
            found.push(Edit(vec![put, Change::Take { letters: letters(at..len), to }]));
        }
        if len > 0 {
            found.push(Edit(vec![Change::Erase { letters: letters(0..1) }]));
        }
        if let Some(upper) = page.blocks().nth(n.wrapping_sub(1)) {
            let to = Spot { page: page.id, block: upper.id, behind: upper.behind(upper.text().len()) };
            let gone = Change::Remove { page: page.id, blocks: vec![id] };
            found.push(Edit(vec![Change::Take { letters: letters(0..len), to }, gone]));
        }
        found.push(Edit(vec![Change::Remove { page: page.id, blocks: vec![id] }]));
        for place in page.blocks().filter(|b| b.id != id).flat_map(|b| places(Some(b.id))).chain([places(None)[0]]) {
            found.push(Edit(vec![Change::Move { page: page.id, roots: vec![id], place }]));
        }
    }
    found
}

/// The letters an edit typed, and where they were typed.
fn typed(edit: &Edit) -> Option<Letters> {
    let Some(Change::Type { spot, first, text }) = edit.0.first() else { return None };
    Some(Letters { page: spot.page, block: spot.block, runs: vec![Run::new(*first, text.len() as u32)] })
}

/// They stand somewhere, all of them, not torn, and are found from where they were typed.
fn stand(pages: &Pages, letters: &Letters) -> bool {
    let found = pages.letters(letters);
    assert_eq!(found.iter().flat_map(|l| &l.runs).map(|r| r.len).sum::<u32>(), letters.runs[0].len, "{letters:?}");
    assert_eq!((found.len(), found[0].runs.len()), (1, 1), "torn: {found:?}");
    let page = pages.get(found[0].page).unwrap();
    let block = page.remembered_block(found[0].block).unwrap();
    let run = found[0].runs[0];
    block.is_here()
        && block.stretches().iter().any(|s| s.fate == Fate::Stands && s.run.holds(run.first) && s.run.holds(run.last()))
}

#[test]
fn all_pairs_on_small_pages() {
    let mut runs = 0;
    for outline in SMALL {
        let start = pages(outline);
        let page = start.get(PAGE).unwrap();
        let (mine, others) = (edits(page, &mut Stamps::of(8)), edits(page, &mut Stamps::of(9)));
        for a in &mine {
            for b in &others {
                for (first, second) in [(a, b), (b, a)] {
                    let after = apply(&apply(&start, first), second);
                    check(&after);
                    if let Some(letters) = typed(second) {
                        assert!(stand(&after, &letters), "{outline:?} {first:?} {second:?}");
                    }
                    let removes = matches!(second.0.last(), Some(Change::Remove { .. }));
                    if let Some(letters) = typed(first) {
                        assert!(stand(&after, &letters) || removes, "{outline:?} {first:?} {second:?}");
                    }
                    runs += 1;
                }
            }
        }
    }
    assert!(runs > 10_000, "{runs}");
}

/// The same row of numbers each time.
struct Chance(u64);
impl Chance {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (self.0 >> 33) as usize % n
    }
}

#[test]
fn long_rows_of_edits_made_on_old_pages() {
    for seed in 0..60 {
        let mut chance = Chance(seed);
        let outline: String = (0..12).map(|n| format!("{}w{n}\n", "  ".repeat(chance.below(3).min(n)))).collect();
        let mut start = pages(&outline);
        start.put(Arc::new(page(OTHER, "aa\n  bb")));
        let mut stood = vec![start];
        let mut stamps = Stamps::of(8);
        let mut all_typed = Vec::new();
        for _ in 0..60 {
            let seen = &stood[stood.len() - 1 - chance.below(stood.len().min(4))];
            let on = if chance.below(4) == 0 { OTHER } else { PAGE };
            let mut possible = edits(seen.get(on).unwrap(), &mut stamps);
            let mut edit = possible.swap_remove(chance.below(possible.len()));
            if let Some(Change::Move { place, .. }) = edit.0.first_mut()
                && chance.below(3) == 0
            {
                *place = Place { page: if on == PAGE { OTHER } else { PAGE }, under: None, after: None };
            }
            let now = apply(stood.last().unwrap(), &edit);
            check(&now);
            all_typed.extend(typed(&edit));
            for letters in &all_typed {
                let found = now.letters(letters);
                let count: u32 = found.iter().flat_map(|l| &l.runs).map(|r| r.len).sum();
                assert_eq!(count, letters.runs[0].len, "seed {seed}: letters are found from where they were typed");
            }
            stood.push(now);
        }
    }
}
