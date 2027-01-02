//! The list of all acts, by the alphabet. A new one is a file here, with its type and its `impl Act`, a file of the same name
//! in `tests/each`, a line `mod`, and one in the list.
use crate::OfCore;
use crate::draft::{Done, Draft, Stop};
use rules::{By, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What most acts say of themselves (`Act::pages`, `Act::has_own_text`). There is no silent default: who forgets to say
/// whether a text comes with the wish doesn't compile.
macro_rules! on_its_page {
    () => {
        fn pages(&self) -> Vec<rules::PageId> {
            vec![self.page]
        }
    };
}
macro_rules! no_own_text {
    () => {
        fn has_own_text(&self) -> bool {
            false
        }
    };
}

mod add;
mod arrange_today;
mod attach;
mod begin_day;
mod capture;
mod carry;
mod check;
mod complete;
mod correct;
mod create_page;
mod cut;
mod cycle;
mod delete;
mod delete_page;
mod duplicate;
mod enter;
mod erase;
mod filter;
mod fold;
mod format;
mod give_id;
mod indent;
mod insert_template;
mod instead;
mod join;
mod keep;
mod keep_search;
mod leave;
mod link_mentions;
mod link_to_day;
mod make_template;
mod merge;
mod r#move;
mod move_notes;
mod move_to_end;
mod nest;
mod new_block;
mod number;
mod outdent;
mod paste;
mod refer;
mod remove_picture;
mod rename_alias;
mod rename_field;
mod rename_page;
mod replace;
mod resize;
mod rewrite;
mod set_answer_look;
mod set_cells;
mod set_colour;
mod set_date;
mod set_direction;
mod set_heading;
mod set_icon;
mod set_language;
mod set_priority;
mod set_property;
mod set_query_title;
mod set_state;
mod shift;
mod sort;
mod split_lines;
mod switch;
mod take_back;
mod take_out;
mod tick;
mod turn_reference;
mod r#type;
mod unsign;

/// The acts of each file, and what else others need of it.
macro_rules! acts {
    ($($file:ident: $($act:ident)+ $(, with $($more:ident)+)?;)*) => {
        $(pub use $file::{$($act,)+ $($($more,)+)?};)*

        /// What can be wished for.
        #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
        pub enum What {
            $($($act($act),)+)*
            OfCore(OfCore),
        }

        impl What {
            pub(crate) fn as_act(&self) -> &dyn Act {
                match self {
                    $($(What::$act(act) => act,)+)*
                    What::OfCore(wish) => wish,
                }
            }
        }
    };
}
acts! {
    add: Add;
    arrange_today: ArrangeToday;
    attach: Attach, with Attached;
    begin_day: BeginDay;
    capture: Capture;
    carry: Carry, with FromDays;
    check: Check;
    complete: Complete;
    correct: Correct;
    create_page: CreatePage;
    cut: Cut;
    cycle: Cycle;
    delete: Delete;
    delete_page: DeletePage, with all_goes;
    duplicate: Duplicate;
    enter: Enter EnterInText;
    erase: Erase;
    filter: Filter;
    fold: Fold;
    format: Format;
    give_id: GiveId;
    indent: Indent;
    insert_template: InsertTemplate;
    instead: Instead;
    join: Join JoinLines, with Clash;
    keep: Keep;
    keep_search: KeepSearch;
    leave: Leave;
    link_mentions: LinkMentions;
    link_to_day: LinkToDay;
    make_template: MakeTemplate;
    r#move: Move;
    move_notes: MoveNotes;
    move_to_end: MoveToEnd;
    nest: Nest;
    new_block: NewBlock, with NewAt;
    number: Number;
    outdent: Outdent;
    paste: Paste, with Clip LARGEST_PASTE PasteAt;
    refer: Refer;
    remove_picture: RemovePicture;
    rename_alias: RenameAlias;
    rename_field: RenameField, with FieldRow NoColumnName;
    rename_page: PutTitleBack RenamePage Retitle;
    replace: Replace;
    resize: Resize;
    rewrite: Rewrite;
    set_answer_look: SetAnswerLook;
    set_cells: SetCells, with ColumnOff NewCell NotInCell WhyNotInCell;
    set_colour: SetColour;
    set_date: SetDate, with NewDate;
    set_direction: SetDirection;
    set_heading: SetHeading;
    set_icon: SetIcon;
    set_language: SetLanguage;
    set_priority: SetPriority;
    set_property: SetProperty;
    set_query_title: SetQueryTitle;
    set_state: SetState;
    shift: Shift;
    sort: Sort, with Sorted;
    split_lines: SplitLines;
    switch: Switch;
    take_back: TakeBack, with Write Written;
    take_out: TakeOut;
    tick: Tick;
    turn_reference: TurnReference;
    r#type: Type;
    unsign: Unsign;
}

/// One thing a user can do. The type itself is the wish: what somebody did, with its targets as he saw them.
pub(crate) trait Act {
    /// The pages it is about, before it is done: their files are looked at first (T3).
    fn pages(&self) -> Vec<PageId>;

    /// The wish carries a text that stands nowhere else yet: typed, pasted, sent by a command. Then the act changes one page
    /// and no other file, so that it never waits: if Tine died meanwhile, the text would be gone (T17). And a command is
    /// refused if its file would not say the same (C4).
    fn has_own_text(&self) -> bool;

    /// What it moves lands where a hand let it fall. (New blocks always do.)
    fn drops(&self) -> bool {
        false
    }

    /// It changes words that one sees, and nothing else: the lines that nobody sees are not shown to it.
    fn is_of_words(&self) -> bool {
        false
    }

    /// It leaves out a page that can't be changed now, and says so; what it names itself it needs (`World::shut`).
    fn goes_without(&self) -> bool {
        false
    }

    /// What makes it dearer than what it changes, and why (C18).
    fn costs_more(&self) -> &'static [(By, &'static str)] {
        &[]
    }

    /// Does it, on a copy of the pages (C2: from the world, the wish and nothing else).
    fn act(&self, draft: &mut Draft) -> Done;
}

/// Of a block with a fence, a formula or the like, when it gets the form of its file.
pub(crate) const READS_BELOW: &[(By, &str)] =
    &[(By::Page, "what is open here would be closed by a line further down, so what stands there is read (P3)")];

/// No window can do these, and in the core none comes this far.
impl Act for OfCore {
    fn pages(&self) -> Vec<PageId> {
        vec![] // the authority knows them
    }
    fn has_own_text(&self) -> bool {
        false
    }
    fn costs_more(&self) -> &'static [(By, &'static str)] {
        match self {
            OfCore::Restore(_) => {
                &[(By::Graph, "all that stands now is backed up first, and for a whole backup compared")]
            }
            OfCore::Undo(_) | OfCore::Redo(_) | OfCore::Press(_) | OfCore::PutBack(_) | OfCore::Set(_) => &[],
        }
    }
    fn act(&self, _: &mut Draft) -> Done {
        Err(Stop::NotHere)
    }
}
