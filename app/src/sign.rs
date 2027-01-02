//! What is written on a key before the page gets it: that the Windows key was held, and a sign of our own.
//!
//! A sign behind all keys that the system has given us. A page gets them one by one, and an input method may still have some;
//! those it refuses it puts at the end of our events, in their order. So the sign goes the same way, as the release of a key
//! that no keyboard has: that changes no word being composed. The page knows it by its letter, one for private use: `signOf` in
//! ui/src/surface/hand.ts.
use gtk::gdk::{Display, Event, EventKey, EventType, Keymap, ModifierType};
use gtk::glib::translate::{IntoGlib, IntoGlibPtr};
use gtk::prelude::{SeatExt, WidgetExt};
use webkit2gtk::WebView;

/// WebKitGTK tells a page of Meta only, and GDK calls the Windows key Super, under X perhaps only the fourth modifier: the page would
/// take Super+Up for Up.
pub(crate) fn says_meta(event: &mut Event) {
    let Some(key) = event.downcast_mut::<EventKey>() else { return };
    let mut state = key.state();
    if let Some(keymap) = Display::default().and_then(|display| Keymap::for_display(&display)) {
        keymap.add_virtual_modifiers(&mut state);
    }
    if state.contains(ModifierType::SUPER_MASK) {
        key.as_mut().state |= ModifierType::META_MASK.bits();
    }
}

/// Behind all keys until now, for the page.
const FOR_PAGE: u32 = 0xF_0000;
/// Behind one key, for `hand.rs`; the page never hears it.
const BEHIND_KEY: u32 = 0x10_0000;
/// The letters for private use in each of these planes. The numbers go round: ui/src/surface/hand.ts does the same.
const ROUND: u32 = 0xFFFE;
const OF_UNICODE: u32 = 0x100_0000;

pub(crate) fn new(view: &WebView, number: u32) -> Option<Event> {
    release(view, FOR_PAGE + number % ROUND)
}
pub(crate) fn behind_key(view: &WebView, number: u32) -> Option<Event> {
    release(view, BEHIND_KEY + number % ROUND)
}

fn release(view: &WebView, letter: u32) -> Option<Event> {
    let mut key = Event::new(EventType::KeyRelease).downcast::<EventKey>().ok()?;
    let held =
        ModifierType::SHIFT_MASK | ModifierType::CONTROL_MASK | ModifierType::MOD1_MASK | ModifierType::META_MASK;
    let sign = key.as_mut();
    sign.window = view.window()?.into_glib_ptr();
    sign.keyval = OF_UNICODE | letter;
    sign.state = held.bits();
    key.set_device(view.display().default_seat().and_then(|seat| seat.keyboard()).as_ref());
    Some(Event::clone(&key))
}

#[derive(Clone, Copy)]
pub(crate) enum Sign {
    ForPage(u32),
    BehindKey(u32),
}

pub(crate) fn of(key: &EventKey) -> Option<Sign> {
    let letter = key.keyval().into_glib().checked_sub(OF_UNICODE)?;
    let within = |first: u32| letter.checked_sub(first).filter(|number| *number < ROUND);
    within(FOR_PAGE).map(Sign::ForPage).or_else(|| within(BEHIND_KEY).map(Sign::BehindKey))
}

pub(crate) fn is_one(event: &Event) -> bool {
    event.downcast_ref::<EventKey>().is_some_and(|key| of(key).is_some())
}

/// What has come back is the sign waited for, or one put behind that.
pub(crate) const fn has_come(back: u32, awaited: u32) -> bool {
    (back + ROUND - awaited % ROUND) % ROUND < ROUND / 2
}

const _: () = assert!(has_come(3, ROUND - 2) && has_come(7, 7) && !has_come(6, 7) && !has_come(ROUND - 2, 3 + ROUND));
