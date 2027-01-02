//! What the worker calls (ui/src/channel/live/worker.ts).
use crate::{Reader, Said, as_json};
use facts::Clock;
use js_sys::Date;
use page::{Day, Moment};
use serde::Deserialize;
use serde::de::IgnoredAny;
use wasm_bindgen::prelude::*;

/// A window says much that is for a program with the notes at hand.
#[derive(Deserialize)]
#[serde(untagged)]
enum Heard {
    Known(Said),
    Other(IgnoredAny),
}

#[wasm_bindgen]
pub struct Worker(Reader);

#[wasm_bindgen]
impl Worker {
    /// Fails if this is no material, as if a host has cut it off.
    #[wasm_bindgen(constructor)]
    pub fn new(material: &str) -> Result<Worker, String> {
        let material = serde_json::from_str(material).map_err(|why| why.to_string())?;
        Ok(Worker(Reader::new(material, clock)))
    }
    pub fn hello(&self) -> String {
        as_json(&self.0.hello())
    }
    /// Messages as the window has them, and a list of those for it.
    pub fn said(&mut self, messages: &str) -> String {
        let heard: Vec<Heard> = serde_json::from_str(messages).unwrap_or_default();
        let said =
            heard.into_iter().filter_map(|one| if let Heard::Known(said) = one { Some(said) } else { None }).collect();
        let mut tells = vec![];
        self.0.hear(said, &mut |one| tells.push(one));
        as_json(&tells)
    }
}

fn clock() -> Clock {
    let now = Date::new_0();
    let day = Day::new(now.get_full_year() as u16, now.get_month() as u8 + 1, now.get_date() as u8);
    let (hour, minute, second) = (now.get_hours() as u8, now.get_minutes() as u8, now.get_seconds() as u8);
    Clock { now: Moment { day: day.expect("the browser knows the day"), hour, minute, second }, since_1970 }
}

fn since_1970(at: Moment) -> i64 {
    let Moment { day, hour, minute, second } = at;
    let (year, month, date) = (u32::from(day.year), i32::from(day.month) - 1, i32::from(day.day));
    let (hour, minute, second) = (i32::from(hour), i32::from(minute), i32::from(second));
    Date::new_with_year_month_day_hr_min_sec(year, month, date, hour, minute, second).get_time() as i64
}
