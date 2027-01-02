//! Of the store only `outside`; no bags; no wish in answer to an accepted edit.
use serde_json::{Value as V, from_str}; //~ bag
use store::outside;
use store::open; //~ direction

struct Setting {
    name: String,
}

fn read(text: &str) -> Setting {
    let anything: V = from_str(text).unwrap();
    let more = serde_json::json!({}); //~ bag
    let setting: Setting = from_str(text).unwrap();
    outside::save_as();
    store::outside::save_as();
    setting
}

fn hear(event: authority::Event, authority: &Authority) {
    match event {
        Event::Accepted { revision } => authority.submit(revision), //~ reaction
        Event::Question { step } => authority.submit(step),
    }
    if let Event::Accepted { revision } = event {
        tell_plugins(authority); //~ reaction
        println!("{revision}");
    }
    while let Some(Event::Accepted { .. }) = next() {
        print();
    }
}

fn tell_plugins(authority: &Authority) {
    print();
    authority.ask_for("tidy up");
}

fn print() {
    let raw = String::new();
    from_str(&raw)
}
