use super::Act;
use super::delete::tell_links;
use super::rewrite::by_words;
use crate::draft::{Done, Draft};
use crate::links::lead_nowhere;
use crate::{Told, WhyKept};
use page::{Exchange, Kind, exchanges, in_file};
use rules::{BlockId, By, Change, Fresh, Page, PageId, Place, Stamps};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use ts_rs::TS;

/// What a run of an agent wrote is taken back, and nothing that anybody did since (chapter 16): a block that says what the
/// agent wrote goes, or says again what it said before; one that was changed since stays, and so does what stands over
/// something new. All pages at once, or none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TakeBack {
    pub pages: Vec<Written>,
}

/// What was written into one file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Written {
    pub page: PageId,
    pub file: String,
    /// The oldest first.
    pub writes: Vec<Write>,
}

/// What the file said before and after; `None`: there was none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Write {
    pub before: Option<String>,
    pub after: Option<String>,
}

/// The page's own properties are the first, on level 0, as in `Page::row`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    /// `None`: it is to be put.
    id: Option<BlockId>,
    depth: u16,
    text: String,
}

impl Act for TakeBack {
    fn pages(&self) -> Vec<PageId> {
        self.pages.iter().map(|p| p.page).collect()
    }
    fn has_own_text(&self) -> bool {
        false // it stands in Git
    }

    fn costs_more(&self) -> &'static [(By, &'static str)] {
        &[(By::Page, "the page is compared with what the agent has written")]
    }
    fn act(&self, draft: &mut Draft) -> Done {
        for Written { page: id, file, writes } in &self.pages {
            let page = draft.page(*id)?.clone();
            let kind = Kind::of(file).unwrap_or(Kind::Markdown);
            let mut rows = rows_of(&page);
            for write in writes.iter().rev() {
                let [before, after] = [&write.before, &write.after].map(|text| said(text.as_deref(), kind));
                let (left, kept) = taken_back(&before, &after, &rows);
                rows = left;
                let kept = kept.into_iter().map(|(text, why)| Told::NotTakenBack { page: *id, text, why });
                draft.told.extend(kept);
            }
            becomes(draft, &page, &rows)?;
            let was_begun = writes.first().is_some_and(|w| w.before.is_none());
            let says_nothing = draft.page(*id)?.says_nothing();
            if was_begun && page.file.is_some() && says_nothing {
                draft.make(Change::File { page: *id, file: None });
            } else if page.file.is_none() && !says_nothing {
                // in its own again: the text is written as that one has it
                draft.make(Change::File { page: *id, file: Some(file.clone()) });
            }
        }
        tell_links(draft, lead_nowhere);
        Ok(())
    }
}

fn rows_of(page: &Page) -> Vec<Row> {
    let all = in_file(page);
    let all = all.iter();
    all.map(|b| Row { id: Some(b.id), depth: b.depth, text: b.text().to_owned() }).collect()
}

fn said(text: Option<&str>, kind: Kind) -> Vec<Row> {
    let row = page::read(text.unwrap_or_default().as_bytes(), kind, &mut Stamps::of(0)).row;
    let rows = row.iter().filter(|b| b.is_here());
    let mut rows: Vec<Row> = rows.map(|b| Row { id: None, depth: b.depth, text: b.text().to_owned() }).collect();
    if rows.is_empty() {
        rows.push(Row { id: None, depth: 0, text: String::new() });
    }
    rows
}

/// For each of `old` where it stands in `new`, if it does.
fn stands_at<T: Eq + std::hash::Hash>(old: &[T], new: &[T]) -> Vec<Option<usize>> {
    let mut at = vec![None; old.len()];
    let (mut from, mut to) = (0, 0);
    let end = Exchange { old: old.len()..old.len(), new: new.len()..new.len() };
    for hunk in exchanges(old, new).into_iter().chain([end]) {
        for i in 0..hunk.old.start - from {
            at[from + i] = Some(to + i);
        }
        (from, to) = (hunk.old.end, hunk.new.end);
    }
    at
}

/// The rows without what was done between `before` and `after`, and the texts that stay all the same.
fn taken_back(before: &[Row], after: &[Row], now: &[Row]) -> (Vec<Row>, Vec<(String, WhyKept)>) {
    fn texts(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.text.as_str()).collect()
    }
    fn places(rows: &[Row]) -> Vec<(u16, &str)> {
        rows.iter().map(|r| (r.depth, r.text.as_str())).collect()
    }
    let mut stands = stands_at(&texts(&after[1..]), &texts(&now[1..]));
    stands.iter_mut().flatten().for_each(|at| *at += 1);
    // the page's own properties are always those of the page
    stands.insert(0, (after[0].text == now[0].text).then_some(0));

    let mut rows = now.to_vec();
    let mut goes = vec![false; now.len()];
    let mut kept: Vec<(usize, WhyKept)> = Vec::new();
    // where what the agent took away came from: the row of `before` in front of it, and the rows
    let mut gone: Vec<Range<usize>> = Vec::new();
    let mut at_now: Vec<Option<usize>> = vec![None; before.len()];
    for (was, is) in stands_at(&places(before), &places(after)).into_iter().enumerate() {
        at_now[was] = is.and_then(|is| stands[is]);
    }
    let mut changes = |old: usize, new: usize| {
        at_now[old] = stands[new].or(if new == 0 { Some(0) } else { None });
        match stands[new] {
            Some(at) => rows[at].text.clone_from(&before[old].text),
            None => kept.extend(instead_of(new, after, &stands, now).map(|at| (at, WhyKept::Changed))),
        }
    };
    let mut came: Vec<usize> = Vec::new();
    for Exchange { old, new } in exchanges(&places(before), &places(after)) {
        let is_same_place = |(a, b): (usize, usize)| before[a].depth == after[b].depth;
        if old.len() == new.len() && old.clone().zip(new.clone()).all(is_same_place) {
            old.zip(new).for_each(|(a, b)| changes(a, b));
            continue;
        }
        let (mut old, mut new) = (old, new);
        if old.start == 0 || new.start == 0 {
            changes(0, 0);
            (old.start, new.start) = (old.start.max(1), new.start.max(1));
            (old.end, new.end) = (old.end.max(1), new.end.max(1));
        }
        came.extend(new);
        gone.push(old);
    }
    for new in &came {
        match stands[*new] {
            Some(at) => goes[at] = true,
            None => kept.extend(instead_of(*new, after, &stands, now).map(|at| (at, WhyKept::Changed))),
        }
    }
    // from below: one that stays keeps those over it
    for at in (1..now.len()).rev().filter(|at| goes[*at]).collect::<Vec<_>>() {
        let end = (at + 1..now.len()).find(|n| now[*n].depth <= now[at].depth).unwrap_or(now.len());
        if goes[at + 1..end].iter().any(|goes| !goes) {
            goes[at] = false;
            kept.push((at, WhyKept::HasOthersUnder));
        }
    }
    kept.sort_by_key(|(at, _)| *at);
    kept.dedup_by_key(|(at, _)| *at);
    let mut kept: Vec<(String, WhyKept)> = kept.into_iter().map(|(at, why)| (now[at].text.clone(), why)).collect();

    // what the agent took away comes back, unless it still stands somewhere, or nobody can tell where it stood
    let is_known: HashSet<usize> = stands.iter().flatten().copied().collect();
    let still = |text: &str| (1..now.len()).any(|at| !goes[at] && now[at].text == text && !is_known.contains(&at));
    let was_moved = |text: &str| came.iter().any(|n| after[*n].text == text && stands[*n].is_none_or(|at| !goes[at]));
    let mut puts: Vec<Vec<Row>> = vec![vec![]; now.len() + 1]; // in front of each row
    for part in gone {
        let mut place = part.start.checked_sub(1).and_then(|over| at_now[over]).map(|over| over + 1);
        for row in &before[part] {
            let known = place.filter(|_| !still(&row.text) && !was_moved(&row.text));
            let Some(mut at) = known else {
                kept.push((row.text.clone(), WhyKept::NotKnown));
                continue;
            };
            // behind what stands under the one before by now
            while at < now.len() && now[at].depth > row.depth {
                at += 1;
            }
            puts[at].push(row.clone());
            place = Some(at);
        }
    }
    let mut left: Vec<Row> = Vec::with_capacity(now.len());
    for (at, puts) in puts.into_iter().enumerate() {
        for mut row in puts {
            let deepest = if left.len() > 1 { left[left.len() - 1].depth + 1 } else { 0 };
            row.depth = row.depth.min(deepest);
            left.push(row);
        }
        left.extend(rows.get(at).filter(|_| !goes[at]).cloned());
    }
    (left, kept)
}

/// The row that stands by now where this one of `after` stood: in the same gap between two that are the same, and most like it.
fn instead_of(new: usize, after: &[Row], stands: &[Option<usize>], now: &[Row]) -> Option<usize> {
    if new == 0 {
        return Some(0);
    }
    let over = (0..new).rev().find_map(|n| Some((n, stands[n]?))).unwrap_or((0, 0));
    let under = (new + 1..after.len()).find_map(|n| Some((n, stands[n]?))).unwrap_or((after.len(), now.len()));
    let gap = over.1 + 1..under.1.max(over.1 + 1);
    if gap.len() == under.0 - over.0 - 1 {
        return Some(over.1 + new - over.0);
    }
    let same = |a: &str, b: &str| a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    let alike = |at: &usize| same(&now[*at].text, &after[new].text);
    gap.filter(|at| alike(at) > 0).max_by_key(alike)
}

/// The page gets these rows; those with an id are on it, in this order.
fn becomes(draft: &mut Draft, page: &Page, rows: &[Row]) -> Done {
    let stay: HashSet<BlockId> = rows.iter().filter_map(|r| r.id).collect();
    let go: Vec<BlockId> = page.blocks().map(|b| b.id).filter(|id| !stay.contains(id)).collect();
    if !go.is_empty() {
        draft.make(Change::Remove { page: page.id, blocks: go });
    }
    let there = in_file(page);
    let said: HashMap<BlockId, &str> = there.iter().map(|b| (b.id, b.text())).collect();
    let mut ids: Vec<BlockId> = Vec::with_capacity(rows.len());
    for (at, row) in rows.iter().enumerate() {
        if let Some(id) = row.id {
            ids.push(id);
            if said.get(&id).is_none_or(|text| *text != row.text)
                && let Some(found) = draft.find(page.id, id)?
            {
                draft.patch(&found, by_words(found.block().text(), &row.text));
            }
            continue;
        }
        let over = |depth: u16| (1..at).rev().take_while(|n| rows[*n].depth >= depth).find(|n| rows[*n].depth == depth);
        let parent = row.depth.checked_sub(1).and_then(|depth| (1..at).rev().find(|n| rows[*n].depth == depth));
        let place = Place { page: page.id, under: parent.map(|n| ids[n]), after: over(row.depth).map(|n| ids[n]) };
        let id = draft.stamps.block();
        let first = draft.stamps.take(row.text.len()).first;
        draft.make(Change::Put { place, blocks: vec![Fresh { id, depth: 0, text: row.text.clone(), first }] });
        ids.push(id);
    }
    Ok(())
}
