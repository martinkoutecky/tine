//! Two texts beside each other, line by line: what stands in both, and what in one of them alone. Whoever shows or counts that
//! asks here, so that the numbers fit what is shown.
use crate::matching::{Difference, common_by, differences};
use acts::{Compared, LinePart};
use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;

/// How a line ends, as another program may write it by the page, is no difference. Blanks at its end are one: in code they can count.
pub fn lines(text: &str) -> impl Iterator<Item = &str> {
    whole_lines(text).map(|line| line.strip_suffix('\r').unwrap_or(line))
}

fn whole_lines(text: &str) -> impl Iterator<Item = &str> {
    let lines = (!text.is_empty()).then(|| text.strip_suffix('\n').unwrap_or(text).split('\n'));
    lines.into_iter().flatten()
}

/// So many lines came and so many went. They may be prints of lines.
pub fn changed<T: Eq + Hash>(then: &[T], now: &[T]) -> (u64, u64) {
    let all = differing(then, now);
    let sum = |of: fn(&Difference) -> usize| all.iter().map(of).sum::<usize>() as u64;
    (sum(|d| d.new.len()), sum(|d| d.old.len()))
}

pub fn beside(then: &str, now: &str) -> Vec<Compared> {
    let is_same = differing(&lines(then).collect::<Vec<_>>(), &lines(now).collect::<Vec<_>>());
    let [then, now] = [then, now].map(|text| whole_lines(text).collect::<Vec<_>>());
    let (mut all, mut at) = (vec![], 0);
    let same = |lines: &[&str]| {
        (!lines.is_empty()).then(|| Compared::Same(lines.iter().map(|line| (*line).to_owned()).collect()))
    };
    for Difference { old, new } in is_same {
        all.extend(same(&then[at..old.start]));
        at = old.end;
        let [then, now] = marked(&then[old], &now[new]);
        all.push(Compared::Other { then, now });
    }
    all.extend(same(&then[at..]));
    all
}

fn differing<T: Eq + Hash>(then: &[T], now: &[T]) -> Vec<Difference> {
    let before = then.iter().zip(now).take_while(|(a, b)| a == b).count();
    let [then, now] = [&then[before..], &now[before..]];
    let behind = then.iter().rev().zip(now.iter().rev()).take_while(|(a, b)| a == b).count();
    let mut all = parting(&then[..then.len() - behind], &now[..now.len() - behind], |_| true);
    let later = |range: &Range<usize>| range.start + before..range.end + before;
    all.iter_mut().for_each(|d| *d = Difference { old: later(&d.old), new: later(&d.new) });
    all
}

fn parting<T: Eq + Hash>(then: &[T], now: &[T], counts: impl Fn(&T) -> bool) -> Vec<Difference> {
    let mut known = HashMap::new();
    let [old, new] = [then, now].map(|row| {
        let number = |thing| {
            let next = known.len() as u32;
            *known.entry(thing).or_insert(next)
        };
        row.iter().map(number).collect::<Vec<u32>>()
    });
    differences(&common_by(&old, &new, |i| counts(&then[i])), old.len(), new.len())
}

/// Lines that went and those that came in their place, each with the words that differ. Where less than half of a line stands on
/// the other side, too, it differs as a whole, and no word is marked.
fn marked(then: &[&str], now: &[&str]) -> [Vec<Vec<LinePart>>; 2] {
    let words = |lines: &[&str]| {
        let of_line = |line: &str| page::words(line).into_iter().map(|w| line[w].to_owned()).collect::<Vec<_>>();
        lines.iter().flat_map(|line| [of_line(line), vec!["\n".to_owned()]].concat()).collect::<Vec<String>>()
    };
    let [then, now] = [words(then), words(now)];
    let (mut went, mut came) = (vec![false; then.len()], vec![false; now.len()]);
    for Difference { old, new } in parting(&then, &now, |word| !word.trim().is_empty()) {
        went[old].fill(true);
        came[new].fill(true);
    }
    [(then, went), (now, came)].map(|(words, is_other)| {
        let mut all = vec![];
        let mut line: Vec<LinePart> = vec![];
        let mut counts = [0; 2];
        for (word, other) in words.into_iter().zip(is_other) {
            if word == "\n" {
                let is_whole = counts[1] > counts[0];
                let text = |line: &[LinePart]| line.iter().map(|part| part.text.as_str()).collect();
                all.push(match std::mem::take(&mut line) {
                    line if is_whole => vec![LinePart { text: text(&line), other: false }],
                    line => line,
                });
                counts = [0; 2];
                continue;
            }
            counts[usize::from(other)] += usize::from(!word.trim().is_empty());
            match line.last_mut().filter(|last| last.other == other) {
                Some(last) => last.text.push_str(&word),
                None => line.push(LinePart { text: word, other }),
            }
        }
        all
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `-` and `+` before a line that went or came, `[` and `]` round the words that differ.
    fn said(then: &str, now: &str) -> String {
        let line = |sign: &str, line: &[LinePart]| {
            let words = line.iter().map(|p| if p.other { format!("[{}]", p.text) } else { p.text.clone() });
            format!("{sign}{}\n", words.collect::<String>())
        };
        let of = |stretch: &Compared| match stretch {
            Compared::Same(lines) => lines.iter().map(|line| format!(" {line}\n")).collect::<String>(),
            Compared::Other { then, now } => {
                then.iter().map(|l| line("-", l)).chain(now.iter().map(|l| line("+", l))).collect()
            }
        };
        let all = beside(then, now);
        let count =
            |sign: &str| all.iter().map(&of).collect::<String>().lines().filter(|l| l.starts_with(sign)).count();
        let prints = |text| lines(text).collect::<Vec<_>>();
        let changed = changed(&prints(then), &prints(now));
        assert_eq!(changed, (count("+") as u64, count("-") as u64), "what is counted is what is shown");
        all.iter().map(of).collect()
    }

    #[test]
    fn lines_that_came_and_went() {
        assert_eq!(said("a\nb\nc\n", "a\nx\nc\nd\n"), " a\n-b\n+x\n c\n+d\n");
        assert_eq!(said("a\nb\n", "b\na\n"), "+b\n a\n-b\n", "one that stands elsewhere went, and came");
        assert_eq!(said("a\r\n\r\nb\r\n", "a\n\nb"), " a\r\n \r\n b\r\n", "nothing that one could see");
        assert_eq!(said("", "a\n"), "+a\n");
        assert_eq!(said("", ""), "");
        assert_eq!(said("a\n\n\nb\n", "a\n\nb\n"), " a\n \n-\n b\n");
    }

    #[test]
    fn the_words_that_differ() {
        assert_eq!(
            said("- call the roofer now\n", "- call the baker now\n"),
            "-- call the [roofer] now\n+- call the [baker] now\n"
        );
        assert_eq!(said("- one two three\n", "- one two three four\n"), "-- one two three\n+- one two three[ four]\n");
        assert_eq!(said("- one \n- b\n", "- one\n- b\n"), "-- one[ ]\n+- one\n - b\n", "a blank alone");
        assert_eq!(said("- all of it\n", "- else here\n"), "-- all of it\n+- else here\n", "nothing in common");
        assert_eq!(said("- kůň skáče\n- b\n", "- kůň stojí\n"), "-- kůň [skáče]\n-- b\n+- kůň [stojí]\n");
    }
}
