//! Finishing a repeating task (06): its dates go on to the next time, it stays open, and its record says when.
use crate::dates::redated;
use crate::{CountedFrom, Day, Kind, Moment, Patch, State, Time, Unit, When, meaning, set_state};
use rules::Block;

/// What finishing the block changes, in order of place, if a date of it repeats: it is `open` again, every such date
/// stands at its next time, and the record has a line more. Words that stand in a date and are not read stay. `None`: none
/// repeats.
pub fn finish_repeat(block: &Block, kind: Kind, open: State, now: Moment) -> Result<Option<Vec<Patch>>, NoNextTime> {
    let said = meaning(block, kind);
    let Some((from, ..)) = said.state else { return Ok(None) };
    let text = block.text();
    // finishing early can leave the next date exactly as written, without a patch
    let mut repeats: Option<Vec<Patch>> = None;
    for date in &said.dates {
        let (Some((_, stamp)), Some((_, when))) = (date.parts_of_date(text), date.as_date()) else { continue };
        match when.again(now) {
            Again::No => {}
            Again::Never => return Err(NoNextTime),
            Again::At(next) => {
                repeats.get_or_insert_default().extend(redated(&text[stamp.clone()], stamp.start, &next));
            }
        }
    }
    let Some(mut patches) = repeats else { return Ok(None) };
    patches.extend(set_state(block, kind, Some(open)));
    let bullet = if kind == Kind::Org { '-' } else { '*' };
    let line = format!(r#"{bullet} State "DONE" from "{}" [{}]"#, from.word(), now.as_said(false));
    patches.extend(crate::patch::record_line(block, kind, &line));
    patches.sort_by_key(|p| p.part.start);
    Ok(Some(patches))
}

/// A date of it repeats, and there is no next one before the year 10000.
#[derive(Debug)]
pub struct NoNextTime;

/// When a date comes round again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Again {
    At(When),
    /// It does not repeat; also if it has hours and no time of day.
    No,
    /// It repeats, and the calendar has no such day any more.
    Never,
}

impl When {
    /// If finished `now`.
    pub fn again(self, now: Moment) -> Again {
        let Some(repeat) = self.repeat.filter(|r| r.unit != Unit::Hour || self.time.is_some()) else {
            return Again::No;
        };
        // where the steps are counted from
        let (day, time) = match (repeat.from, repeat.unit) {
            (CountedFrom::Finished, Unit::Hour) => (now.day, self.time.map(|t| Time { hour: now.hour, ..t })),
            (CountedFrom::Finished, _) => (now.day, self.time),
            _ => (self.day, self.time),
        };
        let every = i64::from(repeat.every) * if repeat.unit == Unit::Week { 7 } else { 1 };
        let every = every * if repeat.unit == Unit::Year { 12 } else { 1 };
        let hour = |time: Option<Time>| i64::from(time.map_or(0, |t| t.hour));
        let months = |day: Day| i64::from(day.year) * 12 + i64::from(day.month);
        // each step counted from the planned day, so that a 31st stays one where the month has it
        let step = |n: i64| -> Option<(Day, Option<Time>)> {
            match repeat.unit {
                Unit::Hour => {
                    let hours = hour(time) + n * every;
                    let time = time.map(|t| Time { hour: hours.rem_euclid(24) as u8, ..t });
                    Some((day.later(hours.div_euclid(24))?, time))
                }
                Unit::Day | Unit::Week => Some((day.later(n * every)?, time)),
                Unit::Month | Unit::Year => Some((day.months_later(n * every)?, time)),
            }
        };
        let is_to_come = |(d, t): (Day, Option<Time>)| match (repeat.unit, t) {
            (Unit::Hour, Some(t)) => (d, t.hour, t.minute) > (now.day, now.hour, now.minute),
            _ => d > now.day,
        };
        let since = match repeat.unit {
            Unit::Hour => now.day.days_since(day) * 24 + i64::from(now.hour) - hour(time),
            Unit::Day | Unit::Week => now.day.days_since(day),
            Unit::Month | Unit::Year => months(now.day) - months(day),
        };
        let next = if repeat.from == CountedFrom::NextToCome {
            // the last one in or before this hour, day or month may be still to come; the one behind it is
            let last = (since.div_euclid(every)).max(1);
            step(last).filter(|at| is_to_come(*at)).or_else(|| step(last + 1).filter(|at| is_to_come(*at)))
        } else {
            step(1)
        };
        next.map_or(Again::Never, |(day, time)| Again::At(When { day, time, ..self }))
    }
}
