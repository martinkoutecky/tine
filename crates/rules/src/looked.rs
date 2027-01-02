//! How much was looked at: for the test that says what each act may cost (`sim/costs`).
#[cfg(debug_assertions)]
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Looked {
    /// Blocks that were passed on the way from one to another.
    pub blocks: usize,
    /// How often a page was gone through from its top.
    pub searches: usize,
    /// Pages that were passed on the way through all of them.
    pub pages: usize,
    /// Answers to questions that were worked out.
    pub answers: usize,
}

impl Looked {
    pub fn and(self, more: Looked) -> Looked {
        Looked {
            blocks: self.blocks + more.blocks,
            searches: self.searches + more.searches,
            pages: self.pages + more.pages,
            answers: self.answers + more.answers,
        }
    }
    /// What came since then.
    pub fn since(self, before: Looked) -> Looked {
        Looked {
            blocks: self.blocks - before.blocks,
            searches: self.searches - before.searches,
            pages: self.pages - before.pages,
            answers: self.answers - before.answers,
        }
    }
}

#[cfg(debug_assertions)]
thread_local! {
    static LOOKED: Cell<Looked> = const { Cell::new(Looked { blocks: 0, searches: 0, pages: 0, answers: 0 }) };
}

/// What may make an operation dearer than what it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum By {
    /// The length of the page.
    Page,
    /// How many pages there are.
    Graph,
}

/// In this thread, until now; in a release nothing.
pub fn looked() -> Looked {
    #[cfg(debug_assertions)]
    return LOOKED.get();
    #[cfg(not(debug_assertions))]
    Looked::default()
}

/// For whoever looks at pages in a way of his own.
#[inline]
pub fn counts(_what: impl FnOnce(&mut Looked)) {
    #[cfg(debug_assertions)]
    {
        let mut now = LOOKED.get();
        _what(&mut now);
        LOOKED.set(now);
    }
}
