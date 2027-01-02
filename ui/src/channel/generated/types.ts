// Made from the Rust types by `bin/make types`. Don't edit.

/**
 * What a view is about: by this it is called, and is the same as another.
 */
export type About = { "Page": PageName } | { "Block": Zoomed } | { "Search": Search } | { "File": PdfFile } | { "Later": string };

export type Above = { block: BlockId, 
/**
 * The beginning of its first line, as it reads.
 */
words: string, };

export type Accepted = { revision: number, answers: Answers, from: Who, because_of: Step | null, edit: Edit, 
/**
 * Pages the listener shows and has to take whole, after the edit: something has come to them by the name of another
 * page, which he may not hold, or they have another name now.
 */
whole: Array<Page>, 
/**
 * Where the act leaves the cursor of whoever wished for it.
 */
cursor: Cursor, told: Array<Told>, };

/**
 * New blocks at a place, as a text with one line `- ` for each; without a place as the last of the page. What stands before
 * the first bullet of the text is a block as well, but on a page without a word it is what stands before the first block
 * there, too; so are the page's properties behind a first bullet (chapter 13) or
 * alone, except for a command, which is told.
 */
export type Add = { page: PageId, place: Place | null, text: string, 
/**
 * Who has written it, if that is to be seen: each new block gets it as `tine.author::` (chapter 16).
 */
author: string | null, 
/**
 * The time in UTC. A message that comes into a comment's thread gets it as its date (chapter 11).
 */
sent: Moment | null, };

export type Alternative = "OpenTasks" | "AnyTask" | "Priorities" | "Dates" | "WithoutTransform";

/**
 * Rests on one revision alone (F1), and stands for all later ones until another comes (F4).
 */
export type Answer = { revision: number, rows: Found, 
/**
 * So many rows more there are than were asked for.
 */
more: number, whole: Whole, 
/**
 * Pages whose file could not be read, by name: what they say is missing here (F5). Mostly there is none.
 */
not_read: Array<NotRead>, 
/**
 * By what `LinksTo` was narrowed, with the names the pages have.
 */
filters: Filters, 
/**
 * Conditions of a query that were not run, while the others were.
 */
left_out: Array<LeftOut>, 
/**
 * So many values were of another kind than what they were compared with, so they did not fit.
 */
mismatched: number, 
/**
 * Other questions, offered where this one is not run as it is written.
 */
alternatives: Array<[Alternative, SearchFor]>, 
/**
 * The day for which a query was answered (F1).
 */
as_of: Day | null, 
/**
 * Of a query that was run: how its rows are to be shown.
 */
arranged: Arranged | null, };

/**
 * What is said of the answer to a query, in the words of the window; `{n}`, `{of}` and `{part}` are gaps.
 */
export type AnswerLabels = { pages: string, blocks: string, 
/**
 * How many were found: one, and any other number.
 */
count_one: string, count_other: string, sampled: string, not_counted: string, 
/**
 * A block has more queries than are asked.
 */
too_many: string, not_run: string, 
/**
 * By the names of `WhyNotRun` and `WhyLeftOut`.
 */
not_run_why: { [key in string]: string }, left_out_why: { [key in string]: string }, 
/**
 * The filter is wrong in some row, so all are there.
 */
filter_off: string, 
/**
 * How the window writes numbers: its signs from nought to nine, and what stands between thousands.
 */
digits: string, thousands: string, };

/**
 * Nothing where nobody has said it. What is empty says that there is to be none.
 */
export type AnswerLook = { view: View | null, sort: Array<SortBy> | null, group: GroupBy | null, 
/**
 * The groups with most results come first, not in the order of what they are grouped by.
 */
largest_first: boolean | null, 
/**
 * 0: all.
 */
sample: number | null, 
/**
 * Of a table, in this order.
 */
columns: Array<Field> | null, 
/**
 * Of a table of what is under a block: these stand first, also without a value; what else a row has comes behind them (09).
 */
fields: Array<Field> | null, totals: Array<TotalOf> | null, 
/**
 * Above a result stands what it is under.
 */
ways: boolean | null, 
/**
 * The results of a page stand under its name.
 */
by_page: boolean | null, };

export type Answers = "Nobody" | { "Wish": { sender: Sender, number: number, } } | { "Ticket": { sender: Sender, ticket: number, } };

/**
 * A part of the window: one split, or divided again, and then the other way: under a part that stands beside others these stand
 * one below the other, and so on in turns.
 */
export type Area = { 
/**
 * Of the room of what it stands in; those that stand there together have 1.
 */
share: number, 
/**
 * None: it is a split.
 */
areas: Array<Area>, };

/**
 * What stands round a page (chapter 04). Of `below` and `tagged` at most as many as were asked for.
 */
export type Around = { 
/**
 * Its other names that are no page of their own.
 */
aliases: Array<PageName>, 
/**
 * The other pages of its group: they share a name, but are never blended.
 */
others: Array<Name>, 
/**
 * The other files that claim its own name, as they are called (Q-second-file).
 */
same_name: Array<PageName>, 
/**
 * `Shed` and `Shed/Tools` for `Shed/Tools/Saw`, the topmost first, whether or not they are there.
 */
above: Array<Name>, below: Array<Name>, 
/**
 * Those that have it in their `tags`, by any of its names.
 */
tagged: Array<Name>, };

/**
 * A new page arranges from now on what shows with today (06). It begins with what shows there now, a block each, as
 * `page::sections_of_today` has them. A page on which something stands stays as it is.
 */
export type ArrangeToday = { page: PageId, 
/**
 * In Markdown.
 */
sections: Array<string>, };

/**
 * How the results of a query stand, and what is said of them beside themselves.
 */
export type Arranged = { 
/**
 * All fields that what was found has, also those that are not shown or only left-out rows have.
 */
available: Array<Field>, 
/**
 * The filter is wrong in some row, so it keeps all.
 */
filter_off: Wrong | null, 
/**
 * So many fit before a filter; nothing: there is none that works.
 */
unfiltered: number | null, view: View, 
/**
 * Above a result stands what it is under.
 */
ways: boolean, 
/**
 * The results of a page stand under its name.
 */
by_page: boolean, order: Array<SortBy>, group: Field | null, 
/**
 * The groups with most results come first.
 */
largest_first: boolean, sample: number | null, 
/**
 * So many there are, each counted once, also if it stands in several groups; as `more` it says nothing while it is
 * `StillLooking`.
 */
results: number, 
/**
 * So many fit, before a sample was taken.
 */
matches: number, 
/**
 * How it would look if the block had none of our own properties.
 */
plain: AnswerLook, 
/**
 * Of a table, those that it has.
 */
columns: Array<Field>, 
/**
 * Those that somebody has chosen.
 */
chosen: Array<Field> | null, totals: Array<Totalled>, 
/**
 * All of them; none if nobody groups. The rows stand in their order, `Group.shown` of each.
 */
groups: Array<Group>, 
/**
 * Of a table, for each row that is shown a cell for each column.
 */
cells: Array<Array<Array<Piece>>>, 
/**
 * The same as one writes it there. `None`: nobody can write in this cell.
 */
written: Array<Array<InCell | null>>, 
/**
 * Of a table of blocks, for each row that is shown: is its box ticked? `None`: it is no task. A cancelled one counts as
 * ticked, as the act that ticks opens it again.
 */
ticked: Array<boolean | null>, 
/**
 * For each page that is shown: what stands on it before the blocks, if something of it can be seen.
 */
heads: Array<BlockId | null>, };

/**
 * One window.
 */
export type Arrangement = { left: SideBar, right: SideBar, 
/**
 * What stands in the right side bar, from top to bottom.
 */
parked: Array<Parked>, 
/**
 * In the order of the leaves of `areas`; there is always one.
 */
splits: Array<Split>, 
/**
 * How they share the window: these stand side by side, from left to right.
 */
areas: Array<Area>, 
/**
 * The split the user was in last.
 */
here: number, 
/**
 * That one has the window for itself, for a while.
 */
filled: boolean, 
/**
 * How the lists of references were left that aren't as at first, the one touched last at the end.
 */
references: Array<ReferencesOf>, 
/**
 * Last reading places of PDFs opened in this graph, most recent last (never in the graph folder).
 */
pdfs: Array<PdfPlace>, 
/**
 * The sections with today that were folded or opened by hand, where no page arranges them.
 */
today: Array<SectionLeft>, 
/**
 * What was written in cells of tables and stands nowhere else yet (chapter 09).
 */
drafts: Array<DraftLeft>, };

/**
 * An arrow or a dash in plain signs, which becomes the real one.
 */
export type Arrow = { part: Part, 
/**
 * Where it begins in the row.
 */
from: Caret, sign: string, };

/**
 * `->` and `--`.
 */
export type Arrows = "Shown" | "Turned" | "LeftAlone";

/**
 * A query as it is written (chapter 08).
 */
export type AskedQuery = { text: string, language: Language, 
/**
 * What the block says of how the answer looks.
 */
looks: Looks, 
/**
 * The page in view.
 */
here: PageName | null, 
/**
 * The block it is written in, which is never found, and the page on which it was seen.
 */
within: [PageId, BlockId] | null, 
/**
 * Another number draws another sample.
 */
draw: number, 
/**
 * Only the pages that fit or only the blocks: of a query with `Looks.pages_too`, which has both answers. `None`: as it says.
 */
half: Half | null, 
/**
 * The columns that whoever asks has seen: one stays, also when nothing is in it any more (09), unless they are chosen.
 */
seen: Array<Field>, 
/**
 * The rows in which whoever asks writes, each by the page on which it was seen (and without a block, if it is that page): they
 * stay as long as they are there, whatever no longer fits them, the query, its filter, its sample or the number of rows.
 */
stays: Array<[PageId, BlockId | null]>, };

/**
 * What a block asks that says nothing else.
 */
export type Asks = { "Query": QueryText } | "Upcoming";

/**
 * Links to files that one has brought (C9), each in a line, where one was then. It is wished at once, while the files are on
 * their way; only the authority knows when they lie beside the notes, and writes in where (T17).
 */
export type Attach = { at: PasteAt, 
/**
 * Selected letters that go.
 */
instead_of: Letters | null, 
/**
 * None of them came: nothing happens.
 */
files: Array<Attached>, };

export type Attached = { 
/**
 * The number by which its window brings it.
 */
number: number, 
/**
 * What it was called where it came from.
 */
name: string, 
/**
 * The way to it from the graph's folder, once it stands there whole.
 */
file: string | null, };

export type Author = { name: string, 
/**
 * The row above is not by the same.
 */
begins: boolean, 
/**
 * The row below is, too.
 */
continues: boolean, };

/**
 * A thin line, a faint ground, or none; the name stands with either.
 */
export type AuthorMarks = "Line" | "Ground" | "Hidden";

export type BackupId = { 
/**
 * The graph it is of, as `Shelf::of` has it; `None`: of this one.
 */
of: string | null, 
/**
 * As in `BackupSeen`.
 */
name: string, };

/**
 * Only what is whole can be restored.
 */
export type BackupIs = "Whole" | "Damaged" | "Unreadable" | "Newer";

export type BackupList = { "Listed": Array<BackupSeen> } | { "Failed": string };

/**
 * A backup as it stands in the list (chapter 12).
 */
export type BackupSeen = { name: string, 
/**
 * Milliseconds since 1970; 0 if that cannot be read any more.
 */
made: number, is: BackupIs, 
/**
 * Made because another one was to be restored: it is never let go by itself.
 */
before_restoring: boolean, files: number, 
/**
 * Files and folders that could not be read then, and are not in it.
 */
missing: Array<string>, };

/**
 * The template of the day comes onto its page (06): below what was typed there already, and not at all if some text came
 * with the file of the page. Only the core wishes for it, once a day.
 */
export type BeginDay = { page: PageId, 
/**
 * The depth and the text of each block that `page::from_template` gave.
 */
blocks: Array<[number, string]>, };

/**
 * Something is begun before the cursor for which a menu may offer what one can choose (W12).
 */
export type Begun = { what: Opens, 
/**
 * The first of its signs: it is the same opening as long as this is the same.
 */
sign: Stamp, 
/**
 * Where it begins in the row, and where what a choice exchanges ends.
 */
from: Caret, to: number, 
/**
 * The words up to the cursor.
 */
typed: string, 
/**
 * All of them.
 */
words: string, 
/**
 * The property whose value it is.
 */
of: string | null, };

/**
 * What stands beside a line of a calculator.
 */
export type Beside = "Nothing" | { "Result": string } | { "Marked": NoResult };

/**
 * A block with its text (all lines but the hidden ones, without bullet and indentation) and the stamps of its letters.
 * Letters are bytes; a character is only ever put, erased or taken whole.
 */
export type Block = { id: BlockId, depth: number, standing: Standing, is_head: boolean, text: string, stretches: Array<Stretch>, };

/**
 * A block, also one that never was: an empty row on the screen has one, and the first letter makes the block (R5).
 */
export type BlockId = number & { readonly "a block": never };

/**
 * How a block looks by its properties, whatever its words are.
 */
export type BlockLook = { ground: Ground | null, 
/**
 * The size of a heading without signs; 0: by its depth.
 */
heading: number | null, };

export type Boxed = "Caution" | "Center" | "Example" | "Important" | "Note" | "Pinned" | "Quote" | "Tip" | "Verse" | "Warning";

/**
 * What the clipboard has.
 */
export type Brought = { text: string, 
/**
 * The same as a web page has put it there.
 */
web: Array<Web> | null, clip: Clip | null, how: PasteAs, };

export type Builder = { 
/**
 * Only its text can be edited.
 */
opaque: boolean, blocks: boolean, 
/**
 * All in one, or none.
 */
nodes: Array<Clause>, 
/**
 * What can be chosen for a task: those that are open, any, and each.
 */
tasks: Array<string>, 
/**
 * By the `id` of each condition: how many it finds alone, and how many are found without it.
 */
counts: Array<[number, number]> | null, };

/**
 * What is asked of the conditions of a query.
 */
export type Building = "Rows" | "Explain" | { "Change": [PageId, EditCondition] };

/**
 * How what was typed fits a Chinese name by its Pinyin (chapter 07).
 */
export type BySound = "Begins" | "Holds";

/**
 * What stands on this page, the box for captures, goes to the end of another one (chapter 15), and the box is empty again.
 */
export type Capture = { page: PageId, 
/**
 * The name of the page, as it stands in the box; empty: where the settings say.
 */
to: string, };

/**
 * The key that opens the box for captures from any program.
 */
export type CaptureKey = "None" | "Holds" | { "Not": string | null } | "Taken" | "Unread";

export type Captures = { 
/**
 * Where one goes for which no page is named, instead of today.
 */
page: PageName | null, 
/**
 * It goes to today all the same.
 */
today: boolean, 
/**
 * The page is opened after each capture.
 */
opens: boolean, 
/**
 * What is written, with `{text}` for the words of the first block.
 */
template: string | null, };

export type Caret = { section: number, block: BlockId, 
/**
 * In the row's text.
 */
at: number, };

/**
 * The unfinished tasks of earlier days go to the day that is today when it is wished for (06), each with all that is under
 * it; they stay the blocks they are.
 */
export type Carry = { from: FromDays, 
/**
 * What stands over a task comes along: the block itself if nothing else stays under it, else its words once more.
 */
with_outline: boolean, 
/**
 * They come under a heading of their own, one for all that is carried to this day.
 */
under_heading: boolean, };

/**
 * A press of something that a plugin has added (`OfCore::Press`), by the sender and the number of its wish. What the plugin
 * does because of it is one step.
 */
export type Cause = { sender: Sender, number: number, };

export type Change = { "Type": { spot: Spot, first: Stamp, text: string, } } | { "Erase": { letters: Letters, } } | { "Take": { letters: Letters, to: Spot, } } | { "Put": { place: Place, blocks: Array<Fresh>, } } | { "Move": { page: PageId, roots: Array<BlockId>, place: Place, } } | { "Remove": { page: PageId, blocks: Array<BlockId>, } } | { "Wake": { page: PageId, blocks: Array<BlockId>, letters: Array<Letters>, } } | { "Hide": { letters: Letters, } } | { "Show": { letters: Letters, } } | { "Lead": { page: PageId, stamps: Run, to: Spot, } } | { "File": { page: PageId, file: string | null, } } | { "Name": { page: PageId, name: string, } };

/**
 * The box of an entry in a list within a text: ticked, or no longer (03). `letters`: its signs, so that of two boxes that
 * read alike the one is meant that was pressed.
 */
export type Check = { letters: Letters, };

export type Child = { block: BlockId, 
/**
 * `page::name_in_list`
 */
name: string, };

/**
 * What stands directly under a block, in the order of the page.
 */
export type Children = { page: PageId, under: BlockId, children: Array<Child>, };

/**
 * What the window for choosing begins with.
 */
export type Choice = { language: InLanguage, 
/**
 * The graph that was open last, and why it can't be opened.
 */
failed: [string, string] | null, };

export type Chosen = { "Page": PageName } | { "Tag": PageName } | { "Block": { id: GivenId, without: [PageId, BlockId] | null, } } | { "Language": string } | { "Box": Boxed } | { "Placeholder": Placeholder } | { "Property": string } | { "Value": string } | { "Signs": Signs };

/**
 * Why two blocks can't be one.
 */
export type Clash = "LinksToBoth" | "OnlyOne" | "NotOnlyWords" | "State" | { "Property": string };

/**
 * A condition, or several that are joined.
 */
export type Clause = { id: number, at: { start: number, end: number, }, join: Connect | null, children: Array<Clause>, 
/**
 * `None`: no row can say it, so it is shown as `words` and edited as text.
 */
line: Predicate | null, 
/**
 * Within `off(…)`.
 */
off: { start: number, end: number, } | null, 
/**
 * It asks for something.
 */
active: boolean, 
/**
 * It can't be asked as it is written, so the query is not run. It stays as it is, and so do all others.
 */
wrong: NotRun | null, words: string, };

/**
 * Which blocks the text on the clipboard was made of: all, also those under others.
 */
export type Clip = { page: PageId, blocks: Array<BlockId>, 
/**
 * The window that pastes has copied or cut them. If not, their cut may still be on its way (T3).
 */
is_mine: boolean, };

/**
 * The code block at a place of a row. `first`: the line with which it begins: what is asked and done later goes by its letters.
 */
export type CodeHere = { first: Part, 
/**
 * As it is written; empty: none is.
 */
language: string, takes_language: boolean, 
/**
 * The place is in the code itself, and not in its first or last line.
 */
is_within: boolean, };

/**
 * Colours as a style sheet writes them; each is a plain one (`is_colour`).
 */
export type Colours = { letters: string | null, ground: Ground | null, 
/**
 * Of the line under the words.
 */
line: string | null, };

/**
 * What the block that shows the table says of this column goes too. A formula that uses it stays, and says what it lacks.
 */
export type ColumnOff = { page: PageId, block: BlockId, name: PropertyName, };

/**
 * Lines of an old text and of today's.
 */
export type Compared = { "Same": Array<string> } | { "Other": { then: Array<Array<LinePart>>, now: Array<Array<LinePart>>, } };

/**
 * What was begun is exchanged for what was chosen from the menu under it (16, W12): a step of its own, together with the
 * `id::` that a block may need for the link to it.
 */
export type Complete = { 
/**
 * In front of the signs with which it was begun.
 */
at: Spot, 
/**
 * These signs, the words, and what closed them; none, if it was not begun but chosen elsewhere.
 */
letters: Letters, into: Chosen, 
/**
 * A blank comes behind a link, if there is none (02).
 */
with_blank: boolean, };

export type Connect = "All" | "Any" | "NotAll";

/**
 * For the clipboard: the text, and which blocks it was made of (C11).
 */
export type Copied = { text: string, clip: Clip, };

/**
 * A span in the time record of a task began or ended at another time (06). It stood open for a while: the span is known by
 * what it said then, and if it doesn't say that any more, nothing is done.
 */
export type Correct = { page: PageId, block: BlockId, old: Span, 
/**
 * So many spans above it say the same.
 */
before: number, new: Span, };

/**
 * What the next time is counted from.
 */
export type CountedFrom = "Planned" | "NextToCome" | "Finished";

/**
 * The page gets a file with nothing in it, so that it is there before anything is written on it (chapter 04).
 */
export type CreatePage = { page: PageId, 
/**
 * Whoever wished has seen that there was no file. Today gets its template first (06), and has one by that: then it is
 * made as he wished.
 */
was_free: boolean, };

/**
 * Where the cursor of a window was when its user acted, and where an act leaves it (C14).
 */
export type Cursor = "Stays" | { "At": Spot } | { "Selects": { page: PageId, blocks: Array<BlockId>, } };

/**
 * As `Delete`, wished for when the clipboard has the blocks (C11). Links to them follow the paste, and until then lead nowhere.
 */
export type Cut = { page: PageId, blocks: Array<Seen>, 
/**
 * As in `Delete`.
 */
unseen: boolean, };

/**
 * The key: no task, to do, doing, done, and no task again. As Logseq's key does it. A state that is not of
 * the round begins it. Each of several blocks goes on from its own, also as there.
 */
export type Cycle = { page: PageId, blocks: Array<BlockId>, };

/**
 * Which of the two dates of a block: when one means to work on it, or when it must be done.
 */
export type DateKind = "Scheduled" | "Deadline";

export type Day = { year: number, month: number, day: number, };

/**
 * A day that keeps its tasks.
 */
export type DayStayed = { name: PageName, why: Reason, };

/**
 * All blocks that go, also those under others and in folds, with the words they had when they were seen (C6).
 */
export type Delete = { page: PageId, blocks: Array<Seen>, 
/**
 * The window did not show all of them, as some were folded away: then he is told how many went.
 */
unseen: boolean, };

/**
 * The page goes with all that stands on it by now, and its file to the trash: here the page was meant and not its
 * words, so C6 does not hold. Afterwards it is a page without a file, and whoever types there begins it anew (R5).
 */
export type DeletePage = { page: PageId, 
/**
 * What it said when the user was asked (`page::print_of_page`).
 */
print: Print, 
/**
 * As the question called it (`Directory::unmistakable`); `None`: nobody was asked.
 */
called: PageName | null, };

/**
 * What is in force. A new setting: a field here, a line in `DeviceSetting`, one in `with` and one in `default`.
 */
export type Device = { dress: Dress, 
/**
 * Those made by others that he has loaded.
 */
themes: Array<MadeTheme>, language: Spoken, 
/**
 * The outline begins at the right: its bullets, its guide lines, its depth. `None`: as the language is read.
 */
outline_from_right: boolean | null, 
/**
 * Tine remembers which names were chosen for which words, and lists those first (chapter 07).
 */
habits: boolean, video_paste: boolean, 
/**
 * Chinese names are found by their Pinyin, too (chapter 07).
 */
pinyin: boolean, 
/**
 * So many backups of each graph are kept (chapter 12).
 */
backups: number, 
/**
 * Brackets and quotes close themselves.
 */
closes_pairs: boolean, 
/**
 * For a half-typed name Enter takes it as it is typed, not the page that begins so.
 */
own_words_first: boolean, 
/**
 * A picked link gets a blank behind it.
 */
blank_behind_link: boolean, 
/**
 * A plain click on a reference shows the block by itself, not on its page (chapter 04).
 */
reference_zooms: boolean, arrows: Arrows, 
/**
 * Lines of code that are too long go on below; otherwise the code scrolls sideways (chapter 03).
 */
wraps_code: boolean, 
/**
 * What the topmost row stands under stays at the top while one scrolls (chapter 02).
 */
pins_parents: boolean, 
/**
 * Without bullets, and Enter makes a line in the text.
 */
document_mode: boolean, 
/**
 * Undo and Redo take only what was done on the page one is on (chapter 02).
 */
undoes_here: boolean, 
/**
 * Unfinished tasks are fetched from so many days before today; 0: from the last one with notes (chapter 06).
 */
carries_from: number, 
/**
 * What a carried task stands under comes along.
 */
carries_outline: boolean, 
/**
 * Carried tasks stand under a heading.
 */
carries_heading: boolean, 
/**
 * Beside the title of a day stands a button that carries its tasks.
 */
offers_to_carry: boolean, 
/**
 * How new files beside the notes are called (chapter 03): `<name>` is their own name, `<date>` and `<time>` when they came.
 */
file_names: string, 
/**
 * What draw.io drawings are edited in (chapter 03); empty: draw.io, where its own packages put it.
 */
drawio_program: string, 
/**
 * The same for those of Excalidraw; empty: he is asked, as it has no program of its own.
 */
excalidraw_program: string, 
/**
 * Of a nested name a link shows the shortest unmistakable ending (chapter 04).
 */
short_names: boolean, 
/**
 * In the box for captures Enter files at once instead of making a new block (chapter 15).
 */
capture_enter_files: boolean, 
/**
 * That box stays ready in memory behind the windows; `None`: nothing was ever captured, and it doesn't.
 */
capture_ready: boolean | null, 
/**
 * Opens it from any program, where the desktop lets us; empty: none is wanted.
 */
capture_key: string, 
/**
 * Light, warm or dark pages in the PDF reader (chapter 11).
 */
pdf_tone: PdfTone, 
/**
 * Show the small "?" help button at the bottom corner of the window (chapter 18).
 */
help_button: boolean, 
/**
 * Arrangements can have names (chapter 10); otherwise nothing is seen of that, and those there are wait.
 */
workspaces: boolean, 
/**
 * How large everything is, in hundredths of what it is at first.
 */
size: number, 
/**
 * An icon in the system tray or the menu bar (chapter 19); the other two hold only with it.
 */
tray: boolean, 
/**
 * A window that is minimised goes there.
 */
tray_minimized: boolean, starts_in_tray: boolean, };

/**
 * One of them. In the file each stands in a line of its own: `{"Look":"Dark"}`.
 */
export type DeviceSetting = { "Look": Look } | { "Colours": Theme } | { "Themes": Array<MadeTheme> } | { "Accent": number | null } | { "OwnAccent": string } | { "Style": Style | null } | { "TextFont": string | null } | { "TitleFont": string | null } | { "CodeFont": string | null } | { "Width": number } | { "WideWidth": number | null } | { "Wide": boolean } | { "OneGuide": boolean } | { "Thread": Thread } | { "ThreadWidth": number } | { "ThreadColour": ThreadColour } | { "EmbedsShaded": boolean } | { "EmbedSources": boolean } | { "CountsFolded": boolean } | { "WebLinks": WebLinks } | { "MissingLinks": MissingLinks } | { "Authors": AuthorMarks } | { "Language": Spoken } | { "OutlineFromRight": boolean | null } | { "Habits": boolean } | { "VideoPaste": boolean } | { "Pinyin": boolean } | { "Backups": number } | { "ClosesPairs": boolean } | { "OwnWordsFirst": boolean } | { "BlankBehindLink": boolean } | { "ReferenceZooms": boolean } | { "Arrows": Arrows } | { "WrapsCode": boolean } | { "PinsParents": boolean } | { "DocumentMode": boolean } | { "UndoesHere": boolean } | { "CarriesFrom": number } | { "CarriesOutline": boolean } | { "CarriesHeading": boolean } | { "OffersToCarry": boolean } | { "FileNames": string } | { "DrawioProgram": string } | { "ExcalidrawProgram": string } | { "ShortNames": boolean } | { "CaptureEnterFiles": boolean } | { "CaptureReady": boolean } | { "CaptureKey": string } | { "PdfTone": PdfTone } | { "HelpButton": boolean } | { "Tray": boolean } | { "TrayMinimized": boolean } | { "StartsInTray": boolean } | { "Workspaces": boolean } | { "Size": number };

export type Direction = "LeftToRight" | "RightToLeft";

export type Done = { submit: Array<Submission>, shown: Shown, };

/**
 * It is offered again after a start, to be copied.
 */
export type DraftLeft = { 
/**
 * What its row and its column were called.
 */
row: string, field: string, text: string, };

/**
 * A picture whose file holds a drawing that can still be edited in its own program (chapter 03).
 */
export type DrawingKind = "Drawio" | "Excalidraw";

/**
 * All that says how a window looks. One without a core has it, too: `app/src/wears.js` puts each on the page under its name here.
 */
export type Dress = { look: Look, colours: Theme, 
/**
 * The one made by others that `colours` names.
 */
made: MadeTheme | null, 
/**
 * Of what is chosen or can be pressed: only its hue in degrees, as how light it is follows from the colours round it. `None`:
 * as those have it.
 */
accent: number | null, 
/**
 * Instead of it: any colour, `#rrggbb`, taken as it is.
 */
own_accent: string | null, 
/**
 * How titles and headings stand out. `None`: as the theme has it.
 */
style: Style | null, 
/**
 * Fonts of this device for the text, for titles and headings, and for code. `None`: as the style has them.
 */
text_font: string | null, title_font: string | null, code_font: string | null, 
/**
 * The column of the text is so many pixels wide, in wide mode so many. `None`: as wide as there is room.
 */
width: number, wide_width: number | null, wide: boolean, 
/**
 * The guide lines of all depths in one colour, not each in its own.
 */
one_guide: boolean, 
/**
 * The path from the row with the cursor to the outermost one over it, or a thread along every branch: how wide, in which colour.
 */
thread: Thread, thread_width: number, thread_colour: ThreadColour, 
/**
 * What is embedded stands on a ground of its own; else only the line beside it says so.
 */
embeds_shaded: boolean, 
/**
 * An embedded block says from which page it is.
 */
embed_sources: boolean, 
/**
 * Behind a folded block stands how many blocks are under it (chapter 02).
 */
counts_folded: boolean, web_links: WebLinks, 
/**
 * Links to pages not made yet.
 */
missing_links: MissingLinks, 
/**
 * How blocks that somebody else wrote are marked (chapter 11).
 */
authors: AuthorMarks, };

/**
 * The blocks once more, with all that is under them, below or above themselves. The copies are new blocks, without the
 * `id::`, so links lead to the old ones, and without the name of a template, which only one can have. Whoever writes goes on in the copy.
 */
export type Duplicate = { page: PageId, blocks: Array<BlockId>, below: boolean, };

/**
 * What came of a wish. Its changes are made one after the other, each on what the last has left.
 */
export type Edit = Array<Change>;

export type EditCondition = { "Put": [number, Predicate] } | { "Add": [number | null, Predicate] } | { "Delete": number } | { "Toggle": number } | { "Group": [number, Connect] } | { "Ungroup": number } | { "Move": [number, number] } | { "Blocks": boolean } | { "Swap": [number, number] };

/**
 * A section that stands in another: what a block embeds, or what was put under a row.
 */
export type Embed = { section: number, 
/**
 * The one that the column was given.
 */
within: number, 
/**
 * The one that was put under a row (`put_under`), if it is that or stands in it.
 */
told: number | null, 
/**
 * The row under which it stands.
 */
holder: Holding, 
/**
 * What that row's text embeds: the first, or a later one. `None`: it was put there.
 */
nth: number | null, page: SectionPage, };

export type Ends = "Waiting" | "Gone" | "InItself" | "TooDeep";

/**
 * Splits the block at the spot, or adds a line in code, a quote and the like (`on_enter`), whose empty last line it leaves.
 * The first given stamp is the new block's, the second the line break's. The part above the cursor stays the block it was, with its children and everything that belongs to it.
 * A list in the text goes on with another line, one of numbered blocks with another block, and an empty one ends it.
 */
export type Enter = { spot: Spot, };

/**
 * Enter in document mode (02): as `Enter` in lists, code, quotes and the like; in words it adds a line and splits nothing.
 */
export type EnterInText = { spot: Spot, };

/**
 * Letters go: a selection, or the one beside the cursor.
 */
export type Erase = { letters: Letters, };

/**
 * What must still be so for the wish to make sense (C5).
 */
export type Expects = "Nothing" | { "Words": { page: PageId, blocks: Array<Seen>, } } | { "Page": { page: PageId, print: Print, } };

/**
 * A column that is worked out, or, without a name, the filter (09). As he typed it, also if nobody can read it.
 */
export type Expression = { name: PropertyName | null, source: string, };

export type Fate = "Stands" | { "Erased": string } | { "Hidden": string } | { "Taken": Seat };

/**
 * Something about a block or a page: a column, or by what results are sorted and grouped (09).
 */
export type Field = "Title" | "State" | "Priority" | "Scheduled" | "Deadline" | "Due" | "Tags" | "Page" | { "Property": PropertyName } | { "Formula": PropertyName };

export type FieldRow = { page: PageId, 
/**
 * `None`: it is the page that says it.
 */
block: BlockId | null, };

/**
 * Narrows the list of what links to a page (chapter 04): kept in the page's own properties, as Logseq does.
 */
export type Filter = { page: PageId, filters: Filters, };

/**
 * Names of pages, and states of tasks (`TODO`).
 */
export type Filters = { 
/**
 * All of these are to be there,
 */
with: Array<PageName>, 
/**
 * and none of these.
 */
without: Array<PageName>, };

export type FirstCopy = { "Whole": { folder: string, missing: Array<string>, links: Array<string>, } } | { "Stuck": { why: string, has_notes: boolean, } };

/**
 * Hides what stands under some blocks, and shows it under others; one step, also for a whole page.
 */
export type Fold = { page: PageId, shut: Array<BlockId>, open: Array<BlockId>, };

/**
 * What is asked of some blocks and all that is under them.
 */
export type Folding = "Shut" | "Open" | "ShutLevel" | "OpenLevel" | { "Depth": number | null } | "ShutAll" | "Under";

/**
 * These words get a formatting, or lose it if they have it.
 */
export type Format = { 
/**
 * Where the cursor is: counts if no words are selected.
 */
at: Spot, letters: Letters | null, how: Formatting, };

export type Formatting = "Bold" | "Italic" | "Strike" | "Highlight" | "Code" | { "Link": string | null } | { "Colour": string | null };

export type Found = { "Kinds": Array<PropertyKind> } | { "Conditions": Builder } | { "Proposed": { Ok : Proposal } | { Err : string } } | { "Names": Array<Name> } | { "Endings": Array<string> } | { "Blocks": Array<Section> } | { "Used": Array<Used> } | { "Outline": Outline } | { "Around": Around } | { "Text": string } | { "InColumn": Array<InColumn> } | { "Taken": Taken } | { "Printed": Printable } | { "Quotes": Array<Quote> } | { "NotRun": NotRun };

/**
 * A block to be put. The depth counts from the place: the first has 0. Its letters are one run.
 */
export type Fresh = { id: BlockId, depth: number, text: string, first: Stamp, };

export type FromDays = { "Page": PageId } | "LastWithNotes" | { "Last": number };

/**
 * Messages sent from an isolated PDF reader view back to its notes window (17, H11).
 */
export type FromReader = "Ready" | "Sharp" | { "Place": { kept: string, calm: boolean, search: string | null, } } | { "Ways": { back: boolean, forward: boolean, } } | "Did" | "Focused" | { "Leave": { backward: boolean, } } | { "SetTone": PdfTone } | "SecondView" | "Reload" | { "Undo": { again: boolean, } } | "OpenElsewhere" | { "OpenExternal": { address: string, } };

export type FromWindow = { "Measure": { activity: "Opening" | "Window" | "Search" | "References" | "Query" | "Edit" | "Notice" | "Refusal" | "Unsaved" | "InputMethod" | "DrawingFailed" | "AnswerFailed" | "WindowLost" | "KeyToFrame" | { "Typed": number } | "DriveFull" | "NoRights" | "ChangedElsewhere" | "CannotRead" | "FileBusy" | "FolderGone" | "CannotLog" | "CannotBackUp" | "ReadOnly" | "MissingTemplate", ms: number | null, } } | { "Inspect": "Preview" | "Clear" | { "Logging": boolean } | { "Save": number } } | "Reread" | { "Compare": { ticket: number, pasted: string | null, } } | "StopComparing" | { "SaveText": { name: string, text: string, save: string, cancel: string, } } | { "Submit": { number: number, wish: Wish, } } | { "PageOf": PageName } | { "NameOf": PageId } | { "PageOfBlock": GivenId } | { "Listen": Array<PageId> } | { "LastChanges": boolean } | { "Ask": { number: number, question: Question, most: number, 
/**
 * What this number asked is not shown any more; what was found for it is used if that serves this one.
 */
instead_of: number | null, } } | { "AskedNoMore": number } | { "DoAnswersStand": number } | "Given" | { "LastNumber": { request: number, number: number, } } | "Without" | { "Undelete": PageId } | { "FileShown": string } | { "FileShownNoMore": string } | { "BringsNoMore": number } | { "ClosesBehind": Array<string> } | { "CallOff": number } | { "Approve": string } | { "NotHere": string } | { "LeavesOffered": number } | "KeptTexts" | "Backups" | { "Shelves": string | null } | { "WouldDelete": PageId } | { "WouldRestore": BackupId } | "LeaveRestoreCut" | "LeaveFirstCopy" | { "OldTexts": PageId } | { "OldText": [PageId, OldText] } | "LooksNoMore" | { "Empty": PageId | null } | { "LookedBack": PageId } | "ShowBackups" | "ShowDiagnostics" | { "Forget": KeptId } | "Trash" | { "FromTrash": string } | "Copied" | { "InFront": boolean } | { "Arranged": { 
/**
 * The one with a name that it has, or had when this was so.
 */
of: number | null, 
/**
 * The last of `News::Renamed` that it has followed.
 */
renames: number, arrangement: Arrangement, } } | { "Workspace": WorkspaceWish } | { "IsAt": IsAt } | { "Visited": { of: number | null, page: PageName, } } | { "Deleted": PageName } | { "Chose": { typed: string, name: PageName, } } | { "OpenWindow": Show } | { "ShowInFront": Show } | { "Slip": string | null } | "OpenBox" | "HideBox" | { "SetDevice": DeviceSetting } | { "TakeTheme": string } | { "OwnStyles": { are_off: boolean, } } | { "OpenStyles": StylesOf } | { "TypedStyles": [StylesOf, StylesTyped] } | "LeavesTypedStyles" | { "StylesInOwnProgram": StylesOf } | { "Resize": number } | { "PlayFile": string } | { "EditDrawing": string } | { "ShowAsset": string } | { "PageFile": { page: PageName, shown: boolean, } } | { "PdfElsewhere": PdfFile } | { "OpenAddress": { address: string, 
/**
 * He has seen the whole address and said yes.
 */
is_sure: boolean, how: OpenHow, 
/**
 * Came from inside a PDF: even web and mail links ask first (chapter 11).
 */
from_pdf: boolean, } } | { "OutsidePdf": string } | { "ApproveOutsidePdf": string } | "Quit" | "Closed" | "MayBeHidden" | "MustBeSeen" | { "Git": GitAction };

export type GitAction = "Show" | { "On": { seconds: number, top: string, } } | { "Create": { seconds: number, } } | "Off" | "Now" | { "Unlock": number };

export type GitStatus = { 
/**
 * Seconds from one commit to the next at least. `None`: it is off.
 */
every: number | null, 
/**
 * The repository's folder; empty: there is none.
 */
top: string, 
/**
 * The graph is only a part of it.
 */
is_part: boolean, branch: string, 
/**
 * What it is called, its id, and when.
 */
last: [string, string, number] | null, 
/**
 * Of a repository that is the graph's alone.
 */
bytes: number | null, 
/**
 * Lines that were added to `.gitignore`.
 */
added: Array<string>, problem: GitStop | null, 
/**
 * Acts that have no commit of their own.
 */
missing: Array<string>, 
/**
 * Since when it is there.
 */
lock: number | null, };

/**
 * Why there is no commit. With the file, the lock, the hook, or what the system says.
 */
export type GitStop = "NoRepository" | "Untrusted" | { "Other": string } | "NoBranch" | "Unfinished" | "Signed" | { "Hook": string } | "NoList" | { "NotLaidOut": string } | { "Prepared": string } | { "Filter": string } | { "LineEnds": string } | { "Busy": string } | "Changed" | "Unsaved" | "Full" | { "Failed": string };

/**
 * These blocks get these `id::`, so that references can lead to them; one that has an id keeps it.
 */
export type GiveId = { page: PageId, ids: Array<[BlockId, GivenId]>, };

/**
 * Found out once, by whoever wishes, so that the act gives the same wherever it is done.
 */
export type Given = { time: Moment, 
/**
 * Those a window has given the new blocks and letters, for the core to call them the same. If it needs more, because the
 * window has done nothing or not seen all, it goes on with its own.
 */
stamps: Run, 
/**
 * Where the cursor of the window is at that moment; `Stays`: that is unknown, or there is none.
 */
cursor: Cursor, 
/**
 * The root of the section in which the user acted, if it shows one block and not a page (C15).
 */
within: BlockId | null, 
/**
 * The composition the letters belong to, or the paste, cut or drop, by a number of the window (T10).
 */
composition: number | null, 
/**
 * When the key was pressed that wrote or erased these letters, in milliseconds by the clock of the window (T10).
 */
pressed: number | null, 
/**
 * The stamps of links to files that were on their way to where he acted, as far as the window knew: he means the place
 * behind them, wherever they have come (T17).
 */
links: Array<Run>, };

/**
 * Letter case and the blanks around it make no other id.
 */
export type GivenId = { readonly "the id of a block": never };

/**
 * A row that shows what is under it as a grid.
 */
export type Grid = { section: number, block: BlockId, folded: boolean, rows: Array<GridRow>, };

export type GridRow = { block: BlockId, 
/**
 * The block of the row has words of its own.
 */
says: boolean, cells: Array<BlockId>, };

export type Ground = { 
/**
 * As a style sheet writes it.
 */
color: string, 
/**
 * So that letters are read on it; `None`: it goes with the window's look.
 */
is_dark: boolean | null, };

export type Group = { 
/**
 * The same for the same group in the next answer, and no other has it; not to be shown.
 */
key: string, 
/**
 * What its results have in common. Nothing: they have nothing there.
 */
of: Array<Piece>, results: number, shown: number, totals: Array<Totalled>, };

export type GroupBy = "Nothing" | { "Field": Field };

/**
 * Which of the two answers of a query that has two is meant (07: pages and blocks, each apart).
 */
export type Half = "Pages" | "Blocks";

/**
 * 1 to 6, or the level of the block's depth.
 */
export type Heading = { "Level": number } | "Auto";

/**
 * What a new sender is told first.
 */
export type Hello = { sender: Sender, 
/**
 * Of the stamps he makes.
 */
writer: number, settings: Settings, 
/**
 * So many times names have changed in this run (`News::Renamed`).
 */
renames: number, };

export type Hit = { 
/**
 * The page's head, if its properties fit.
 */
block: BlockId, 
/**
 * Its `id::`.
 */
id: GivenId | null, 
/**
 * 200 letters of what a user reads of it, without signs of the markup, to choose by; where it can be written in, the
 * page itself is shown. They are the first ones, or, if what was sought stands only further down, those around it.
 */
words: string, 
/**
 * Where in `words` the sought ones stand: from, to, counted as JavaScript counts.
 */
marks: Array<[number, number]>, 
/**
 * Only for `Mentions`: where the name stands. The first of them are those of `marks`, the others stand further down.
 */
mentions: Array<Mentioned>, 
/**
 * What it stands under, the topmost first.
 */
above: Array<Above>, 
/**
 * What a query found directly under it, and under that: shown within it, and no hits of their own.
 */
inside: Array<BlockId>, };

/**
 * The block that says what is embedded, and the section in which it stands.
 */
export type Holding = { section: number, block: BlockId, };

export type Icon = { "Words": string } | { "Picture": string };

/**
 * What stands in the field, as one writes it there; a cell shows it without brackets, and cut when it is long.
 */
export type InCell = { text: string, 
/**
 * Of every line and sign in which the field stands, also of those that don't count: whoever changes it replaces them all.
 */
was: Print, };

export type InColumn = { page: PageId, 
/**
 * `None`: it is the page that says it.
 */
block: BlockId | null, 
/**
 * `InCell::was`.
 */
was: Print, 
/**
 * It is found too, but stands within another result and is no row (`Hit.inside`).
 */
inside: boolean, };

export type InItsPlace = "Words" | "Embed" | "Label" | "Nothing";

/**
 * One of the three interface languages, after "as the system" is settled.
 */
export type InLanguage = "English" | "Chinese" | "Persian";

/**
 * A file that was deleted (chapter 12).
 */
export type InTrash = { 
/**
 * Its own name in the trash.
 */
name: string, 
/**
 * Where it was and goes back to, as far as that name says; `None`: only by hand.
 */
path: string | null, 
/**
 * The page it is.
 */
page: PageName | null, bytes: number, 
/**
 * Since it was changed last.
 */
seconds: number, };

/**
 * Blocks with everything under them, in the order of the page: each goes under the sister above it, behind what stands there.
 */
export type Indent = { page: PageId, blocks: Array<BlockId>, };

/**
 * A copy of the template that has this name now comes where pasted blocks go, its blanks filled (05). The template is found
 * when it is done, so it is never one that another program has changed since the list was opened.
 */
export type InsertTemplate = { at: PasteAt, name: string, };

/**
 * Letters by which something to do was looked for in a menu go, and it is done, in one step (16, W12). It is wished for as
 * if they stood there still. Not for what only the authority does: Undo, Redo, a kept text put back.
 */
export type Instead = { letters: Letters, then: What, };

/**
 * Where the user is in a window, for whoever asks from outside (16).
 */
export type IsAt = { show: Show, 
/**
 * Of several one below the other that with the cursor, else the topmost one that is seen; `None`: none is there yet.
 */
page: PageId | null, 
/**
 * With the cursor, or the first that is selected; in an embed it is of another page.
 */
block: BlockId | null, };

/**
 * Backspace at the start of `lower`, or Delete at the end of `upper`: two rows drawn next to each other in one section,
 * as the user saw them. `upper` is `None` for the first row of a section. Whether they may be joined, the act says (C10).
 */
export type Join = { page: PageId, upper: BlockId | null, lower: BlockId, };

/**
 * Several blocks become the first of them, one line each (chapter 02): the same as `Join`, one after the other, and refused as
 * a whole. What stood under them stands under the first, in order.
 */
export type JoinLines = { page: PageId, blocks: Array<BlockId>, };

/**
 * These are favorites from now on, the last ones on the page that arranges them (chapter 07). A page without a word becomes
 * such a page.
 */
export type Keep = { page: PageId, kept: Array<Kept>, };

/**
 * A search gets a name (07): the page of this name holds a query that asks the same and looks the same. One that is there
 * already, under this or any other name, stays as it is, but for one without a word.
 */
export type KeepSearch = { page: PageId, search: Search, };

/**
 * One of the favorites, as the page that arranges them says it in a bullet (chapter 07).
 */
export type Kept = { "Page": PageName } | { "Block": GivenId } | { "Heading": string };

/**
 * The number under which a text is kept.
 */
export type KeptId = { log: number, count: number, };

/**
 * `OfCore::PutBack` brings it back.
 */
export type KeptText = { id: KeptId, 
/**
 * The page it belongs to, by the name it had then; `page`: if there is one now.
 */
name: PageName, page: PageId | null, seconds: number, text: string, };

export type Kind = "Markdown" | "Org";

/**
 * In what a query is written.
 */
export type Language = "Logseq" | "Tine" | "Under";

/**
 * The cursor leaves the block, which gets its file form (P4), also that of the head. `state`: the one it had when the cursor came (C7).
 */
export type Leave = { page: PageId, block: BlockId, state: State | null, 
/**
 * At so many places the head had what is `page::astray` when the cursor came.
 */
astray: number, };

/**
 * A part that is not run while the others are; it is marked.
 */
export type LeftOut = { part: string, why: WhyLeftOut, };

/**
 * A stretch of text as the set of its letters, not as two ends (R4). `page` and `block` say where they stood when they
 * were seen; they are found wherever they went.
 */
export type Letters = { page: PageId, block: BlockId, runs: Array<Run>, };

/**
 * A row, said so that it is found again after a restart, when the blocks have other stamps.
 */
export type Line = { page: PageName, 
/**
 * It stands in the foot of that page, a reference: the page it is on.
 */
from: PageName | null, 
/**
 * The how-manieth of the page's rows it was, or of those of the reference, and the words it had.
 */
row: number, print: Print, };

/**
 * Of a line. `other`: the line stands on the other side, too, but for these words.
 */
export type LinePart = { text: string, other: boolean, };

/**
 * Makes a link to a page of each of these places, which say its name already (chapter 04: unlinked references).
 */
export type LinkMentions = { 
/**
 * The page, by a name of it.
 */
to: PageName, 
/**
 * In one block, as they were seen.
 */
letters: Array<Letters>, };

/**
 * What a link is to lead to that is copied for other programs.
 */
export type LinkTo = "Graph" | { "Page": PageName } | { "Block": GivenId };

/**
 * A link to a day at the spot, called as this graph calls its days. Without a day: the one whose page this is (06).
 */
export type LinkToDay = { spot: Spot, day: Day | null, };

/**
 * A graph in the list.
 */
export type Listed = { drawer: string, name: string, folder: string, stands: Stands, };

export type Look = "AsTheSystem" | "Light" | "Dark";

/**
 * One thing that is to be so from now on. `None`: the block says nothing of it any more, so it is as the query's text says, or
 * as usual.
 */
export type LookChange = { "Expression": { name: PropertyName | null, was: string | null, source: string | null, } } | { "View": View | null } | { "Sort": Array<SortBy> | null } | { "Group": GroupBy | null } | { "LargestFirst": boolean | null } | { "Sample": number | null } | { "Columns": { these: Array<Field> | null, as_logseq: boolean, } } | { "Fields": Array<Field> } | { "Totals": Array<TotalOf> | null } | { "Ways": boolean | null } | { "PagesToo": PagesBy | null };

/**
 * All that a block says of the look of its answer.
 */
export type Looks = { expressions: Array<Expression>, 
/**
 * Of these the kind is said, so they are columns also where no row has one (05).
 */
declared: Array<Field>, 
/**
 * Of the blocks and of the pages that are found, by the properties of ours.
 */
blocks: AnswerLook, pages: AnswerLook, 
/**
 * By Logseq's; its order counts in a table alone, as there.
 */
logseq: AnswerLook, 
/**
 * Beside the blocks that fit, pages are found too, as an answer of their own (07). `None`: only what the text asks for.
 */
pages_too: PagesBy | null, };

/**
 * As it was written, but for what this Tine doesn't use.
 */
export type MadeTheme = { id: string, name: string, author: string, light: { [key in string]: string }, dark: { [key in string]: string }, 
/**
 * Letters with feet for the text.
 */
has_serifs: boolean, 
/**
 * Days larger, today in the middle, without the calendar sign.
 */
has_large_days: boolean, 
/**
 * Under today, how many of its tasks are open and how many in progress.
 */
has_task_line: boolean, 
/**
 * Names of fonts, the best first.
 */
text_font: string | null, title_font: string | null, code_font: string | null, 
/**
 * How high a line of the text is, in pixels at the usual size.
 */
line: number | null, };

/**
 * The block is a template of this name from now on, and stays where it is (05).
 */
export type MakeTemplate = { page: PageId, block: BlockId, 
/**
 * `None`: it is none any more.
 */
name: string | null, 
/**
 * Else only what stands under it is inserted.
 */
with_parent: boolean, };

/**
 * How a part of a text is drawn. Marks may lie in one another.
 */
export type Mark = { from: number, to: number, kind: MarkKind, };

export type MarkKind = "Sign" | "Bold" | "Italic" | "Strike" | "Underline" | "Highlight" | "Code" | "Raised" | "Lowered" | "Keys" | { "Colored": Colours } | { "Becomes": { text: string, marks: Array<Mark>, } } | "Cloze" | "Footnote" | "Language" | { "CodeText": string } | "CodeBlock" | "Quote" | { "Box": string } | "Item" | "Fence" | "Rule" | { "Table": { head: boolean, sides: Array<Side | null>, } } | "Cell" | { "Bullet": string } | { "Shown": string } | { "BoxName": string } | { "Check": boolean } | { "Heading": number } | { "PageLink": PageName } | { "Tag": PageName } | { "Path": PageName } | { "BlockLink": GivenId } | { "Address": string } | { "State": State } | { "Priority": Priority } | { "Date": { which: DateKind, when: When, } } | "Property" | "PropertyName" | { "Typed": string } | "Plain";

/**
 * Where something that was sought stands in a row; the row may be folded away.
 */
export type Match = { section: number, block: BlockId, 
/**
 * In the row's text.
 */
at: number, to: number, 
/**
 * Only letters that one sees lie in it, so that other words can stand in their place.
 */
whole: boolean, };

/**
 * What `find` has found, and where it could not look.
 */
export type Matches = { places: Array<Match>, 
/**
 * Rows that embed something that isn't shown yet: their folds are shut, or its page is on its way.
 */
embeds: Array<Holding>, 
/**
 * Rows with a query whose answer isn't shown yet.
 */
answers: Array<Holding>, 
/**
 * The first match from the place on that was asked for; as many as there are, if none is behind it.
 */
first: number, };

/**
 * What a wish may change at most; else it is refused, whatever act it is (T11). Only whoever isn't a window is held to less
 * than everything.
 */
export type MayChange = "Nothing" | { "Block": { page: PageId, block: BlockId, } } | { "Page": PageId } | "Everything";

export type Mentioned = { letters: Letters, 
/**
 * Brackets round it would make a link there and change nothing else.
 */
can_link: boolean, };

export type MissingLinks = "Weaker" | "Dashed" | "Alike";

/**
 * Why a text can't be read as a formula.
 */
export type Mistake = "Empty" | "TooLong" | "TooLarge" | { "NotClosed": { start: number, end: number, } } | { "Unexpected": { start: number, end: number, } };

/**
 * A time as the clock of the device shows it.
 */
export type Moment = { day: Day, hour: number, minute: number, second: number, };

/**
 * Blocks with everything under them to another place, perhaps on another page.
 */
export type Move = { page: PageId, blocks: Array<BlockId>, to: Place, };

/**
 * All that is written on a page goes under what stands on another one, and a link to that one stays here: a day keeps its
 * date, but not its notes (chapter 04). What the page says of itself stays, too.
 */
export type MoveNotes = { page: PageId, to: PageId, };

/**
 * Blocks with everything under them to the end of a page: what is the last one there, the act finds out.
 */
export type MoveToEnd = { page: PageId, blocks: Array<BlockId>, to: PageId, };

/**
 * A name that leads to a page, or would if there were one.
 */
export type Name = { name: PageName, 
/**
 * It is another name of the page with this one, or in `Named` another spelling of the day.
 */
alias_of: PageName | null, 
/**
 * `None`: it exists only because something links to it.
 */
page: PageId | null, 
/**
 * Its page has been read, and nothing stands on it.
 */
is_empty: boolean, is_day: boolean, 
/**
 * Only where these names are an answer of their own.
 */
icon: Icon | null, 
/**
 * It has not in it what was typed, but sounds like it (`Asked::by_sound`); mostly `None`.
 */
by_sound: BySound | null, 
/**
 * It begins as was meant by what was typed, also by its sound: Enter may take it (Q68). Only where `typed` was asked for.
 */
begins: boolean, 
/**
 * So many blocks are its linked references, by whichever of its names (Q32); in `BesideLinksTo`: in so many entries.
 */
links: number, };

/**
 * Tab, or Shift+Tab (`out`), with the cursor in a block: a line of a list in its text goes below the one above it, or out
 * again; in code each line with selected letters stands further in, or out; anywhere else it is `Indent` or `Outdent` of `block`.
 */
export type Nest = { spot: Spot, 
/**
 * Selected letters of the block, from the spot on.
 */
over: Letters | null, 
/**
 * The block whose bullet he sees, which is moved else: in an embed's first row the one that holds the embed.
 */
page: PageId, block: BlockId, out: boolean, };

export type NeverCame = { name: string, 
/**
 * The page into which it was to be put.
 */
page: string, };

export type NewAt = "Above" | "Behind" | "Under" | "AsRow";

/**
 * An empty block beside or under these, and the cursor in it; nothing is split.
 */
export type NewBlock = { page: PageId, blocks: Array<BlockId>, at: NewAt, };

export type NewCell = { page: PageId, 
/**
 * `None`: it is the page's.
 */
block: BlockId | null, field: Field, 
/**
 * What stood there when it was opened (`page::written`).
 */
was: Print, 
/**
 * Or what the same hand has written there since: the answer that says so may still be on its way.
 */
or: string | null, 
/**
 * As one writes it there. Nothing: it goes.
 */
to: string, };

export type NewDate = "Off" | { "Day": Day } | { "When": When };

/**
 * Every answer and every change comes in this stream, in one order, and by no second way.
 */
export type News = { "Named": { name: PageName, page: PageId, } } | { "BlockIs": { id: GivenId, at: [PageId, BlockId] | null, } } | { "Page": PageNews } | { "Accepted": Accepted } | { "Refused": Refused } | { "Waits": Waits } | { "Pressed": { cause: Cause, press: Press, } } | { "InFiles": { ticket: number, all: boolean, 
/**
 * The pages it changed, before and after.
 */
pages: Array<[Page, Page]>, } } | { "Next": { number: number, } } | { "YourLast": { request: number, } } | { "Stands": { page: PageId, read_only: ReadOnly | null, } } | { "Settings": Settings } | { "Renamed": { 
/**
 * The how-manieth of this run: all hear the same ones, and who keeps names for several follows each once.
 */
number: number, pages: Array<[PageName, PageName]>, } } | { "StepsGone": Array<Step> } | { "Unsaved": Array<Unsaved> } | { "Kept": Array<KeptText> } | { "Slip": { to: string, goes_to: PageName, } } | { "Backups": BackupList } | { "Shelves": { Ok : Array<Shelf> } | { Err : string } } | { "WouldRestore": { backup: BackupId, would: { Ok : WouldRestore } | { Err : string }, } } | { "WouldDelete": { page: PageId, would: WouldDelete | null, } } | { "RestoreCut": RestoreCut | null } | { "FirstCopy": FirstCopy | null } | { "OldTexts": { page: PageId, texts: Array<OldTextSeen>, failed: string | null, } } | { "OldText": { page: PageId, from: OldText, beside: { Ok : Array<Compared> } | { Err : string }, } } | { "Emptied": { page: PageId | null, failed: string | null, } } | { "WordsWent": Array<WentFrom> } | { "Trash": { Ok : Array<InTrash> } | { Err : string } } | { "FromTrash": { 
/**
 * As `InTrash::name`.
 */
name: string, 
/**
 * Where it stands now, or why it is in the trash still.
 */
back: { Ok : string } | { Err : string }, 
/**
 * What the page is called that it is there.
 */
page: PageName | null, 
/**
 * Something else has its old place by now, so it got another name.
 */
is_beside: boolean, } } | { "FileStays": { file: string, why: WhyThere, } };

/**
 * Why a column can't have this name.
 */
export type NoColumnName = "CannotBe" | "IsNamed" | { "IsUsed": PageName } | "NotInFormula" | "NotInQuery" | "OfPrograms";

/**
 * Why a line has none.
 */
export type NoResult = { "NotRead": { start: number, end: number, } } | { "NoSuchName": { start: number, end: number, } } | { "NamedInVain": [string, number] } | { "Comma": string | null } | "Fixed" | "NoNumber" | "TooLarge";

export type NoTheme = { "NotOne": string } | { "Newer": string } | { "NotAllowed": string };

/**
 * Which cell could not be written, and why.
 */
export type NotInCell = { page: PageId, block: BlockId | null, field: Field, why: WhyNotInCell, };

export type NotRead = { page: PageId, name: PageName, why: string, };

/**
 * The whole query is not run, for this part of it: never half an answer.
 */
export type NotRun = { part: string, why: WhyNotRun, };

/**
 * Blocks become points of a numbered list, or are none any more. The numbers stand nowhere: the window counts.
 */
export type Number = { page: PageId, blocks: Array<BlockId>, 
/**
 * `None`: they are none any more if all are such points, else all become some.
 */
on: boolean | null, };

export type OfCore = { "Press": Press } | { "PutBack": PutBack } | { "Redo": UndoWhich } | { "Restore": Restore } | { "Set": Set } | { "Undo": UndoWhich };

export type Offered = { number: number, name: string, };

/**
 * Where a text of a page stands that it had.
 */
export type OldText = { "Backup": { backup: BackupId, file: string, } } | { "Version": string };

/**
 * A text that a page had.
 */
export type OldTextSeen = { from: OldText, 
/**
 * When it stood in the file, or was written there; in milliseconds since 1970.
 */
at: number, bytes: number, 
/**
 * Tine wrote it. `false`: another program did, or nobody knows.
 */
ours: boolean, 
/**
 * So many lines came with it and went, beside the one before in the history; `None`: nobody knows.
 */
changed: [number, number] | null, 
/**
 * So many of the words that went from the page without a notice does it have (`News::WordsWent`).
 */
had: number, };

/**
 * All that the clipboard has for whoever pastes now. No words: `null`.
 */
export type OnClipboard = { text: string | null, html: string | null, 
/**
 * Also a picture, if there is nothing else.
 */
files: Array<Offered>, };

/**
 * How a link asks to be opened (17, frame.ts).
 */
export type OpenHow = "Here" | "Tab" | "Front" | "Panel" | "Split";

/**
 * The first a window hears.
 */
export type Opening = { interrupted: boolean, log_redirected: boolean, hello: Hello, show: Show, 
/**
 * How the window was arranged when it was last there; it goes before `show`.
 */
arrangement: Arrangement | null, 
/**
 * The pages visited last in this graph, the latest first.
 */
recent: Array<PageName>, 
/**
 * The arrangements with a name.
 */
workspaces: Workspaces, 
/**
 * The settings of this device.
 */
device: Device, 
/**
 * How it all looks until he chooses.
 */
usual: Dress, 
/**
 * What he has written for this graph.
 */
styles: OwnStyles, 
/**
 * Which of the three languages the system speaks, for `Spoken::AsTheSystem`.
 */
system_language: InLanguage, 
/**
 * Their file, and why it can't be read: the usual ones hold.
 */
device_unread: string | null, 
/**
 * The arrangements with names could not be read. They are kept aside, and this is said once.
 */
are_workspaces_unread: boolean, 
/**
 * Where the graph is.
 */
folder: string, 
/**
 * Which Tine this is.
 */
version: string, 
/**
 * The last sign given to the window before its page could hear one: that one never comes.
 */
signs: number, 
/**
 * It is the box for captures (chapter 15); `show` is what stands in it.
 */
is_box: boolean, 
/**
 * Whether the key for it holds in the whole system.
 */
capture_key: CaptureKey, tray: Tray, };

export type Opens = "Page" | "Tag" | "Block" | "Language" | "Box" | "Placeholder" | "Property" | "Value" | "Command";

/**
 * Each goes behind its parent. The sisters that followed come under it, or stay, by the graph's setting.
 */
export type Outdent = { page: PageId, blocks: Array<BlockId>, };

/**
 * A page as an outline, to draw something else from it than the page: the favorites. Who writes in it is shown the page.
 * Always all of it, however few rows are asked for: what is made from it would be wrong with less.
 */
export type Outline = { 
/**
 * `None`: there is no such page.
 */
page: PageId | null, rows: Array<OutlineRow>, };

/**
 * Which page.
 */
export type OutlineOf = { "Named": PageName } | { "Page": PageId };

export type OutlineRow = { 
/**
 * With the words it has now, for an act that takes it away.
 */
block: BlockId, print: Print, depth: number, folded: boolean, is: Kept, 
/**
 * It says nothing else.
 */
asks: Asks | null, };

/**
 * The folder outside that he has not allowed.
 */
export type Outside = { folder: string, 
/**
 * `false`: he has said no, and is not asked by himself.
 */
asks: boolean, };

/**
 * What a window hears of them, at first and whenever it is otherwise.
 */
export type OwnStyles = { 
/**
 * `null`: there are none. While the file can't be used: as it was when it last could.
 */
text: string | null, 
/**
 * Those of this device, for all graphs; weaker than the graph's.
 */
of_device: string | null, 
/**
 * He has switched them off, until Tine is started again.
 */
are_off: boolean, trouble: StylesTrouble | null, 
/**
 * What he typed in them earlier isn't in the file yet; that is said once, by one window.
 */
lies_typed: boolean, 
/**
 * They name something of the web, which is not fetched; that is said once, by one window.
 */
name_the_web: boolean, 
/**
 * This device has not had any in this graph before: one window says once how they are switched off, before he needs it.
 */
are_new: boolean, };

/**
 * What a block says of itself as a template.
 */
export type OwnTemplate = { name: string | null, 
/**
 * The block itself is inserted, too.
 */
with_parent: boolean, 
/**
 * Something stands under it.
 */
has_children: boolean, };

/**
 * A page as a row of blocks, each with a depth. The first of the row is the head: everything before the first bullet.
 * It is always there, perhaps empty; nothing stands above or under it.
 */
export type Page = { id: PageId, 
/**
 * The name it was first mentioned by, or that of its file; a title in the head goes before it (P6).
 */
name: string, 
/**
 * Path in the graph; `None` as long as the page has no file.
 */
file: string | null, 
/**
 * What its file will be as long as it has none.
 */
will_be: Kind, 
/**
 * Each change of the page copies this list, not what is in it: 19 of the 22 µs that a letter takes on 4,000 blocks. It would
 * matter at some 40,000 (0.2 ms); then a list in parts of 64, with an index by id, ends it.
 */
row: Array<Block>, 
/**
 * Stamps that were given and not used, and where they lead (C4).
 */
leads: Array<[Run, Spot]>, 
/**
 * Only these are held, with all under them and what they stand under, and the head; `None`: all is.
 */
pieces: Array<BlockId> | null, };

/**
 * A page; it has one from its first mention on, file or not.
 */
export type PageId = number & { readonly "a page": never };

/**
 * How a page is called, as TypeScript has it: closed, so that no letter in it is compared or changed there. `near` makes one
 * of what was typed, says whether two are one, and `said` turns it into words. Rust has it as a `String` still.
 */
export type PageName = { readonly "the name of a page": never };

export type PageNews = { revision: number, page: Page, read_only: ReadOnly | null, 
/**
 * The file has not been read yet: once it is, the page comes whole again.
 */
unread: boolean, };

/**
 * When a page counts, of which words are asked for that its blocks have.
 */
export type PagesBy = "Name" | "Text" | "Either";

export type Parked = { show: Show, 
/**
 * As in `Visit`.
 */
kept: string | null, folded: boolean, };

/**
 * Some letters of a row, for a wish.
 */
export type Part = { 
/**
 * In front of them.
 */
at: Spot, letters: Letters, };

/**
 * A text from the clipboard as blocks: where Enter would put the next one, or in the place of an empty block; words, or
 * anything in code, at the cursor. Blocks that were cut are the same again (C11).
 */
export type Paste = { at: PasteAt, text: string, 
/**
 * Selected letters that go.
 */
instead_of: Letters | null, clip: Clip | null, 
/**
 * Exactly these letters, whatever they look like: all in one block (chapter 02).
 */
is_plain: boolean, };

/**
 * How it was asked for.
 */
export type PasteAs = "Usual" | "Plain" | "Link";

export type PasteAt = { "Spot": Spot } | { "Blocks": { page: PageId, blocks: Array<BlockId>, } };

/**
 * What a pasted text comes to in a row.
 */
export type Pastes = { "Letters": string } | { "Wish": What };

/**
 * Which PDF a view shows (22, O5; design/24-pdf.md).
 */
export type PdfFile = { "Graph": string } | { "Outside": string };

/**
 * Last remembered reading position for a PDF in this graph's drawer (never in the graph folder).
 */
export type PdfPlace = { file: PdfFile, kept: string, };

/**
 * How PDF pages look on this device (chapter 11).
 */
export type PdfTone = "Light" | "Warm" | "Dark";

/**
 * Words, or a link to a page.
 */
export type Piece = { wrong?: Wrong, words: string, page: PageName | null, 
/**
 * Of a cloze: to be seen only by who asks for it.
 */
covered: boolean, };

/**
 * Where a block stands: under a block or at the top, behind a sister and all that is under her, or as the first.
 */
export type Place = { page: PageId, under: BlockId | null, after: BlockId | null, };

/**
 * What a template fills in where it is used.
 */
export type Placeholder = "CurrentPage" | "Time" | "Today" | "Tomorrow" | "Yesterday";

/**
 * What a block says of when it is to be done, and how much it matters.
 */
export type Planned = { priority: Priority | null, scheduled: When | null, deadline: When | null, };

export type PluginCommand = { 
/**
 * By the plugin.
 */
name: string, label: string, };

/**
 * Why nothing came of a press, or of the beginning of a plugin; each is a sentence in the window.
 */
export type PluginFailed = "Ate" | "Slow" | "Died" | { "NotBegun": string } | "NotHere" | { "Fault": string } | "NotAllowed" | "Nowhere" | "Refused" | "Nothing";

/**
 * What of a plugin stands in the window.
 */
export type PluginShown = { name: string, 
/**
 * To be named in a press (`OfCore::Press`).
 */
sender: Sender, commands: Array<PluginCommand>, };

export type Predicate = { field: Subject, op: TestAs, value: string, to: string, };

/**
 * The user has chosen something that a plugin has added. It is done when the plugin has changed something because of it, with
 * `Wish::because_of`; until then it waits, and holds up nobody (T17).
 */
export type Press = { 
/**
 * The plugin, as the sender it is.
 */
plugin: Sender, 
/**
 * What was chosen, by the plugin's own name for it.
 */
command: string, 
/**
 * What it was chosen for, which needn't be where the cursor is. An Undo held to this page calls it off (T9).
 */
page: PageId | null, 
/**
 * `None`: for the page, or for several blocks.
 */
block: BlockId | null, };

/**
 * A fingerprint of the words a user sees in a block, not of its hidden lines (C5). Fits a number of JavaScript.
 */
export type Print = number;

/**
 * Localized labels from `words/en`, so no English sentence lives in Rust.
 */
export type PrintLabels = { comment: string, resolved: string, missing: string, empty_block: string, cycle: string, query_title: string, query_empty: string, query_no_results: string, hours: string, minutes: string, answer: AnswerLabels, box_names: { [key in string]: string }, 
/**
 * The columns of a table, but for properties and formulas.
 */
fields: { [key in string]: string }, };

export type PrintMargins = "Narrow" | "Normal" | "Wide";

export type PrintOutcome = "Printed" | "Saved" | "Cancelled" | "NotTold" | "NotThere" | { "Failed": string };

export type PrintPage = { name: PageName, page: PageId | null, expand_folded: boolean, comments: boolean, short_names: boolean, shows_arrows: boolean, document_mode: boolean, labels: PrintLabels, };

export type PrintPayload = { title: string, html: string, size: PrintSize, margins: PrintMargins, target: PrintTarget, sides: PrintSides, pictures: { [key in string]: string | null }, };

export type PrintRefusal = "StillReading" | "Absent" | "Empty" | { "Unreadable": string } | { "Unsaved": string } | "TooLarge" | { "Failed": string };

export type PrintRequest = { name: PageName, page: PageId | null, target: PrintTarget, expand_folded: boolean, comments: boolean, size: PrintSize, margins: PrintMargins, labels: PrintLabels, sides: PrintSides, save_label: string, cancel_label: string, };

/**
 * On which sides things stand in the window that asks (chapter 18).
 */
export type PrintSides = { is_mirrored: boolean, outline_from_right: boolean, };

export type PrintSize = "Small" | "Normal" | "Large" | "Huge";

export type PrintStart = { "Started": { ticket: number, } } | "Cancelled" | { "Refused": PrintRefusal };

export type PrintState = "Absent" | "Empty" | "TooLarge" | { "Ready": { html: string, } };

export type PrintTarget = "Printer" | "Pdf";

export type Printable = { title: string, icon: Icon | null, state: PrintState, pages: Array<PageId>, pictures: Array<string>, };

/**
 * `[#A]`, `[#B]`, `[#C]`.
 */
export type Priority = "A" | "B" | "C";

/**
 * A property, and what stands in it (chapter 05).
 */
export type PropertyKind = { name: PropertyName, kind: ValueKind, 
/**
 * Its page says so with `tine.type::`; else it is what most of its values are.
 */
declared: boolean, many: boolean, 
/**
 * So many of its values are of another kind.
 */
wrong: number, choices: Array<string>, };

/**
 * Which properties lead to pages, by their names and by what stands in them (chapter 05).
 */
export type PropertyLinks = { 
/**
 * The name of a property is a link to the page of that name.
 */
by_name: boolean, 
/**
 * But for these.
 */
not_by_name: Array<PropertyName>, 
/**
 * Values that are lists of names, as `tags` is.
 */
lists: Array<PropertyName>, 
/**
 * Links in these values don't count.
 */
without_links: Array<PropertyName>, };

/**
 * The name of a property. Two spellings are one name if they differ only by letter case, or by hyphen, underscore and blank.
 */
export type PropertyName = { readonly "the name of a property": never };

/**
 * A change of a query, to be handed in.
 */
export type Proposal = { letters: Letters, 
/**
 * To stand there instead.
 */
text: string, 
/**
 * What the block says now.
 */
print: Print, 
/**
 * Logseq has no word for it, so all of the query is in Tine's language then.
 */
leaves_logseq: boolean, };

/**
 * Which pages, as he who publishes chooses them.
 */
export type PublishChoice = { 
/**
 * Only those it finds, or on which it finds something; the site is kept in the graph's folder then.
 */
query: AskedQuery | null, 
/**
 * All that are not marked as private.
 */
all: boolean, comments: boolean, 
/**
 * Its readers see the query, too.
 */
shows_query: boolean, };

export type PublishRequest = { choice: PublishChoice, 
/**
 * The pages he has seen in the list; if there are others by now, nothing is written.
 */
seen: Array<PageId>, 
/**
 * Of a query's site only the name counts, and the size.
 */
place: SitePlace, 
/**
 * A query's site of this name, if there is one.
 */
replaces: boolean, };

/**
 * What came of it, for him who publishes.
 */
export type PublishedSite = { 
/**
 * The folder with `index.html`.
 */
folder: string, pages: number, 
/**
 * Not marked, but the word "public" stands in their first lines.
 */
doubtful: Array<string>, 
/**
 * Those that weren't in the site that stood there.
 */
new: Array<string>, 
/**
 * Meant, but marked as private.
 */
private: Array<string>, missing: Array<string>, too_large: Array<string>, };

/**
 * Which pages are published, by what the settings file says (chapter 15). `public::` of a page goes before.
 */
export type Publishing = "Marked" | "All" | { "Unclear": string };

/**
 * A kept text goes back to the page it belongs to (C12).
 */
export type PutBack = { text: KeptId, };

/**
 * The page gets its old title back after one that another page has: links and file have kept the old name (`TitleIsTaken`),
 * and those with the other name are the other page's.
 */
export type PutTitleBack = { page: PageId, title: PageName, };

/**
 * A row whose text holds a query.
 */
export type QueryRow = { section: number, block: BlockId, 
/**
 * The first in the text; its place is one of the row.
 */
query: QueryText, 
/**
 * The text says nothing else.
 */
is_all: boolean, folded: boolean, };

/**
 * A query as it is written in a block.
 */
export type QueryText = { 
/**
 * All of it, in bytes: `{{query …}}`, or the lines from `#+BEGIN_QUERY` to `#+END_QUERY`.
 */
part: { start: number, end: number, }, language: Language, 
/**
 * What `Query::read` reads.
 */
text: string, title: string | null, 
/**
 * It is to be folded at first.
 */
collapsed: boolean, 
/**
 * What the block's properties say of how the answer looks.
 */
looks: Looks, 
/**
 * It speaks of the page in view, so on another page it is another question.
 */
asks_here: boolean, 
/**
 * Nobody has written yet what is to be found.
 */
asks_nothing: boolean, };

export type Question = { "Names": { typed: string, } } | { "Named": { names: Array<PageName>, } } | { "Endings": { names: Array<PageName>, } } | { "BlocksOf": { ids: Array<GivenId>, } } | { "TemplateNamed": { name: string, } } | { "Quotes": { ids: Array<GivenId>, } } | { "Outline": OutlineOf } | { "Pages": { under: PageName | null, } } | { "Around": { page: PageName, } } | { "Days": { today: Day, ahead: boolean, } } | { "Words": { typed: string, on: PageId | null, } } | { "ToLink": { typed: string, but: BlockId, } } | { "LinksTo": { page: PageName, words: string, filters: Filters | null, } } | { "BesideLinksTo": { page: PageName, words: string, filters: Filters | null, typed: string, } } | { "Mentions": { page: PageName, words: string, filters: Filters | null, } } | { "BesideMentions": { page: PageName, words: string, filters: Filters | null, typed: string, } } | { "RefersTo": { id: GivenId, } } | { "Properties": { typed: string, } } | { "Values": { of: string, typed: string, } } | "Kinds" | { "Query": AskedQuery } | { "Building": [AskedQuery, Building] } | { "QueryAsText": AskedQuery } | { "InColumn": [AskedQuery, PropertyName] } | { "Take": Take } | { "Print": PrintPage };

/**
 * The properties whose lines no row shows, also while one writes there: what programs keep for themselves, and these besides (P9).
 */
export type Quiet = Array<PropertyName>;

export type Quotable = { page: PageId, block: BlockId, 
/**
 * The words it has now, for an act on it.
 */
print: Print, 
/**
 * The places in it are counted as JavaScript counts.
 */
says: Quoted, };

/**
 * What an `id::` leads to. As long as not all pages are read, or if one can't be, the block may be missing here and the count
 * too small.
 */
export type Quote = { id: GivenId, 
/**
 * `None`: no block has it.
 */
of: Quotable | null, 
/**
 * So many blocks refer to it or embed it, as `RefersTo` lists them.
 */
refers: number, };

/**
 * As the window gets it, with the places of `text` as JavaScript counts them: only `Quotation::in_units` makes one.
 */
export type Quoted = { 
/**
 * Empty if the block has no words.
 */
text: string, marks: Array<Mark>, 
/**
 * Pictures, formulas, and references of its own.
 */
slots: Array<Slot>, 
/**
 * Of a task: is it done, or cancelled? So its box is ticked, and `Tick` opens it again.
 */
ticked: boolean | null, 
/**
 * It says more than this line.
 */
more: boolean, };

/**
 * Why a page is shown and not written in (T14).
 */
export type ReadOnly = "MergeMarkers" | "NoText" | "NotWritableBack" | { "FileOf": string } | { "CannotRead": string } | "LeftOut" | { "BreaksTine": string } | "Published" | "NoSettings";

/**
 * Logical rectangle of a child reader webview inside its notes window.
 */
export type ReaderBounds = { x: number, y: number, width: number, height: number, };

/**
 * Reader-local commands that can be triggered from the window or shortcuts.
 */
export type ReaderCommand = "Find" | "FindNext" | "FindPrev" | "ZoomIn" | "ZoomOut" | "ZoomReset" | "FitWidth" | "FitPage" | "ToggleOutline" | "Rotate" | "Back" | "Forward";

/**
 * Events delivered from `app` to a notes window about its child PDF reader webviews.
 */
export type ReaderEvent = { "From": { id: string, message: FromReader, } } | { "Died": { id: string, } };

/**
 * Why a wish is not done; each has a sentence for the user in the window and on the command line.
 */
export type Reason = { "BreaksTine": string } | "CalledOff" | "CannotGoThere" | { "CannotJoin": Clash } | "CannotLog" | { "CannotWrite": [PageId, string] } | "ChangedByOthers" | { "ChangedSince": BlockId } | "DaysKeepTheirNames" | "DoesNotReadBack" | { "EmptyTemplate": string } | { "SaysOtherwiseThere": { words: string, } } | { "IsReferredTo": BlockId } | "LeadsNowhere" | { "NameIsAlias": { of: PageName, merge: RenamePage, take: RenamePage, } } | { "NameIsLinked": { again: What, name: PageName, links: number, on: Array<PageName>, } } | { "NameIsTaken": PageId } | "NameLeftOut" | { "TitleIsTaken": { page: PageId, name: PageName, old: PageName, } } | { "NewerStep": { page: PageId, name: PageName, } } | { "UndoneLater": { page: PageId, name: PageName, } } | { "NoAnswer": PageId } | { "CannotReadBackup": string } | { "NoBackup": string } | "NoDate" | "NoDay" | { "NotInCell": NotInCell } | { "NoColumnName": NoColumnName } | "NoHeading" | "NoName" | { "NoNextTime": BlockId } | { "PlaceIsGone": { files: Array<string>, } } | "NotWhole" | { "NoFile": PageId } | { "NoTemplate": string } | "NoFreeId" | "NoOldText" | "NotKept" | "NotKnown" | "NotAsAsked" | "NotAllowed" | "NotYet" | "NothingAbove" | "NothingToUndo" | "NothingToRedo" | "NothingToUndoHere" | "NothingToRedoHere" | "StepIsGone" | "OnlyCapitalsDiffer" | { "OtherSyntax": PageId } | "OverProperties" | { "PageChangedSince": PageId } | { "ReadOnly": [PageId, ReadOnly] } | "RenamesPage" | { "WouldMerge": { again: RenamePage, names: Array<PageName>, } } | "SettingsBroken" | { "TemplateIsTaken": { name: string, page: PageName, block: BlockId, } } | "TakenBack" | "TooLarge" | "WouldBeOfPage";

/**
 * These blocks stay where they are, and a reference to each comes there: they are dragged there with a key held down.
 */
export type Refer = { page: PageId, 
/**
 * Each with the `id::` that it gets if it has none.
 */
blocks: Array<[BlockId, GivenId]>, to: Place, };

/**
 * The list of what links to this page (chapter 04).
 */
export type ReferencesOf = { page: PageName, 
/**
 * `None`: by how long it is.
 */
folded: boolean | null, 
/**
 * The pages in it that are folded.
 */
pages: Array<PageName>, 
/**
 * Of a page that has nothing written on it, which could keep them.
 */
filters: Filters | null, };

/**
 * All of these must fit; what is empty asks for nothing.
 */
export type Refined = { 
/**
 * As it is typed in the search box, with all its forms.
 */
all: string, 
/**
 * One of these words.
 */
any: string, 
/**
 * These just so, one after the other.
 */
phrase: string, 
/**
 * None of these words.
 */
none: string, };

export type Refused = { answers: Answers, reason: Reason, };

/**
 * A picture goes out of a text, and its file into the trash if nothing else links to it (03). `letters`: as for `Resize`.
 * `file`: its way from the graph's folder. The act takes the link; the core does the rest when the page is saved without it.
 */
export type RemovePicture = { letters: Letters, file: string, };

/**
 * Another name of a page becomes another one: in its line of aliases, and where links use it. The page and its file keep
 * theirs (chapter 04).
 */
export type RenameAlias = { page: PageId, alias: PageName, name: PageName, 
/**
 * He has been told what else would lead there (`Reason::NameIsLinked`).
 */
is_sure: boolean, };

/**
 * A column of a table gets another name (09): the property in these rows, and what the block that shows the table says of it,
 * with its query, its formulas and its filter. All of it or nothing.
 */
export type RenameField = { 
/**
 * Those of the whole answer that had it when the user was told how many they are; one that comes later keeps its name.
 */
rows: Array<FieldRow>, old: PropertyName, new: PropertyName, 
/**
 * The block that shows the table.
 */
page: PageId, block: BlockId, };

/**
 * The page gets another name, and with it every page under it, their files, and all that carries the name: links, tags,
 * aliases, properties (chapter 04).
 */
export type RenamePage = { page: PageId, name: PageName, 
/**
 * He has been told what else would lead there (`Reason::NameIsLinked`).
 */
is_sure: boolean, 
/**
 * The page and those under it may become one with these, which have the name (`Reason::WouldMerge`).
 */
into: Array<PageId>, 
/**
 * The page takes the name from the one that has it as an alias (`Reason::NameIsAlias`).
 */
takes_alias: boolean, 
/**
 * It is called so by its title already, as another page is (`Reason::TitleIsTaken`), and had this name before; its
 * links and its file have it still.
 */
had: PageName | null, };

export type Repeat = { from: CountedFrom, every: number, unit: Unit, };

/**
 * Other words in the place of each of these (chapter 07). Where the letters no longer stand together as they were seen,
 * nothing is changed, and the user is told.
 */
export type Replace = { parts: Array<Letters>, text: string, };

/**
 * A picture in a text gets another size (03). `letters`: its link with what stands behind it, so that of two that read alike the
 * one is meant that was pulled. `width`: in hundredths of the room its row has; without it, its own size.
 */
export type Resize = { letters: Letters, width: number | null, };

/**
 * Notes are to be again as they were (chapter 12). What stands now is backed up first.
 */
export type Restore = { "All": BackupId } | { "Page": { page: PageId, from: OldText, } };

/**
 * The other files may be those of the backup already; the pages and the settings are not.
 */
export type RestoreCut = { backup: BackupId, 
/**
 * The one that was made just before it.
 */
before: BackupId | null, };

/**
 * The page is called by its title, so it had the new name as soon as that was typed; now the user has left the title, and
 * what carried the old name follows: its file, the pages under it, the links (chapter 04).
 */
export type Retitle = { page: PageId, 
/**
 * Its name before the title was changed.
 */
old: PageName, };

/**
 * The block's words are to be these; what stays the same keeps its letters.
 */
export type Rewrite = { page: PageId, block: BlockId, text: string, 
/**
 * As in `Add`; without one the block keeps the author it has.
 */
author: string | null, };

/**
 * A line-group of a column. Positions in `text` are those of JavaScript (UTF-16); hidden lines are not in it (W3).
 */
export type Row = { 
/**
 * Whose row it is: that of the column, or of an embed in it (W14).
 */
section: number, block: BlockId, depth: number, text: string, look: BlockLook, 
/**
 * It has blocks under it, and they are not shown.
 */
folded: boolean, has_children: boolean, 
/**
 * So many blocks are folded away under it, all levels together; what it embeds counts, too. 0: it is open.
 */
hidden: number, state: RowState, 
/**
 * In an embed's first row: whose bullet it has. What is done to the whole block is done to that one (W14).
 */
holder: Holding | null, 
/**
 * Why an embed that its text names isn't shown.
 */
ends: Ends | null, 
/**
 * `2.`, `b.` or `ii.`, if it is a point of a numbered list: what stands there instead of the bullet.
 */
number: string | null, 
/**
 * The spans in which the task was worked on, as its hidden time record says: how long it took stands behind its first line.
 */
worked: Array<Worked>, 
/**
 * Its `id::`: how many places refer to it stands there, too.
 */
id: GivenId | null, 
/**
 * Somebody else's words (chapter 11).
 */
author: Author | null, };

export type RowState = "Block" | "Head" | "Empty" | "Removed";

/**
 * A change of the rows of one section that a column was given, with those of the embeds in it: `gone` rows go at `at`, and these come in their place.
 */
export type Rows = { section: number, at: number, gone: number, rows: Array<Row>, };

/**
 * `len` stamps in a row, the first of them `first`. Letters are bytes.
 */
export type Run = { first: Stamp, len: number, };

export type Search = { asks: SearchFor, 
/**
 * How what it finds is shown, and whether pages are found beside the blocks.
 */
looks: Looks, 
/**
 * The page it was begun on, for a query that speaks of the page in view.
 */
here: PageName | null, };

export type SearchFor = { "Words": Refined } | { "Query": { text: string, language: Language, } };

/**
 * A block and the page it was on.
 */
export type Seat = { page: PageId, block: BlockId, };

/**
 * Blocks of one page, in its order.
 */
export type Section = { page: PageId, name: PageName, is_day: boolean, blocks: Array<Hit>, };

/**
 * What shows with today (chapter 06), by its key (`page::TodaySection`).
 */
export type SectionLeft = { section: string, folded: boolean, };

/**
 * What a section shows.
 */
export type SectionPage = { page: PageId, name: PageName, 
/**
 * By its path in the graph.
 */
file: string | null, 
/**
 * Which signs its text is formatted with.
 */
kind: Kind, 
/**
 * The day that it is the page of.
 */
day: Day | null, 
/**
 * It is a day with tasks that are neither done nor cancelled.
 */
has_open_tasks: boolean, 
/**
 * Why there is no cursor in it (T14).
 */
read_only: ReadOnly | null, 
/**
 * The page has not come yet, or its file has not been read: its rows are not all there.
 */
waiting: boolean, 
/**
 * It was to show one block, and that was removed, or never stood on the page.
 */
root_is_gone: boolean, };

/**
 * A block and the words it had when it was seen.
 */
export type Seen = { block: BlockId, print: Print, };

export type Selected = { section: number, blocks: Array<BlockId>, };

/**
 * Whoever wishes: the number of the log file he began under and a count, so that no two are ever called alike (T2).
 */
export type Sender = { log: number, count: number, };

/**
 * One entry of the graph's settings is changed (13, 18). It is no step of Undo (T9).
 */
export type Set = { setting: Setting, };

/**
 * The answer of the query in this block is to look otherwise from now on (08): kept in the block's properties.
 */
export type SetAnswerLook = { page: PageId, block: BlockId, 
/**
 * Pages are found, not blocks.
 */
of_pages: boolean, change: LookChange, };

/**
 * Cells of a table say something else (09): one that was written in, or several that were pasted into, filled or cleared.
 * All of it or nothing: if one can't take what it is to say, or says something else than when it was seen, no block changes.
 */
export type SetCells = { cells: Array<NewCell>, 
/**
 * A whole column goes with them.
 */
off: ColumnOff | null, };

/**
 * Gives these blocks a background colour by its name (Logseq: `background-color::`), or takes it off; one step.
 */
export type SetColour = { page: PageId, blocks: Array<BlockId>, colour: string | null, };

/**
 * The blocks are scheduled for a day or get a deadline, or lose it (06). It is chosen in a calendar that stood open for a
 * while: the date goes to those of them that are still there, with whatever words they have by now, or nowhere, and that is
 * said (S158).
 */
export type SetDate = { page: PageId, blocks: Array<BlockId>, which: DateKind, to: NewDate, };

/**
 * These blocks are read this way; `None`: each as its first word says. One step.
 */
export type SetDirection = { page: PageId, blocks: Array<BlockId>, direction: Direction | null, };

/**
 * Makes these blocks headings of a level, or ones that follow their depth, or plain again; one step. Those that can't have a
 * level stay as they are; if none of them can, it is refused.
 */
export type SetHeading = { page: PageId, blocks: Array<BlockId>, heading: Heading | null, };

/**
 * Gives the page an icon, or takes it away, Logseq's too (chapter 04). Letters go where Logseq has them, if it has any there.
 */
export type SetIcon = { page: PageId, 
/**
 * An emoji, a few letters, or a link to a picture of the graph.
 */
icon: string | null, };

/**
 * A code block gets another language, or none (03). `letters`: the line with which it begins, so that of two that begin
 * alike the one is meant that was pressed.
 */
export type SetLanguage = { letters: Letters, language: string, };

/**
 * The blocks get a priority, or lose it (06).
 */
export type SetPriority = { page: PageId, blocks: Array<BlockId>, priority: Priority | null, };

/**
 * A property of a block or of the page gets this value, or goes (05). The value stands on one line. `scheduled` and
 * `deadline` of a block are its dates (`SetDate`).
 */
export type SetProperty = { page: PageId, 
/**
 * `None`: of the page.
 */
block: BlockId | null, name: PropertyName, 
/**
 * `None`: it goes.
 */
value: string | null, 
/**
 * As in `Add`: a block becomes a comment by its `tine.quote`.
 */
sent: Moment | null, };

/**
 * The query in the block gets another title, or none if this is empty (08).
 */
export type SetQueryTitle = { page: PageId, block: BlockId, title: string, };

/**
 * The blocks are tasks in this state, or none any more (06).
 */
export type SetState = { page: PageId, blocks: Array<BlockId>, state: State | null, };

/**
 * One entry of the settings file, as the user wants it. Each means what the field of its name in `Settings` means.
 */
export type Setting = { "Favorites": Array<Kept> } | { "FavoritesPage": PageName | null } | { "Home": PageName | null } | { "Journals": boolean } | { "DayTitle": string } | { "DayTemplate": string | null } | { "PreferredKind": Kind } | { "LaterNow": boolean } | { "LogicalOutdenting": boolean } | { "TimeTracking": boolean } | { "SplitsInDocumentMode": boolean } | { "ClockSeconds": boolean } | { "AccentsCount": boolean } | { "FirstWeekday": number } | { "DatedWithToday": boolean } | { "DaysAhead": number } | { "Quiet": Quiet } | { "Shortcut": { command: string, keys: Array<string> | null, } };

/**
 * What `logseq/config.edn` says, with Logseq's value where it says nothing.
 */
export type Settings = { pages_folder: string, journals_folder: string, hidden: Array<string>, preferred_kind: Kind, 
/**
 * `/` in a page's name is `___` in its file's name, else `%2F`.
 */
triple_lowbar: boolean, 
/**
 * How the title of a day looks, and the name of its file.
 */
day_title: string, day_file: string, 
/**
 * Tasks run "later, now, done" instead of "to do, doing, done".
 */
later_now: boolean, logical_outdenting: boolean, 
/**
 * A folded block also hides all but its first line, so that headings stand alone (02).
 */
title_collapse: boolean, time_tracking: boolean, clock_seconds: boolean, 
/**
 * A search tells `léto` from `leto`.
 */
accents_count: boolean, 
/**
 * Enter makes new blocks in document mode too.
 */
splits_in_document_mode: boolean, 
/**
 * A list of references this long is folded at first, and its entries are open so many levels.
 */
references_fold_from: number, references_levels: number, properties: PropertyLinks, quiet: Quiet, 
/**
 * The day a week begins with in calendars, 0 for Monday to 6 for Sunday.
 */
first_weekday: number, 
/**
 * In order, without headings (07).
 */
favorites: Array<Kept>, 
/**
 * The page whose outline arranges the favorites instead, if it is there.
 */
favorites_page: PageName | null, 
/**
 * The page that opens first, instead of today.
 */
home: PageName | null, 
/**
 * Named sorts in the original EDN. The query reader recognizes only its allowed forms.
 */
query_transforms: string | null, 
/**
 * The user's own macros: their names, and what they become.
 */
macros: Array<[string, string]>, 
/**
 * There is a journal: Tine opens on today, and days begin with their template.
 */
journals: boolean, 
/**
 * The name of the template each day begins with.
 */
day_template: string | null, captures: Captures, 
/**
 * Open blocks with a date show with today (06): those of so many days to come, and what is overdue.
 */
dated_with_today: boolean, days_ahead: number, 
/**
 * The queries that show with today, each as it is written there, in this order. What is no query is among them, as whoever
 * runs it says what is wrong.
 */
queries_with_today: Array<string>, 
/**
 * Which pages are published (15).
 */
publishing: Publishing, shortcuts: Array<[string, Array<string> | null]> | null, };

/**
 * How a block shows what is under it (09).
 */
export type Shape = "Outline" | "Table" | "Grid" | "Answer";

/**
 * The backups of another graph.
 */
export type Shelf = { 
/**
 * By this they are asked for: `BackupId::of`.
 */
of: string, 
/**
 * Where it lay when it was last opened here, if anybody knows.
 */
graph: string | null, 
/**
 * It lies there still.
 */
is_there: boolean, backups: BackupList, };

/**
 * Up or down by one, past the end of the parent into the neighbouring one, and from day to day; where that is, the act
 * finds out.
 */
export type Shift = { page: PageId, blocks: Array<BlockId>, down: boolean, 
/**
 * The day that is shown there, if it was seen: it may be one that has no file yet, as something only names it.
 */
day: PageId | null, };

/**
 * What a window shows.
 */
export type Show = "Journal" | { "Page": PageName } | { "Block": Zoomed } | { "View": { name: string, about: About | null, } };

/**
 * What is to be drawn after something was wished or heard.
 *
 * A held row (W4) is never among the changes with another text than it has on the screen, but may come with another
 * depth or place. After typing, the row typed in is among them only if it is to read otherwise than it does on the screen.
 */
export type Shown = { 
/**
 * To be made one after the other, each on what the last has left.
 */
rows: Array<Rows>, 
/**
 * `embeds` would answer otherwise than before.
 */
embeds: boolean, 
/**
 * Where the cursor is now, in the text as drawn; `None`: this window has none.
 */
caret: Caret | null, 
/**
 * Where the letters end at which it stands, if some are selected.
 */
anchor: number | null, 
/**
 * The block in which the act that was wished leaves the cursor, also if it is no row here.
 */
made: BlockId | null, 
/**
 * The same place, or letters, by their stamps: for when this window's `near` is no more.
 */
place: Stamped | null, 
/**
 * Where an answer leaves the cursor, also if his stays where he is by now: for what he typed behind that wish, before he went on.
 */
behind: Stamped | null, 
/**
 * The blocks that an act left selected instead of a cursor, in the one place where they are so (C14).
 */
selected: Selected | null, 
/**
 * The row in which an Undo or a Redo changed something: it is to be seen (C14).
 */
undone: Undone | null, 
/**
 * Pages on which an act of this window left something, or an Undo changed something, that it doesn't show (C14).
 */
elsewhere: Array<PageId>, 
/**
 * What was changed on those pages; `None`: the page itself. A table that is drawn by others may show it all the same.
 */
changed_there: Array<[PageId, BlockId | null]>, 
/**
 * What an Undo has brought back is not shown, but the answers that are drawn here may show it, which come after the text: when
 * all of them know of it, `Near::answers_stand` is to be called.
 */
asks_answers: boolean, told: Array<Told>, refused: Array<Reason>, 
/**
 * The core has refused it: the number of the wish.
 */
refused_by: number | null, 
/**
 * The step of Undo that `told` is about, if it was done here, or in the box for captures.
 */
step: Step | null, 
/**
 * Pages whose title was another page's (`Reason::TitleIsTaken`), and is not any more.
 */
settled: Array<PageId>, 
/**
 * The wishes among them that the user has called off, by number.
 */
called_off: Array<number>, 
/**
 * Something wished here can only be done by the core, and has no answer yet: keys wait until a `Shown` says `false`
 * (W6).
 */
waits: boolean, };

export type Side = "Left" | "Center" | "Right";

export type SideBar = { open: boolean, 
/**
 * In pixels of the page.
 */
width: number, 
/**
 * The names of the sections that are folded.
 */
folded: Array<string>, };

/**
 * Signs that are written with the cursor in them.
 */
export type Signs = "BlockLink" | "Code" | "EmbedBlock" | "EmbedPage" | "Formula" | "FormulaBlock" | "PageLink" | "Property" | "Query" | "Table";

/**
 * In the folder `above` a folder of this name; all files that belong to the pages take up to `most` MiB.
 */
export type SitePlace = { above: string, name: string, most: number, };

/**
 * How large the text wants it: `{:width "50%"}` right behind the link, or Logseq's `{:height 300, :width 400}`. With a
 * width the height follows from the picture, so that it is never pressed out of shape.
 */
export type Size = "Own" | { "Part": number } | { "Wide": number } | { "High": number };

/**
 * A part of a text in whose place something else may be drawn, with all that belongs to it.
 */
export type Slot = { from: number, to: number, what: SlotKind, };

export type SlotKind = { "Picture": { file: string, name: string, size: Size, drawing: DrawingKind | null, } } | { "Media": { file: string, video: boolean, size: Size, grip: boolean, } } | { "Player": { site: string, source: string, } } | { "Moment": number } | { "Formula": { tex: string, display: boolean, opens: number, closes: number, } } | { "Calculated": { line: number, beside: Beside, } } | { "Code": { asks_language: boolean, } } | { "Tree": PageName } | { "Upcoming": null } | { "Worked": Array<Worked> } | { "Reference": GivenId } | { "Referred": GivenId } | { "Hidden": number };

/**
 * What stands directly under these blocks gets an order, each with everything under it. Which one, the window says by the
 * names it has seen: only there it is known how the user's language sorts.
 */
export type Sort = { lists: Array<Sorted>, };

export type SortBy = { field: Field, 
/**
 * For priorities that is from A on: A is the highest.
 */
descending: boolean, };

export type Sorted = { page: PageId, under: BlockId, 
/**
 * All that was seen directly under it, the first first.
 */
blocks: Array<BlockId>, };

/**
 * What is sought, as one piece.
 */
export type Sought = { text: string, 
/**
 * Case and accents count.
 */
exactly: boolean, };

export type Source = { "Block": GivenId } | { "Page": PageName };

/**
 * From when to when somebody worked on it, as the line says.
 */
export type Span = { from: Moment, to: Moment | null, };

export type Split = { 
/**
 * There is always one.
 */
tabs: Array<Tab>, front: number, };

/**
 * Each line of the block becomes a block, side by side; the first stays the block it was (C13).
 */
export type SplitLines = { page: PageId, block: BlockId, };

/**
 * The language of the interface, as chosen in the settings (chapter 18).
 */
export type Spoken = "AsTheSystem" | "English" | "Chinese" | "Persian";

/**
 * A position: behind a letter, or at the start of a block. `page` and `block` say where the letter stood when the spot
 * was taken; the spot goes with the letter, wherever that goes (R2).
 */
export type Spot = { page: PageId, block: BlockId, behind: Stamp | null, };

/**
 * Who made a letter or a block, and the how-manieth of his it is, in 52 bits, so that it fits a number of JavaScript.
 * Valid while the graph is open.
 *
 * The first writer, of whom all is that comes from files, has half of them: a file of a megabyte that another program writes
 * anew each second would use up in an hour the 2^32 that each of the others has.
 */
export type Stamp = number;

/**
 * A place in a row, or the letters that are selected there, as the user had it before him: whatever waits, or is done later, keeps
 * this and no number, for a number counts only until something else comes (W2, W6). Only `near` makes one (`stamped`), and only
 * `go_to` says where it is by then.
 */
export type Stamped = { readonly "only near makes one": never, readonly section: number, readonly block: BlockId, readonly spot: Spot, readonly letters: Letters | null };

/**
 * Blocks that are taken away are remembered in their place (R3).
 */
export type Standing = "Here" | "Removed" | { "Moved": PageId } | "Beyond";

export type Stands = "Here" | "Open" | "Closed" | { "Missing": string };

export type State = "Todo" | "Doing" | "Now" | "Later" | "Waiting" | "Wait" | "Started" | "InProgress" | "Done" | "Canceled" | "Cancelled";

/**
 * A step of Undo, called by the revision it made.
 */
export type Step = number;

/**
 * Letters that stand together and have stamps in a row.
 */
export type Stretch = { run: Run, fate: Fate, };

/**
 * How titles and headings stand out (`ui/src/shell/themes.css`), in whatever colours.
 */
export type Style = "Tine" | "Book" | "Dense";

/**
 * For who opens them to write.
 */
export type StylesHeld = { of: StylesOf, 
/**
 * What the file holds.
 */
text: string | null, 
/**
 * Typed before, and not in the file yet.
 */
typed: StylesTyped | null, 
/**
 * The file can't be read, for this reason: nothing can be written over it.
 */
unread: string | null, };

export type StylesOf = "Graph" | "Device";

/**
 * Why the file is not in force as it stands now.
 */
export type StylesTrouble = { "Unread": string } | "NotUtf8" | "CutOff";

/**
 * What is typed: in the place of `from` the file is to hold `to`. `null`: there is no file.
 */
export type StylesTyped = { from: string | null, to: string, };

/**
 * What came of something typed. Until it is `Saved`, it lies on this device.
 */
export type StylesWent = { "Saved": string } | "Open" | { "Changed": string | null } | { "Waits": string };

export type Subject = "Content" | "Task" | "Priority" | "Scheduled" | "Deadline" | "Created" | "Modified" | "Name" | "Day" | "Journal" | "Namespace" | "UsedAsTag" | "Ref" | "DirectRef" | "Tag" | "PageTag" | { "Property": PropertyName } | { "PageProperty": PropertyName };

/**
 * To be sent to the core as it is, in the order of the numbers.
 */
export type Submission = { number: number, wish: Wish, };

/**
 * The state word: from to do to doing, or later to now, and back. Any other state stays as it is.
 */
export type Switch = { page: PageId, block: BlockId, };

/**
 * A tab with its own past.
 */
export type Tab = { 
/**
 * It stands first, and keeps its page.
 */
pinned: boolean, 
/**
 * Under how many others it stands in the column of tabs.
 */
level: number, 
/**
 * In that column those under it are not shown.
 */
folded: boolean, visits: Array<Visit>, 
/**
 * The visit that is shown; those behind it can be gone forward to.
 */
at: number, };

export type Take = { from: TakeFrom, format: TakeFormat, indent: TakeIndent, blank_lines: boolean, max_depth: number | null, drop_brackets: boolean, drop_emphasis: boolean, drop_tags: boolean, drop_properties: boolean, comments: boolean, labels: TakeLabels, };

/**
 * What a run of an agent wrote is taken back, and nothing that anybody did since (chapter 16): a block that says what the
 * agent wrote goes, or says again what it said before; one that was changed since stays, and so does what stands over
 * something new. All pages at once, or none.
 */
export type TakeBack = { pages: Array<Written>, };

export type TakeFormat = "Text" | "Markdown" | "Org" | "Opml" | "Html";

export type TakeFrom = { "Page": { name: PageName, page: PageId | null, } } | { "Blocks": Array<[PageId, Array<BlockId>]> } | { "Query": AskedQuery } | { "LinksTo": { page: PageName, words: string, filters: Filters | null, } };

export type TakeIndent = "Tab" | "Two" | "Four" | "None";

/**
 * Localized labels from `words/en/take.txt`, so no English sentence lives in Rust.
 */
export type TakeLabels = { comment: string, cut_short: string, missing: string, cycle: string, large_block: string, not_read: string, resolved: string, answer: AnswerLabels, };

/**
 * What the user is told of the piece. Of what is missing the piece itself says it too.
 */
export type TakeNote = "CutSize" | "Cycle" | "MissingRef" | "LargeBlock" | "CutQueries" | "NotRead" | { "QueryNotRun": NotRun } | { "Folded": number } | "Pictures";

/**
 * One block goes, and what stood under it takes its place: a heading among the favorites (chapter 07). If its words were
 * others when they were seen, all stays as it is.
 */
export type TakeOut = { page: PageId, block: Seen, };

export type TakeState = "Absent" | "Empty" | { "Ready": { text: string, plain: string | null, notes: Array<TakeNote>, } };

export type Taken = { title: string, state: TakeState, };

export type TestAs = "Equal" | "Different" | "Less" | "AtMost" | "More" | "AtLeast" | "Between" | "Like" | "Matches" | "Regexp" | "Set" | "Missing" | "Contains";

/**
 * The themes that come with Tine (`ui/src/shell/themes.css`), and any other by its id.
 */
export type Theme = "Tine" | "Nord" | "Solarized" | "Gruvbox" | "Soft" | { "Made": string };

export type Thread = "No" | "Path" | "Branches";

/**
 * The accent, that of the guide line it follows, or a quiet one.
 */
export type ThreadColour = "Accent" | "Guides" | "Quiet";

/**
 * The box in front of a task: finishes it, or opens it again. A block that is no task becomes one that is done.
 */
export type Tick = { page: PageId, block: BlockId, };

export type Time = { hour: number, minute: number, };

/**
 * To be seen before anything is written.
 */
export type ToPublish = { pages: Array<PageId>, 
/**
 * The names of those that aren't in the website which stands there.
 */
new: Array<string>, 
/**
 * Not marked, but the word "public" stands in their first lines.
 */
doubtful: Array<string>, 
/**
 * Marked as private.
 */
private: Array<string>, };

/**
 * Messages sent from the notes window to an isolated PDF reader view (17, H11).
 */
export type ToReader = { "Load": { address: string, name: string, outside: boolean, page: number | null, kept: string | null, search: string | null, tone: PdfTone, dress: Dress, language: InLanguage, size: number, } } | { "Jump": { page: number, } } | { "Dress": { tone: PdfTone, dress: Dress, language: InLanguage, size: number, } } | { "Command": ReaderCommand } | "Focus";

export type ToWindow = { "Git": GitStatus } | "BoxShown" | { "CaptureKey": CaptureKey } | { "Tray": Tray } | "Hide" | { "DeviceResult": { ticket: number, result: "Invalid" | "TooLarge" | { "Copy": { stable: boolean, text: string, } } | { "Differences": { here: boolean, there: boolean, only_here: Array<string>, only_there: Array<string>, different: Array<string>, } }, } } | { "Inspected": [number, string, boolean, boolean] | null } | { "Saved": boolean | null } | { "Printed": { ticket: number, outcome: PrintOutcome, } } | { "NearPage": { page: PageId, news: string, } } | { "Near": string } | { "News": News } | { "YourLast": { request: number, sign: number, } } | { "LastChanges": Array<[PageId, number | null]> } | "AllRead" | { "Workspaces": Workspaces } | { "Woken": Woken } | "NotWoken" | { "Recent": Array<PageName> } | { "WordsWent": Array<PageName> } | { "Device": Device } | { "OwnStyles": OwnStyles } | { "StylesHeld": StylesHeld } | { "StylesWent": [StylesOf, StylesWent] } | { "DeviceNotSet": string } | { "NoTheme": NoTheme } | { "AskFirst": string } | { "AskFirstPdf": { address: string, shown: string, how: OpenHow, } } | { "OpenPdf": { file: PdfFile, page: number | null, how: OpenHow, } } | { "OutsidePdf": { path: string, address: string | null, } } | { "NotOpened": string } | { "DrawingNotOpened": { file: string, kind: DrawingKind, program: string | null, } } | { "OpenedAsBefore": PageName } | { "NoFile": PageName } | { "Answer": { number: number, answer: Answer | null, } } | { "AnswersStand": number } | { "File": { file: string, version: string | null, } } | { "Dropped": { x: number, y: number, files: Array<Offered>, } } | { "Attachments": Outside | null } | { "CloseWithoutFiles": number } | { "NotAdded": [string, string] } | { "WaitsFor": Array<string> } | { "NeverCame": Array<NeverCame> } | { "Plugins": Array<PluginShown> } | { "PluginFailed": [string, PluginFailed] } | "CameBack" | "Gone" | { "Closing": number } | { "Go": [Show, BlockId | null] } | { "OfLink": { says: string, link: string | null, } } | { "StillUnsaved": { graph: string, pages: Array<string>, } };

export type TodaySection = { 
/**
 * Of the block that asks the same, in Markdown.
 */
text: string, query: QueryText, folded: boolean, 
/**
 * By this one knows again how it was left, whatever its title and its days are now.
 */
key: string, };

/**
 * What the user must be told.
 */
export type Told = { "Captured": { page: PageId, name: PageName, } } | { "Carried": { tasks: number, to: PageName, none_on: PageName | null, } } | { "DeletedElsewhere": { page: PageId, } } | { "FieldRenamed": { old: PropertyName, new: PropertyName, rows: Array<FieldRow>, } } | { "HadChanged": { page: PageId, } } | { "PageDeleted": { name: PageName, } } | { "Replaced": { places: number, } } | { "Went": { cut: boolean, under: number, several: boolean, } } | { "IdTakenApart": { block: BlockId, } } | { "Kept": { page: PageId, } } | { "LeftOut": { pages: Array<PageName>, } } | { "KeepsItsName": { left_out: Array<string>, } } | { "LinksDoNotFollow": { links: number, } } | { "LinksLeadNowhere": { links: number, 
/**
 * The ids they name: when all of them lead somewhere again, this is no longer true.
 */
ids: Array<GivenId>, } } | "LinksMayLeadNowhere" | { "LinksWait": { links: number, } } | { "LinksLeadTo": { block: BlockId, links: number, } } | { "LinksTurn": { name: PageName, from: PageName, links: number, } } | { "NoBackup": { why: string, of_act: boolean, } } | { "NoHistory": { why: string, } } | { "LogDamaged": { folder: string, } } | { "NoLog": { why: string, } } | { "NoProperty": { all: boolean, } } | { "NoTemplate": { name: string, day: PageName, } } | { "NotDeleted": { page: PageId, why: string, } } | { "NotReplaced": { places: number, } } | { "NotSet": { setting: Setting, } } | { "OldNameStays": { places: number, pages: Array<PageName>, } } | { "NotTakenBack": { page: PageId, text: string, why: WhyKept, } } | { "ReadAgain": { unread: Array<string>, } } | { "PutBack": { page: PageId, } } | { "Restored": { files: number, left_out: Array<string>, before: string | null, } } | { "OnlyPagesBack": { backup: string, } } | { "SettingsLate": { why: string, } } | { "StandsApart": { page: PageId, block: BlockId, } } | { "Stayed": { page: PageId, blocks: Array<BlockId>, } } | { "TasksStayed": { days: Array<DayStayed>, } } | { "TwoWordings": { page: PageId, mine: BlockId | null, other: BlockId, } };

/**
 * What is said under a column, of all its values (09).
 */
export type Total = "Sum" | "Average" | "Median" | "Min" | "Max" | "Range" | "Stddev" | "Earliest" | "Latest" | "Empty" | "Filled" | "Unique" | "Checked" | "Unchecked";

export type TotalOf = "Count" | { "Field": [Field, Total] };

export type Totalled = { of: TotalOf, 
/**
 * Nothing: there was nothing to count.
 */
value: string, 
/**
 * So many values can't be counted.
 */
left_out: number, };

/**
 * The icon in the system tray, or the menu bar (chapter 19).
 */
export type Tray = "None" | { "Stands": { sees_minimized: boolean, } } | "Not";

/**
 * Something else comes in the place of a reference to a block; that block stays as it is (chapter 04).
 */
export type TurnReference = { 
/**
 * The reference, as it was seen.
 */
letters: Letters, into: InItsPlace, };

/**
 * Letters typed at a spot, perhaps in place of others: a selection, or the word as the keyboard had it before.
 * They get the given stamps from the first on.
 */
export type Type = { spot: Spot, text: string, instead_of: Letters | null, };

/**
 * Undo or Redo. Without `step` the last one; with `page` the last one that touched this page (T9).
 */
export type UndoWhich = { page: PageId | null, step: Step | null, };

export type Undone = { section: number, block: BlockId, 
/**
 * It comes late, and the user has gone on: his cursor and what he sees stay where they are.
 */
is_late: boolean, 
/**
 * All rows that it has changed and that stand, the nearest to the user first; none if the cursor is in one: then that is seen.
 */
rows: Array<[number, BlockId]>, 
/**
 * Those that stand no more, as they stood until now.
 */
gone: Array<[number, BlockId]>, 
/**
 * The pages shown here of which it has changed something, also if that has gone.
 */
pages: Array<PageId>, };

export type Unit = "Hour" | "Day" | "Week" | "Month" | "Year";

export type Unsaved = { page: PageId, name: PageName, seconds: number, why: string, 
/**
 * It was deleted, its file can't go, and nobody has written there since: the user may have it back as it was (D10).
 */
may_come_back: boolean, };

/**
 * Takes the author's name off these blocks: the user has made the words his (chapter 11). Each is named, also one under
 * another or in a fold.
 */
export type Unsign = { page: PageId, blocks: Array<BlockId>, };

/**
 * Something written in so many blocks, in the spelling used most.
 */
export type Used = { words: string, blocks: number, 
/**
 * As in `Name`.
 */
begins: boolean, };

export type ValueKind = "Unknown" | "Text" | "Number" | "Date" | "Datetime" | "Checkbox" | "Ref" | "Choice";

export type View = "List" | "Table" | "Board" | "Grid" | "Excerpts";

export type Visit = { show: Show, 
/**
 * Where the user was there, once he has left it.
 */
place: Where | null, 
/**
 * How a view was left there, in its own words: nobody else reads them (22, O5).
 */
kept: string | null, };

/**
 * An act of this window that the core holds back for now (T17).
 */
export type Waiting = { 
/**
 * That of the wish, by which it is called off.
 */
number: number, 
/**
 * The pages it is about, by name.
 */
pages: Array<PageName>, on: WaitsFor, 
/**
 * The one whose file does not answer.
 */
stopped_by: PageName | null, };

export type Waits = { answers: Answers, on: WaitsFor, };

/**
 * What an act waits for of which its sender is told (T17).
 */
export type WaitsFor = "Backup" | "File" | { "Page": PageId } | "Plugin" | "Reading" | "Window";

/**
 * A block by which another is reached, or that one itself: its name, and how it is found again when it has another stamp
 * (17, H5).
 */
export type Waypoint = { block: BlockId, 
/**
 * `page::beginning`
 */
words: string, 
/**
 * The how-manieth of the page's blocks it is, and what it says.
 */
nth: number, print: Print, 
/**
 * The one it has in the file: that decides, before place and words.
 */
id: GivenId | null, };

/**
 * A part of a web page, as the window has read it; what is none of these is its words alone.
 */
export type Web = { "Text": string } | { "Part": { form: WebForm, 
/**
 * Where a link leads or a picture lies; the language of code.
 */
about: string, inside: Array<Web>, } };

export type WebForm = "Paragraph" | "Break" | { "Heading": number } | "List" | "Numbered" | "Point" | "Quote" | "Table" | "Row" | "Cell" | "CodeBlock" | "Code" | "Bold" | "Italic" | "Strike" | "Highlight" | "Link" | "Picture";

export type WebLinks = "Underlined" | "Dotted" | "Plain";

/**
 * Words typed here went from this page.
 */
export type WentFrom = { page: PageName, 
/**
 * Each with how often it has to stand there for all of them to be back.
 */
words: { [key in string]: number }, };

/**
 * What can be wished for.
 */
export type What = { "Add": Add } | { "ArrangeToday": ArrangeToday } | { "Attach": Attach } | { "BeginDay": BeginDay } | { "Capture": Capture } | { "Carry": Carry } | { "Check": Check } | { "Complete": Complete } | { "Correct": Correct } | { "CreatePage": CreatePage } | { "Cut": Cut } | { "Cycle": Cycle } | { "Delete": Delete } | { "DeletePage": DeletePage } | { "Duplicate": Duplicate } | { "Enter": Enter } | { "EnterInText": EnterInText } | { "Erase": Erase } | { "Filter": Filter } | { "Fold": Fold } | { "Format": Format } | { "GiveId": GiveId } | { "Indent": Indent } | { "InsertTemplate": InsertTemplate } | { "Instead": Instead } | { "Join": Join } | { "JoinLines": JoinLines } | { "Keep": Keep } | { "KeepSearch": KeepSearch } | { "Leave": Leave } | { "LinkMentions": LinkMentions } | { "LinkToDay": LinkToDay } | { "MakeTemplate": MakeTemplate } | { "Move": Move } | { "MoveNotes": MoveNotes } | { "MoveToEnd": MoveToEnd } | { "Nest": Nest } | { "NewBlock": NewBlock } | { "Number": Number } | { "Outdent": Outdent } | { "Paste": Paste } | { "Refer": Refer } | { "RemovePicture": RemovePicture } | { "RenameAlias": RenameAlias } | { "RenameField": RenameField } | { "PutTitleBack": PutTitleBack } | { "RenamePage": RenamePage } | { "Retitle": Retitle } | { "Replace": Replace } | { "Resize": Resize } | { "Rewrite": Rewrite } | { "SetAnswerLook": SetAnswerLook } | { "SetCells": SetCells } | { "SetColour": SetColour } | { "SetDate": SetDate } | { "SetDirection": SetDirection } | { "SetHeading": SetHeading } | { "SetIcon": SetIcon } | { "SetLanguage": SetLanguage } | { "SetPriority": SetPriority } | { "SetProperty": SetProperty } | { "SetQueryTitle": SetQueryTitle } | { "SetState": SetState } | { "Shift": Shift } | { "Sort": Sort } | { "SplitLines": SplitLines } | { "Switch": Switch } | { "TakeBack": TakeBack } | { "TakeOut": TakeOut } | { "Tick": Tick } | { "TurnReference": TurnReference } | { "Type": Type } | { "Unsign": Unsign } | { "OfCore": OfCore };

/**
 * `<2026-07-07 Tue 14:30 +1w>`.
 */
export type When = { day: Day, time: Time | null, repeat: Repeat | null, };

/**
 * Where the user was.
 */
export type Where = { 
/**
 * The topmost row on the screen.
 */
top: Line, 
/**
 * Pixels of it that are above the edge.
 */
above: number, 
/**
 * The row with the cursor, and where in its text.
 */
cursor: [Line, number] | null, };

export type Who = "Me" | "Agent" | { "Plugin": string } | "Program" | "Tine";

/**
 * Was everything looked at (F5)?
 */
export type Whole = "Yes" | "StillLooking" | "StillReading";

export type WhyKept = "Changed" | "HasOthersUnder" | "NotKnown";

export type WhyLeftOut = "AsInLogseq" | "SwitchedOff" | "AsksNothing" | "NotBuilt" | "InGroups";

export type WhyNotInCell = "Changed" | "Gone" | "OnlyShown" | "TwoValues" | "ReadsOtherwise" | "InSentence" | "NoDate" | "NoState" | "NoPriority";

export type WhyNotRun = "NotKnown" | "DoesNotFit" | "NotWhole" | "TooDeep" | "NotBuilt";

export type WhyThere = { "NamedIn": string } | "Outside" | { "Failed": string } | "PlaceIsGone" | { "BackAs": string } | { "NotBack": string };

/**
 * What somebody did, never what came of it, with its targets as he saw them (C2, W2).
 */
export type Wish = { what: What, given: Given, from: Who, 
/**
 * The press this answers: it becomes part of its step (T11).
 */
because_of: Cause | null, expects: Expects, may_change: MayChange, };

/**
 * The window has this one now.
 */
export type Woken = { key: number, 
/**
 * The one it had before; `None`: that is not kept.
 */
left: number | null, 
/**
 * `None`: it is new.
 */
arrangement: Arrangement | null, 
/**
 * It was put away before this start of Tine.
 */
is_from_before: boolean, 
/**
 * What it has missed, one after the other; …
 */
renamed: Array<Array<[PageName, PageName]>>, 
/**
 * … up to this one of this run (`News::Renamed`).
 */
renames: number, recent: Array<PageName>, };

/**
 * A span as it is shown.
 */
export type Worked = { from: Moment, to: Moment | null, runs: boolean, };

/**
 * For the list one chooses from.
 */
export type Workspace = { key: number, name: string, 
/**
 * In a window, this one or another.
 */
is_open: boolean, };

/**
 * What a window wants with them. `first`: what its arrangement is called from then on if it has no name.
 */
export type WorkspaceWish = { "Name": string } | { "New": { name: string, first: string, } } | { "Go": { to: number, first: string, } } | { "Rename": { key: number, name: string, } } | { "Delete": number };

/**
 * All of this graph, the one used last first.
 */
export type Workspaces = { 
/**
 * That of this window.
 */
here: number | null, all: Array<Workspace>, };

/**
 * A page as it is now: what is asked about, and what goes with `DeletePage` if the answer is yes.
 */
export type WouldDelete = { 
/**
 * With its file, if several have the name.
 */
called: PageName, print: Print, 
/**
 * Its file does not hold all of it yet.
 */
is_unsaved: boolean, };

/**
 * How many pages get another text, are there again, and go to the trash, as the backup doesn't have them.
 */
export type WouldRestore = { change: number, come_back: number, go: number, };

/**
 * What the file said before and after; `None`: there was none.
 */
export type Write = { before: string | null, after: string | null, };

/**
 * What was written into one file.
 */
export type Written = { page: PageId, file: string, 
/**
 * The oldest first.
 */
writes: Array<Write>, };

/**
 * Why there is no value; it goes on to all that uses it.
 */
export type Wrong = { "Unread": Mistake } | { "NoColumn": PropertyName } | { "NoFormula": PropertyName } | { "NoFunction": string } | { "Kind": string } | { "Circle": PropertyName } | "DividedByZero" | { "NoSpan": string } | "TooLarge" | "TooDeep" | "NotTrueOrFalse";

/**
 * A block, said so that it is found again after a restart (17, H5).
 */
export type Zoomed = { page: PageName, 
/**
 * The how-manieth of the page's blocks it was, and the words it had.
 */
nth: number, print: Print, 
/**
 * The one it has in the file: that decides, before place and words.
 */
id: GivenId | null, 
/**
 * The beginning of its first line, to call it by.
 */
words: string, 
/**
 * Its stamp, as long as this program runs.
 */
block: BlockId | null, };
