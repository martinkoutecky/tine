//! The settings of this device, for all graphs (17, H1): one small file in Tine's own folder. What is set there is in force when
//! the file holds it, and not before; so what a window shows is true.
use crate::themes::MadeTheme;
use crate::{CaptureKey, Tray, words};
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use store::outside;
use ts_rs::TS;

/// What is in force. A new setting: a field here, a line in `DeviceSetting`, one in `with` and one in `default`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct Device {
    pub dress: Dress,
    /// Those made by others that he has loaded.
    pub themes: Vec<MadeTheme>,
    pub language: Spoken,
    /// The outline begins at the right: its bullets, its guide lines, its depth. `None`: as the language is read.
    pub outline_from_right: Option<bool>,
    /// Tine remembers which names were chosen for which words, and lists those first (chapter 07).
    pub habits: bool,
    pub video_paste: bool,
    /// Chinese names are found by their Pinyin, too (chapter 07).
    pub pinyin: bool,
    /// So many backups of each graph are kept (chapter 12).
    pub backups: u32,
    /// Brackets and quotes close themselves.
    pub closes_pairs: bool,
    /// For a half-typed name Enter takes it as it is typed, not the page that begins so.
    pub own_words_first: bool,
    /// A picked link gets a blank behind it.
    pub blank_behind_link: bool,
    /// A plain click on a reference shows the block by itself, not on its page (chapter 04).
    pub reference_zooms: bool,
    pub arrows: Arrows,
    /// Lines of code that are too long go on below; otherwise the code scrolls sideways (chapter 03).
    pub wraps_code: bool,
    /// What the topmost row stands under stays at the top while one scrolls (chapter 02).
    pub pins_parents: bool,
    /// Without bullets, and Enter makes a line in the text.
    pub document_mode: bool,
    /// Undo and Redo take only what was done on the page one is on (chapter 02).
    pub undoes_here: bool,
    /// Unfinished tasks are fetched from so many days before today; 0: from the last one with notes (chapter 06).
    pub carries_from: u32,
    /// What a carried task stands under comes along.
    pub carries_outline: bool,
    /// Carried tasks stand under a heading.
    pub carries_heading: bool,
    /// Beside the title of a day stands a button that carries its tasks.
    pub offers_to_carry: bool,
    /// How new files beside the notes are called (chapter 03): `<name>` is their own name, `<date>` and `<time>` when they came.
    pub file_names: String,
    /// What draw.io drawings are edited in (chapter 03); empty: draw.io, where its own packages put it.
    pub drawio_program: String,
    /// The same for those of Excalidraw; empty: he is asked, as it has no program of its own.
    pub excalidraw_program: String,
    /// Of a nested name a link shows the shortest unmistakable ending (chapter 04).
    pub short_names: bool,
    /// In the box for captures Enter files at once instead of making a new block (chapter 15).
    pub capture_enter_files: bool,
    /// That box stays ready in memory behind the windows; `None`: nothing was ever captured, and it doesn't.
    pub capture_ready: Option<bool>,
    /// Opens it from any program, where the desktop lets us; empty: none is wanted.
    pub capture_key: String,
    /// Light, warm or dark pages in the PDF reader (chapter 11).
    pub pdf_tone: PdfTone,
    /// Show the small "?" help button at the bottom corner of the window (chapter 18).
    pub help_button: bool,
    /// Arrangements can have names (chapter 10); otherwise nothing is seen of that, and those there are wait.
    pub workspaces: bool,
    /// How large everything is, in hundredths of what it is at first.
    pub size: u32,
    /// An icon in the system tray or the menu bar (chapter 19); the other two hold only with it.
    pub tray: bool,
    /// A window that is minimised goes there.
    pub tray_minimized: bool,
    pub starts_in_tray: bool,
}

/// No column of text is narrower because of a setting, whatever somebody has written into the file.
const NARROWEST: u16 = 320;

/// The newest ones that stay in any case.
const FEWEST: u32 = 3;
/// Smaller nobody can read it, larger no window holds it; and one step of a key or the wheel (questions/Q-INTERFACE-SIZE.md).
const SIZES: RangeInclusive<u32> = 50..=300;
const STEP: i64 = 10;

impl Default for Device {
    fn default() -> Self {
        Device {
            dress: Dress::default(),
            themes: vec![],
            language: Spoken::default(),
            outline_from_right: None,
            habits: true,
            video_paste: true,
            pinyin: system_language() == InLanguage::Chinese,
            backups: 10,
            closes_pairs: true,
            own_words_first: false,
            blank_behind_link: false,
            reference_zooms: false,
            arrows: Arrows::Shown,
            wraps_code: true,
            pins_parents: true,
            document_mode: false,
            undoes_here: false,
            carries_from: 0,
            carries_outline: true,
            carries_heading: false,
            offers_to_carry: true,
            file_names: "<name>".into(),
            drawio_program: String::new(),
            excalidraw_program: String::new(),
            short_names: false,
            capture_enter_files: false,
            capture_ready: None,
            capture_key: String::new(),
            pdf_tone: PdfTone::default(),
            help_button: true,
            workspaces: true,
            size: 100,
            tray: false,
            tray_minimized: false,
            starts_in_tray: false,
        }
    }
}

/// Which of the three languages the system speaks with this user (Q-LANGUAGES).
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn system_language() -> InLanguage {
    first_known(sys_locale::get_locales())
}
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn system_language() -> InLanguage {
    system_language_from(|name| std::env::var(name).ok())
}

/// Of his languages in his own order, as `zh-Hans-CN`.
#[cfg(any(test, windows, target_os = "macos"))]
fn first_known(mut his: impl Iterator<Item = String>) -> InLanguage {
    his.find_map(|one| parse_locale(&one)).unwrap_or(InLanguage::English)
}

#[cfg(any(test, not(any(windows, target_os = "macos"))))]
/// Empty and absent environment variables both count as unset.
fn system_language_from(get: impl Fn(&str) -> Option<String>) -> InLanguage {
    let nonempty = |name: &str| get(name).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    if let Some(all) = nonempty("LC_ALL") {
        return parse_locale(&all).unwrap_or(InLanguage::English);
    }
    let fallback = nonempty("LC_MESSAGES").or_else(|| nonempty("LANG"));
    let is_posix = fallback.as_deref().is_some_and(is_c_locale);
    if !is_posix && let Some(list) = nonempty("LANGUAGE") {
        for part in list.split(':') {
            if let Some(lang) = parse_locale(part) {
                return lang;
            }
        }
    }
    fallback.as_deref().and_then(parse_locale).unwrap_or(InLanguage::English)
}

#[cfg(any(test, not(any(windows, target_os = "macos"))))]
fn is_c_locale(locale: &str) -> bool {
    let base = locale.split(['.', '@']).next().unwrap_or(locale);
    base.eq_ignore_ascii_case("c") || base.eq_ignore_ascii_case("posix")
}

fn parse_locale(locale: &str) -> Option<InLanguage> {
    let primary = locale.trim().split(['_', '-', '.', '@']).next()?;
    if primary.eq_ignore_ascii_case("zh") {
        Some(InLanguage::Chinese)
    } else if primary.eq_ignore_ascii_case("fa") {
        Some(InLanguage::Persian)
    } else if primary.eq_ignore_ascii_case("en") {
        Some(InLanguage::English)
    } else {
        None
    }
}

/// One of them. In the file each stands in a line of its own: `{"Look":"Dark"}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum DeviceSetting {
    Look(Look),
    Colours(Theme),
    Themes(Vec<MadeTheme>),
    Accent(Option<u16>),
    /// `#rrggbb`.
    OwnAccent(String),
    Style(Option<Style>),
    TextFont(Option<String>),
    TitleFont(Option<String>),
    CodeFont(Option<String>),
    Width(u16),
    WideWidth(Option<u16>),
    Wide(bool),
    OneGuide(bool),
    Thread(Thread),
    ThreadWidth(u8),
    ThreadColour(ThreadColour),
    EmbedsShaded(bool),
    EmbedSources(bool),
    CountsFolded(bool),
    WebLinks(WebLinks),
    MissingLinks(MissingLinks),
    Authors(AuthorMarks),
    Language(Spoken),
    OutlineFromRight(Option<bool>),
    Habits(bool),
    VideoPaste(bool),
    Pinyin(bool),
    Backups(u32),
    ClosesPairs(bool),
    OwnWordsFirst(bool),
    BlankBehindLink(bool),
    ReferenceZooms(bool),
    Arrows(Arrows),
    WrapsCode(bool),
    PinsParents(bool),
    DocumentMode(bool),
    UndoesHere(bool),
    CarriesFrom(u32),
    CarriesOutline(bool),
    CarriesHeading(bool),
    OffersToCarry(bool),
    FileNames(String),
    DrawioProgram(String),
    ExcalidrawProgram(String),
    ShortNames(bool),
    CaptureEnterFiles(bool),
    CaptureReady(bool),
    CaptureKey(String),
    PdfTone(PdfTone),
    HelpButton(bool),
    Tray(bool),
    TrayMinimized(bool),
    StartsInTray(bool),
    Workspaces(bool),
    Size(u32),
}

/// How PDF pages look on this device (chapter 11).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PdfTone {
    #[default]
    Light,
    Warm,
    Dark,
}

/// All that says how a window looks. One without a core has it, too: `app/src/wears.js` puts each on the page under its name here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Dress {
    pub look: Look,
    pub colours: Theme,
    /// The one made by others that `colours` names.
    pub made: Option<MadeTheme>,
    /// Of what is chosen or can be pressed: only its hue in degrees, as how light it is follows from the colours round it. `None`:
    /// as those have it.
    pub accent: Option<u16>,
    /// Instead of it: any colour, `#rrggbb`, taken as it is.
    pub own_accent: Option<String>,
    /// How titles and headings stand out. `None`: as the theme has it.
    pub style: Option<Style>,
    /// Fonts of this device for the text, for titles and headings, and for code. `None`: as the style has them.
    pub text_font: Option<String>,
    pub title_font: Option<String>,
    pub code_font: Option<String>,
    /// The column of the text is so many pixels wide, in wide mode so many. `None`: as wide as there is room.
    pub width: u16,
    pub wide_width: Option<u16>,
    pub wide: bool,
    /// The guide lines of all depths in one colour, not each in its own.
    pub one_guide: bool,
    /// The path from the row with the cursor to the outermost one over it, or a thread along every branch: how wide, in which colour.
    pub thread: Thread,
    pub thread_width: u8,
    pub thread_colour: ThreadColour,
    /// What is embedded stands on a ground of its own; else only the line beside it says so.
    pub embeds_shaded: bool,
    /// An embedded block says from which page it is.
    pub embed_sources: bool,
    /// Behind a folded block stands how many blocks are under it (chapter 02).
    pub counts_folded: bool,
    pub web_links: WebLinks,
    /// Links to pages not made yet.
    pub missing_links: MissingLinks,
    /// How blocks that somebody else wrote are marked (chapter 11).
    pub authors: AuthorMarks,
}

impl Default for Dress {
    fn default() -> Self {
        Dress {
            look: Look::default(),
            colours: Theme::default(),
            made: None,
            accent: None,
            own_accent: None,
            style: None,
            text_font: None,
            title_font: None,
            code_font: None,
            width: 714,
            wide_width: None,
            wide: false,
            one_guide: false,
            thread: Thread::default(),
            thread_width: 2,
            thread_colour: ThreadColour::default(),
            embeds_shaded: false,
            embed_sources: false,
            counts_folded: true,
            web_links: WebLinks::default(),
            missing_links: MissingLinks::default(),
            authors: AuthorMarks::default(),
        }
    }
}

impl Dress {
    /// For the page that puts them on before it can ask for anything.
    pub fn written(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// The themes that come with Tine (`ui/src/shell/themes.css`), and any other by its id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Theme {
    #[default]
    Tine,
    Nord,
    Solarized,
    Gruvbox,
    Soft,
    Made(String),
}

/// How titles and headings stand out (`ui/src/shell/themes.css`), in whatever colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Style {
    #[default]
    Tine,
    Book,
    Dense,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Thread {
    #[default]
    No,
    Path,
    Branches,
}

/// The accent, that of the guide line it follows, or a quiet one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ThreadColour {
    #[default]
    Accent,
    Guides,
    Quiet,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum WebLinks {
    #[default]
    Underlined,
    Dotted,
    Plain,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum MissingLinks {
    #[default]
    Weaker,
    Dashed,
    Alike,
}

/// A thin line, a faint ground, or none; the name stands with either.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum AuthorMarks {
    #[default]
    Line,
    Ground,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Look {
    #[default]
    AsTheSystem,
    Light,
    Dark,
}

/// The language of the interface, as chosen in the settings (chapter 18).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Spoken {
    #[default]
    AsTheSystem,
    English,
    Chinese,
    Persian,
}

/// One of the three interface languages, after "as the system" is settled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum InLanguage {
    #[default]
    English,
    Chinese,
    Persian,
}

impl InLanguage {
    pub fn of(choice: Spoken) -> Self {
        match choice {
            Spoken::AsTheSystem => system_language(),
            Spoken::English => Self::English,
            Spoken::Chinese => Self::Chinese,
            Spoken::Persian => Self::Persian,
        }
    }

    pub(crate) fn digits(self, text: &str) -> String {
        if self != Self::Persian {
            return text.to_owned();
        }
        text.chars().map(|c| c.to_digit(10).and_then(|d| char::from_u32(0x06F0 + d)).unwrap_or(c)).collect()
    }

    pub(crate) fn list_sep(self) -> &'static str {
        match self {
            Self::English => ", ",
            Self::Chinese => "、",
            Self::Persian => "، ",
        }
    }
}

/// `->` and `--`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Arrows {
    /// As real signs; the file keeps the plain ones.
    Shown,
    /// They become real signs as they are typed.
    Turned,
    LeftAlone,
}

/// As the system's field for colours gives them.
fn is_colour(text: &str) -> bool {
    text.strip_prefix('#').is_some_and(|digits| digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
}

impl Device {
    pub fn spoken(&self) -> InLanguage {
        InLanguage::of(self.language)
    }

    fn with(mut self, setting: DeviceSetting) -> Self {
        match setting {
            DeviceSetting::Look(look) => self.dress.look = look,
            DeviceSetting::Colours(colours) => self.dress.colours = colours,
            DeviceSetting::Themes(themes) => self.themes = themes,
            DeviceSetting::Accent(hue) => {
                (self.dress.accent, self.dress.own_accent) = (hue.map(|hue| hue % 360), None);
            }
            DeviceSetting::OwnAccent(colour) if is_colour(&colour) => {
                (self.dress.accent, self.dress.own_accent) = (None, Some(colour));
            }
            DeviceSetting::OwnAccent(_) => {}
            DeviceSetting::Style(style) => self.dress.style = style,
            DeviceSetting::TextFont(font) => self.dress.text_font = font,
            DeviceSetting::TitleFont(font) => self.dress.title_font = font,
            DeviceSetting::CodeFont(font) => self.dress.code_font = font,
            DeviceSetting::Width(pixels) => self.dress.width = pixels.max(NARROWEST),
            DeviceSetting::WideWidth(pixels) => self.dress.wide_width = pixels.map(|pixels| pixels.max(NARROWEST)),
            DeviceSetting::Wide(yes) => self.dress.wide = yes,
            DeviceSetting::OneGuide(is) => self.dress.one_guide = is,
            DeviceSetting::Thread(is) => self.dress.thread = is,
            DeviceSetting::ThreadWidth(is) => self.dress.thread_width = is.clamp(1, 4),
            DeviceSetting::ThreadColour(is) => self.dress.thread_colour = is,
            DeviceSetting::EmbedsShaded(is) => self.dress.embeds_shaded = is,
            DeviceSetting::EmbedSources(is) => self.dress.embed_sources = is,
            DeviceSetting::CountsFolded(is) => self.dress.counts_folded = is,
            DeviceSetting::WebLinks(is) => self.dress.web_links = is,
            DeviceSetting::MissingLinks(is) => self.dress.missing_links = is,
            DeviceSetting::Authors(is) => self.dress.authors = is,
            DeviceSetting::Language(language) => self.language = language,
            DeviceSetting::OutlineFromRight(is) => self.outline_from_right = is,
            DeviceSetting::Habits(on) => self.habits = on,
            DeviceSetting::VideoPaste(on) => self.video_paste = on,
            DeviceSetting::Pinyin(on) => self.pinyin = on,
            DeviceSetting::Backups(so_many) => self.backups = so_many.max(FEWEST),
            DeviceSetting::ClosesPairs(yes) => self.closes_pairs = yes,
            DeviceSetting::OwnWordsFirst(yes) => self.own_words_first = yes,
            DeviceSetting::BlankBehindLink(yes) => self.blank_behind_link = yes,
            DeviceSetting::ReferenceZooms(yes) => self.reference_zooms = yes,
            DeviceSetting::Arrows(arrows) => self.arrows = arrows,
            DeviceSetting::WrapsCode(yes) => self.wraps_code = yes,
            DeviceSetting::PinsParents(yes) => self.pins_parents = yes,
            DeviceSetting::DocumentMode(yes) => self.document_mode = yes,
            DeviceSetting::UndoesHere(yes) => self.undoes_here = yes,
            DeviceSetting::CarriesFrom(days) => self.carries_from = days,
            DeviceSetting::CarriesOutline(yes) => self.carries_outline = yes,
            DeviceSetting::CarriesHeading(yes) => self.carries_heading = yes,
            DeviceSetting::OffersToCarry(yes) => self.offers_to_carry = yes,
            DeviceSetting::FileNames(pattern) if pattern.trim().is_empty() => {
                self.file_names = Device::default().file_names
            }
            DeviceSetting::FileNames(pattern) => self.file_names = pattern.trim().to_owned(),
            DeviceSetting::DrawioProgram(program) => self.drawio_program = program.trim().to_owned(),
            DeviceSetting::ExcalidrawProgram(program) => self.excalidraw_program = program.trim().to_owned(),
            DeviceSetting::ShortNames(yes) => self.short_names = yes,
            DeviceSetting::CaptureEnterFiles(yes) => self.capture_enter_files = yes,
            DeviceSetting::CaptureReady(yes) => self.capture_ready = Some(yes),
            DeviceSetting::CaptureKey(key) => self.capture_key = key.trim().to_owned(),
            DeviceSetting::PdfTone(tone) => self.pdf_tone = tone,
            DeviceSetting::HelpButton(yes) => self.help_button = yes,
            DeviceSetting::Tray(yes) => self.tray = yes,
            DeviceSetting::TrayMinimized(yes) => self.tray_minimized = yes,
            DeviceSetting::StartsInTray(yes) => self.starts_in_tray = yes,
            DeviceSetting::Workspaces(yes) => self.workspaces = yes,
            DeviceSetting::Size(size) => self.size = size.clamp(*SIZES.start(), *SIZES.end()),
        }
        self.dress.made = match &self.dress.colours {
            Theme::Made(id) => self.themes.iter().find(|one| one.id == *id).cloned(),
            _ => None,
        };
        self
    }

    /// What a newer Tine has written, or nobody understands, counts as not set.
    fn of(lines: &[Line]) -> Self {
        let settings = lines.iter().filter_map(|line| serde_json::from_str(&line.text).ok());
        let mut device = settings.fold(Device::default(), Device::with);
        if matches!(device.dress.colours, Theme::Made(_)) && device.dress.made.is_none() {
            device.dress.colours = Theme::default(); // it is not there any more
        }
        device
    }
}

/// How many backups are kept, for whoever opens a graph. While the file can't be read none goes, as nobody knows how many
/// are wanted.
pub(crate) fn kept_backups(drawers: &Path) -> usize {
    read(drawers).map_or(usize::MAX, |lines| Device::of(&lines).backups as usize)
}

/// A line of the file, also one that says nothing to this Tine.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    name: String,
    text: String,
}

impl Line {
    /// An error if it isn't one name with its value, whole.
    fn of(text: &str) -> Result<Self, String> {
        let entry: BTreeMap<String, IgnoredAny> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        match entry.into_keys().next() {
            Some(name) => Ok(Line { name, text: text.to_owned() }),
            None => Err(words::device_no_name(system_language())),
        }
    }
}

/// The graphs that are listed, by their drawers, those used last first. They stand in the same file, in a line of their own.
#[derive(Serialize, Deserialize)]
enum Listed {
    Graphs(Vec<String>),
}

pub(crate) fn listed_graphs(drawers: &Path) -> Result<Vec<String>, String> {
    Ok(listed(&read(drawers)?))
}

fn listed(lines: &[Line]) -> Vec<String> {
    let of = |line: &Line| serde_json::from_str(&line.text).ok().map(|Listed::Graphs(graphs)| graphs);
    lines.iter().find_map(of).unwrap_or_default()
}

/// What is told of a wish to set something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Told {
    /// This holds from now on, for whoever looks; the drive may not have it yet.
    Holds(Device),
    /// The drive has it. What can't be taken back (fewer backups are kept, habits are forgotten) waits for this.
    Kept(Device),
    NotKept(String),
}

pub(crate) struct DeviceSettings {
    now: Arc<Mutex<Device>>,
    /// The file that is there and could not be read at the start: the usual settings hold.
    pub(crate) unread: Option<String>,
    wishes: mpsc::Sender<Asked>,
    /// Whether the key for the box for captures holds.
    key: Mutex<CaptureKey>,
    tray: Mutex<Tray>,
}

enum Asked {
    Set(DeviceSetting),
    /// So many steps larger; 0: as at first.
    Resize(i8),
    AtTheDrive(AtTheDrive),
}

/// One after the other, each as long as the drive takes.
enum AtTheDrive {
    Set(DeviceSetting),
    /// Once all that was asked for before is written.
    Now(mpsc::Sender<Device>),
    /// This graph stands first in the list; unless it `is_opened`, only if it stands there.
    Used {
        drawer: String,
        is_opened: bool,
    },
    Unlist {
        drawer: String,
        came: mpsc::Sender<Result<(), String>>,
    },
}

/// What holds: at once what was wished for, and when nothing more is to be written what stands in the file.
struct Holding<Tell> {
    now: Arc<Mutex<Device>>,
    /// So many wishes are still to be written. Who tells something holds this, so that everybody hears everything in its order.
    unwritten: Mutex<usize>,
    tell: Tell,
}

impl<Tell: Fn(Told)> Holding<Tell> {
    fn now(&self) -> Device {
        self.now.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
    fn holds(&self, device: Device) {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner) = device.clone();
        (self.tell)(Told::Holds(device));
    }
    fn is_wished(&self, setting: DeviceSetting) {
        let mut unwritten = self.unwritten.lock().unwrap_or_else(PoisonError::into_inner);
        *unwritten += 1;
        self.holds(self.now().with(setting));
    }
    /// `in_file`: as it stands there now, whatever came of the wish.
    fn is_written(&self, in_file: &Device, why_not: Option<String>) {
        let mut unwritten = self.unwritten.lock().unwrap_or_else(PoisonError::into_inner);
        *unwritten -= 1;
        if *unwritten == 0 && self.now() != *in_file {
            self.holds(in_file.clone());
        }
        (self.tell)(why_not.map_or_else(|| Told::Kept(in_file.clone()), Told::NotKept));
    }
}

impl DeviceSettings {
    /// `tell` hears of each wish before it is written, in their order: a drive may take long, and nobody waits for it to see what he
    /// has chosen. What can't be written is taken back.
    pub(crate) fn of(drawers: PathBuf, tell: impl Fn(Told) + Send + Sync + 'static) -> Self {
        let (device, unread) = match read(&drawers) {
            Ok(file) => (Device::of(&file), None),
            Err(why) => (Device::default(), Some(why)),
        };
        let now = Arc::new(Mutex::new(device.clone()));
        let (wishes, wished) = mpsc::channel();
        let (write, to_write) = mpsc::channel();
        let holding = Arc::new(Holding { now: now.clone(), unwritten: Mutex::new(0), tell });
        let at_once = holding.clone();
        thread::spawn(move || {
            for asked in wished {
                let setting = match asked {
                    Asked::Set(setting) => setting,
                    Asked::Resize(steps) => {
                        // reckoned here, so that of many at once none is lost
                        let size = at_once.now().size;
                        let wanted = resized(size, steps);
                        if wanted == size {
                            continue;
                        }
                        DeviceSetting::Size(wanted)
                    }
                    Asked::AtTheDrive(asked) => {
                        let _ = write.send(asked);
                        continue;
                    }
                };
                at_once.is_wished(setting.clone());
                let _ = write.send(AtTheDrive::Set(setting));
            }
        });
        thread::spawn(move || {
            let mut in_file = device;
            for asked in to_write {
                match asked {
                    AtTheDrive::Set(setting) => {
                        let why_not = set(&drawers, &setting).map(|device| in_file = device).err();
                        holding.is_written(&in_file, why_not);
                    }
                    AtTheDrive::Now(tell) => {
                        let _ = tell.send(holding.now());
                    }
                    AtTheDrive::Used { drawer, is_opened } => {
                        crate::trial::last_graph_waits();
                        // nobody has set this, so nobody is told if it can't be written
                        let stands =
                            listed_graphs(&drawers).map(|graphs| graphs.iter().position(|graph| *graph == drawer));
                        if let Ok(stands) = stands
                            && stands != Some(0)
                            && (is_opened || stands.is_some())
                        {
                            let _ = list(&drawers, drawer, true);
                        }
                    }
                    AtTheDrive::Unlist { drawer, came } => {
                        let _ = came.send(list(&drawers, drawer, false));
                    }
                }
            }
        });
        DeviceSettings { now, unread, wishes, key: Mutex::new(CaptureKey::None), tray: Mutex::new(Tray::None) }
    }

    pub(crate) fn key(&self) -> CaptureKey {
        self.key.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
    pub(crate) fn key_is(&self, now: CaptureKey) {
        *self.key.lock().unwrap_or_else(PoisonError::into_inner) = now;
    }

    pub(crate) fn tray(&self) -> Tray {
        *self.tray.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub(crate) fn tray_is(&self, now: Tray) {
        *self.tray.lock().unwrap_or_else(PoisonError::into_inner) = now;
    }

    pub(crate) fn now(&self) -> Device {
        self.now.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The same as `now().spoken()`, for a thread of its own.
    pub(crate) fn speaks(&self) -> impl Fn() -> InLanguage + Send + 'static {
        let now = self.now.clone();
        move || now.lock().unwrap_or_else(PoisonError::into_inner).spoken()
    }

    pub(crate) fn wish(&self, setting: DeviceSetting) {
        let _ = self.wishes.send(Asked::Set(setting));
    }

    pub(crate) fn resize(&self, steps: i8) {
        let _ = self.wishes.send(Asked::Resize(steps));
    }

    /// He is in this graph now, or opens it. No window waits until that is written.
    pub(crate) fn is_used(&self, drawer: String, is_opened: bool) {
        let _ = self.wishes.send(Asked::AtTheDrive(AtTheDrive::Used { drawer, is_opened }));
    }

    /// Takes as long as the drive does.
    pub(crate) fn unlist(&self, drawer: String) -> Result<(), String> {
        let (came, comes) = mpsc::channel();
        let _ = self.wishes.send(Asked::AtTheDrive(AtTheDrive::Unlist { drawer, came }));
        comes.recv().unwrap_or(Ok(()))
    }

    /// With all that has been wished for until now, for what follows from it. Takes as long as the drive does.
    pub(crate) fn with_what_is_wished(&self) -> Device {
        let (tell, hear) = mpsc::channel();
        let _ = self.wishes.send(Asked::AtTheDrive(AtTheDrive::Now(tell)));
        hear.recv().unwrap_or_else(|_| self.now())
    }
}

/// An error names the file.
fn read(drawers: &Path) -> Result<Vec<Line>, String> {
    let why = |why: String| format!("{} ({why})", outside::device_settings_file(drawers).display());
    let Some(bytes) = outside::device_settings(drawers).map_err(|e| why(e.to_string()))? else { return Ok(vec![]) };
    let text = String::from_utf8(bytes).map_err(|e| why(e.to_string()))?;
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    if lines.is_empty() {
        return Err(why(words::device_empty(system_language()))); // Tine never leaves it so: whoever did may have broken more
    }
    lines.into_iter().map(Line::of).collect::<Result<_, _>>().map_err(why)
}

/// Into the file as it is now: another Tine of this account may have written there. One that can't be read is left alone.
fn set(drawers: &Path, setting: &DeviceSetting) -> Result<Device, String> {
    put(drawers, read(drawers)?, setting).map(|lines| Device::of(&lines))
}

fn list(drawers: &Path, drawer: String, stays: bool) -> Result<(), String> {
    let lines = read(drawers)?;
    let mut graphs = listed(&lines);
    graphs.retain(|other| *other != drawer);
    if stays {
        graphs.insert(0, drawer);
    }
    put(drawers, lines, &Listed::Graphs(graphs)).map(drop)
}

/// Writes the file with this line instead of the one of its name.
fn put(drawers: &Path, mut lines: Vec<Line>, line: &impl Serialize) -> Result<Vec<Line>, String> {
    let new = Line::of(&serde_json::to_string(line).expect("it is JSON")).expect("a name with a value");
    match lines.iter_mut().find(|line| line.name == new.name) {
        Some(old) => *old = new,
        None => lines.push(new),
    }
    let text: String = lines.iter().map(|line| format!("{}\n", line.text)).collect();
    outside::set_device_settings(drawers, text.as_bytes())
        .map_err(|e| format!("{} ({e})", outside::device_settings_file(drawers).display()))?;
    Ok(lines)
}

/// So many steps larger or smaller, to a full step; 0: as at first.
fn resized(size: u32, steps: i8) -> u32 {
    if steps == 0 {
        return Device::default().size;
    }
    let (size, steps) = (i64::from(size), i64::from(steps));
    let full = if steps > 0 { size.div_euclid(STEP) } else { -(-size).div_euclid(STEP) };
    u32::try_from((full + steps) * STEP).unwrap_or(0).clamp(*SIZES.start(), *SIZES.end())
}

/// Only through `outside`, as everything here.
#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tine-device-{}-{name}", std::process::id()))
    }
    fn dark() -> Dress {
        Dress { look: Look::Dark, ..Dress::default() }
    }
    fn holds(drawers: &Path) -> String {
        String::from_utf8(outside::device_settings(drawers).unwrap().unwrap()).unwrap()
    }

    #[test]
    fn what_is_set_is_there_after_a_start_and_the_rest_stays() {
        let drawers = folder("set");
        assert_eq!(read(&drawers), Ok(vec![]), "nothing was ever set");
        assert_eq!(set(&drawers, &DeviceSetting::Look(Look::Dark)), Ok(Device { dress: dark(), ..Device::default() }));
        assert_eq!(holds(&drawers), "{\"Look\":\"Dark\"}\n");
        outside::set_device_settings(&drawers, b"{\"Newer\": {\"a\": 1}}\n{\"Look\": \"Dark\"}\n").unwrap();
        assert_eq!(Device::of(&read(&drawers).unwrap()), Device { dress: dark(), ..Device::default() });
        set(&drawers, &DeviceSetting::Look(Look::Light)).unwrap();
        assert_eq!(holds(&drawers), "{\"Newer\": {\"a\": 1}}\n{\"Look\":\"Light\"}\n", "a newer Tine's line is kept");
    }

    #[test]
    fn the_graph_opened_last_is_listed_first() {
        let drawers = folder("graphs");
        for (graph, stays) in [("a", true), ("b", true), ("c", true), ("a", true), ("c", false)] {
            list(&drawers, graph.to_owned(), stays).unwrap();
            set(&drawers, &DeviceSetting::Look(Look::Dark)).unwrap();
        }
        assert_eq!(listed_graphs(&drawers), Ok(vec!["a".to_owned(), "b".to_owned()]));
        assert_eq!(Device::of(&read(&drawers).unwrap()).dress, dark());
    }

    #[test]
    fn what_was_just_wished_holds_for_what_follows() {
        let device = DeviceSettings::of(folder("wished"), |_| ());
        for n in 0..20 {
            device.wish(DeviceSetting::FileNames(format!("{n} <name>")));
            assert_eq!(device.with_what_is_wished().file_names, format!("{n} <name>"));
        }
    }

    /// Many clicks while the drive is slow: each is told at once, in its order, and so they are written.
    #[test]
    fn what_was_wished_last_holds_and_stands_in_the_file() {
        let drawers = folder("order");
        let told: Arc<Mutex<Vec<Told>>> = Arc::default();
        let (hears, file) = (told.clone(), drawers.clone());
        let (seen_before_written, seen) = mpsc::channel();
        let device = DeviceSettings::of(drawers.clone(), move |told| {
            if matches!(told, Told::Holds(_)) {
                let _ = seen_before_written.send(outside::device_settings(&file).unwrap().is_none());
            }
            hears.lock().unwrap().push(told);
        });
        let widths: Vec<u16> = (0..50).map(|n| 600 + n).collect();
        widths.iter().for_each(|width| device.wish(DeviceSetting::Width(*width)));
        assert_eq!(device.with_what_is_wished().dress.width, 649);
        assert!(seen.recv().unwrap(), "the first is told before anything is written");
        assert_eq!(holds(&drawers), "{\"Width\":649}\n");
        let told = told.lock().unwrap();
        let held: Vec<u16> =
            told.iter().filter_map(|t| if let Told::Holds(d) = t { Some(d.dress.width) } else { None }).collect();
        let kept: Vec<u16> =
            told.iter().filter_map(|t| if let Told::Kept(d) = t { Some(d.dress.width) } else { None }).collect();
        assert_eq!((&held, &kept), (&widths, &widths));
    }

    #[test]
    fn a_broken_file_is_named_and_never_written_over() {
        let drawers = folder("broken");
        for broken in ["{\"Look\":\"Da", "", "\n", "[1]", "{}", "nonsense"] {
            outside::set_device_settings(&drawers, broken.as_bytes()).unwrap();
            let why = set(&drawers, &DeviceSetting::Look(Look::Dark)).unwrap_err();
            assert!(why.contains("settings.jsonl"), "{why}");
            assert_eq!(holds(&drawers), broken);
        }
        outside::set_device_settings(&drawers, b"{\"Look\":\"Purple\"}\n").unwrap();
        assert_eq!(Device::of(&read(&drawers).unwrap()), Device::default(), "nonsense counts as not set");
    }

    #[test]
    fn language_setting_persists_and_system_locale_handles_empty_and_absent() {
        let drawers = folder("language");
        assert_eq!(
            set(&drawers, &DeviceSetting::Language(Spoken::Chinese)),
            Ok(Device { language: Spoken::Chinese, ..Device::default() })
        );
        assert_eq!(holds(&drawers), "{\"Language\":\"Chinese\"}\n");
        set(&drawers, &DeviceSetting::Language(Spoken::Persian)).unwrap();
        assert_eq!(Device::of(&read(&drawers).unwrap()).language, Spoken::Persian);

        let from = |pairs: &[(&str, &str)]| {
            system_language_from(|k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| (*v).to_owned()))
        };
        assert_eq!(from(&[]), InLanguage::English);
        assert_eq!(from(&[("LC_ALL", ""), ("LANG", "")]), InLanguage::English);
        assert_eq!(from(&[("LC_ALL", "   "), ("LANG", "fa_IR.UTF-8")]), InLanguage::Persian);
        assert_eq!(from(&[("LC_ALL", "zh_CN.UTF-8"), ("LANG", "fa_IR.UTF-8")]), InLanguage::Chinese);
        assert_eq!(from(&[("LC_ALL", "C.UTF-8"), ("LANGUAGE", "fa:zh")]), InLanguage::English);
        assert_eq!(from(&[("LANG", "C.UTF-8"), ("LANGUAGE", "fa:zh")]), InLanguage::English);
        assert_eq!(from(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "de:fa_IR:en")]), InLanguage::Persian);
        assert_eq!(from(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "en:zh_CN")]), InLanguage::English);
        assert_eq!(from(&[("LC_MESSAGES", "zh-Hans"), ("LANG", "fa_IR.UTF-8")]), InLanguage::Chinese);
        assert_eq!(from(&[("LANG", "de_DE.UTF-8")]), InLanguage::English);
        assert_eq!(InLanguage::Persian.digits("14:05"), "۱۴:۰۵");
        assert_eq!(InLanguage::Chinese.digits("14:05"), "14:05");
        assert_eq!(InLanguage::English.digits("14:05"), "14:05");
    }

    #[test]
    fn his_first_language_of_those_we_have() {
        let first = |his: &[&str]| first_known(his.iter().map(|one| (*one).to_owned()));
        assert_eq!(first(&["zh-Hans-CN", "en-US"]), InLanguage::Chinese);
        assert_eq!(first(&["cs-CZ", "fa-IR", "en-US"]), InLanguage::Persian);
        assert_eq!(first(&["en-GB", "zh-TW"]), InLanguage::English);
        assert_eq!(first(&["cs-CZ"]), InLanguage::English);
    }

    #[test]
    fn everything_grows_step_by_step_and_within_limits() {
        let drawers = folder("size");
        assert_eq!(Device::default().size, 100);
        assert_eq!(resized(100, 1), 110);
        assert_eq!(resized(100, -1), 90);
        assert_eq!(resized(115, 1), 120);
        assert_eq!(resized(115, -1), 110);
        assert_eq!(resized(300, 1), 300);
        assert_eq!(resized(50, -1), 50);
        assert_eq!(resized(150, 0), 100);

        // Persists and clamps out-of-range values
        assert_eq!(set(&drawers, &DeviceSetting::Size(150)), Ok(Device { size: 150, ..Device::default() }));
        assert_eq!(holds(&drawers), "{\"Size\":150}\n");
        outside::set_device_settings(&drawers, b"{\"Size\": 300}\n").unwrap();
        assert_eq!(Device::of(&read(&drawers).unwrap()).size, 300);
        outside::set_device_settings(&drawers, b"{\"Size\": 20}\n").unwrap();
        assert_eq!(Device::of(&read(&drawers).unwrap()).size, 50);

        // Rapid serialized steps never drop updates
        let drawers_steps = folder("size-steps");
        let results: Arc<Mutex<Vec<Told>>> = Arc::default();
        let heard = results.clone();
        let device = DeviceSettings::of(drawers_steps.clone(), move |s| {
            heard.lock().unwrap().push(s);
        });
        device.resize(1);
        device.resize(1);
        device.resize(1);
        assert_eq!(device.with_what_is_wished().size, 130);
        device.resize(-1);
        assert_eq!(device.with_what_is_wished().size, 120);
        device.resize(0);
        assert_eq!(device.with_what_is_wished().size, 100);
        assert_eq!(holds(&drawers_steps), "{\"Size\":100}\n");

        // Broken file refuses without changing state or overwriting
        outside::set_device_settings(&drawers_steps, b"{\"Size\":").unwrap();
        device.resize(1);
        assert_eq!(device.with_what_is_wished().size, 100);
        assert_eq!(holds(&drawers_steps), "{\"Size\":");
        assert!(matches!(results.lock().unwrap().last(), Some(Told::NotKept(_))));
    }

    #[test]
    fn drawing_program_settings_persist_and_trim() {
        let drawers = folder("drawing-programs");
        assert_eq!(
            (Device::default().drawio_program.as_str(), Device::default().excalidraw_program.as_str()),
            ("", "")
        );
        assert_eq!(
            set(&drawers, &DeviceSetting::DrawioProgram("  /usr/bin/drawio  ".into())),
            Ok(Device { drawio_program: "/usr/bin/drawio".into(), ..Device::default() })
        );
        assert_eq!(
            set(&drawers, &DeviceSetting::ExcalidrawProgram(" code ".into())),
            Ok(Device {
                drawio_program: "/usr/bin/drawio".into(),
                excalidraw_program: "code".into(),
                ..Device::default()
            })
        );
        assert_eq!(Device::of(&read(&drawers).unwrap()).drawio_program, "/usr/bin/drawio");
        assert_eq!(Device::of(&read(&drawers).unwrap()).excalidraw_program, "code");
        assert_eq!(set(&drawers, &DeviceSetting::DrawioProgram("   ".into())).unwrap().drawio_program, "");
    }
}
