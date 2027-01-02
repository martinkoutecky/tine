//! The days that a number `yyyymmdd` stands for, also where no calendar has such a day: it is compared as a number.
use super::clauses::Op;
use page::Day;

/// No day is between these two.
const NONE: (Day, Day) = (Day::MAX, Day::MIN);

/// The first and the last day of which `yyyymmdd op n` is true. `Op::Ne` is taken as `Op::Eq`: the caller turns it round.
pub(super) fn days(op: Op, n: i64) -> (Day, Day) {
    let from = |n| first_from(n).map_or(NONE, |day| (day, Day::MAX));
    let to = |n| last_to(n).map_or(NONE, |day| (Day::MIN, day));
    match op {
        Op::Ge => from(n),
        Op::Gt => from(n.saturating_add(1)),
        Op::Le => to(n),
        Op::Lt => to(n.saturating_sub(1)),
        Op::Eq | Op::Ne => (from(n).0, to(n).1),
    }
}

/// Year, month and day of the number, as they stand there.
fn read(n: i64) -> (i64, i64, i64) {
    (n / 10_000, n / 100 % 100, n % 100)
}

fn day(year: i64, month: i64, day: i64) -> Option<Day> {
    Day::new(u16::try_from(year).ok()?, u8::try_from(month).ok()?, u8::try_from(day).ok()?)
}

/// The first day whose number is `n` or more.
fn first_from(n: i64) -> Option<Day> {
    let (year, month, of_month) = read(n.max(101));
    if year > i64::from(Day::MAX.year) {
        None
    } else if month == 0 {
        day(year, 1, 1)
    } else if month > 12 {
        day(year + 1, 1, 1).filter(|d| d.year <= Day::MAX.year)
    } else if let Some(found) = day(year, month, of_month.max(1)) {
        Some(found)
    } else {
        // behind the end of the month
        let next = if month == 12 { day(year + 1, 1, 1) } else { day(year, month + 1, 1) };
        next.filter(|d| d.year <= Day::MAX.year)
    }
}

/// The last day whose number is `n` or less.
fn last_to(n: i64) -> Option<Day> {
    if n < 101 {
        return None;
    }
    let (year, month, of_month) = read(n);
    if year > i64::from(Day::MAX.year) {
        Some(Day::MAX)
    } else if month > 12 {
        day(year, 12, 31)
    } else if month == 0 {
        day(year - 1, 12, 31)
    } else if of_month == 0 {
        if month == 1 { day(year - 1, 12, 31) } else { last_to(year * 10_000 + (month - 1) * 100 + 31) }
    } else {
        (1..=of_month.min(31)).rev().find_map(|d| day(year, month, d))
    }
}
