//! A search that is kept, for the window that changes it: only the core writes and reads what it is as a query (07, 08).
use crate::window::{from_js, to_js};
use page::{ARRANGES_TODAY, Language, LookChange, Looks, QueryText, SearchFor, Settings, State};
use serde::Serialize;
use wasm_bindgen::prelude::*;

/// The query that asks the same.
#[must_use]
#[wasm_bindgen(js_name = searchText, unchecked_return_type = "{ text: string, language: Language }")]
pub fn search_text(#[wasm_bindgen(unchecked_param_type = "SearchFor")] asks: &JsValue) -> JsValue {
    #[derive(Serialize)]
    struct Asked {
        text: String,
        language: Language,
    }
    let (text, language) = from_js::<SearchFor>(asks).query();
    to_js(&Asked { text, language })
}

/// What this query asks, in plain words if they say it all.
#[must_use]
#[wasm_bindgen(js_name = searchFor, unchecked_return_type = "SearchFor")]
pub fn search_for(text: &str, #[wasm_bindgen(unchecked_param_type = "Language")] language: &JsValue) -> JsValue {
    to_js(&SearchFor::of(text, from_js::<Language>(language)))
}

#[must_use]
#[wasm_bindgen(js_name = looksWith, unchecked_return_type = "Looks")]
pub fn looks_with(
    #[wasm_bindgen(unchecked_param_type = "Looks")] looks: &JsValue,
    of_pages: bool,
    #[wasm_bindgen(unchecked_param_type = "LookChange")] change: &JsValue,
) -> JsValue {
    to_js(&from_js::<Looks>(looks).with(of_pages, &from_js::<LookChange>(change)))
}

/// What shows with today where no page arranges it (06).
#[must_use]
#[wasm_bindgen(js_name = sectionsOfToday, unchecked_return_type = "TodaySection[]")]
pub fn sections_of_today(
    #[wasm_bindgen(unchecked_param_type = "Settings")] settings: &JsValue,
    due: &str,
    overdue: &str,
) -> JsValue {
    to_js(&page::sections_of_today(&from_js::<Settings>(settings), due, overdue))
}

/// The query that finds the pages which arrange it.
#[must_use]
#[wasm_bindgen(js_name = arrangesToday, unchecked_return_type = "QueryText")]
pub fn arranges_today() -> JsValue {
    to_js(&QueryText::alone(ARRANGES_TODAY, Language::Tine))
}

/// The open tasks of the page in view, or only those of them that somebody is at.
#[must_use]
#[wasm_bindgen(js_name = tasksOfPage, unchecked_return_type = "QueryText")]
pub fn tasks_of_page(in_progress: bool) -> JsValue {
    let is_in_progress =
        |state: &State| matches!(state, State::Doing | State::Now | State::Started | State::InProgress);
    let states = State::ALL.iter().filter(|state| state.is_open() && !in_progress || is_in_progress(state));
    let words: Vec<&str> = states.map(|state| state.word()).collect();
    let text = format!("(and (page <% current page %>) (task {}))", words.join(" "));
    to_js(&QueryText::alone(&text, Language::Logseq))
}

/// What is read again of a formula once it stands on its line.
#[must_use]
#[wasm_bindgen(js_name = formulaSource)]
pub fn formula_source(text: &str) -> String {
    page::formula::from_stored(&page::formula::to_stored(text.trim()))
}

/// What a new computed column would be called; nothing if it can't be called so.
#[must_use]
#[wasm_bindgen(js_name = formulaName, unchecked_return_type = "PropertyName | undefined")]
pub fn formula_name(typed: &str) -> Option<String> {
    page::formula::name(typed).map(String::from)
}

/// A text as it stands in a formula.
#[must_use]
#[wasm_bindgen(js_name = formulaLiteral)]
pub fn formula_literal(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}
