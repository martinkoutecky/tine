//! apply exists; a list of names is no bag; a function given for the length of a call is not kept.
use std::collections::HashMap;

pub struct Pages(pub HashMap<String, u32>);

pub fn apply(pages: &mut Pages) {
    each(pages, &|_| ());
}

pub fn each(pages: &Pages, what: &dyn Fn(u32)) {
    pages.0.values().copied().for_each(what);
}

pub fn now_or_later(what: impl Fn() + 'static) {} //~ callback

pub struct Listeners {
    pub all: Vec<Box<dyn FnMut(u32) + Send>>, //~ callback
    own: Vec<Box<dyn FnMut(u32) + Send>>,
}

pub(crate) fn inside(what: Box<dyn Fn()>) {}

macro_rules! signs {
    ($($sign:ident)*) => {
        pub enum Sign { $($sign),* }
    };
}
signs! { Star Plus }

macro_rules! hidden {
    () => {
        pub(crate) struct Hidden;
    };
}
hidden! {}
