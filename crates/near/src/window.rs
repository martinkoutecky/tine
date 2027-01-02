use crate::Near;
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

/// `Near` for TypeScript. Everything goes over as JSON; see `Near` for what the calls mean.
#[wasm_bindgen]
pub struct Window(Near);

pub(crate) fn from_js<T: DeserializeOwned>(value: &JsValue) -> T {
    let text = js_sys::JSON::stringify(value).ok().and_then(|t| t.as_string()).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_else(|e| wasm_bindgen::throw_str(&e.to_string()))
}

pub(crate) fn to_js<T: Serialize>(value: &T) -> JsValue {
    let text = serde_json::to_string(value).unwrap_or_else(|e| wasm_bindgen::throw_str(&e.to_string()));
    js_sys::JSON::parse(&text).unwrap_or(JsValue::NULL)
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console)]
    fn error(text: &str);
}

#[wasm_bindgen]
impl Window {
    #[wasm_bindgen(constructor)]
    pub fn new(#[wasm_bindgen(unchecked_param_type = "Hello")] hello: &JsValue) -> Self {
        // else the page hears only "unreachable", and nobody where. What it says of it may hold the user's words, so only the
        // place goes on from the page (ui/src/surface/fallen.ts)
        std::panic::set_hook(Box::new(|fell| {
            error(&format!("near fell: {fell}"));
            let at = fell.location().map(|at| format!("{}:{}", at.file(), at.line())).unwrap_or_default();
            let _ = js_sys::Reflect::set(&js_sys::global(), &"nearFell".into(), &at.into());
        }));
        Window(Near::new(from_js(hello)))
    }

    #[wasm_bindgen]
    pub fn show(&mut self, #[wasm_bindgen(unchecked_param_type = "PageId")] page: f64) -> u32 {
        self.0.show(from_js(&page.into()))
    }
    #[wasm_bindgen]
    pub fn show_block(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "PageId")] page: f64,
        #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64,
    ) -> u32 {
        self.0.show_block(from_js(&page.into()), from_js(&block.into()))
    }
    /// Only the words of this block, to write in a cell of a table.
    pub fn show_words(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "PageId")] page: f64,
        #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64,
    ) -> u32 {
        self.0.show_words(from_js(&page.into()), from_js(&block.into()))
    }
    pub fn show_as_there(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "PageId")] page: f64,
        #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64,
    ) -> u32 {
        self.0.show_as_there(from_js(&page.into()), from_js(&block.into()))
    }
    #[wasm_bindgen(unchecked_return_type = "Shown")]
    pub fn put_under(
        &mut self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64,
        parts: Option<Vec<u32>>,
    ) -> JsValue {
        to_js(&self.0.put_under(section, from_js(&block.into()), parts.as_deref()))
    }
    #[wasm_bindgen(unchecked_return_type = "QueryRow[]")]
    pub fn queries(&self, section: u32) -> JsValue {
        to_js(&self.0.queries(section))
    }
    #[wasm_bindgen(unchecked_return_type = "Grid[]")]
    pub fn grids(&self, section: u32) -> JsValue {
        to_js(&self.0.grids(section))
    }
    #[wasm_bindgen(unchecked_return_type = "Matches")]
    pub fn find(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "readonly number[]")] sections: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "Sought")] sought: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "Caret | null")] from: &JsValue,
    ) -> JsValue {
        to_js(&self.0.find(&from_js::<Vec<_>>(sections), &from_js(sought), from_js(from)))
    }
    #[wasm_bindgen(unchecked_return_type = "Shown")]
    pub fn show_for_find(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "readonly Holding[]")] rows: &JsValue,
        with_all: bool,
        instead: bool,
    ) -> JsValue {
        to_js(&self.0.show_for_find(&from_js::<Vec<_>>(rows), with_all, instead))
    }
    #[wasm_bindgen(unchecked_return_type = "Shown")]
    pub fn end_find(&mut self, #[wasm_bindgen(unchecked_param_type = "Holding | null")] stopped: &JsValue) -> JsValue {
        to_js(&self.0.end_find(from_js(stopped)))
    }
    #[wasm_bindgen(unchecked_return_type = "What | null")]
    pub fn replacing(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "readonly Match[]")] places: &JsValue,
        text: &str,
    ) -> JsValue {
        to_js(&self.0.replacing(&from_js::<Vec<_>>(places), text))
    }
    #[wasm_bindgen]
    pub fn show_sought(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "PageId")] page: f64,
        nth: usize,
        #[wasm_bindgen(unchecked_param_type = "Print")] print: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "GivenId | null")] id: &JsValue,
    ) -> u32 {
        self.0.show_sought(from_js(&page.into()), nth, from_js(print), from_js(id))
    }
    #[wasm_bindgen(unchecked_return_type = "Waypoint[]")]
    pub fn way(
        &self,
        section: u32,
        #[wasm_bindgen(unchecked_optional_param_type = "BlockId")] block: Option<f64>,
    ) -> JsValue {
        to_js(&self.0.way(section, block.map(|b| from_js(&b.into()))))
    }
    pub fn hide(&mut self, section: u32) {
        self.0.hide(section);
    }
    pub fn hide_all(&mut self, sections: &[u32]) {
        self.0.hide_all(sections);
    }
    #[wasm_bindgen(unchecked_return_type = "PageId[]")]
    pub fn follows(&mut self) -> JsValue {
        to_js(&self.0.follows())
    }

    /// Takes the JSON as it came over the channel: a page can be large.
    #[wasm_bindgen(unchecked_return_type = "Shown")]
    pub fn hear(&mut self, news: &str) -> JsValue {
        let news = serde_json::from_str(news).unwrap_or_else(|e| wasm_bindgen::throw_str(&e.to_string()));
        to_js(&self.0.hear(news))
    }

    #[wasm_bindgen(unchecked_return_type = "Shown")]
    pub fn answers_stand(&mut self) -> JsValue {
        to_js(&self.0.answers_stand())
    }

    #[wasm_bindgen(unchecked_return_type = "Done")]
    pub fn typed(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "Caret")] at: &JsValue,
        to: usize,
        text: &str,
        composition: Option<u32>,
        pressed: u32,
        #[wasm_bindgen(unchecked_param_type = "Moment")] now: &JsValue,
    ) -> JsValue {
        to_js(&self.0.typed(from_js(at), to, text, composition, pressed, from_js(now)))
    }
    #[wasm_bindgen(unchecked_return_type = "Done")]
    pub fn reads(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "Caret")] row: &JsValue,
        text: &str,
        composition: Option<u32>,
        pressed: u32,
        #[wasm_bindgen(unchecked_param_type = "Moment")] now: &JsValue,
    ) -> JsValue {
        to_js(&self.0.reads(from_js(row), text, composition, pressed, from_js(now)))
    }
    #[wasm_bindgen(unchecked_return_type = "Done")]
    pub fn wish(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "What")] what: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "Expects")] expects: &JsValue,
        section: Option<u32>,
        #[wasm_bindgen(unchecked_param_type = "BlockId[]")] selected: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "Moment")] now: &JsValue,
    ) -> JsValue {
        to_js(&self.0.wish(from_js(what), from_js(expects), section, &from_js::<Vec<_>>(selected), from_js(now)))
    }
    #[wasm_bindgen(unchecked_return_type = "Done")]
    pub fn go(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "Caret | null")] to: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "Moment")] now: &JsValue,
    ) -> JsValue {
        to_js(&self.0.go(from_js(to), from_js(now)))
    }

    #[wasm_bindgen(unchecked_return_type = "Done")]
    pub fn select(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "Caret")] to: &JsValue,
        anchor: usize,
        #[wasm_bindgen(unchecked_param_type = "Moment")] now: &JsValue,
    ) -> JsValue {
        to_js(&self.0.select(from_js(to), anchor, from_js(now)))
    }
    #[wasm_bindgen(unchecked_return_type = "Stamped | null")]
    pub fn stamped(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Caret")] at: &JsValue,
        anchor: Option<usize>,
    ) -> JsValue {
        to_js(&self.0.stamped(from_js(at), anchor))
    }
    #[wasm_bindgen(unchecked_return_type = "Done | null")]
    pub fn go_to(
        &mut self,
        section: Option<u32>,
        #[wasm_bindgen(unchecked_param_type = "Stamped")] place: &JsValue,
        in_turn: bool,
        #[wasm_bindgen(unchecked_param_type = "Moment")] now: &JsValue,
    ) -> JsValue {
        to_js(&self.0.go_to(section, &from_js(place), in_turn, from_js(now)))
    }
    #[wasm_bindgen(unchecked_return_type = "Caret | null")]
    pub fn place_of(&mut self, #[wasm_bindgen(unchecked_param_type = "Stamped")] place: &JsValue) -> JsValue {
        to_js(&self.0.place_of(&from_js(place)))
    }
    pub fn waits(&self) -> bool {
        self.0.waits()
    }
    #[wasm_bindgen(unchecked_return_type = "Shown")]
    pub fn waits_no_longer(&mut self) -> JsValue {
        to_js(&self.0.waits_no_longer())
    }
    #[wasm_bindgen(unchecked_return_type = "Done")]
    pub fn enter(
        &mut self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64,
        #[wasm_bindgen(unchecked_param_type = "Moment")] now: &JsValue,
    ) -> JsValue {
        to_js(&self.0.enter(section, from_js(&block.into()), from_js(now)))
    }
    #[wasm_bindgen(unchecked_return_type = "Done")]
    pub fn write_at_end(
        &mut self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "Moment")] now: &JsValue,
    ) -> JsValue {
        to_js(&self.0.write_at_end(section, from_js(now)))
    }
    #[wasm_bindgen(unchecked_return_type = "BlockId | null")]
    pub fn row_for(&self, section: u32, #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64) -> JsValue {
        to_js(&self.0.row_for(section, from_js(&block.into())))
    }

    #[wasm_bindgen(unchecked_return_type = "Done")]
    pub fn fold_here(
        &mut self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "BlockId[]")] shut: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "BlockId[]")] open: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "Moment")] now: &JsValue,
    ) -> JsValue {
        to_js(&self.0.fold_here(section, &from_js::<Vec<_>>(shut), &from_js::<Vec<_>>(open), from_js(now)))
    }
    #[wasm_bindgen(unchecked_return_type = "What | null")]
    pub fn folding(
        &self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "BlockId[]")] blocks: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "Folding")] how: &JsValue,
        shuts_root: bool,
    ) -> JsValue {
        to_js(&self.0.folding(section, &from_js::<Vec<_>>(blocks), from_js(how), shuts_root))
    }
    #[wasm_bindgen(unchecked_return_type = "Shown")]
    pub fn open_levels(&mut self, section: u32, levels: Option<u16>) -> JsValue {
        to_js(&self.0.open_levels(section, levels))
    }
    #[wasm_bindgen(unchecked_return_type = "Shown")]
    pub fn leave_out(
        &mut self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "readonly BlockId[]")] blocks: &JsValue,
    ) -> JsValue {
        to_js(&self.0.leave_out(section, &from_js::<Vec<_>>(blocks)))
    }
    #[wasm_bindgen(unchecked_return_type = "Shown")]
    pub fn widen(&mut self, section: u32, #[wasm_bindgen(unchecked_param_type = "BlockId")] root: f64) -> JsValue {
        to_js(&self.0.widen(section, from_js(&root.into())))
    }
    #[wasm_bindgen(unchecked_return_type = "Embed[]")]
    pub fn embeds(&self) -> JsValue {
        to_js(&self.0.embeds())
    }
    #[wasm_bindgen(unchecked_return_type = "Source[]")]
    pub fn sought(&mut self) -> JsValue {
        to_js(&self.0.sought())
    }
    #[wasm_bindgen(unchecked_return_type = "Done")]
    pub fn open_embed(
        &mut self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64,
        #[wasm_bindgen(unchecked_param_type = "Moment")] now: &JsValue,
    ) -> JsValue {
        to_js(&self.0.open_embed(section, from_js(&block.into()), from_js(now)))
    }
    #[wasm_bindgen]
    pub fn hold(&mut self, section: u32, #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64) {
        self.0.hold(section, from_js(&block.into()));
    }
    #[wasm_bindgen(unchecked_return_type = "Shown")]
    pub fn release(&mut self) -> JsValue {
        to_js(&self.0.release())
    }

    #[wasm_bindgen(unchecked_return_type = "Row[]")]
    pub fn rows(&self, section: u32) -> JsValue {
        to_js(&self.0.rows(section))
    }
    #[wasm_bindgen(unchecked_return_type = "Mark[]")]
    pub fn marks(&self, section: u32, #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64) -> JsValue {
        to_js(&self.0.marks(section, from_js(&block.into())))
    }
    #[wasm_bindgen(unchecked_return_type = "Direction | null")]
    pub fn direction(&self, section: u32, #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64) -> JsValue {
        to_js(&self.0.direction(section, from_js(&block.into())))
    }
    #[wasm_bindgen(unchecked_return_type = "Slot[]")]
    pub fn slots(&self, section: u32, #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64) -> JsValue {
        to_js(&self.0.slots(section, from_js(&block.into())))
    }
    #[wasm_bindgen(unchecked_return_type = "SectionPage | null")]
    pub fn page(&self, section: u32) -> JsValue {
        to_js(&self.0.page(section))
    }
    #[wasm_bindgen(unchecked_return_type = "Search")]
    pub fn search_renamed(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Search")] search: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "PageName")] old: &str,
        #[wasm_bindgen(unchecked_param_type = "PageName")] new: &str,
    ) -> JsValue {
        to_js(&self.0.search_renamed(&from_js(search), old, new))
    }
    #[wasm_bindgen(unchecked_return_type = "Day | null")]
    pub fn day_named(&self, #[wasm_bindgen(unchecked_param_type = "PageName")] name: &str) -> JsValue {
        to_js(&self.0.day_named(name))
    }
    #[wasm_bindgen(unchecked_return_type = "Waiting[]")]
    pub fn waiting(&self) -> JsValue {
        to_js(&self.0.waiting())
    }
    #[wasm_bindgen(unchecked_return_type = "Seen[]")]
    pub fn seen(&self, section: u32, #[wasm_bindgen(unchecked_param_type = "BlockId[]")] blocks: &JsValue) -> JsValue {
        to_js(&self.0.seen(section, &from_js::<Vec<_>>(blocks)))
    }
    #[wasm_bindgen(unchecked_return_type = "Children[]")]
    pub fn children(
        &self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "BlockId[]")] blocks: &JsValue,
    ) -> JsValue {
        to_js(&self.0.children(section, &from_js::<Vec<_>>(blocks)))
    }
    #[wasm_bindgen(unchecked_return_type = "BlockId[]")]
    pub fn signed(
        &self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "BlockId[]")] blocks: &JsValue,
    ) -> JsValue {
        to_js(&self.0.signed(section, &from_js::<Vec<_>>(blocks)))
    }
    #[wasm_bindgen(unchecked_return_type = "Part | null")]
    pub fn part(&self, #[wasm_bindgen(unchecked_param_type = "Caret")] at: &JsValue, to: usize) -> JsValue {
        to_js(&self.0.part(from_js(at), to))
    }
    #[wasm_bindgen(unchecked_return_type = "[Caret, number] | null")]
    pub fn stands(&self, section: u32, #[wasm_bindgen(unchecked_param_type = "Letters")] letters: &JsValue) -> JsValue {
        to_js(&self.0.stands(section, &from_js(letters)))
    }
    #[wasm_bindgen(unchecked_return_type = "Begun | null")]
    pub fn begun(&self, by_command: bool) -> JsValue {
        to_js(&self.0.begun(by_command))
    }

    #[wasm_bindgen(unchecked_return_type = "Part | null")]
    pub fn list_signs(&self, new: bool) -> JsValue {
        to_js(&self.0.list_signs(new))
    }
    #[wasm_bindgen(unchecked_return_type = "CodeHere | null")]
    pub fn code_at(&self, #[wasm_bindgen(unchecked_param_type = "Caret")] at: &JsValue) -> JsValue {
        to_js(&self.0.code_at(from_js(at)))
    }
    #[wasm_bindgen(unchecked_return_type = "string | null")]
    pub fn code_in(&self, section: u32, #[wasm_bindgen(unchecked_param_type = "Letters")] first: &JsValue) -> JsValue {
        to_js(&self.0.code_in(section, &from_js(first)))
    }
    pub fn ends_code(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Caret")] at: &JsValue,
        to: usize,
        text: &str,
    ) -> bool {
        self.0.ends_code(from_js(at), to, text)
    }
    #[wasm_bindgen(unchecked_return_type = "Arrow | null")]
    pub fn arrow(&self) -> JsValue {
        to_js(&self.0.arrow())
    }
    #[wasm_bindgen(unchecked_return_type = "OwnTemplate | null")]
    pub fn own_template(
        &self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "BlockId")] block: &JsValue,
    ) -> JsValue {
        to_js(&self.0.own_template(section, from_js(block)))
    }
    #[wasm_bindgen(unchecked_return_type = "Planned | null")]
    pub fn planned(&self, section: u32, #[wasm_bindgen(unchecked_param_type = "BlockId")] block: f64) -> JsValue {
        to_js(&self.0.planned(section, from_js(&block.into())))
    }
    pub fn is_numbered(&self, #[wasm_bindgen(unchecked_param_type = "BlockId")] block: &JsValue) -> bool {
        self.0.is_numbered(from_js(block))
    }
    #[wasm_bindgen(unchecked_return_type = "Shape | null")]
    pub fn shape(&self, #[wasm_bindgen(unchecked_param_type = "BlockId")] block: &JsValue) -> JsValue {
        to_js(&self.0.shape(from_js(block)))
    }

    #[wasm_bindgen(unchecked_return_type = "Copied | null")]
    pub fn copied(
        &self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "BlockId[]")] blocks: &JsValue,
    ) -> JsValue {
        to_js(&self.0.copied(section, &from_js::<Vec<_>>(blocks)))
    }
    #[wasm_bindgen(unchecked_return_type = "Pastes | null")]
    pub fn pasted(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Caret")] at: &JsValue,
        to: usize,
        #[wasm_bindgen(unchecked_param_type = "Brought")] brought: &JsValue,
    ) -> JsValue {
        to_js(&self.0.pasted(from_js(at), to, from_js(brought)))
    }
    #[wasm_bindgen(unchecked_return_type = "What | null")]
    pub fn pasted_behind(
        &self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "BlockId[]")] blocks: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "Brought")] brought: &JsValue,
    ) -> JsValue {
        to_js(&self.0.pasted_behind(section, &from_js::<Vec<_>>(blocks), from_js(brought)))
    }
    #[wasm_bindgen]
    pub fn references(
        &self,
        section: u32,
        #[wasm_bindgen(unchecked_param_type = "BlockId[]")] blocks: &JsValue,
        whole: bool,
    ) -> Option<String> {
        self.0.references(section, &from_js::<Vec<_>>(blocks), whole)
    }
    #[wasm_bindgen(unchecked_return_type = "GivenId[] | null")]
    pub fn ids(&self, section: u32, #[wasm_bindgen(unchecked_param_type = "BlockId[]")] blocks: &JsValue) -> JsValue {
        to_js(&self.0.ids(section, &from_js::<Vec<_>>(blocks)))
    }

    #[wasm_bindgen(unchecked_return_type = "Submission[]")]
    pub fn unanswered(&self) -> JsValue {
        to_js(&self.0.unanswered())
    }
    #[wasm_bindgen]
    pub fn last_number(&self) -> f64 {
        self.0.last_number() as f64
    }
}
