//! For the lists the window makes itself: whether two names are one, and whether a text fits what was typed, as the core has it.
use crate::window::from_js;
use page::{Fit, fit, fold};
use wasm_bindgen::prelude::*;

/// Two spellings of which this is the same are one name. Of an alias, or of a day written in another way, only the core knows.
#[must_use]
#[wasm_bindgen(js_name = nameKey)]
pub fn name_key(#[wasm_bindgen(unchecked_param_type = "PageName")] name: &str) -> String {
    page::name_key(name)
}

/// Of what was typed, or of what a link in the page says.
#[must_use]
#[wasm_bindgen(js_name = pageName, unchecked_return_type = "PageName")]
pub fn page_name(typed: &str) -> String {
    typed.trim().to_owned()
}

/// As it is shown.
#[must_use]
#[wasm_bindgen]
pub fn said(#[wasm_bindgen(unchecked_param_type = "PageName | PropertyName")] name: &str) -> String {
    name.to_owned()
}

/// Does it begin with what was typed, or one of its parts after a slash (Q44)?
#[must_use]
#[wasm_bindgen]
pub fn begins(text: &str, typed: &str) -> bool {
    matches!(fit(&fold(text.trim(), false), &fold(typed.trim(), false)), Some(Fit::Is | Fit::Begins | Fit::PartBegins))
}

/// Does a name have in it what was typed? As the core's `Names` has it, but that accents never count.
#[must_use]
#[wasm_bindgen]
pub fn fits(name: &str, typed: &str) -> bool {
    fit(&fold(name.trim(), false), &fold(typed.trim(), false)).is_some()
}

/// What was typed, as the name of a property: it is one with every other spelling of it.
#[must_use]
#[wasm_bindgen(js_name = propertyName, unchecked_return_type = "PropertyName")]
pub fn property_name(name: &str) -> String {
    page::PropertyName::of(name).as_page().to_owned()
}

/// For lists of the window's own. Do all the words that were typed stand in it, as parts of words?
#[must_use]
#[wasm_bindgen]
pub fn holds(text: &str, typed: &str) -> bool {
    let text = fold(text, false);
    typed.split_whitespace().all(|word| fit(&text, &fold(word, false)).is_some())
}

/// What a day is called as a page, by a pattern of the settings file.
#[must_use]
#[wasm_bindgen(js_name = dayTitle)]
pub fn day_title(#[wasm_bindgen(unchecked_param_type = "Day")] day: &JsValue, pattern: &str) -> String {
    from_js::<page::Day>(day).as_said(pattern)
}
