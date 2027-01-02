//! The `id::` of a block for the window, which can make none itself.
use page::GivenId;
use wasm_bindgen::prelude::*;

/// Of what stands in the page, or of a new one.
#[must_use]
#[wasm_bindgen(js_name = givenId, unchecked_return_type = "GivenId")]
pub fn given_id(said: &str) -> String {
    GivenId::of(said).as_written().to_owned()
}

/// As it is written in a file.
#[must_use]
#[wasm_bindgen(js_name = idAsWritten)]
pub fn id_as_written(#[wasm_bindgen(unchecked_param_type = "GivenId")] id: &str) -> String {
    id.to_owned()
}
