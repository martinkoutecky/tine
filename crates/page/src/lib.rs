//! From the bytes of a file to blocks and back, and what a text means. design/11-page.md
//!
//! The only place that knows how Logseq's Markdown and Org look. Whoever wants to know what a text says asks here.

mod alike;
mod answer_look;
mod attached;
mod calculator;
mod capture;
mod card;
mod carried;
mod cell;
mod chosen;
mod clip;
mod code;
mod code_lines;
mod compare;
mod dates;
mod day;
mod direction;
mod directory;
mod dress;
pub mod edn;
mod every;
mod file_form;
mod filters;
mod folds;
mod format;
pub mod formula;
mod given_id;
mod grid;
mod head;
mod heading;
mod hidden;
mod html;
mod icon;
mod in_kind;
mod kept;
mod lines;
mod links;
mod lists;
mod look;
mod macros;
mod math;
mod meaning;
mod mentions;
mod names;
mod number;
mod opening;
mod outline;
mod own_lines;
mod paint;
mod patch;
mod places;
mod players;
mod property;
mod query;
mod quoted;
mod read;
mod reading;
mod record;
mod reference;
mod remarks;
mod repeat;
mod said;
mod search;
mod settings;
mod sight;
mod slots;
mod snapshot;
mod state;
mod table;
mod template;
mod today;
mod used;
mod values;
mod web;
mod words;
mod write;

pub use alike::{Fit, fit, fold, fold_into, places};
pub use answer_look::{
    AnswerLook, Expression, Field, GroupBy, LookChange, Looks, NoSuchColumn, PagesBy, SortBy, Total, TotalOf, View,
    set_answer_look, with_other_column,
};
pub use attached::link_to_file;
pub use calculator::{Beside, NoResult, calculate};
pub use capture::Captures;
pub use card::{
    Card, Public, becomes_head, card_of, has_public_unmarked, head_to_be, is_public, lines_of_page, names_said,
    own_name, properties_of_page, says_of_page, seems_to_give, set_title, title_of,
};
pub use carried::{
    has_open_tasks, has_words, heading_of_carried, is_heading_of_carried, is_only_heading_of_carried, is_open_task,
    is_something, words_over,
};
pub use cell::{
    InCell, are_same_names, beside_words, has_property, rename_property, set_tags, set_words, tags_of, written,
    written_of_page,
};
pub use chosen::{Boxed, Chosen, Placeholder, Signs, chosen};
pub use clip::{
    OutlineForm, Pasted, begins_with_lines, copied, copy_in_kind, ends_with_lines, is_only_properties, outlined,
    pasted, pasted_over, set_aside, set_aside_in_kind, with_plain_ends,
};
pub use code::{CodeParts, code_at, codes, ends_code, set_language};
pub use code_lines::code_nested;
pub use compare::{Exchange, exchanges};
pub use dates::{CountedFrom, DateKind, Repeat, Time, Unit, When};
pub use day::{Day, Moment, date_in};
pub use direction::{Direction, direction, has_from_right, set_direction};
pub use directory::{Answer, Changes, Directory, FileFor, LinksLost, changes};
pub use file_form::{file_form, is_left_open, says_the_same, stands_so};
pub use filters::{Filters, is_arrangement, is_favorites};
pub use folds::{is_folded, row_above, row_shown_for};
pub use format::{Formatted, Formatting, format, is_address, link_over, place_of};
pub use given_id::GivenId;
pub use grid::{GridRow, grid_rows};
pub use head::{Astray, astray};
pub use heading::{Heading, can_have_level, set_heading};
pub use hidden::{
    closing, closing_all, hiding_anew, in_file, on_page, opened, opening as opening_hidden, print_of_all, text_in_file,
};
pub use html::{Colours, Ground, WrittenHtml, written_html};
pub use icon::{Icon, icon_from, icon_of};
pub use in_kind::{in_kind, text_in_kind};
pub use kept::Kept;
pub use lines::{Piece, begins_with_many, is_in_quote, pieces};
pub use links::{How, Link, joined, links_in, may_be_link, other_alias};
pub use lists::{nested, next_item, signs_before};
pub use look::{Look, look_of};
pub use macros::Macros;
use meaning::code_ranges;
pub use meaning::{
    BlockLook, Code, Drawer, Meaning, Print, Property, beginning, meaning, name_in_list, print_of, print_of_page,
    print_of_rows, visible, visible_but_queries, whole_lines, words_of_head,
};
pub use mentions::{Mention, Named};
pub use names::{PageName, Trace, endings, from_url, is_folder_name, link_to, name_key, names_above, tag_to};
pub use number::{number, number_before};
pub use opening::{By, Opening, Opens, opening, sign_typed};
pub use own_lines::{may_have_own_lines, own_in_file, own_said, way_back};
pub use paint::{Mark, MarkKind, paint, paint_with, tick_box};
pub use patch::{
    OwnLine, Patch, Priority, Room, drawer_line, room_for, set_date, set_lines, set_priority, set_property, set_state,
    start_clock, stop_clock,
};
pub use places::{OnEnter, on_enter};
pub use property::PropertyName;
pub use query::{Language, QueryText, is_grid, queries, queries_in, set_query_title, table_of_children};
pub use quoted::{Quotation, Quoted, quoted, words_quoted};
pub use read::{Read, ReadOnly, read};
pub use reading::{Reading, as_read};
pub use record::{Clock, Span, Worked, correct_clock};
pub use reference::{InItsPlace, Reference, id_in_name, in_its_place, reference_at};
pub use remarks::{is_remark, text_without_remarks, without_remarks};
pub use repeat::{Again, NoNextTime, finish_repeat};
pub use rules::Kind;
pub use said::{Said, said_by_page, said_in};
pub use search::{Refined, Search, SearchFor, search_pieces};
pub use settings::{NEW_SETTINGS, PropertyLinks, Publishing, Quiet, Setting, Settings, can_have_keys};
pub use sight::{Sight, Sighted, Sought, sight};
pub use slots::file_type;
pub use slots::{
    DrawingKind, Embed, Size, Slot, SlotKind, Source, attachment, drawing_kind, embeds, has_more_under, picture_type,
    resized, slots, without_picture,
};
pub use snapshot::Snapshot;
pub use state::State;
pub use table::{Side, table_of};
pub use template::{
    Beginning, Filling, OF_ONE_BLOCK, OwnTemplate, as_beginning, block_of, from_template, own_template, template_name,
    templates_in, without_blank,
};
pub use today::{ARRANGES_TODAY, Asks, TodaySection, asks_alone, sections_of_today};
pub use used::used_in;
pub use values::{links_in_values, value_as_read, value_painted};
pub use web::{Web, WebForm, from_web};
pub use words::{begins_word, is_word, key_words_in, parts, words, words_in};
pub use write::{Written, write};
