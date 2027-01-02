//! What goes to a window and what comes from one (N7). The app hands both on; it decides nothing.
use crate::answers::{Questions, To};
use crate::arrangement::{Arrangement, Arrangements, Kept, Size, Went};
use crate::attachments::{Attachments, Outside};
use crate::bringing::{Bringing, Given, Offered, Offers};
use crate::changes::LastChanges;
use crate::coming::{Coming, NeverCame};
use crate::device::{Device, DeviceSetting, DeviceSettings, Dress, InLanguage, Theme, Told, system_language};
use crate::diagnostics::{Activity, Diagnostics, Inspection};
use crate::files::{self, Looks};
use crate::links::{TineLink, graph_id, is_tine_link};
use crate::pdf::{self, OpenHow, OutsidePdfs, PdfFile};
use crate::plugins::{Door, Failed, Plugins, Shown, Tells, TheEngine};
use crate::print::{PendingPrints, PrintOutcome};
use crate::styles::{OwnStyles, Styles};
use crate::styles_written::{StylesHeld, StylesOf, StylesTyped, StylesWent};
use crate::themes::{self, NoTheme};
use crate::workspaces::{Woken, WorkspaceWish, Workspaces};
use crate::{File, NoFile, Piece, Stretch, guide, places, trial, words};
use authority::{
    Answers, BackupId, BlockId, Connection, FirstCopy, Hello, KeptId, News, OldText, PageId, Running, SLIP, Sender,
    What, Wish,
};
use facts::{AddressKind, Answer, Liking, Question, address_kind};
use page::{GivenId, Moment};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use ts_rs::TS;

/// What a window shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Show {
    /// Today, and the days before it that have something.
    Journal,
    Page(#[ts(as = "page::PageName")] String),
    /// One block with all that is under it.
    Block(Zoomed),
    /// Whatever is no column: the window has the list (`ui/src/shell/views`), and keeps a name that isn't in it (22, O5).
    View {
        name: String,
        #[serde(default, deserialize_with = "or_later")]
        about: Option<About>,
    },
}

/// What a view is about: by this it is called, and is the same as another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum About {
    Page(#[ts(as = "page::PageName")] String),
    Block(Zoomed),
    /// A search that is kept (07).
    Search(Box<page::Search>),
    /// A PDF file, inside the graph (`assets/...`) or outside of it (11, design/24-pdf.md).
    File(PdfFile),
    /// Something that only a later Tine knows, as it wrote it.
    Later(String),
}

/// Something that only a later Tine knows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Json {
    Nothing(()),
    Is(bool),
    Number(serde_json::Number),
    Text(String),
    List(Vec<Json>),
    Fields(BTreeMap<String, Json>),
}

/// What a later Tine wrote is kept for it as a text, and is read again by the one that knows it.
fn or_later<'de, D: Deserializer<'de>>(from: D) -> Result<Option<About>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Said {
        Known(About),
        Later(Json),
    }
    Ok(match Option::<Said>::deserialize(from)? {
        Some(Said::Known(About::Later(text))) => Some(serde_json::from_str(&text).unwrap_or(About::Later(text))),
        Some(Said::Known(about)) => Some(about),
        Some(Said::Later(json)) => serde_json::to_string(&json).ok().map(About::Later),
        None => None,
    })
}

impl Show {
    /// The block that this is, or is about.
    pub(crate) fn block_mut(&mut self) -> Option<&mut Zoomed> {
        match self {
            Show::Block(block) | Show::View { about: Some(About::Block(block)), .. } => Some(block),
            _ => None,
        }
    }
}

/// A block, said so that it is found again after a restart (17, H5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Zoomed {
    #[ts(as = "page::PageName")]
    pub page: String,
    /// The how-manieth of the page's blocks it was, and the words it had.
    pub nth: usize,
    #[ts(type = "Print")]
    pub print: u64,
    /// The one it has in the file: that decides, before place and words.
    #[serde(default)]
    pub id: Option<page::GivenId>,
    /// The beginning of its first line, to call it by.
    pub words: String,
    /// Its stamp, as long as this program runs.
    pub block: Option<BlockId>,
}

/// Where the user is in a window, for whoever asks from outside (16).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, TS)]
pub struct IsAt {
    pub show: Show,
    /// Of several one below the other that with the cursor, else the topmost one that is seen; `None`: none is there yet.
    pub page: Option<PageId>,
    /// With the cursor, or the first that is selected; in an embed it is of another page.
    pub block: Option<BlockId>,
}

/// What a link is to lead to that is copied for other programs.
#[derive(Clone, Debug, Deserialize, TS)]
pub enum LinkTo {
    Graph,
    Page(#[ts(as = "page::PageName")] String),
    Block(GivenId),
}

/// The first a window hears.
#[derive(Clone, Debug, Serialize, TS)]
pub struct Opening {
    pub interrupted: bool,
    pub log_redirected: bool,
    pub hello: Hello,
    pub show: Show,
    /// How the window was arranged when it was last there; it goes before `show`.
    pub arrangement: Option<Arrangement>,
    /// The pages visited last in this graph, the latest first.
    #[ts(as = "Vec<page::PageName>")]
    pub recent: Vec<String>,
    /// The arrangements with a name.
    pub workspaces: Workspaces,
    /// The settings of this device.
    pub device: Device,
    /// How it all looks until he chooses.
    pub usual: Dress,
    /// What he has written for this graph.
    pub styles: OwnStyles,
    /// Which of the three languages the system speaks, for `Spoken::AsTheSystem`.
    pub system_language: InLanguage,
    /// Their file, and why it can't be read: the usual ones hold.
    pub device_unread: Option<String>,
    /// The arrangements with names could not be read. They are kept aside, and this is said once.
    pub are_workspaces_unread: bool,
    /// Where the graph is.
    pub folder: String,
    /// Which Tine this is.
    pub version: String,
    /// The last sign given to the window before its page could hear one: that one never comes.
    pub signs: u32,
    /// It is the box for captures (chapter 15); `show` is what stands in it.
    pub is_box: bool,
    /// Whether the key for it holds in the whole system.
    pub capture_key: CaptureKey,
    pub tray: Tray,
}

/// The key that opens the box for captures from any program.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub enum CaptureKey {
    /// None is wanted.
    None,
    Holds,
    /// This desktop gives programs no such keys, or he has not agreed; what it says of that.
    Not(Option<String>),
    /// Another program has it, or the system itself.
    Taken,
    /// What he wrote is no key that could be held.
    Unread,
}

/// The icon in the system tray, or the menu bar (chapter 19).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum Tray {
    /// None is wanted.
    None,
    /// `sees_minimized`: this system tells a program that a window of its was minimised; Wayland doesn't.
    Stands { sees_minimized: bool },
    /// This desktop has no place for one now.
    Not,
}

#[derive(Clone, Debug, Serialize, TS)]
pub enum ToWindow {
    Git(crate::GitStatus),
    /// The box is on the screen again.
    BoxShown,
    CaptureKey(CaptureKey),
    Tray(Tray),
    /// He wants it in the tray: answered by `FromWindow::MayBeHidden`, unless something in it waits for him.
    Hide,
    DeviceResult {
        ticket: u64,
        #[ts(inline)]
        result: crate::DeviceResult,
    },
    /// Ticket of the exact preview, report, logging on, written to disk.
    Inspected(Option<(u32, String, bool, bool)>),
    /// Result of saving reviewed export text: `None` cancelled, `Some(true)` saved, `Some(false)` failed.
    Saved(Option<bool>),
    /// Terminal outcome of an asynchronous Print / Save as PDF job started by this window.
    Printed {
        ticket: u32,
        outcome: PrintOutcome,
    },
    /// A `News::Page` as JSON, and which page it is: a window that has gone on meanwhile leaves it unread.
    NearPage {
        page: PageId,
        news: String,
    },
    /// Another `News` as JSON, to be given to `near` unread.
    Near(String),
    News(News),
    /// To be answered by `FromWindow::LastNumber` with this number of the request, when the sign has come and nothing waits any
    /// more that was typed before it (T3).
    YourLast {
        request: u64,
        sign: u32,
    },
    /// When pages were last changed, in ms since 1970: at first all with a file, then those that have changed; `None`: it has no file any more.
    LastChanges(Vec<(PageId, Option<f64>)>),
    /// The core has read every file after the start: from now on searches, references and queries answer with all there is.
    AllRead,
    /// Whenever one of them, or which window has it, has changed.
    Workspaces(Workspaces),
    /// This window has another one now, by its own wish.
    Woken(Box<Woken>),
    /// It wished for one that is no more, or that this Tine can't read.
    NotWoken,
    /// The pages visited last, whenever that has changed in one of the windows.
    Recent(#[ts(as = "Vec<page::PageName>")] Vec<String>),
    /// The pages from which words typed here went, and nobody has looked at their older versions yet (chapter 12).
    WordsWent(#[ts(as = "Vec<page::PageName>")] Vec<String>),
    /// The settings of this device, whenever one of them was set.
    Device(Device),
    /// The styles of this graph, whenever they are otherwise, or are switched off or on.
    OwnStyles(OwnStyles),
    /// What he opens to write, as he wished by `OpenStyles`.
    StylesHeld(StylesHeld),
    StylesWent(StylesOf, StylesWent),
    /// One could not be set, in this file and for this reason: it is as it was.
    DeviceNotSet(String),
    NoTheme(NoTheme),
    /// It would leave the browser and the mail program aside: the user is shown it and asked, then it is sent again as sure.
    AskFirst(String),
    /// A link to a PDF outside the graph: show its exact resolved path and ask before reading anything (chapter 11).
    AskFirstPdf {
        address: String,
        shown: String,
        how: OpenHow,
    },
    /// Open a PDF in the reader view (in-graph, or outside after the user confirmed).
    OpenPdf {
        file: PdfFile,
        page: Option<u32>,
        how: OpenHow,
    },
    /// Answer to `OutsidePdf` / `ApproveOutsidePdf`: the `tine-file` path suffix (`.outside/...`) if approved and readable.
    OutsidePdf {
        path: String,
        address: Option<String>,
    },
    /// No program took this address, or it is none that Tine gives away.
    NotOpened(String),
    /// A drawing could not be opened in its editor (none set, or the program failed to start).
    DrawingNotOpened {
        file: String,
        kind: page::DrawingKind,
        program: Option<String>,
    },
    /// This page's file was opened in another program before what was typed last was in it.
    OpenedAsBefore(#[ts(as = "page::PageName")] String),
    /// This page has no file yet.
    NoFile(#[ts(as = "page::PageName")] String),
    /// To the question with this number: the first rows while the rest is still sought, then all that were asked for, and
    /// again after each change. `null`: Tine broke down over it, by a fault of its own; it may be asked again.
    Answer {
        number: u64,
        answer: Option<Answer>,
    },
    /// To `DoAnswersStand` with this number: all answers sent before this one know of what the window knew then.
    AnswersStand(u64),
    /// To `FileShown`, now and whenever it is otherwise: what its address has to say of it; in a published site it may be
    /// the address itself, with `data:`. `null`: it isn't there.
    File {
        file: String,
        version: Option<String>,
    },
    /// Files were dropped at this point of the page, and are offered to it.
    Dropped {
        x: f64,
        y: f64,
        files: Vec<Offered>,
    },
    /// The graph's attachments lie in this folder outside of it, and the user has not agreed to that yet: until
    /// `FromWindow::Approve` none is shown and none is added. `null`: there is nothing to ask any more.
    Attachments(Option<Outside>),
    /// It is to be closed without the files that are on their way, once all else is taken in that was given before this sign.
    CloseWithoutFiles(u32),
    /// A file for a window that has gone could not be put beside the notes, and why.
    NotAdded(String, String),
    /// It is the last window and could go, but for these files of others.
    WaitsFor(Vec<String>),
    /// Files that were on their way when Tine was last ended without closing: told once, at the start.
    NeverCame(Vec<NeverCame>),
    /// What the plugins add to the window, all of it: at first if there is any, and whenever it has changed.
    Plugins(Vec<Shown>),
    /// Of the plugin with this name.
    PluginFailed(String, Failed),
    /// The process of this window's page had died, and this is the page loaded again.
    CameBack,
    /// The core has broken down: nothing is saved any more, and nothing will come.
    Gone,
    /// It is to be closed: when the sign with this number has come and nothing waits any more, say what is still to be said,
    /// then `FromWindow::Closed`.
    Closing(u32),
    /// It is to go there: another window or another start of the program asks for it.
    /// The cursor to this block of it, if one is named.
    Go(Show, Option<BlockId>),
    /// Of a `tine://` link that wasn't followed: why it can't be, or what it leads to, with the link to be followed if he wants.
    /// Without a link also of other programs that can't reach this graph.
    OfLink {
        says: String,
        link: Option<String>,
    },
    /// Of a graph without a window: these pages of it are not in their files yet. It is kept until they are.
    StillUnsaved {
        graph: String,
        pages: Vec<String>,
    },
}

#[derive(Clone, Debug, Deserialize, TS)]
#[allow(clippy::large_enum_variant)] // nobody keeps them
pub enum FromWindow {
    Measure {
        #[ts(inline)]
        activity: Activity,
        ms: Option<u32>,
    },
    Inspect(#[ts(inline)] Inspection),
    Reread,
    Compare {
        ticket: u64,
        pasted: Option<String>,
    },
    StopComparing,
    /// Save reviewed export text at a place chosen by the user (`ToWindow::Saved`).
    SaveText {
        name: String,
        text: String,
        save: String,
        cancel: String,
    },
    /// The next wish in the window's row, or one sent again (T2).
    Submit {
        number: u64,
        wish: Wish,
    },
    /// Answered by `News::Named`.
    PageOf(#[ts(as = "page::PageName")] String),
    /// Answered by `News::Named`.
    NameOf(PageId),
    /// By its `id::`; answered by `News::BlockIs`.
    PageOfBlock(GivenId),
    Listen(Vec<PageId>),
    /// Answered by `ToWindow::LastChanges`, now, which in a large graph may take a moment, and after each change, until it is
    /// said with `false`.
    LastChanges(bool),
    /// Answered by `ToWindow::Answer`, now and after each change. The same question with a larger `most` is "more"; another
    /// one has another number, so no late answer to the old one is taken for its own.
    Ask {
        number: u64,
        question: Question,
        most: usize,
        /// What this number asked is not shown any more; what was found for it is used if that serves this one.
        #[ts(type = "number | null")]
        instead_of: Option<u64>,
    },
    /// What this number asked is not shown any more.
    AskedNoMore(u64),
    /// Answered by `ToWindow::AnswersStand` once.
    DoAnswersStand(u64),
    /// Something begins here that may take a while to become a wish: said before that, as it may have come by no key.
    Given,
    LastNumber {
        request: u64,
        number: u64,
    },
    /// What waits here for another window goes on without it.
    Without,
    /// This page was deleted and its file can't go: it is to come back.
    Undelete(PageId),
    /// A file that is no note is shown, by its way from the graph's folder; answered by `ToWindow::File`.
    FileShown(String),
    FileShownNoMore(String),
    /// Of the file that it brings by this number nothing more will come.
    BringsNoMore(u64),
    /// Asked to close, it waits for nothing but these files, by their names; again whenever they are others.
    ClosesBehind(Vec<String>),
    /// The user waits no longer for the wish of this number; no other is touched.
    CallOff(u64),
    /// The user has read this folder and agrees that his attachments lie there.
    Approve(String),
    /// … and doesn't want them on this device.
    NotHere(String),
    /// It has no place for what is offered with this number.
    LeavesOffered(u64),
    /// Answered by `News::Kept`, now and whenever it changes.
    KeptTexts,
    /// Answered by `News::Backups`, once; in a large graph it may take a moment.
    Backups,
    /// The backups of other graphs, also of those that have moved or are gone; answered by `News::Shelves`. With a name,
    /// those of this one (`Shelf::of`) are removed first: the user has given that graph up.
    Shelves(Option<String>),
    /// What deleting this page would take away; answered by `News::WouldDelete`.
    WouldDelete(PageId),
    /// What restoring this backup would do; answered by `News::WouldRestore`.
    WouldRestore(BackupId),
    /// The restore that ended in the middle stays as it is.
    LeaveRestoreCut,
    /// He has read where the copy before the first write is, or goes on without it.
    LeaveFirstCopy,
    /// The texts this page had; answered by `News::OldTexts`.
    OldTexts(PageId),
    /// One of them, to be looked at; answered by `News::OldText`.
    OldText(PageId, OldText),
    /// He looks at none any more.
    LooksNoMore,
    /// The history and the kept texts go, all or those of this page: only because the user said so. Answered by `News::Emptied`.
    Empty(Option<PageId>),
    /// The user has looked at the older versions of this page: the sign that words of his went is not needed any more.
    LookedBack(PageId),
    /// The folder in which they lie is to be shown, by the program for folders; `NotOpened` if that can't be done.
    ShowBackups,
    ShowDiagnostics,
    /// The user wants this kept text no more.
    Forget(KeptId),
    /// Answered by `News::Trash`.
    Trash,
    /// The file of this name there is to leave the trash; answered by `News::FromTrash`.
    FromTrash(String),
    /// Something is on the clipboard now. Of a cut it is said before the wish.
    Copied,
    InFront(bool),
    /// The window is arranged like this now.
    Arranged {
        /// The one with a name that it has, or had when this was so.
        #[ts(type = "number | null")]
        of: Option<u64>,
        /// The last of `News::Renamed` that it has followed.
        renames: u64,
        arrangement: Arrangement,
    },
    Workspace(WorkspaceWish),
    /// The user is here now.
    IsAt(IsAt),
    /// The user has gone to this page; `of` as in `Arranged`.
    Visited {
        #[ts(type = "number | null")]
        of: Option<u64>,
        #[ts(as = "page::PageName")]
        page: String,
    },
    /// The page of this name was there and is no more, whoever has deleted it: it leaves the pages visited last.
    Deleted(#[ts(as = "page::PageName")] String),
    /// In the box to jump, of the names found for these words, the user took this one.
    Chose {
        typed: String,
        #[ts(as = "page::PageName")]
        name: String,
    },
    OpenWindow(Show),
    /// In the window that was in front last; if there is none, in a new one.
    ShowInFront(Show),
    /// Answered by `News::Slip`. `Some`: that stands now in the field for the page.
    Slip(Option<String>),
    /// The box for captures is wanted.
    OpenBox,
    /// All that was typed in it is told, and it is to go from the screen.
    HideBox,
    /// A setting of this device; answered to all windows by `ToWindow::Device`, or by `DeviceNotSet`.
    SetDevice(DeviceSetting),
    /// The text of a file with a theme: it is kept and worn, as after `SetDevice`, or `ToWindow::NoTheme` says why not.
    TakeTheme(String),
    /// The styles he has written himself are to be off, or on again, in all windows of all graphs, until Tine is started again.
    OwnStyles {
        are_off: bool,
    },
    /// He opens them to write. Answered by `StylesHeld`.
    OpenStyles(StylesOf),
    /// Whenever he pauses. Answered by `StylesWent`, once or more often.
    TypedStyles(StylesOf, StylesTyped),
    /// What he typed isn't to be saved any more: he has taken what the graph's file holds.
    LeavesTypedStyles,
    /// He would rather write them in the program that this computer has for it.
    StylesInOwnProgram(StylesOf),
    /// Everything so many steps larger, or smaller; 0: as at first. Answered as `SetDevice` is.
    Resize(i8),
    PlayFile(String),
    /// Open an editable drawing in `assets/` with its configured program (or default draw.io).
    EditDrawing(String),
    /// Show a file of `assets/` in its folder.
    ShowAsset(String),
    /// The file of this page is to be shown in its folder, or opened in the program that this computer has for it. Answered by
    /// `ToWindow::NoFile` if it has none.
    PageFile {
        #[ts(as = "page::PageName")]
        page: String,
        shown: bool,
    },
    /// This PDF is to be opened in the program that this computer has for it; answered by `ToWindow::NotOpened` if it isn't there
    /// or, outside the graph, the user has not allowed it.
    PdfElsewhere(PdfFile),
    /// The user has followed a link to it; answered by `ToWindow::AskFirst`, `AskFirstPdf`, `OpenPdf`, or `NotOpened`.
    OpenAddress {
        address: String,
        /// He has seen the whole address and said yes.
        is_sure: bool,
        #[serde(default)]
        how: OpenHow,
        /// Came from inside a PDF: even web and mail links ask first (chapter 11).
        #[serde(default)]
        from_pdf: bool,
    },
    /// Ask whether an outside PDF is approved in this session (never reads disk if unapproved).
    OutsidePdf(String),
    /// User explicitly confirmed reading this outside PDF in this session (e.g. from a restored tab).
    ApproveOutsidePdf(String),
    /// All windows are to be closed, and to come back at the next start.
    Quit,
    Closed,
    /// The answer to `ToWindow::Hide`.
    MayBeHidden,
    /// From now on something in it waits for him: a question, an error, words of his that are not saved.
    MustBeSeen,
    Git(crate::GitAction),
}

/// So long another program waits for a file that is still to be saved; then it gets it as it is, and he is told.
const SAVING: Duration = Duration::from_secs(5);
/// So long a new window waits to learn from `config.edn` which page is the home page.
const SETTINGS: Duration = Duration::from_secs(2);

/// What a window has asked for and only the app can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForTheApp {
    OpenWindow(Show),
    /// The window of this name is to come to the front.
    ToFront(String),
    OpenBox,
    HideBox,
    /// Those that nobody sees, of all graphs.
    EndBoxes,
    /// `Graphs::capture_key` is another one.
    CaptureKey,
    /// For `Graphs::styles_of_device_are_other`.
    StylesOfDevice,
    /// `Graphs::tray` may be another one.
    Tray,
    MayBeHidden,
    MustBeSeen,
    /// For `Graphs::styles_are_off`.
    OwnStyles {
        are_off: bool,
    },
    /// An address, or the path of a folder: in the program that this computer has for it.
    OpenAddress(String),
    /// He has pressed this `tine://` link here.
    FollowLink(String),
    /// A file, in the program for folders, marked there.
    ShowFile(PathBuf),
    /// A file, in the program that this computer has for it, as soon as it holds what was typed (`until_saved`).
    OpenFile(PathBuf),
    PlayFile(String),
    EditDrawing(String),
    SaveReport {
        ticket: u32,
        save: String,
        cancel: String,
    },
    SaveFile {
        ticket: u32,
        name: String,
        save: String,
        cancel: String,
    },
    Quit,
    Close,
}

/// So the name of a box for captures begins: each graph has its own.
const BOX: &str = "capture-";
pub(crate) fn is_box(window: &str) -> bool {
    window.starts_with(BOX)
}

/// What a new window begins with.
pub enum Begin {
    With(Show),
    Again(Box<Kept>),
}

/// A window that is to be made: by which name, and how large.
pub struct Planned {
    pub name: String,
    pub size: Size,
}

/// The windows of one graph, each known by the name the app gives it.
pub struct Windows {
    pub(crate) history: crate::git::Keeper,
    pub(crate) diagnostics: Arc<Diagnostics>,
    log_redirected: bool,
    pub(crate) graph: Running,
    pub(crate) questions: Arc<Questions>,
    looks: Looks,
    outside_pdfs: OutsidePdfs,
    attachments: Arc<Attachments>,
    bringing: Bringing,
    coming: Coming,
    changes: LastChanges,
    offers: Mutex<Offers>,
    open: Arc<Mutex<Open>>,
    arrangements: Arc<Arrangements>,
    pub(crate) device: Arc<DeviceSettings>,
    /// Counts the windows and prints of all graphs there ever were, for their names.
    ever: Arc<AtomicUsize>,
    /// That of the graph.
    pub(crate) folder: PathBuf,
    /// Reviewed export text awaiting the file chooser, by window name and ticket.
    saves: Mutex<PendingSaves>,
    /// What is being printed or made a PDF.
    pub(crate) prints: Mutex<PendingPrints>,
    /// Tine's own folder of drawers on this device.
    pub(crate) drawers: PathBuf,
    /// What starts of the program asked for or have to say, until the first window hears: `Go` and `OfLink`.
    first: Mutex<Vec<ToWindow>>,
    /// Those that run on this graph.
    pub(crate) plugins: Arc<Door>,
    pub(crate) styles: Arc<Styles>,
}

/// What all graphs in this process have in common.
#[derive(Clone)]
pub(crate) struct OfAll {
    pub(crate) device: Arc<DeviceSettings>,
    pub(crate) ever: Arc<AtomicUsize>,
    pub(crate) engine: TheEngine,
    /// His own styles are switched off.
    pub(crate) unstyled: Arc<AtomicBool>,
}

#[derive(Default)]
struct PendingSaves(u32, HashMap<(String, u32), String>);

#[derive(Default)]
struct Open {
    /// What was told last of the history; `None`: nobody has asked, and it is off.
    history: Option<crate::GitStatus>,
    by_name: HashMap<String, Window>,
    /// Of windows that have gone: the app still copies files of theirs.
    behind: Vec<Behind>,
    /// The number of the one that has the keyboard, or had it last.
    in_front: usize,
    /// `ToWindow::AllRead` was said.
    is_all_read: bool,
    plugins: Vec<Shown>,
}

struct Behind {
    /// Its number.
    window: usize,
    sender: Sender,
    files: Vec<u64>,
}

struct Window {
    /// Only the box for captures can be: it is ready, and nobody sees it.
    is_hidden: bool,
    /// The how-manieth it was.
    number: usize,
    show: Show,
    /// Its page has died since it was loaded last.
    has_died: bool,
    /// It was loaded again by itself, and he has typed and pressed nothing in it since.
    is_untouched: bool,
    /// Since it has loaded its page.
    line: Option<(Sender, mpsc::Sender<ToWindow>)>,
    /// So many signs were put behind its keys (N13).
    signs: u32,
    /// Since it was last asked for its last number it was given something, and the core knows that.
    is_given: bool,
    comparing: Option<Arc<()>>,
    is_closing: bool,
    /// It will be closed at any moment.
    goes: bool,
    /// Then it waits for these files only.
    closes_behind: Vec<String>,
    is_at: Option<IsAt>,
    /// When it last said something.
    heard: Option<Moment>,
}

/// What follows when the page of a window has died.
#[derive(Debug, PartialEq, Eq)]
pub enum Died {
    /// It was asked to close: it goes.
    Goes,
    /// Its page is loaded again.
    Again,
    /// That was done already, and he has not come to do anything in it: he is asked, or it might go on for ever.
    Asks,
}

/// What follows when a window is to be closed.
#[derive(Debug, PartialEq, Eq)]
pub enum Closing {
    /// It can say no last words.
    AtOnce,
    Asked,
    /// It was asked before and is not closed yet: the user decides.
    NotYet(NotYet),
}

/// The question whether to wait for a window: what is the matter, what becomes of it if it is closed all the same, and the two answers.
#[derive(Debug, PartialEq, Eq)]
pub struct NotYet {
    pub why: String,
    pub about: String,
    pub wait: String,
    pub anyway: String,
}

impl Open {
    /// No other one stays.
    fn is_last(&self, name: &str) -> bool {
        !self.by_name.iter().any(|(other, window)| other != name && !window.goes && !window.is_hidden)
    }
    fn is_empty(&self) -> bool {
        self.by_name.values().all(|window| window.is_hidden)
    }
    /// The one with notes that was in front last.
    fn front(&self) -> Option<(&String, &Window)> {
        let notes = self.by_name.iter().filter(|(name, _)| !is_box(name));
        notes.max_by_key(|(_, window)| (window.number == self.in_front, window.number))
    }
    fn the_box(&mut self) -> Option<&mut Window> {
        self.by_name.iter_mut().find(|(name, _)| is_box(name)).map(|(_, window)| window)
    }
    /// Each those of its own.
    fn hear_recent(&self, of: &Arrangements) {
        self.each_hears(|number, tell| of.with_recent(number, |recent| tell(ToWindow::Recent(recent))));
    }
    fn hear_workspaces(&self, of: &Arrangements) {
        self.each_hears(|number, tell| of.with_workspaces(number, |all| tell(ToWindow::Workspaces(all))));
    }
    fn each_hears(&self, says: impl Fn(usize, &dyn Fn(ToWindow))) {
        for window in self.by_name.values() {
            if let Some((_, line)) = &window.line {
                says(window.number, &|message| drop(line.send(message)));
            }
        }
    }
    fn front_hears(&self, message: ToWindow) -> bool {
        let line = self.front().and_then(|(_, window)| window.line.as_ref());
        line.is_some_and(|(_, line)| line.send(message).is_ok())
    }
    fn all_hear(&self, message: impl Fn() -> ToWindow) {
        for (_, line) in self.by_name.values().filter_map(|w| w.line.as_ref()) {
            let _ = line.send(message());
        }
    }
}

/// Of a page by its name; `None`: not all names are known yet.
fn has_file(graph: &Running) -> impl Fn(&str) -> Option<bool> + use<> {
    let now = graph.snapshot();
    move |name| {
        let page::Answer::Is(page) = now.directory.page_named(name) else { return None };
        Some(page.and_then(|page| now.pages.get(page)).is_some_and(|page| page.file.is_some()))
    }
}

fn lock<T>(open: &Mutex<T>) -> MutexGuard<'_, T> {
    open.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Windows {
    /// `folder`: that of the graph.
    pub fn new(graph: Running, folder: &Path, drawers: PathBuf) -> Self {
        let device = Arc::new(DeviceSettings::of(drawers.clone(), |_| ()));
        let of_all = OfAll { device, ever: Arc::default(), engine: TheEngine::default(), unstyled: Arc::default() };
        Self::at_launch(graph, folder, drawers, Instant::now(), false, of_all)
    }

    pub(crate) fn at_launch(
        graph: Running,
        folder: &Path,
        drawers: PathBuf,
        began: Instant,
        debug: bool,
        OfAll { device, ever, engine, unstyled }: OfAll,
    ) -> Self {
        let diagnostics = Diagnostics::begin(graph.clone(), drawers.clone(), began, debug);
        let arrangements = Arc::new(Arrangements::of(graph.own().clone()));
        let open = Arc::new(Mutex::<Open>::default());
        if !device.now().habits {
            arrangements.forget_habits(); // switched off while another graph was open
        }
        let questions = Arc::new(Questions::of(&graph));
        let all = open.clone();
        let (of, kept) = (graph.clone(), arrangements.clone());
        let changes = LastChanges::of(&graph, move || {
            kept.all_read(&has_file(&of));
            let mut open = lock(&all);
            open.hear_recent(&kept);
            open.is_all_read = true;
            open.all_hear(|| ToWindow::AllRead);
        });
        let all = open.clone();
        let history = crate::git::Keeper::of(&graph, folder, move |status| {
            let mut open = lock(&all);
            open.all_hear(|| ToWindow::Git(status.clone()));
            open.history = Some(status);
        });
        let all = open.clone();
        let tells = move |tells| {
            let mut open = lock(&all);
            match tells {
                Tells::Shown(now) => {
                    open.all_hear(|| ToWindow::Plugins(now.clone()));
                    open.plugins = now;
                }
                Tells::Failed { of, why, to } => {
                    let lines = || open.by_name.values().filter_map(|window| window.line.as_ref());
                    let message = ToWindow::PluginFailed(of, why);
                    match lines().find(|(sender, _)| Some(*sender) == to) {
                        Some((_, line)) => drop(line.send(message)),
                        None => drop(open.front_hears(message)),
                    }
                }
            }
        };
        let plugins = Arc::new(Door::of(Arc::new(Plugins::of_a_graph(engine)), graph.clone(), tells));
        trial::is_at_the_door(&plugins);
        let coming = Coming::of(graph.own().clone());
        let attachments = Attachments::of(folder.to_path_buf(), graph.clone());
        let all = open.clone();
        let styles = Styles::of(&graph, &drawers, unstyled, move |styles| {
            lock(&all).all_hear(|| ToWindow::OwnStyles(styles.said()));
        });
        let (looks, bringing) = (Looks::of(&graph), Bringing::default());
        Windows {
            history,
            diagnostics: Arc::new(diagnostics),
            log_redirected: debug && std::env::var_os("TINE_DEBUG_LOG").is_some_and(|v| !v.is_empty()),
            questions,
            changes,
            looks,
            outside_pdfs: OutsidePdfs::default(),
            attachments,
            bringing,
            coming,
            offers: Mutex::default(),
            graph,
            open,
            arrangements,
            device,
            ever,
            folder: folder.to_path_buf(),
            saves: Mutex::default(),
            prints: Mutex::default(),
            drawers,
            first: Mutex::default(),
            plugins,
            styles,
        }
    }

    pub(crate) fn styles_of_device_are_other(&self) {
        if self.styles.looks() {
            self.styles_are_switched();
            self.styles.are_seen();
        }
    }

    pub(crate) fn styles_are_switched(&self) {
        self.open().all_hear(|| ToWindow::OwnStyles(self.styles.said()));
    }

    /// A setting of the device was wished for, from a window of whatever graph.
    pub(crate) fn device_is(&self, told: &Told) {
        match told {
            Told::Holds(device) => self.open().all_hear(|| ToWindow::Device(device.clone())),
            Told::Kept(device) => {
                self.graph.keep_backups(device.backups as usize);
                if !device.habits {
                    self.arrangements.forget_habits();
                }
            }
            Told::NotKept(why) => self.open().all_hear(|| ToWindow::DeviceNotSet(why.clone())),
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.open().by_name.contains_key(name)
    }

    /// Also no box that nobody sees.
    pub fn is_empty(&self) -> bool {
        self.open().by_name.is_empty()
    }

    pub fn box_is_hidden(&self) -> bool {
        self.open().the_box().is_some_and(|window| window.is_hidden)
    }

    /// What the first window is to show, whatever it showed before, or to say.
    pub(crate) fn begins_with(&self, first: Option<ToWindow>) {
        lock(&self.first).extend(first);
    }

    /// A link for other programs (chapter 16). `Err`: none can be made, and why.
    pub fn link_to(&self, to: LinkTo) -> Result<String, String> {
        if guide::is_one(&self.drawers, &self.folder) {
            return Err(words::link_not_for_guide(self.language()));
        }
        let graph = self.graph.part("logseq/tine-graph-id", 0, u64::MAX).and_then(|part| graph_id(&part.bytes));
        let link = match to {
            LinkTo::Graph => TineLink::Graph(graph.ok_or_else(|| words::link_no_graph_id(self.language()))?),
            LinkTo::Page(name) => TineLink::Page { name, graph },
            LinkTo::Block(id) => TineLink::Block(id),
        };
        Ok(link.to_string())
    }

    /// For the commands on the same graph.
    pub(crate) fn questions(&self) -> Arc<Questions> {
        self.questions.clone()
    }

    pub(crate) fn window_sender(&self, name: &str) -> Option<Sender> {
        self.open().by_name.get(name).and_then(|w| w.line.as_ref().map(|(s, _)| *s))
    }

    /// To this window, or to that in front. One that is just coming hears it when it is there.
    pub(crate) fn tell_now_or_first(&self, name: Option<&str>, message: ToWindow) {
        let open = self.open();
        let window = name.map_or_else(|| open.front().map(|(_, window)| window), |name| open.by_name.get(name));
        match window.and_then(|window| window.line.as_ref()) {
            Some((_, line)) => _ = line.send(message),
            None => lock(&self.first).push(message), // `open` is held, so it can't come in between
        }
    }

    pub(crate) fn send_to_window(&self, name: &str, message: ToWindow) {
        if let Some((_, to_window)) = self.open().by_name.get(name).and_then(|w| w.line.as_ref()) {
            let _ = to_window.send(message);
        }
    }

    fn open(&self) -> MutexGuard<'_, Open> {
        lock(&self.open)
    }

    /// None is open, not yet or no more: those there were, or one with the home page (chapter 07).
    pub fn begins(&self) -> Vec<Begin> {
        let before = self.arrangements.begins();
        if before.is_empty() {
            let mut all = lock(&self.first);
            let first = all.iter().enumerate().find_map(|(at, one)| match one {
                ToWindow::Go(show, block) => Some((at, show.clone(), block.is_none())),
                _ => None,
            });
            // what is to be said, and where the cursor is to go, the window hears
            let first = first.map(|(at, show, is_all)| {
                if is_all {
                    all.remove(at);
                }
                show
            });
            drop(all);
            let show =
                first.or_else(|| self.graph.settings(SETTINGS).home.clone().map(Show::Page)).unwrap_or(Show::Journal);
            vec![Begin::With(show)]
        } else {
            before.into_iter().map(|kept| Begin::Again(Box::new(kept))).collect()
        }
    }

    /// What the system calls the windows: which graph it is.
    pub fn title(&self) -> String {
        let is_guide = self.folder.parent() == Some(&*self.drawers);
        let name = self.folder.file_name().map(|name| name.to_string_lossy()).filter(|_| !is_guide);
        format!("{} – Tine Next", name.unwrap_or(guide::FIRST.into()))
    }

    /// The window that was in front last, or else the newest.
    pub fn front_name(&self) -> Option<String> {
        self.open().front().map(|(name, _)| name.clone())
    }

    /// Those with notes: all but the box for captures.
    pub fn names(&self) -> Vec<String> {
        self.open().by_name.keys().filter(|name| !is_box(name)).cloned().collect()
    }

    /// It answers itself whether it may go from the screen; one whose page doesn't answer stays there.
    pub fn asks_to_hide(&self, name: &str) {
        self.tell(name, ToWindow::Hide);
    }

    /// Answers whether there is one that hears.
    pub(crate) fn tell_front(&self, message: ToWindow) -> bool {
        self.open().front_hears(message)
    }

    /// A window is about to be made. If that fails, it is `closed`.
    pub fn planned(&self, begin: Begin) -> Planned {
        let size = match &begin {
            Begin::Again(kept) => kept.size,
            Begin::With(_) => None,
        };
        let number = self.one_more();
        let name = format!("window-{number}");
        let show = match begin {
            Begin::With(show) => show,
            Begin::Again(kept) => {
                self.arrangements.set(number, *kept);
                Show::Journal
            }
        };
        self.is_planned(name.clone(), number, show);
        Planned { name, size: size.unwrap_or(Size { width: 1200.0, height: 800.0, maximized: false }) }
    }

    /// The same for the box for captures of this graph, unless it is there. Answers with its name and its title.
    pub fn plans_box(&self) -> (String, String) {
        let there = self.box_name();
        if let Some(window) = self.open().the_box() {
            window.is_hidden = false; // so the graph stays, even if its last window goes now
        }
        let name = there.unwrap_or_else(|| {
            let number = self.one_more();
            let name = format!("{BOX}{number}");
            self.is_planned(name.clone(), number, Show::Page(SLIP.to_owned()));
            name
        });
        (name, words::capture_name(self.language()))
    }

    /// If it is there, seen or not.
    pub fn box_name(&self) -> Option<String> {
        self.open().by_name.keys().find(|name| is_box(name)).cloned()
    }

    /// A number that nothing else in this process has.
    pub(crate) fn one_more(&self) -> usize {
        self.ever.fetch_add(1, Relaxed) + 1
    }

    fn is_planned(&self, name: String, number: usize, show: Show) {
        self.open().by_name.insert(
            name,
            Window {
                is_hidden: false,
                number,
                show,
                has_died: false,
                is_untouched: false,
                line: None,
                signs: 0,
                is_given: false,
                comparing: None,
                is_closing: false,
                goes: false,
                closes_behind: vec![],
                is_at: None,
                heard: None,
            },
        );
    }

    /// The box is on the screen now, or no more.
    pub fn box_shown(&self, is_shown: bool) {
        let mut open = self.open();
        let Some(window) = open.the_box() else { return };
        window.is_hidden = !is_shown;
        window.is_closing = false;
        window.goes = false;
        if let Some((_, to_window)) = window.line.as_ref().filter(|_| is_shown) {
            let _ = to_window.send(ToWindow::BoxShown);
        }
    }

    /// It is to stay ready behind the windows with notes, so that it opens at once.
    pub fn keeps_box(&self) -> bool {
        self.device.with_what_is_wished().capture_ready == Some(true) && self.open().front().is_some()
    }

    /// The key for the box holds in the whole system, or no more.
    pub(crate) fn capture_key_is(&self, now: &CaptureKey) {
        self.open().all_hear(|| ToWindow::CaptureKey(now.clone()));
    }
    pub(crate) fn tray_is(&self, now: Tray) {
        self.open().all_hear(|| ToWindow::Tray(now));
    }

    /// The window has this size now.
    pub fn sized(&self, name: &str, size: Size) {
        if let Some(window) = self.open().by_name.get(name).filter(|_| !is_box(name)) {
            self.arrangements.sized(window.number, size);
        }
    }

    /// The window has the keyboard now.
    pub fn focused(&self, name: &str) {
        let sender = {
            let mut open = self.open();
            let Some(window) = open.by_name.get(name) else { return };
            let (number, sender) = (window.number, window.line.as_ref().map(|(sender, _)| *sender));
            open.in_front = number;
            sender
        };
        if let Some(sender) = sender {
            self.graph.in_front(sender, true);
        }
    }

    /// Where the user is in the window that was in front last. `None`: there is no window, or it has not yet said.
    pub(crate) fn is_at(&self) -> Option<IsAt> {
        self.open().front()?.1.is_at.clone()
    }

    /// All windows are closed on purpose, and shall come back. Answers with their names.
    pub fn quit(&self) -> Vec<String> {
        self.graph.hurry();
        self.arrangements.stay();
        self.open().by_name.keys().cloned().collect()
    }

    /// The window has loaded its page. Loaded anew, it is a new sender. What comes is to be given to it in this order.
    pub fn opened(&self, name: &str) -> Option<(Opening, Receiver<ToWindow>)> {
        let (to_window, messages) = mpsc::channel();
        let Connection { hello, news, .. } = self.graph.connect();
        let (show, number, signs) = {
            let mut open = self.open();
            let is_all_read = open.is_all_read;
            if let Some(status) = &open.history {
                let _ = to_window.send(ToWindow::Git(status.clone()));
            }
            if !open.plugins.is_empty() {
                let _ = to_window.send(ToWindow::Plugins(open.plugins.clone()));
            }
            let window = open.by_name.get_mut(name)?;
            window.is_given = false;
            if let Some((old, _)) = window.line.replace((hello.sender, to_window.clone())) {
                self.bringing.has_gone(window.number);
                self.offers().has_gone(window.number);
                self.has_gone(old);
            }
            if is_all_read {
                let _ = to_window.send(ToWindow::AllRead);
            }
            if std::mem::take(&mut window.has_died) {
                let _ = to_window.send(ToWindow::CameBack);
            }
            (window.show.clone(), window.number, window.signs)
        };
        self.attachments.ask(to_window.clone(), false);
        if !is_box(name)
            && let Some(files) = self.coming.never_came()
        {
            let _ = to_window.send(ToWindow::NeverCame(files));
        }
        if !is_box(name) {
            std::mem::take(&mut *lock(&self.first)).into_iter().for_each(|first| _ = to_window.send(first));
        }
        let (diagnostics, speaks) = (self.diagnostics.clone(), self.device.speaks());
        let slowly = trial::answers_wait(number);
        let arrangements = self.arrangements.clone();
        thread::spawn(move || {
            for mut news in slowly.of(news) {
                if let News::Unsaved(pages) = &mut news {
                    for page in pages {
                        let (kind, advice) = crate::diagnostics::unsaved(&page.why, speaks());
                        diagnostics.measure(kind, None);
                        page.why = advice;
                    }
                }
                if let News::FirstCopy(Some(FirstCopy::Stuck { why, .. })) = &mut news {
                    *why = crate::diagnostics::unsaved(why, speaks()).1;
                }
                if let News::Renamed { number: times, pages } = &news {
                    let _ = to_window.send(ToWindow::Recent(arrangements.renamed(number, *times, pages)));
                }
                if to_window.send(of_news(news)).is_err() {
                    return;
                }
            }
            let _ = to_window.send(ToWindow::Gone); // of a window that is closed nobody hears it
        });
        let arrangement = self.arrangements.of_window(number);
        self.diagnostics.measure(Activity::Window, None);
        let opening = Opening {
            interrupted: self.diagnostics.interrupted(),
            log_redirected: self.log_redirected,
            hello,
            show,
            arrangement,
            recent: self.arrangements.recent(number),
            workspaces: self.arrangements.workspaces(number),
            device: self.device.now(),
            usual: Dress::default(),
            styles: self.styles.said(),
            system_language: system_language(),
            device_unread: self.device.unread.clone(),
            are_workspaces_unread: !is_box(name) && self.arrangements.tells_unread(),
            folder: self.folder.display().to_string(),
            version: places::VERSION.to_owned(),
            signs,
            is_box: is_box(name),
            capture_key: self.device.key(),
            tray: self.device.tray(),
        };
        Some((opening, messages))
    }

    /// Only the system chooser may give a destination. None means it was cancelled.
    pub fn report_path(&self, name: &str, ticket: u32, path: Option<PathBuf>) {
        if let Some((_, to)) = self.open().by_name.get(name).and_then(|w| w.line.clone()) {
            self.diagnostics.inspect(Inspection::Save(ticket), path, to);
        }
    }

    /// Writes reviewed export text to the path chosen in the system dialog via `outside::save_as`.
    pub fn save_file_path(&self, name: &str, ticket: u32, path: Option<PathBuf>) {
        let text = self.saves.lock().unwrap_or_else(PoisonError::into_inner).1.remove(&(name.to_owned(), ticket));
        let Some((_, to)) = self.open().by_name.get(name).and_then(|w| w.line.clone()) else { return };
        let Some((path, text)) = path.zip(text) else {
            let _ = to.send(ToWindow::Saved(None));
            return;
        };
        let drawers = self.drawers.clone();
        thread::spawn(move || {
            let ok = store::outside::save_as(&drawers, &path, text.as_bytes()).is_ok();
            let _ = to.send(ToWindow::Saved(Some(ok)));
        });
    }

    pub fn hear(&self, name: &str, messages: Vec<FromWindow>) -> Vec<ForTheApp> {
        let window = self.open().by_name.get_mut(name).and_then(|w| {
            w.heard = Some(Running::now());
            Some((w.number, w.line.clone()?))
        });
        let Some((number, (sender, to_window))) = window else {
            return Vec::new();
        };
        let mut wanted = Vec::new();
        for message in messages {
            match message {
                FromWindow::Reread => self.graph.reread(sender),
                FromWindow::Compare { ticket, pasted } => {
                    let live = Arc::new(());
                    if let Some(window) = self.open().by_name.get_mut(name) {
                        window.comparing = Some(live.clone());
                    }
                    crate::devices::start(self.graph.clone(), ticket, pasted, Arc::downgrade(&live), to_window.clone());
                }
                FromWindow::StopComparing => {
                    if let Some(window) = self.open().by_name.get_mut(name) {
                        window.comparing = None;
                    }
                }
                FromWindow::Measure { activity, ms } => self.diagnostics.measure(activity, ms),
                FromWindow::Inspect(Inspection::Save(ticket)) => wanted.push(ForTheApp::SaveReport {
                    ticket,
                    save: words::diagnostic_save(self.language()),
                    cancel: words::diagnostic_cancel(self.language()),
                }),
                FromWindow::Inspect(action) => self.diagnostics.inspect(action, None, to_window.clone()),
                FromWindow::SaveText { name: file_name, text, save, cancel } => {
                    let mut guard = self.saves.lock().unwrap_or_else(PoisonError::into_inner);
                    guard.0 = guard.0.wrapping_add(1);
                    let ticket = guard.0;
                    guard.1.insert((name.to_owned(), ticket), text);
                    drop(guard);
                    let clean: String =
                        file_name.chars().filter(|c| !matches!(c, '/' | '\\' | '\0') && !c.is_control()).collect();
                    let clean = clean.trim_matches('.').trim();
                    let chosen = if clean.is_empty() { "export.txt".to_owned() } else { clean.to_owned() };
                    wanted.push(ForTheApp::SaveFile { ticket, name: chosen, save, cancel });
                }
                FromWindow::Submit { number: wished, wish } => {
                    let activity = match &wish.what {
                        What::Type(typed) => Activity::Typed(typed.text.chars().count() as u32),
                        What::Erase(_) => Activity::Typed(0),
                        _ => Activity::Edit,
                    };
                    self.diagnostics.measure(activity, None);
                    if let What::Attach(attach) = &wish.what {
                        let page = wish
                            .what
                            .pages()
                            .first()
                            .and_then(|p| Some(self.graph.snapshot().pages.get(*p)?.name.clone()));
                        self.coming.wished(number, attach, &page.unwrap_or_default());
                    }
                    if let What::Capture(_) = &wish.what
                        && self.device.now().capture_ready.is_none()
                    {
                        self.device.wish(DeviceSetting::CaptureReady(true)); // who has captured once does so again
                    }
                    self.graph.submit(sender, wished, wish);
                }
                FromWindow::Arranged { of, renames, arrangement } => {
                    self.arrangements.arranged(number, of, renames, arrangement);
                }
                FromWindow::Workspace(wish) => wanted.extend(self.workspace(number, &to_window, wish)),
                FromWindow::IsAt(is_at) => {
                    if let Some(window) = self.open().by_name.get_mut(name) {
                        window.is_at = Some(is_at);
                    }
                }
                FromWindow::Visited { of, page } => {
                    self.arrangements.visited(number, of, page);
                    self.open().hear_recent(&self.arrangements);
                }
                FromWindow::Deleted(page) => {
                    self.arrangements.deleted(&page);
                    self.open().hear_recent(&self.arrangements);
                }
                FromWindow::PageOf(name) => self.graph.page_of(sender, name),
                FromWindow::NameOf(page) => self.graph.name_of(sender, page),
                FromWindow::PageOfBlock(id) => self.graph.page_of_block(sender, id),
                FromWindow::Listen(pages) => self.graph.listen(sender, pages),
                FromWindow::LastChanges(true) => self.changes.wants(sender, to_window.clone()),
                FromWindow::LastChanges(false) => self.changes.wants_no_more(sender),
                FromWindow::Ask { number, question, most, instead_of } => {
                    if let Some(old) = instead_of {
                        self.questions.goes_on_as(sender, old, number);
                    }
                    let habits = match &question {
                        Question::Names { typed } => self.arrangements.habits_for(typed),
                        _ => vec![],
                    };
                    let liking = Liking { habits, by_sound: self.device.now().pinyin };
                    self.questions.ask(sender, number, question, liking, most, To::Window(to_window.clone()));
                }
                FromWindow::AskedNoMore(number) => self.questions.no_more(sender, number),
                FromWindow::DoAnswersStand(number) => self.questions.stand(number, to_window.clone()),
                FromWindow::Given => self.given(name),
                FromWindow::LastNumber { request, number } => self.graph.last_number(sender, request, number),
                FromWindow::Without => self.graph.without(sender),
                FromWindow::Undelete(page) => self.graph.undelete(page),
                FromWindow::FileShown(file) => self.looks.shown(sender, file, to_window.clone()),
                FromWindow::FileShownNoMore(file) => self.looks.shown_no_more(sender, file),
                FromWindow::BringsNoMore(file) => {
                    self.bringing.no_more(number, file);
                    self.coming.is_over(number, file);
                    self.graph.brought(sender, file, None);
                }
                FromWindow::ClosesBehind(files) => {
                    if let Some(window) = self.open().by_name.get_mut(name) {
                        window.closes_behind = files;
                    }
                    if self.goes_on_without(name) {
                        wanted.push(ForTheApp::Close);
                    }
                }
                FromWindow::CallOff(wish) => self.graph.call_off(Answers::Wish { sender, number: wish }),
                FromWindow::Approve(folder) => {
                    if self.attachments.approve(&folder) {
                        self.open().all_hear(|| ToWindow::Attachments(None));
                    } else {
                        self.attachments.ask(to_window.clone(), true);
                    }
                }
                FromWindow::NotHere(folder) => {
                    if self.attachments.refuse(&folder) {
                        let no = || Outside { folder: folder.clone(), asks: false };
                        self.open().all_hear(|| ToWindow::Attachments(Some(no())));
                    } else {
                        self.attachments.ask(to_window.clone(), true);
                    }
                }
                FromWindow::LeavesOffered(file) => drop(self.offers().take(number, file)),
                FromWindow::KeptTexts => self.graph.kept_texts(sender),
                FromWindow::Backups => self.graph.backups(sender),
                FromWindow::Shelves(without) => self.graph.shelves(sender, without),
                FromWindow::WouldDelete(page) => self.graph.would_delete(sender, page),
                FromWindow::WouldRestore(backup) => self.graph.would_restore(sender, backup),
                FromWindow::LeaveRestoreCut => self.graph.leave_restore_cut(),
                FromWindow::LeaveFirstCopy => self.graph.leave_first_copy(),
                FromWindow::OldTexts(page) => self.graph.old_texts(sender, page),
                FromWindow::OldText(page, from) => self.graph.old_text(sender, page, from),
                FromWindow::Empty(page) => self.graph.empty(sender, page),
                FromWindow::LooksNoMore => self.graph.looks_no_more(sender),
                FromWindow::LookedBack(page) => self.graph.looked_back(page),
                FromWindow::ShowDiagnostics => {
                    wanted.extend(places::drawers().map(|f| ForTheApp::OpenAddress(f.display().to_string())));
                }
                FromWindow::ShowBackups => {
                    wanted.push(ForTheApp::OpenAddress(self.graph.own().backups().display().to_string()));
                }
                FromWindow::Forget(text) => self.graph.forget(text),
                FromWindow::Trash => self.graph.trash(sender),
                FromWindow::FromTrash(name) => self.graph.from_trash(sender, name),
                FromWindow::Copied => self.graph.copied(),
                FromWindow::Git(action) => self.history.ask(action),
                FromWindow::InFront(front) => {
                    self.graph.in_front(sender, front);
                    if !front {
                        self.history.goes_away();
                    }
                }
                FromWindow::OpenWindow(show) => wanted.push(ForTheApp::OpenWindow(show)),
                FromWindow::ShowInFront(show) => {
                    let open = self.open();
                    match open.front().and_then(|(name, window)| Some((name, &window.line.as_ref()?.1))) {
                        Some((name, to_window)) => {
                            let _ = to_window.send(ToWindow::Go(show, None));
                            wanted.push(ForTheApp::ToFront(name.clone()));
                        }
                        None => wanted.push(ForTheApp::OpenWindow(show)),
                    }
                }
                FromWindow::Slip(to) => self.graph.slip(sender, to),
                FromWindow::OpenBox => wanted.push(ForTheApp::OpenBox),
                FromWindow::HideBox => wanted.push(ForTheApp::HideBox),
                FromWindow::Chose { typed, name } if self.device.now().habits => self.arrangements.chose(&typed, name),
                FromWindow::Chose { .. } => {}
                FromWindow::SetDevice(setting) => {
                    let is_key = matches!(setting, DeviceSetting::CaptureKey(_));
                    let is_of_tray = matches!(setting, DeviceSetting::Tray(_) | DeviceSetting::Language(_));
                    let ends_boxes = setting == DeviceSetting::CaptureReady(false);
                    self.device.wish(setting);
                    wanted.extend(ends_boxes.then_some(ForTheApp::EndBoxes));
                    wanted.extend(is_key.then_some(ForTheApp::CaptureKey));
                    wanted.extend(is_of_tray.then_some(ForTheApp::Tray));
                }
                FromWindow::TakeTheme(text) => match themes::read(&text) {
                    Ok(theme) => {
                        let worn = Theme::Made(theme.id.clone());
                        let mut all = self.device.with_what_is_wished().themes;
                        match all.iter_mut().find(|one| one.id == theme.id) {
                            Some(older) => *older = theme,
                            None => all.push(theme),
                        }
                        self.device.wish(DeviceSetting::Themes(all));
                        self.device.wish(DeviceSetting::Colours(worn));
                    }
                    Err(why) => drop(to_window.send(ToWindow::NoTheme(why))),
                },
                FromWindow::OpenStyles(of) => drop(to_window.send(ToWindow::StylesHeld(self.styles.written.held(of)))),
                FromWindow::TypedStyles(StylesOf::Graph, typed) => {
                    self.styles.written.of_graph_is(typed, to_window.clone())
                }
                FromWindow::TypedStyles(StylesOf::Device, typed) => {
                    let went = self.styles.written.of_device_is(&typed);
                    if matches!(went, StylesWent::Saved(_)) {
                        wanted.push(ForTheApp::StylesOfDevice);
                    }
                    let _ = to_window.send(ToWindow::StylesWent(StylesOf::Device, went));
                }
                FromWindow::LeavesTypedStyles => self.styles.written.gives_up(),
                FromWindow::StylesInOwnProgram(of) => match self.styles.written.file(of, &self.folder) {
                    Ok(file) => wanted.push(ForTheApp::OpenFile(file)),
                    Err(why) => drop(to_window.send(ToWindow::StylesWent(of, StylesWent::Waits(why)))),
                },
                FromWindow::OwnStyles { are_off } => wanted.push(ForTheApp::OwnStyles { are_off }),
                FromWindow::Resize(steps) => self.device.resize(steps),
                FromWindow::PlayFile(file) => wanted.push(ForTheApp::PlayFile(file)),
                FromWindow::EditDrawing(file) => wanted.push(ForTheApp::EditDrawing(file)),
                FromWindow::ShowAsset(file) => match self.asset(&file) {
                    Some(path) => wanted.push(ForTheApp::ShowFile(path)),
                    None => drop(to_window.send(ToWindow::NotOpened(file))),
                },
                FromWindow::PageFile { page, shown } => match self.file_of(&page) {
                    Some(file) if shown => wanted.push(ForTheApp::ShowFile(file)),
                    Some(file) => wanted.push(ForTheApp::OpenFile(file)),
                    None => drop(to_window.send(ToWindow::NoFile(page))),
                },
                FromWindow::PdfElsewhere(pdf) => {
                    let (shown, file) = match pdf {
                        PdfFile::Graph(path) => {
                            let file = store::outside::file_in(&self.folder, &path)
                                .filter(|_| page::file_type(&path) == Some("application/pdf"));
                            (path, file)
                        }
                        PdfFile::Outside(path) => {
                            let file = Some(PathBuf::from(&path)).filter(|file| self.outside_pdfs.is_approved(file));
                            (path, file)
                        }
                    };
                    match file {
                        Some(file) => wanted.push(ForTheApp::OpenFile(file)),
                        None => drop(to_window.send(ToWindow::NotOpened(shown))),
                    }
                }
                FromWindow::OpenAddress { address, is_sure, how, from_pdf } => {
                    if is_tine_link(&address) && (is_sure || !from_pdf) {
                        wanted.push(ForTheApp::FollowLink(address));
                    } else if !from_pdf && let Some(link) = pdf::classify(&self.folder, &address) {
                        match link.file {
                            PdfFile::Graph(_) => {
                                let _ = to_window.send(ToWindow::OpenPdf { file: link.file, page: link.page, how });
                            }
                            PdfFile::Outside(ref path) if is_sure => {
                                self.outside_pdfs.approve(Path::new(path));
                                let _ = to_window.send(ToWindow::OpenPdf { file: link.file, page: link.page, how });
                            }
                            PdfFile::Outside(shown) => {
                                let _ = to_window.send(ToWindow::AskFirstPdf { address, shown, how });
                            }
                        }
                    } else {
                        match way_of(&address) {
                            Way::Out if !from_pdf || is_sure => wanted.push(ForTheApp::OpenAddress(address)),
                            Way::Out => {
                                let _ = to_window.send(ToWindow::AskFirst(address));
                            }
                            Way::IfHeSaysSo if is_sure => wanted.push(ForTheApp::OpenAddress(address)),
                            Way::IfHeSaysSo => {
                                let _ = to_window.send(ToWindow::AskFirst(address));
                            }
                            Way::None => {
                                let _ = to_window.send(ToWindow::NotOpened(address));
                            }
                        }
                    }
                }
                FromWindow::OutsidePdf(path) => {
                    self.outside_pdf(path, to_window.clone());
                }
                FromWindow::ApproveOutsidePdf(path) => {
                    self.outside_pdfs.approve(Path::new(&path));
                    self.outside_pdf(path, to_window.clone());
                }
                FromWindow::Quit => wanted.push(ForTheApp::Quit),
                FromWindow::Closed if is_box(name) => wanted.push(ForTheApp::HideBox),
                FromWindow::Closed if self.waits_for_others(name) => {}
                FromWindow::Closed => wanted.push(ForTheApp::Close),
                FromWindow::MayBeHidden => wanted.push(ForTheApp::MayBeHidden),
                FromWindow::MustBeSeen => wanted.push(ForTheApp::MustBeSeen),
            }
        }
        wanted
    }

    fn workspace(&self, number: usize, to: &mpsc::Sender<ToWindow>, wish: WorkspaceWish) -> Option<ForTheApp> {
        let has_file = has_file(&self.graph);
        let tell = |woken| drop(to.send(ToWindow::Woken(Box::new(woken))));
        let mut wanted = None;
        match wish {
            WorkspaceWish::Name(name) => self.arrangements.named(number, &name),
            WorkspaceWish::New { name, first } => {
                self.arrangements.begin_workspace(number, &name, &first, &has_file, tell);
            }
            WorkspaceWish::Go { to: key, first } => match self.arrangements.go(number, key, &first, &has_file, tell) {
                Went::There => {}
                Went::IsIn(other) => {
                    let open = self.open();
                    let name = open.by_name.iter().find(|(_, window)| window.number == other);
                    wanted = name.map(|(name, _)| ForTheApp::ToFront(name.clone()));
                }
                Went::Not => drop(to.send(ToWindow::NotWoken)),
            },
            WorkspaceWish::Rename { key, name } => self.arrangements.rename_workspace(key, &name),
            WorkspaceWish::Delete(key) => self.arrangements.delete_workspace(key),
        }
        let open = self.open();
        open.hear_workspaces(&self.arrangements);
        open.hear_recent(&self.arrangements);
        wanted
    }

    fn file_of(&self, name: &str) -> Option<PathBuf> {
        let graph = self.graph.snapshot();
        let page::Answer::Is(page) = graph.directory.page_named(name) else { return None };
        let file = graph.pages.get(page?)?.file.clone()?;
        Some(self.folder.join(file)).filter(|file| file.exists())
    }

    /// A regular file of `assets/` that this graph may show (approved if `assets/` is a link, never a symlinked file).
    pub fn asset(&self, file: &str) -> Option<PathBuf> {
        page::file_type(file)?;
        self.graph.part(file, 0, 0)?;
        let path = store::outside::file_in(&self.folder, file)?;
        Some(std::path::absolute(&path).unwrap_or(path))
    }

    /// A drawing in `assets/`, which kind it is, and any program configured for it on this device.
    pub fn drawing(&self, file: &str) -> Option<(PathBuf, page::DrawingKind, Option<String>)> {
        let kind = page::drawing_kind(file)?;
        let path = self.asset(file)?;
        let device = self.device.with_what_is_wished();
        let configured = match kind {
            page::DrawingKind::Drawio => device.drawio_program,
            page::DrawingKind::Excalidraw => device.excalidraw_program,
        };
        Some((path, kind, (!configured.is_empty()).then_some(configured)))
    }

    /// A drawing could not be opened in its editor (none set, or it failed to start).
    pub fn drawing_not_opened(&self, name: &str, file: String, kind: page::DrawingKind, program: Option<String>) {
        self.tell(name, ToWindow::DrawingNotOpened { file, kind, program });
    }

    /// The same approval and regular file check as the player in the page, on the opener's own thread.
    pub fn media(&self, file: &str) -> Option<PathBuf> {
        let kind = page::file_type(file)?;
        if !kind.starts_with("audio/") && !kind.starts_with("video/") {
            return None;
        }
        self.asset(file)
    }

    /// A picture of the graph, by its way from the graph's folder, and what it is to a browser: to be copied.
    pub fn picture(&self, file: &str) -> Option<(PathBuf, &'static str)> {
        files::picture(&self.graph, &self.folder, file)
    }

    /// What he typed last is in this file, or he is told in that window that it isn't. Not for the thread that draws.
    pub fn until_saved(&self, name: &str, file: &Path) {
        let owed = || {
            let graph = self.graph.snapshot();
            let is_it =
                |page| graph.pages.get(page).and_then(|p| p.file.as_ref()).is_some_and(|f| self.folder.join(f) == file);
            self.graph.standing().owed.into_iter().find(|owed| is_it(owed.page))
        };
        let until = Instant::now() + SAVING;
        while let Some(owed) = owed() {
            if Instant::now() >= until {
                return self.tell(name, ToWindow::OpenedAsBefore(owed.name));
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// No program took the address.
    pub fn not_opened(&self, name: &str, address: String) {
        self.tell(name, ToWindow::NotOpened(address));
    }

    fn tell(&self, name: &str, what: ToWindow) {
        if let Some((_, to_window)) = self.open().by_name.get(name).and_then(|w| w.line.as_ref()) {
            let _ = to_window.send(what);
        }
    }

    fn outside_pdf(&self, path: String, to: mpsc::Sender<ToWindow>) {
        let own = path.clone();
        self.outside_pdfs.stands(&path, move |address| drop(to.send(ToWindow::OutsidePdf { path: own, address })));
    }

    /// What stands at an address of `files`; takes as long as the drive does (N15). `range`: the header of that name.
    pub fn file(&self, address: &str, range: Option<&str>) -> Result<File, NoFile> {
        if address.starts_with("/.outside/")
            || address.starts_with("/.outside%2F")
            || address.starts_with("/.outside%2f")
        {
            self.outside_pdfs.read_part(address, range)
        } else {
            files::file(&self.graph, address, range)
        }
    }

    /// Of a file of the graph: how much is to be sent for this range, by whoever sends it in pieces of `file`.
    pub fn stretch(&self, address: &str, range: Option<&str>) -> Result<Stretch, NoFile> {
        files::stretch(&self.graph, address, range)
    }

    /// The window brings a file into the graph. Returns when this piece was taken, and after the last with the way to the file
    /// from the graph's folder; else with why there is none. Not to be called where windows are drawn.
    pub fn bring(&self, name: &str, piece: Piece) -> Result<Option<String>, String> {
        let (window, sender) = self.bringer(name)?;
        let file = piece.number;
        let brought = self.bringing.piece(&self.graph, window, piece, &self.device.with_what_is_wished().file_names);
        let brought = brought.map_err(|why| self.why_not(why));
        if let Some(came) = brought.clone().transpose() {
            self.came(name, (window, sender), file, &came);
        }
        brought
    }

    /// The interface language in force right now.
    pub(crate) fn language(&self) -> InLanguage {
        self.device.now().spoken()
    }

    /// The system's words for a folder that may not be used say nothing to anybody.
    fn why_not(&self, why: String) -> String {
        if self.attachments.not_approved().is_some() { words::adding_not_allowed(self.language()) } else { why }
    }

    fn came(&self, name: &str, (window, sender): (usize, Sender), file: u64, came: &Result<String, String>) {
        self.graph.brought(sender, file, came.clone().ok());
        let of = self.coming.is_over(window, file);
        let mut open = self.open();
        // closed, or its page is another one by now
        let is_gone = !open.by_name.contains_key(name) || open.behind.iter().any(|behind| behind.sender == sender);
        let of_it = open.by_name.get(name).or_else(|| open.front().map(|(_, window)| window));
        if let Err(why) = came
            && let Some((_, to_window)) = of_it.and_then(|w| w.line.as_ref())
        {
            self.attachments.ask(to_window.clone(), true); // it may be for want of his word
            if let Some(of) = of.filter(|_| is_gone) {
                let _ = to_window.send(ToWindow::NotAdded(of.name, why.clone()));
            }
        }
        self.bringing.is_copied(window, file); // not before the core knows: the window may go at this moment
        let has_more = self.bringing.go_on_without(window).is_some_and(|files| !files.is_empty());
        let waited = open.behind.len();
        open.behind.retain(|behind| behind.window != window || has_more);
        if open.behind.is_empty() && waited > 0 {
            for window in open.by_name.values().filter(|w| w.is_closing) {
                if let Some((_, to_window)) = &window.line {
                    let _ = to_window.send(ToWindow::Closing(window.signs)); // it may have waited for this one
                }
            }
        }
    }

    /// It is closed and waits only for files that the app copies without it, and another window is there to wait for them.
    fn goes_on_without(&self, name: &str) -> bool {
        let mut open = self.open();
        let is_last = open.is_last(name);
        let Some(window) = open.by_name.get_mut(name) else { return false };
        let waits_for = window.closes_behind.len();
        let are_all = |files: Vec<u64>| files.len() == waits_for;
        let goes = !is_last
            && window.is_closing
            && waits_for > 0
            && self.bringing.go_on_without(window.number).is_some_and(are_all);
        window.goes |= goes;
        goes
    }

    /// It has said its last words. The last window stays until the files of others are there.
    fn waits_for_others(&self, name: &str) -> bool {
        let mut open = self.open();
        let waits = !open.behind.is_empty() && open.is_last(name);
        let Some(window) = open.by_name.get_mut(name) else { return false };
        window.goes |= !waits;
        if let Some((_, to_window)) = window.line.as_ref().filter(|_| waits) {
            window.closes_behind = self.coming.names();
            let _ = to_window.send(ToWindow::WaitsFor(window.closes_behind.clone()));
        }
        waits
    }

    /// The number of this window, and what the core knows it by.
    fn bringer(&self, name: &str) -> Result<(usize, Sender), String> {
        let open = self.open();
        let window = open.by_name.get(name).and_then(|w| Some((w.number, w.line.as_ref()?.0)));
        window.ok_or_else(|| "this window has gone".to_owned())
    }

    fn offers(&self) -> MutexGuard<'_, Offers> {
        self.offers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the user has pasted on the window, for `take`.
    pub fn offer(&self, name: &str, given: Vec<Given>) -> Vec<Offered> {
        let number = self.open().by_name.get(name).map(|w| w.number);
        number.map(|number| self.offers().offer(number, given)).unwrap_or_default()
    }

    /// The same, dropped at this point of the page.
    pub fn dropped(&self, name: &str, (x, y): (f64, f64), given: Vec<Given>) {
        let files = self.offer(name, given);
        if let Some((_, to_window)) = self.open().by_name.get(name).and_then(|w| w.line.as_ref())
            && !files.is_empty()
        {
            let _ = to_window.send(ToWindow::Dropped { x, y, files });
        }
    }

    /// Puts into the graph what was offered; `number`: that by which the window brings it. Returns as `bring` does after the last piece.
    /// `closes`: the window was to be closed and needs to wait no longer, as the file comes without it.
    pub fn take(&self, name: &str, offered: u64, number: u64, closes: impl FnOnce()) -> Result<String, String> {
        let (window, sender) = self.bringer(name)?;
        let given = self.offers().take(window, offered).ok_or_else(|| "it is not offered".to_owned());
        let is_over = self.bringing.is_over(window, number);
        if self.goes_on_without(name) {
            closes();
        }
        self.copies(name, (window, sender), given, number, is_over)
    }

    fn copies(
        &self,
        name: &str,
        by: (usize, Sender),
        given: Result<Given, String>,
        number: u64,
        is_over: Arc<AtomicBool>,
    ) -> Result<String, String> {
        let device = self.device.with_what_is_wished();
        let came = given
            .and_then(|given| given.add_to(&self.graph, &self.folder, &device.file_names, device.spoken(), is_over))
            .map_err(|why| self.why_not(why));
        self.came(name, by, number, &came);
        came
    }

    /// What was cut before Tine was closed, for a paste while the clipboard is empty.
    pub fn last_cut(&self) -> Option<String> {
        self.graph.last_cut()
    }

    /// The number of a sign that is put behind the last key this window has had.
    pub fn next_sign(&self, name: &str) -> u32 {
        self.open().by_name.get_mut(name).map_or(0, |window| {
            window.signs += 1;
            window.signs
        })
    }

    /// The window is about to get something from the user: a key, a press, a paste. The core has to know it before, else an Undo
    /// in another window would not wait for it (T3).
    pub fn given(&self, name: &str) {
        let mut open = self.open();
        let Some(window) = open.by_name.get_mut(name) else { return };
        window.is_untouched &= window.line.is_none();
        if let Some((sender, _)) = window.line.as_ref().filter(|_| !window.is_given) {
            self.graph.given(*sender);
            window.is_given = true;
        }
    }

    /// The window is about to be asked for its last number: to be called where its keys come, right behind a sign. Answers with
    /// the number of that.
    pub fn is_asked(&self, name: &str) -> u32 {
        self.open().by_name.get_mut(name).map_or(0, |window| {
            window.is_given = false;
            window.signs
        })
    }

    /// Of a window whose page could not be made: the question, about what, and its answers, to try again and to close it.
    pub fn words_of_a_white_window(&self, why: &str) -> [String; 4] {
        let lang = self.language();
        let answers = (words::closing_again(lang), words::closing_white_close(lang));
        [words::closing_white(lang), words::closing_white_about(lang, why), answers.0, answers.1]
    }

    /// Asks a window for its last words behind its last sign (N13).
    pub fn ask_to_close(&self, name: &str) -> Closing {
        self.graph.hurry();
        let mut open = self.open();
        let Some(window) = open.by_name.get_mut(name) else { return Closing::AtOnce };
        let asks =
            |(_, to_window): &(_, mpsc::Sender<ToWindow>)| to_window.send(ToWindow::Closing(window.signs)).is_ok();
        if !window.line.as_ref().is_some_and(asks) {
            return Closing::AtOnce;
        }
        if !std::mem::replace(&mut window.is_closing, true) {
            return Closing::Asked;
        }
        let lang = self.language();
        let (wait, anyway) = (words::closing_wait(lang), words::closing_anyway(lang));
        if !window.closes_behind.is_empty() {
            let why = words::closing_files(lang, &window.closes_behind.join(lang.list_sep()));
            return Closing::NotYet(NotYet { why, about: words::closing_files_lost(lang), wait, anyway });
        }
        let Moment { hour, minute, .. } = window.heard.unwrap_or_else(Running::now);
        let about = words::closing_saved(lang, &lang.digits(&format!("{hour}:{minute:02}")));
        Closing::NotYet(NotYet { why: words::closing_no_answer(lang), about, wait, anyway })
    }

    /// The user's word on that question: the window is to go at once, else it goes by itself when it has taken in all but the files.
    pub fn closes_anyway(&self, name: &str) -> bool {
        let mut open = self.open();
        let Some(window) = open.by_name.get_mut(name) else { return true };
        let only_files = !std::mem::take(&mut window.closes_behind).is_empty();
        if only_files && open.is_last(name) {
            self.leaves_others(&mut open);
        }
        let Some(window) = open.by_name.get(name) else { return true };
        let tells = |(_, to_window): &(_, mpsc::Sender<ToWindow>)| {
            to_window.send(ToWindow::CloseWithoutFiles(window.signs)).is_ok()
        };
        !(only_files && window.line.as_ref().is_some_and(tells))
    }

    /// The core of a window has fallen at this place of our source.
    pub fn fell(&self, at: &str) {
        self.diagnostics.fell(at);
    }

    /// Its page has died, if only while it was loaded: it hears and says nothing more.
    pub fn died(&self, name: &str) -> Died {
        let is_closing = self.is_closing(name);
        if let Ok((window, _)) = self.bringer(name) {
            self.offers().has_gone(window);
        }
        let died = self.has_died(name);
        if is_closing { Died::Goes } else { died }
    }

    /// The same of a page whose core has fallen: it has left something to do for the next one, so its window doesn't go without that.
    /// `has_left`: no, it could not, and he sees what that is: he is asked. `is_further`: less than it was given. `files`: what it was offered is to be copied by these numbers of its own, as in `take`, and may
    /// not have been asked for yet.
    pub fn is_left(self: &Arc<Self>, name: &str, has_left: bool, is_further: bool, files: &[(u64, u64)]) -> Died {
        if let Ok(by) = self.bringer(name) {
            for &(offered, number) in files {
                let Some(given) = self.offers().take(by.0, offered) else { continue };
                let is_over = self.bringing.is_over(by.0, number);
                let (windows, name) = (self.clone(), name.to_owned());
                thread::spawn(move || drop(windows.copies(&name, by, Ok(given), number, is_over)));
            }
        }
        if (is_further || !has_left)
            && let Some(window) = self.open().by_name.get_mut(name)
        {
            window.is_untouched = !has_left;
        }
        self.has_died(name)
    }

    fn has_died(&self, name: &str) -> Died {
        self.diagnostics.measure(Activity::WindowLost, None);
        let mut open = self.open();
        let Open { by_name, behind, .. } = &mut *open;
        let Some(window) = by_name.get_mut(name) else { return Died::Goes };
        match (self.bringing.go_on_without(window.number), &window.line) {
            (Some(files), Some((sender, _))) if !files.is_empty() => {
                self.graph.goes_without(*sender, files.clone());
                behind.push(Behind { window: window.number, sender: *sender, files });
            }
            _ => self.bringing.has_gone(window.number),
        }
        self.saves.lock().unwrap_or_else(PoisonError::into_inner).1.retain(|(w, _), _| w != name);
        if let Some((sender, _)) = window.line.take() {
            self.has_gone(sender);
        }
        window.has_died = true;
        if std::mem::replace(&mut window.is_untouched, true) { Died::Asks } else { Died::Again }
    }

    /// It was asked to close, and has not said its last words.
    pub fn is_closing(&self, name: &str) -> bool {
        self.open().by_name.get(name).is_some_and(|window| window.is_closing)
    }

    /// The page that was asked before is no more: this one is, behind its last sign.
    pub fn ask_again_to_close(&self, name: &str) {
        if let Some(window) = self.open().by_name.get(name)
            && let Some((_, to_window)) = &window.line
        {
            let _ = to_window.send(ToWindow::Closing(window.signs));
        }
    }

    /// Answers whether it was the last.
    pub fn closed(&self, name: &str) -> bool {
        let mut open = self.open();
        if let Some(window) = open.by_name.remove(name) {
            let go_on =
                self.bringing.go_on_without(window.number).filter(|files| !files.is_empty() && !open.is_empty());
            match (go_on, &window.line) {
                (Some(files), Some((sender, _))) => {
                    self.graph.goes_without(*sender, files.clone());
                    open.behind.push(Behind { window: window.number, sender: *sender, files });
                }
                _ => {
                    self.coming.closed(window.number);
                    self.bringing.has_gone(window.number);
                }
            }
            if open.is_empty() {
                self.leaves_others(&mut open);
            }
            self.offers().has_gone(window.number);
            self.saves.lock().unwrap_or_else(PoisonError::into_inner).1.retain(|(w, _), _| w != name);
            if !is_box(name) {
                self.arrangements.closed(window.number, open.front().is_none(), &has_file(&self.graph));
                open.hear_workspaces(&self.arrangements);
            }
            if let Some((sender, _)) = window.line {
                self.has_gone(sender);
            }
        }
        open.is_empty()
    }

    /// Nobody waits for the files of windows that have gone.
    fn leaves_others(&self, open: &mut Open) {
        for Behind { window, sender, files } in open.behind.drain(..) {
            self.coming.closed(window);
            self.bringing.has_gone(window);
            files.into_iter().for_each(|number| self.graph.brought(sender, number, None));
        }
    }

    fn has_gone(&self, sender: Sender) {
        self.graph.gone(sender);
        self.questions.has_gone(sender);
        self.looks.has_gone(sender);
        self.changes.wants_no_more(sender);
    }
}

/// How an address may leave Tine.
#[derive(Debug, PartialEq, Eq)]
enum Way {
    /// To the browser or the mail program, at once.
    Out,
    /// It may start another program or open any file of this computer.
    IfHeSaysSo,
    None,
}

/// It names a file of this computer that isn't there: whoever opens it would say nothing. Not for the thread that draws.
pub fn leads_to_no_file(address: &str) -> bool {
    let scheme = address.get(..7).filter(|begins| begins.eq_ignore_ascii_case("file://"));
    let Some(path) = scheme.map(|_| address[7..].split(['?', '#']).next().unwrap_or_default()) else { return false };
    let path = path.strip_prefix("localhost").unwrap_or(path);
    if !path.starts_with('/') {
        return false; // on another computer: nobody here knows
    }
    let is_missing = |path: &str| {
        // `/C:/x` of Windows
        let path = if path.as_bytes().get(2) == Some(&b':') { &path[1..] } else { path };
        matches!(Path::new(path).try_exists(), Ok(false))
    };
    // a name may have a sign that should have been written with `%`, as `a#b`
    is_missing(path) && files::decoded(path).is_none_or(|path| is_missing(&path)) && is_missing(&address[7..])
}

#[test]
fn a_file_that_is_gone_is_known() {
    let here = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml").replace('\\', "/");
    let here = if cfg!(windows) { format!("/{here}") } else { here };
    for there in [
        format!("file://{here}"),
        format!("FILE://localhost{here}"),
        format!("file://{}", here.replace("Cargo", "%43argo")),
    ] {
        assert!(!leads_to_no_file(&there), "{there}");
    }
    for gone in [format!("file://{here}x"), "file:///no%20where/a.txt".into()] {
        assert!(leads_to_no_file(&gone), "{gone}");
    }
    for other in ["https://example.org/none", "file://elsewhere/share/a.txt", "zotero://select", "file"] {
        assert!(!leads_to_no_file(other), "{other}");
    }
}

/// A note may come from anybody (chapter 03): an address in it starts no program and opens no file unasked.
fn way_of(address: &str) -> Way {
    match address_kind(address) {
        AddressKind::WebOrMail => Way::Out,
        AddressKind::Other => Way::IfHeSaysSo,
        AddressKind::Refused => Way::None,
    }
}

/// A published site hears the same window, and has names of its own for what it hears.
#[test]
fn a_published_site_hears_what_a_window_says() {
    let id = "\"11111111-1111-4111-8111-111111111111\"";
    for said in [
        r#"{"PageOf":"A"}"#,
        r#"{"NameOf":1}"#,
        &format!(r#"{{"PageOfBlock":{id}}}"#),
        r#"{"Listen":[1,2]}"#,
        r#"{"Ask":{"number":1,"question":{"Names":{"typed":"a"}},"most":9,"instead_of":null}}"#,
        r#"{"AskedNoMore":1}"#,
        r#"{"DoAnswersStand":1}"#,
        r#"{"FileShown":"assets/a.png"}"#,
        r#"{"OpenAddress":{"address":"https://example.org","is_sure":false}}"#,
    ] {
        assert!(serde_json::from_str::<FromWindow>(said).is_ok(), "the window says {said}");
        assert!(serde_json::from_str::<reader::Said>(said).is_ok(), "the site hears {said}");
    }
}

#[test]
fn only_web_and_mail_leave_the_program_unasked() {
    for out in ["https://example.org/a?b=c#d", "HTTP://example.org", "mailto:ada@example.org"] {
        assert_eq!(way_of(out), Way::Out, "{out}");
    }
    for asked in ["file:///etc/passwd", "zotero://select/items/1_AB", "smb://x/y", "https://a b", "https://a\u{85}b"] {
        assert_eq!(way_of(asked), Way::IfHeSaysSo, "{asked}");
    }
    for no in [
        "javascript:alert(1)",
        "Data:text/html,x",
        "/usr/bin/true",
        "C:\\x.exe",
        "-x",
        "--a:b",
        "https:",
        "ada@example.org",
    ] {
        assert_eq!(way_of(no), Way::None, "{no}");
    }
}

fn of_news(news: News) -> ToWindow {
    match news {
        News::YourLast { request } => ToWindow::YourLast { request, sign: 0 }, // the app puts the sign
        News::Named { .. }
        | News::BlockIs { .. }
        | News::InFiles { .. }
        | News::Next { .. }
        | News::Renamed { .. }
        | News::StepsGone(_)
        | News::Unsaved(_)
        | News::Waits(_)
        | News::Pressed { .. }
        | News::Settings(_)
        | News::Kept(_)
        | News::Backups(_)
        | News::Shelves(_)
        | News::Slip { .. }
        | News::WouldDelete { .. }
        | News::WouldRestore { .. }
        | News::RestoreCut(_)
        | News::FirstCopy(_)
        | News::OldTexts { .. }
        | News::OldText { .. }
        | News::Emptied { .. }
        | News::Trash(_)
        | News::FileStays { .. }
        | News::FromTrash { .. } => ToWindow::News(news),
        News::WordsWent(went) => ToWindow::WordsWent(went.into_iter().map(|went| went.page).collect()),
        News::Page(page) => {
            let id = page.page.id;
            ToWindow::NearPage { page: id, news: serde_json::to_string(&News::Page(page)).expect("a message is JSON") }
        }
        News::Accepted(_) | News::Refused(_) | News::Stands { .. } => {
            ToWindow::Near(serde_json::to_string(&news).expect("a message is JSON"))
        }
    }
}
