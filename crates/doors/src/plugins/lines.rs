//! What goes between a plugin and the door, a line of JSON each. These are words of our own, not Tine's acts: runs of letters and
//! types with insides are for Tine alone to make, and what is once said to plugins stays as it is.
use super::limits;
use authority::{BlockId, PageId, Place};
use authority::{Seen, What};
use page::{Day, PropertyName};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
pub(crate) enum ToPlugin {
    /// Its command was chosen. All it changes because of that names this press, until its hearer is through with this line and
    /// every change is answered.
    Pressed {
        press: u64,
        command: String,
        today: Today,
        on: On,
    },
    Done {
        number: u64,
    },
    /// This change was not made, all others may be.
    Refused {
        number: u64,
        why: WhyNot,
    },
    /// This press takes no more changes, and what of it has no answer yet is not done.
    Over {
        press: u64,
        why: WhyNot,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct Today {
    pub(crate) day: Day,
    /// Of its page, as a link names it.
    pub(crate) name: String,
}

/// Where he was. What he has not allowed the plugin to read is `None` (`allowed.rs`).
#[derive(Debug, Serialize)]
pub(crate) struct On {
    pub(crate) page: Option<PageId>,
    /// `None`: on none, or on several.
    pub(crate) block: Option<BlockId>,
    pub(crate) says: Option<Says>,
    pub(crate) whole: Option<Whole>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Says {
    /// To be handed back with a change that only makes sense as long as the block says this.
    pub(crate) seen: Seen,
    pub(crate) depth: u16,
    pub(crate) text: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct Whole {
    pub(crate) name: String,
    pub(crate) head: String,
    pub(crate) blocks: Vec<Says>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum WhyNot {
    NotAllowed,
    /// It may change the block, or the page, for which its command is chosen, and it was chosen for none.
    Nowhere,
    /// The block says something else by now.
    ChangedSince,
    /// He has taken the press back.
    TakenBack,
    /// So many changes no press may make.
    TooMuch,
    /// It can't be written so, or Tine or Logseq keeps something of its own by this name.
    NoName,
    TooLong,
    /// Tine's own reason, by its name.
    Cannot(String),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) enum FromPlugin {
    /// All that it adds to Tine, in the place of what it has added before.
    Adds(Vec<Entry>),
    /// `number`: as the plugin likes; the answer has it. `seen`: only if this block still says so.
    Change { number: u64, press: u64, what: Change, seen: Option<Seen> },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) enum Entry {
    Command { name: String, label: String },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) enum Change {
    /// Without a block it is the page's. Without a value it goes.
    SetProperty { page: PageId, block: Option<BlockId>, name: String, value: Option<String> },
    /// New blocks, a line `- ` for each: under this block, after that one. Without both they are the last of the page.
    Add { page: PageId, under: Option<BlockId>, after: Option<BlockId>, text: String },
}

impl Change {
    pub(crate) fn page(&self) -> PageId {
        match self {
            Change::SetProperty { page, .. } | Change::Add { page, .. } => *page,
        }
    }

    /// In letters.
    pub(crate) fn size(&self) -> usize {
        match self {
            Change::SetProperty { name, value, .. } => name.len() + value.as_ref().map_or(0, String::len),
            Change::Add { text, .. } => text.len(),
        }
    }

    pub(crate) fn into_act(self) -> Result<What, WhyNot> {
        match self {
            Change::SetProperty { page, block, name, value } => {
                let is_name = |c: char| !c.is_control() && !c.is_whitespace() && !matches!(c, ':' | '[' | ']' | '#');
                if name.is_empty() || !name.chars().all(is_name) {
                    return Err(WhyNot::NoName);
                }
                if name.len() > limits::LABEL {
                    return Err(WhyNot::TooLong);
                }
                let name = PropertyName::of(&name);
                if name.is_bookkeeping() {
                    return Err(WhyNot::NoName);
                }
                Ok(What::SetProperty(authority::SetProperty { page, block, name, value, sent: None }))
            }
            Change::Add { page, under, after, text } => {
                let place = (under.is_some() || after.is_some()).then_some(Place { page, under, after });
                Ok(What::Add(authority::Add { page, place, text, author: None, sent: None }))
            }
        }
    }
}

impl From<authority::Reason> for WhyNot {
    fn from(why: authority::Reason) -> Self {
        use authority::Reason;
        match why {
            Reason::NotAllowed => WhyNot::NotAllowed,
            Reason::ChangedSince(_) => WhyNot::ChangedSince,
            Reason::TakenBack | Reason::CalledOff => WhyNot::TakenBack,
            // what is in it may be of pages that he has not allowed the plugin to read
            other => {
                let all = format!("{other:?}");
                WhyNot::Cannot(all.split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default().to_owned())
            }
        }
    }
}
