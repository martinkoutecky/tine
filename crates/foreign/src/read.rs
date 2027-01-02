//! Which version had the other program read? (T6)
use crate::adopt::{adopted, distance};
use crate::line::{Letter, Line, runs_of};
use crate::others::Steps;
use crate::runs::RunSet;
use crate::{Seen, Version};
use rules::{Block, BlockId};
use std::collections::HashSet;
use std::sync::Arc;

/// What the versions tell about their letters.
pub(crate) struct Past {
    /// What stands in each version.
    pub(crate) seen: Vec<RunSet>,
    /// What came with this version for the first time, and of this what we have put in: typed here, or moved from another page.
    new: Vec<RunSet>,
    ours: Vec<RunSet>,
    /// Before the oldest version of ours there was no file.
    never_was: bool,
}

/// What he had read.
pub(crate) struct Reading {
    pub(crate) row: Vec<Line>,
    /// The version it began from, as it was then.
    pub(crate) version: Vec<Arc<Block>>,
    /// Words of ours that the last version has, and not this row.
    pub(crate) unread: RunSet,
}

impl Past {
    pub(crate) fn of(versions: &[Version], never_was: bool) -> Self {
        let seen: Vec<RunSet> = versions.iter().map(|v| RunSet::seen_in(&v.row)).collect();
        let mut past = Past {
            never_was,
            new: vec![RunSet::default(); versions.len()],
            ours: vec![RunSet::default(); versions.len()],
            seen,
        };
        let mut before = past.seen.first().cloned().unwrap_or_default();
        for (i, pair) in versions.windows(2).enumerate() {
            let new = &past.seen[i + 1];
            past.new[i + 1] = new.without(&before);
            if pair[1].ours {
                past.ours[i + 1] = past.new[i + 1].clone();
            }
            before = before.with(new);
        }
        past
    }

    /// What we have put in and this version lacks.
    fn ours_lacking_in(&self, version: usize) -> RunSet {
        RunSet::all(&self.ours).without(&self.seen[version])
    }
}

pub(crate) fn ids(row: &[Arc<Block>]) -> impl Iterator<Item = BlockId> {
    row.iter().filter(|b| b.is_here()).map(|b| b.id)
}

/// `seen.versions` is not empty.
pub(crate) fn reading(seen: &Seen, since: &Since, past: &Past) -> Reading {
    let text = |row: &[Arc<Block>]| row.iter().map(|b| (b.depth, b.text().to_owned())).collect::<Vec<_>>();
    let new = text(seen.new);
    let equal = |seen: &Seen| seen.versions.iter().rposition(|v| text(&v.row) == new);
    let (version, number) = match (seen.before, seen.read) {
        // D7: he takes away what stood there when the same text came the first time; or what stands there now (D13)
        (Some(page), _) => (page.row().to_vec(), equal(since.all).unwrap_or(since.all.versions.len() - 1)),
        (None, Some(candidate)) => (seen.versions[candidate].row.clone(), since.numbers[candidate]),
        (None, None) => match equal(since.all) {
            Some(number) => (since.all.versions[number].row.clone(), number),
            None => {
                let (version, candidate) = read_row(seen, since, past);
                (version, since.numbers[candidate])
            }
        },
    };
    // who puts a text of before back word for word means all of it, as a checkout does; and here nobody else has a say (T6)
    let is_whole = equal(since.all).is_some() || seen.before.is_some() || !seen.versions.iter().any(|v| v.ours);
    let mut row = if is_whole { since.steps.since(number, lines_of(&version)) } else { since.known(number, &version) };
    let last = since.all.versions.last().filter(|v| v.ours && seen.before.is_none() && equal(since.all).is_some());
    if let Some(last) = last {
        leave_what_came_back(&mut row, seen.page.row(), &[&version[..], &last.row[..]]);
    }
    let typed = RunSet::all(&past.ours);
    let gone = typed.without(&past.seen[seen.versions.len() - 1]);
    let unread = typed.without(&gone).without(&letters_of(&row));
    Reading { row, version, unread }
}

/// What stands on the page again, and neither in his text nor in the file as we had written it before, he has not taken away: we
/// had, and have brought it back since.
fn leave_what_came_back(row: &mut Vec<Line>, page: &[Arc<Block>], files: &[&[Arc<Block>]; 2]) {
    let blocks: HashSet<BlockId> = files.iter().flat_map(|row| ids(row)).collect();
    let back: HashSet<BlockId> = ids(page).filter(|b| !blocks.contains(b)).collect();
    let letters = RunSet::seen_in(page).without(&RunSet::all(&files.map(RunSet::seen_in)));
    row.retain(|l| !back.contains(&l.id));
    row.iter_mut().for_each(|l| l.letters.retain(|l| !letters.holds(l.stamp)));
}

/// All versions, and which of them the candidates are.
pub(crate) struct Since<'a> {
    pub(crate) all: &'a Seen<'a>,
    pub(crate) steps: Steps,
    pub(crate) numbers: Vec<usize>,
}

impl Since<'_> {
    /// The row of the version read, with what other programs did since; but not the lines that they added, all but the last of
    /// them, and that he doesn't have word for word: he may not know them.
    fn known(&self, read: usize, version: &[Arc<Block>]) -> Vec<Line> {
        let versions = self.all.versions;
        let by_him = versions.iter().rposition(|v| !v.ours).unwrap_or(0);
        let before: HashSet<BlockId> = ids(&versions[by_him.saturating_sub(1)].row).collect();
        let his: HashSet<&str> = self.all.new.iter().map(|b| b.text()).collect();
        let (blocks, letters): (HashSet<BlockId>, RunSet) = (ids(version).collect(), RunSet::seen_in(version));
        let is_unknown = |l: &Line| {
            before.contains(&l.id)
                && !blocks.contains(&l.id)
                && l.has_ink()
                && l.letters.iter().all(|l| l.is_blank() || !letters.holds(l.stamp))
                && !his.contains(l.text().as_str())
        };
        let mut row = self.steps.since(read, lines_of(version));
        row.retain(|l| !is_unknown(l));
        row
    }
}

fn lines_of(row: &[Arc<Block>]) -> Vec<Line> {
    row.iter().filter(|b| b.is_here()).map(|b| Line::seen(b)).collect()
}

fn letters_of(row: &[Line]) -> RunSet {
    RunSet::of(runs_of(row.iter().flat_map(|l| &l.letters).map(|l| l.stamp)))
}

/// The newest version of which his text shows all that was new in it.
fn newest_shown(seen: &Seen, past: &Past) -> usize {
    let new = |i: usize| if seen.versions[i].ours { &past.ours[i] } else { &past.new[i] };
    (1..seen.versions.len()).rev().find(|i| shows(seen, *i, new(*i)) == Some(true)).unwrap_or(0)
}

/// The row he had read. Of a version that he does not show whole he may have read the rest, if a line of ours stands word for
/// word in his text: then lines of ours of which he shows nothing are left out of the versions, so that they stay (T6).
fn read_row(seen: &Seen, since: &Since, past: &Past) -> (Vec<Arc<Block>>, usize) {
    let shown = newest_shown(seen, past);
    let unread = past.ours_lacking_in(shown);
    if let Some(read) = less_some_lines(seen, past, shown, &unread) {
        return read;
    }
    let lines = unseen_lines(seen, past, shown);
    let mut versions = seen.versions.to_vec();
    for version in &mut versions[shown + 1..] {
        version.row.retain(|b| !lines.contains(&b.id));
    }
    let rest = &Seen { versions: &versions, ..*seen };
    if let Some(shown) = newest_with_a_line_of_ours(rest, past, shown, &unread) {
        let read = nearest(rest, since, past, shown, &unread);
        return (versions[read].row.clone(), read);
    }
    let unread = RunSet::all(&past.ours[shown + 1..]);
    let read = nearest(seen, since, past, shown, &unread);
    (seen.versions[read].row.clone(), read)
}

/// His text is word for word a version less some whole lines: that one he had read; of several the one that asks least of him,
/// so first one of which he lacks no words of ours that are not in the one that is `shown`. Lines with such words are in it as
/// they stood there, or not at all: so they stay.
fn less_some_lines(seen: &Seen, past: &Past, shown: usize, unread: &RunSet) -> Option<(Vec<Arc<Block>>, usize)> {
    let (head, his) = seen.new.split_first()?;
    if his.iter().all(|b| b.text().trim().is_empty()) {
        return None;
    }
    let is = |a: &Arc<Block>, b: &Arc<Block>| (a.depth, a.text()) == (b.depth, b.text());
    let is_unread = |b: &Arc<Block>| b.letters(0..b.text().len()).into_iter().any(|run| unread.meets(run));
    // from the end, as texts are compared (T7)
    let lacking = |i: usize| {
        let row = &seen.versions[i].row;
        let mut left = his;
        let mut lacking = HashSet::new();
        for (at, block) in row.iter().enumerate().skip(1).rev() {
            match left.split_last() {
                _ if left.len() > at => return None,
                Some((last, before)) if is(last, block) => left = before,
                _ => _ = lacking.insert(at),
            }
        }
        (left.is_empty() && is(head, &row[0])).then_some(lacking)
    };
    let asks = |(i, lacking): &(usize, HashSet<usize>)| {
        let lines = || lacking.iter().map(|at| &seen.versions[*i].row[*at]);
        (lines().any(is_unread), lines().map(|b| b.text().trim().len()).sum::<usize>(), *i)
    };
    let may_be = (shown..seen.versions.len()).filter(|i| is_beside_ours(seen, past, *i));
    let (read, lacking) = may_be.filter_map(|i| Some((i, lacking(i)?))).min_by_key(asks)?;
    let as_shown = |b: &Arc<Block>| seen.versions[shown].row.iter().find(|old| old.id == b.id).cloned();
    let row = seen.versions[read].row.iter().enumerate();
    let row =
        row.filter_map(|(at, b)| if lacking.contains(&at) && is_unread(b) { as_shown(b) } else { Some(b.clone()) });
    Some((row.collect(), read))
}

/// Where one foreign text has replaced another, there was nothing of ours between them, unless the later one lacks some.
fn is_beside_ours(seen: &Seen, past: &Past, i: usize) -> bool {
    let versions = seen.versions;
    let lacks_ours = |next: usize| RunSet::all(&past.ours).meets_any(&past.seen[i].without(&past.seen[next]));
    i == versions.len() - 1 || versions[i].ours || versions[i + 1].ours || lacks_ours(i + 1)
}

/// Of one of the versions after the one that is `shown` he shows all these words of ours, and has each line with nothing but
/// such words, of which there is one, word for word; and he has no word that had gone by then, as an older copy would: the
/// version in which the newest of them came.
fn newest_with_a_line_of_ours(seen: &Seen, past: &Past, shown: usize, unread: &RunSet) -> Option<usize> {
    let his: HashSet<&str> = seen.new[1..].iter().map(|b| b.text()).collect();
    let is_ours = |b: &&Arc<Block>| {
        let line = Line::seen(b);
        line.has_ink() && line.letters.iter().all(|l| l.is_blank() || unread.holds(l.stamp))
    };
    let has_lines = |i: usize| {
        let mut lines = seen.versions[i].row[1..].iter().filter(is_ours).peekable();
        lines.peek().is_some() && lines.all(|b| his.contains(b.text()))
    };
    let still = Shown::of(seen, shown).there;
    let inked = |l: &Letter| !l.is_blank() && still.holds(l.stamp);
    let old: Vec<Letter> = seen.versions[shown].row.iter().flat_map(|b| Line::seen(b).letters).filter(inked).collect();
    let has_gone = |i: usize| old.iter().any(|l| !past.seen[i].holds(l.stamp));
    let shows_all = |i: &usize| has_lines(*i) && !has_gone(*i) && shows(seen, *i, unread) == Some(true);
    let version = (shown + 1..seen.versions.len()).rev().find(shows_all)?;
    let letters: Vec<Letter> =
        seen.versions[version].row.iter().flat_map(|b| Line::seen(b).letters).filter(|l| !l.is_blank()).collect();
    let has_new = |i: &usize| letters.iter().any(|l| past.ours[*i].holds(l.stamp));
    (shown + 1..=version).rev().find(has_new)
}

/// Lines with nothing but words of ours that came since, and of which he shows none.
fn unseen_lines(seen: &Seen, past: &Past, shown: usize) -> HashSet<BlockId> {
    let came = RunSet::all(&past.ours[shown + 1..]);
    let mut unseen = HashSet::new();
    let mut others: HashSet<BlockId> = ids(&seen.versions[shown].row).collect();
    for (i, version) in seen.versions.iter().enumerate().skip(shown + 1) {
        let shows = Shown::of(seen, i);
        for block in &version.row[1..] {
            let line = Line::seen(block);
            if !line.has_ink() {
                unseen.remove(&block.id); // emptied since
                continue;
            }
            let is_new = line.letters.iter().all(|l| l.is_blank() || came.holds(l.stamp));
            if is_new && shows.is_gone(&line) && !shows.is_elsewhere(seen, &line) {
                unseen.insert(block.id);
            } else {
                others.insert(block.id);
            }
        }
    }
    unseen.retain(|b| !others.contains(b));
    unseen
}

/// From before a text that came twice (`meant`; D7) the newest version of ours that his text proves, if it has a word in it
/// that the one that came twice lacked: who has such a word has it from an older copy (T6).
pub(crate) fn older(seen: &Seen, meant: usize) -> Option<usize> {
    if meant == 0 {
        return None;
    }
    let past = Past::of(&seen.versions[..=meant], false);
    let mut ours = (1..meant).rev().filter(|i| seen.versions[*i].ours);
    let read = ours.find(|i| shows(seen, *i, &past.ours[*i]) == Some(true))?;
    let lacked = past.ours[read].without(&past.seen[meant]);
    seen.versions[read]
        .row
        .iter()
        .flat_map(|b| Line::seen(b).letters)
        .any(|l| !l.is_blank() && lacked.holds(l.stamp))
        .then_some(read)
}

/// Each of these words of the version stands in his text, in its place, or he has written beside the block that it is in and
/// put it elsewhere. `None`: the version has none of them.
fn shows(seen: &Seen, version: usize, these: &RunSet) -> Option<bool> {
    let row = &seen.versions[version].row;
    let has_some = |b: &&Arc<Block>| b.letters(0..b.text().len()).into_iter().any(|r| these.meets(r));
    let blocks: Vec<Line> = row.iter().filter(has_some).map(|b| Line::seen(b)).collect();
    let of_these = |line: &Line| -> Vec<Letter> {
        line.letters.iter().filter(|l| these.holds(l.stamp) && !l.is_blank()).copied().collect()
    };
    let blocks: Vec<(&Line, Vec<Letter>)> =
        blocks.iter().map(|b| (b, of_these(b))).filter(|(_, letters)| !letters.is_empty()).collect();
    if blocks.is_empty() {
        return None;
    }
    let his = Shown::of(seen, version);
    let is_there = |letters: &[Letter]| letters.iter().all(|l| his.there.holds(l.stamp));
    Some(blocks.iter().all(|(line, letters)| is_there(letters) || his.is_gone(line) && his.is_elsewhere(seen, line)))
}

/// The letters of a version that stand in his text.
struct Shown {
    there: RunSet,
}

impl Shown {
    fn of(seen: &Seen, version: usize) -> Self {
        let his = adopted(&seen.versions[version].row, seen.new);
        let of = |letters: &mut dyn Iterator<Item = &Letter>| RunSet::of(runs_of(letters.map(|l| l.stamp)));
        // a word he has changed doesn't show what it was
        let changed = of(&mut his.exchanged.iter().flat_map(|e| &e.old));
        Shown { there: of(&mut his.row.iter().flat_map(|l| &l.letters)).without(&changed) }
    }

    /// Another block may have come into its place.
    fn is_gone(&self, line: &Line) -> bool {
        line.letters.iter().all(|l| l.is_blank() || !self.there.holds(l.stamp))
    }

    fn is_elsewhere(&self, seen: &Seen, line: &Line) -> bool {
        let text = line.text();
        seen.new[1..].iter().any(|b| b.text() != text && has_words(b.text(), &text))
    }
}

/// These words, one behind the other.
fn has_words(line: &str, these: &str) -> bool {
    let of = |text: &str| -> Vec<String> {
        page::words(text).into_iter().map(|w| text[w].to_owned()).filter(|w| !w.trim().is_empty()).collect()
    };
    let (line, these) = (of(line), of(these));
    line.windows(these.len().max(1)).any(|part| part == these)
}

/// Of the versions he may have read, the one that is least far from his text with what other programs did since; among equals
/// the oldest. One with a word that he doesn't show is none of them.
fn nearest(seen: &Seen, since: &Since, past: &Past, shown: usize, unread: &RunSet) -> usize {
    let versions = seen.versions;
    let last = versions.len() - 1;
    let is_empty = |v: &Version| v.row.len() == 1 && v.row[0].text().is_empty();
    // an empty one of another program was a file being written, unless there never was another
    let all_empty = versions.iter().all(is_empty);
    let may_be = |i: &usize| {
        let is_shown = !unread.meets_any(&past.seen[*i]) || shows(seen, *i, unread) != Some(false);
        let was_whole = versions[*i].ours || !is_empty(&versions[*i]) || *i == 0 && past.never_was;
        is_beside_ours(seen, past, *i) && is_shown && (all_empty || was_whole)
    };
    let stands = ids(&versions[last].row).collect();
    let cost = |i: &usize| {
        let known: Vec<Arc<Block>> =
            since.known(since.numbers[*i], &versions[*i].row).iter().map(Line::block).collect();
        (distance(&known, seen.new, &stands), *i)
    };
    (shown..=last).filter(may_be).min_by_key(cost).unwrap_or(shown)
}
