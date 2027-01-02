//! One life of Tine, and a window in it, for tests of single acts.
use super::{Tine, time};
use authority::{
    Answers, Closed, Cursor, Expects, Given, MayChange, Message, News, OfCore, Page, Sender, Spot, Type, UndoWhich,
    What, Who, Wish,
};
use sim_world::*;
use std::cell::RefCell;
use std::time::Duration;

/// One life of Tine on two pages, that nothing disturbs but what it does itself. Answers with the files that were written or
/// renamed, in this order.
pub(crate) fn lives(life: impl Fn(&mut Tine) + Clone + 'static) -> Vec<String> {
    lives_beside(|_| {}, life)
}
pub(crate) fn lives_beside(another: fn(&Env), life: impl Fn(&mut Tine) + Clone + 'static) -> Vec<String> {
    let files = [("pages/a.md", "- one\n- two\n"), ("pages/b.md", "- three\n")];
    lives_with(&files, another, life)
}
/// The page `a` has to be among them.
pub(crate) fn lives_with(
    files: &[(&str, &str)],
    another: fn(&Env),
    life: impl Fn(&mut Tine) + Clone + 'static,
) -> Vec<String> {
    let written = RefCell::new(vec![]);
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ntfs()).map_err(|e| e.to_string())?;
        files.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
        sim.record();
        sim.limits.steps = 2_000_000;
        sim.other("another", another);
        let life = life.clone();
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            life(&mut tine);
        });
        let ran = sim.run();
        *written.borrow_mut() = sim.events().into_iter().filter_map(file_of).collect();
        ran
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
    written.into_inner()
}
pub(crate) fn file_of(event: Event) -> Option<String> {
    match event.what {
        Happened::Wrote { path, .. } | Happened::Renamed(_, path, _) if event.done => Some(path),
        _ => None,
    }
}

/// A window, as far as the core knows it: a sender with a row of wishes.
pub(crate) struct Row {
    pub(crate) me: Sender,
    pub(crate) stamps: rules::Stamps,
    pub(crate) number: u64,
}

impl Row {
    pub(crate) fn of(tine: &mut Tine) -> Self {
        let hello = tine.authority.connect();
        Row { me: hello.sender, stamps: rules::Stamps::of(hello.writer), number: 0 }
    }
    pub(crate) fn wish(&mut self, tine: &Tine, what: What) -> Wish {
        let stamps = self.stamps.take(1 << 16);
        let time = time(&tine.env).moment;
        let pressed = Some(tine.env.elapsed().as_millis() as u32);
        let given =
            Given { time, stamps, cursor: Cursor::Stays, within: None, composition: None, pressed, links: vec![] };
        Wish {
            what,
            given,
            from: Who::Me,
            because_of: None,
            expects: Expects::Nothing,
            may_change: MayChange::Everything,
        }
    }
    pub(crate) fn wishes(&mut self, tine: &mut Tine, what: What) -> u64 {
        let wish = self.wish(tine, what);
        self.number += 1;
        tine.takes(Message::Submit { sender: self.me, number: self.number, wish });
        self.number
    }
    /// The number of the last request for its last number, when that has come.
    pub(crate) fn request(&self, tine: &mut Tine) -> u64 {
        let asked = |t: &Tine| {
            let mine = t.heard.iter().filter(|(to, _)| *to == self.me);
            mine.rev().find_map(|(_, n)| if let News::YourLast { request } = n { Some(*request) } else { None })
        };
        tine.until(|t| asked(t).is_some());
        asked(tine).unwrap()
    }
    /// What it was told of this wish.
    pub(crate) fn answers(&self, tine: &Tine, wish: u64) -> Vec<String> {
        let mine = Answers::Wish { sender: self.me, number: wish };
        let told = tine.heard.iter().filter(|(to, _)| *to == self.me).filter_map(|(_, news)| match news {
            News::Accepted(a) if a.answers == mine => Some("done".to_owned()),
            News::Refused(r) if r.answers == mine => Some(format!("{:?}", r.reason)),
            News::Waits(w) if w.answers == mine => Some(format!("waits: {:?}", w.on)),
            _ => None,
        });
        told.collect()
    }
    pub(crate) fn is_done(&self, tine: &Tine, wish: u64) -> bool {
        self.answers(tine, wish).iter().any(|a| !a.starts_with("waits"))
    }
    pub(crate) fn until_done(&self, tine: &mut Tine, wish: u64) {
        tine.until(|t| self.is_done(t, wish));
    }
}

pub(crate) fn page(tine: &Tine, name: &str) -> std::sync::Arc<Page> {
    let pages = &tine.authority.snapshot().pages;
    pages.iter().find(|p| p.name == name).unwrap().clone()
}
pub(crate) fn text(tine: &Tine, name: &str) -> String {
    tine.authority.text_of(page(tine, name).id).unwrap()
}
pub(crate) fn types(tine: &Tine, name: &str, text: &str) -> What {
    let page = page(tine, name);
    let block = page.blocks().last().unwrap_or(page.head());
    let spot = Spot { page: page.id, block: block.id, behind: block.behind(block.text().len()) };
    What::Type(Type { spot, text: text.into(), instead_of: None })
}
pub(crate) fn undo() -> What {
    What::OfCore(OfCore::Undo(UndoWhich::default()))
}
pub(crate) fn trash(env: &Env) -> Vec<String> {
    let files = env.files("/graph/logseq/.recycle");
    files.iter().filter_map(|f| env.text(f)).collect()
}
pub(crate) fn passes(tine: &mut Tine, time: Duration) {
    let end = tine.env.elapsed() + time;
    tine.until(|t| t.env.elapsed() >= end);
}
pub(crate) fn closes(tine: &mut Tine) {
    tine.takes(Message::Close { patience: Duration::from_secs(3600) });
    tine.until(|t| t.closed.is_some());
    assert_eq!(tine.closed, Some(Closed::Saved));
}
