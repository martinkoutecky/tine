//! `dates/`.

use super::{ask, Subject};
use crate::fixtures::{self, Get};
use crate::report::Report;

pub fn run(s: &mut dyn Subject, report: &mut Report) {
    for row in fixtures::json("dates/journal-title-formats.json").as_array().unwrap() {
        let format = row.s("format");
        for (day, title) in row["titles"].as_object().unwrap() {
            let wanted = title.as_str().unwrap().to_string();
            ask(report, format!("dates/title/{format}/{day}"), "journal_title", wanted, || {
                s.journal_title(format, day)
            });
        }
    }
    for (n, ordinal) in fixtures::json("dates/ordinals.json").as_object().unwrap() {
        let day = format!("2026-01-{n:0>2}");
        let wanted = format!("{} Jan 2026", ordinal.as_str().unwrap());
        ask(report, format!("dates/ordinal/{n}"), "journal_title", wanted, || s.journal_title("do MMM yyyy", &day));
    }
    for row in fixtures::json("dates/link-to-day.json").as_array().unwrap() {
        let (format, link) = (row.s("title_format"), row.s("link"));
        let wanted = row["day"].as_str().map(String::from);
        ask(report, format!("dates/link/{format}/{link}"), "day_of_link", wanted, || s.day_of_link(format, link));
    }
    for row in fixtures::json("dates/unusable-title-formats.json").as_array().unwrap() {
        let format = row.s("format");
        let wanted = row.s("used_instead").to_string();
        ask(report, format!("dates/unusable-format/{format:?}"), "title_format_used", wanted, || {
            s.title_format_used(format)
        });
    }
    for (i, row) in fixtures::json("dates/repeaters.json").as_array().unwrap().iter().enumerate() {
        let before = row.s("before");
        let wanted = (row.s("after").to_string(), row["record"].as_str().map(String::from));
        let date = before.lines().nth(1).unwrap_or("");
        ask(report, format!("dates/repeat/{}-{date}", i + 1), "repeat", wanted, || {
            s.repeat(row.s("workflow"), row.s("local_time"), row.s("action"), before)
        });
    }
    let days = fixtures::json("dates/relative-days.json");
    for (key, input) in [("in_between", false), ("in_inputs", true)] {
        for (text, day) in days[key].as_object().unwrap() {
            let wanted = day.as_str().unwrap().to_string();
            ask(report, format!("dates/relative/{key}/{text}"), "relative_day", wanted, || {
                s.relative_day(days.s("today"), text, input)
            });
        }
    }
}
