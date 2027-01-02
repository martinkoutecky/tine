//! What goes off the page, or does not get onto it (D8).
use crate::Seen;
use crate::join::Goal;
use crate::line::{Letter, Line};
use crate::read::Reading;
use crate::runs::RunSet;
use page::words;
use rules::Stamp;
use std::cell::LazyCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// One text for each block that loses some: whole words, also if only a letter goes.
///
/// What another program brought counts only if nothing is left of the line, and he lacks something of ours that is in the file,
/// too: else it is a program that takes away or changes what it has written itself.
pub(crate) fn kept(seen: &Seen, reading: &Reading, goals: &[Goal], files: u32) -> Vec<String> {
    let old = seen.versions.iter().filter(|v| v.age >= seen.young);
    let old = old.fold(RunSet::default(), |all, v| all.with(&RunSet::seen_in(&v.row)));
    let letters = goals.iter().filter(|g| g.is_here).flat_map(|g| &g.line.letters);
    let stay: HashSet<Stamp> = letters.filter(|l| l.stands).map(|l| l.stamp).collect();
    let goes = |l: &Letter| !l.is_blank() && !stay.contains(&l.stamp) && !old.holds(l.stamp);
    let mut before = RunSet::default();
    let mut of_others = RunSet::default();
    for version in seen.versions {
        let row = RunSet::seen_in(&version.row);
        if !version.ours {
            of_others = of_others.with(&row.without(&before));
        }
        before = before.with(&row);
    }
    let lacks_ours = !reading.unread.is_empty();
    let is_ours = |l: &Letter| l.stamp.writer() != files || !of_others.holds(l.stamp);
    let of_files = LazyCell::new(|| {
        let rows = seen.versions.iter().filter(|v| !v.ours).flat_map(|v| &v.row);
        rows.flat_map(|b| words_of(b.text())).collect::<HashSet<String>>()
    });
    // another program may have put it elsewhere since, and brought it with that
    let typed = LazyCell::new(|| {
        let mut typed = HashSet::new();
        let gone = seen.page.row().iter().filter(|b| !b.is_here());
        for block in seen.versions.iter().filter(|v| v.ours).flat_map(|v| &v.row).chain(gone) {
            let is_ours = |r: rules::Run| r.first.writer() != files && !old.meets(r);
            let words = words(block.text()).into_iter().filter(|w| block.letters(w.clone()).into_iter().any(is_ours));
            typed.extend(words.map(|w| &block.text()[w]).filter(|w| !w.trim().is_empty()));
        }
        typed
    });
    // if it goes though his file has it, he had read another version than it seems
    let in_file: HashSet<String> = seen.new.iter().flat_map(|b| words_of(b.text())).collect();
    let stand: HashSet<String> = goals.iter().filter(|g| g.is_here).flat_map(|g| words_of(&g.line.text())).collect();
    let here = seen.page.row().iter().filter(|b| b.is_here());
    let of_block = |block: &std::sync::Arc<rules::Block>| {
        let line = crate::line::Line::seen(block);
        let pieces = words(block.text());
        let is_line_lost =
            lacks_ours && line.letters.iter().all(|l| l.is_blank() || l.stamp.writer() != files || goes(l));
        let is_loss = |l: &Letter| is_line_lost || is_ours(l);
        let is_lost = |p: &Range<usize>| {
            let letters = &line.letters[p.clone()];
            let mut gone = letters.iter().filter(|l| goes(l)).peekable();
            // one of which we have only taken letters away is ours, too
            let word = &block.text()[p.clone()];
            gone.peek().is_some()
                && (gone.any(is_loss) || !of_files.contains(word) || in_file.contains(word) || typed.contains(word))
        };
        let lost: Vec<bool> = pieces.iter().map(is_lost).collect();
        // all of it may stand there in letters of his
        if pieces.iter().zip(&lost).all(|(p, lost)| !lost || stand.contains(&block.text()[p.clone()])) {
            return String::new();
        }
        // what stands between two lost words goes along; between others a blank is enough
        let mut text = String::new();
        let mut last: Option<usize> = None;
        for (i, piece) in pieces.iter().enumerate().filter(|(i, _)| lost[*i]) {
            match last {
                Some(l) if i <= l + 2 => text.push_str(&block.text()[pieces[l].end..piece.start]),
                Some(_) => text.push(' '),
                None => {}
            }
            text.push_str(&block.text()[piece.clone()]);
            last = Some(i);
        }
        text
    };
    here.map(of_block).filter(|t| !t.is_empty()).collect()
}

fn words_of(text: &str) -> Vec<String> {
    words(text).into_iter().map(|w| text[w].to_owned()).collect()
}

/// The lines of his text that a version from before has, too, and of which something is missing on the page by a change of
/// ours that was in the file.
pub(crate) fn old(seen: &Seen, his: &[Line], goals: &[Goal]) -> Vec<String> {
    let here = || goals.iter().filter(|g| g.is_here);
    let stand: HashSet<Stamp> = here().flat_map(|g| &g.line.letters).filter(|l| l.stands).map(|l| l.stamp).collect();
    let in_file = RunSet::seen_in(&seen.versions.last().expect("there is one").row);
    let before: HashSet<&str> = seen.versions.iter().flat_map(|v| &v.row).map(|b| b.text()).collect();
    let mut texts: HashMap<String, usize> = HashMap::new();
    here().for_each(|g| *texts.entry(g.line.text()).or_default() += 1);
    // his words may stand there in letters of ours, with more of ours beside them
    let rows: Vec<Vec<String>> = here().map(|g| words_of(&g.line.text())).collect();
    let is_within = |text: &str| {
        let line = words_of(text);
        rows.iter().any(|row| row.windows(line.len().max(1)).any(|part| part == line))
    };
    let mut is_there = |text: &String| match texts.get_mut(text) {
        Some(n) if *n > 0 => {
            *n -= 1;
            true
        }
        _ => is_within(text),
    };
    let lacks = |l: &Letter| !l.is_blank() && !stand.contains(&l.stamp) && !in_file.holds(l.stamp);
    let lines = his.iter().map(|l| (l, l.text())).filter(|(_, text)| !is_there(text));
    let is_old = |l: &Line, text: &str| before.contains(text) && l.letters.iter().any(lacks);
    lines.filter(|(l, text)| is_old(l, text)).map(|(_, text)| text).collect()
}
