//! When a date comes round again (06): the same as step by step, for whatever is written, and at once.
use page::{Again, CountedFrom, Day, Kind, Moment, Repeat, State, Time, Unit, When, finish_repeat};
use rules::{Block, BlockId, Stamp};

fn at(year: u16, month: u8, day: u8, hour: u8, minute: u8) -> Moment {
    Moment { day: Day::new(year, month, day).unwrap(), hour, minute, second: 0 }
}

/// As chapter 06 says it: such a step again and again until it is after today, with hours until it is after now.
fn step_by_step(when: When, repeat: Repeat, now: Moment) -> When {
    let planned = Moment { day: when.day, hour: when.time.unwrap().hour, minute: when.time.unwrap().minute, second: 0 };
    let n = i64::from(repeat.every);
    for i in 1.. {
        let next = match repeat.unit {
            Unit::Hour => planned.later(i * n * 3600).unwrap(),
            Unit::Day => Moment { day: planned.day.plus(i * n), ..planned },
            Unit::Week => Moment { day: planned.day.plus(7 * i * n), ..planned },
            Unit::Month => Moment { day: planned.day.months_later(i * n).unwrap(), ..planned },
            Unit::Year => Moment { day: planned.day.months_later(12 * i * n).unwrap(), ..planned },
        };
        if if repeat.unit == Unit::Hour { next > now } else { next.day > now.day } {
            return When { day: next.day, time: Some(Time { hour: next.hour, minute: next.minute }), ..when };
        }
    }
    unreachable!()
}

#[test]
fn it_is_the_same_as_step_by_step() {
    let mut chance = 7_u64;
    let mut below = |n: u64| {
        chance = chance.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (chance >> 33) % n
    };
    for _ in 0..200_000 {
        let base = Day::new(2023, 11, 1).unwrap();
        let mut moment = |days: u64| Moment {
            day: base.plus(below(days) as i64),
            hour: below(24) as u8,
            minute: [0, 14, 30, 59][below(4) as usize],
            second: 0,
        };
        let (planned, now) = (moment(500), moment(900));
        let unit = [Unit::Hour, Unit::Day, Unit::Week, Unit::Month, Unit::Year][below(5) as usize];
        let repeat = Repeat { from: CountedFrom::NextToCome, every: 1 + below(40) as u32, unit };
        let time = Some(Time { hour: planned.hour, minute: planned.minute });
        let when = When { day: planned.day, time, repeat: Some(repeat) };
        assert_eq!(when.again(now), Again::At(step_by_step(when, repeat, now)), "{when:?} finished {now:?}");
    }
}

/// `TODO water` with this date, finished; `Err`: there is no next time.
fn finished(date: &str, now: Moment) -> Result<Option<String>, ()> {
    let text = format!("TODO water\nSCHEDULED: <{date}>");
    let block = Block::new(BlockId(Stamp::new(1, 1)), 0, text.clone(), Stamp::new(1, 2));
    let patches = finish_repeat(&block, Kind::Markdown, State::Todo, now).map_err(|_| ())?;
    Ok(patches.map(|patches| {
        let new = patches.into_iter().rev().fold(text, |mut text, p| {
            text.replace_range(p.part, &p.text);
            text
        });
        new.lines().nth(1).unwrap().to_owned()
    }))
}

#[test]
fn no_number_of_steps_is_too_many() {
    let now = at(2026, 12, 31, 14, 30);
    let is =
        |date: &str, next: &str| assert_eq!(finished(date, now), Ok(Some(format!("SCHEDULED: <{next}>"))), "{date}");
    is("1890-01-01 Wed 09:00 ++1h", "2026-12-31 Thu 15:00 ++1h");
    is("0100-01-01 Fri ++1d", "2027-01-01 Fri ++1d");
    is("2026-12-01 Tue 08:00 +70000h", "2034-11-26 Sun 00:00 +70000h");
}

/// It would be closed for good, and nobody would know.
#[test]
fn where_no_day_comes_any_more_it_is_said() {
    let now = at(2026, 12, 31, 14, 30);
    for date in ["2026-12-01 Tue +9000y", "2026-12-01 Tue .+3000000d", "2026-12-01 Tue ++99999999999999999999d"] {
        assert_eq!(finished(date, now), Err(()), "{date}");
    }
    assert_eq!(finished("2026-12-01 Tue", now), Ok(None));
}
