use tine_names::Install;
use wasm_bindgen::prelude::*;

/// One bound window's read-only copy of the captured name inputs.
#[wasm_bindgen]
pub struct NameIndex(tine_names::NameIndex);

#[wasm_bindgen]
impl NameIndex {
    #[wasm_bindgen(constructor)]
    pub fn new(binding: u64) -> Self {
        Self(tine_names::NameIndex::new(binding))
    }

    pub fn load(&mut self, snapshot: &str) -> Result<u8, JsValue> {
        let snapshot = serde_json::from_str(snapshot)
            .map_err(|_| JsValue::from_str("invalid name claims snapshot"))?;
        Ok(install_code(self.0.load(snapshot)))
    }

    pub fn apply(&mut self, delta: &str) -> Result<u8, JsValue> {
        let delta = serde_json::from_str(delta)
            .map_err(|_| JsValue::from_str("invalid name claims delta"))?;
        Ok(install_code(self.0.apply(delta)))
    }

    /// The owner's answer to written text as `[identity, existing, path,
    /// title, kind, day]`, no JSON; `undefined` before a snapshot.
    pub fn resolve_written(&self, text: &str) -> Option<js_sys::Array> {
        let answer = self.0.resolve_written(text)?;
        let kind = if answer.kind == tine_names::PageKind::Journal {
            "journal"
        } else {
            "page"
        };
        let day = answer
            .day
            .map_or(JsValue::NULL, |day| JsValue::from_f64(day as f64));
        Some(
            [
                JsValue::from(answer.identity),
                JsValue::from(answer.existing),
                JsValue::from(answer.path.as_str()),
                JsValue::from(answer.title),
                JsValue::from(kind),
                day,
            ]
            .into_iter()
            .collect(),
        )
    }

    pub fn resolve(&self, name: &str, journal: bool) -> Result<String, JsValue> {
        serde_json::to_string(&self.0.resolve(name, journal))
            .map_err(|_| JsValue::from_str("invalid name resolution"))
    }
}

fn install_code(result: Install) -> u8 {
    match result {
        Install::Ignored => 0,
        Install::Applied => 1,
        Install::SnapshotRequired => 2,
    }
}
