//! The window's favorites tests (`src/favorites.test.ts`) run against the
//! store's decision through a recorded hand-off: each config.edn save they make
//! is a question here, with the answer `edit::set_favorites` gives it.

use serde_json::{json, Value};
use tine_config::edit::{check_root, set_favorites, Favorites, FavoritesEdit};
use tine_config::Config;

/// The window tests' config.edn saves (`src/favorites.test.ts`) and this
/// decision's answers to them, as the store gives them: a write is checked
/// whole, and a missing file is read as `{}`. `BLESS_FAVORITES=1` answers the
/// questions the window recorded.
#[test]
fn the_window_tests_get_this_decisions_answers() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/favorites-decisions.json"
    );
    let mut entries: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let values = |value: &Value| -> (Vec<String>, Option<String>) {
        (
            serde_json::from_value(value["names"].clone()).unwrap(),
            value["page"].as_str().map(str::to_string),
        )
    };
    for entry in &mut entries {
        let source = entry["source"].as_str().unwrap();
        let (names, page) = values(entry);
        let expected = (!entry["expected"].is_null()).then(|| values(&entry["expected"]));
        let sent = Favorites {
            names: &names,
            page: page.as_deref(),
        };
        let expected = expected.as_ref().map(|(names, page)| Favorites {
            names,
            page: page.as_deref(),
        });
        let answer = match set_favorites(source, sent, expected) {
            Ok(FavoritesEdit::Write(text)) => match check_root(&text) {
                Ok(()) => {
                    let read = Config::parse(&text);
                    json!({ "write": text, "names": read.favorites, "page": read.favorites_page })
                }
                Err(error) => json!({ "invalid": error.to_string() }),
            },
            Ok(FavoritesEdit::Unchanged) => json!({ "unchanged": true }),
            Ok(FavoritesEdit::Changed { names, page }) => {
                json!({ "changed": { "names": names, "page": page } })
            }
            Err(error) => json!({ "invalid": error.to_string() }),
        };
        if std::env::var_os("BLESS_FAVORITES").is_some() {
            entry["answer"] = answer;
        } else {
            assert_eq!(
                entry["answer"], answer,
                "{source}; BLESS_FAVORITES=1 after changing the decision"
            );
        }
    }
    if std::env::var_os("BLESS_FAVORITES").is_some() {
        std::fs::write(path, serde_json::to_string_pretty(&entries).unwrap() + "\n").unwrap();
    }
}
