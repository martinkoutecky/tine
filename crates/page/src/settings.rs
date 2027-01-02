use crate::edn::{self, Edn};
use crate::{Captures, How, Kept, Kind, PropertyName, day};
use serde::{Deserialize, Serialize};
use std::mem::discriminant;
use ts_rs::TS;

/// What `logseq/config.edn` says, with Logseq's value where it says nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Settings {
    pub pages_folder: String,
    pub journals_folder: String,
    pub hidden: Vec<String>,
    pub preferred_kind: Kind,
    /// `/` in a page's name is `___` in its file's name, else `%2F`.
    pub triple_lowbar: bool,
    /// How the title of a day looks, and the name of its file.
    pub day_title: String,
    pub day_file: String,
    /// Tasks run "later, now, done" instead of "to do, doing, done".
    pub later_now: bool,
    pub logical_outdenting: bool,
    /// A folded block also hides all but its first line, so that headings stand alone (02).
    pub title_collapse: bool,
    pub time_tracking: bool,
    pub clock_seconds: bool,
    /// A search tells `léto` from `leto`.
    pub accents_count: bool,
    /// Enter makes new blocks in document mode too.
    pub splits_in_document_mode: bool,
    /// A list of references this long is folded at first, and its entries are open so many levels.
    pub references_fold_from: usize,
    pub references_levels: usize,
    pub properties: PropertyLinks,
    pub quiet: Quiet,
    /// The day a week begins with in calendars, 0 for Monday to 6 for Sunday.
    pub first_weekday: u8,
    /// In order, without headings (07).
    pub favorites: Vec<Kept>,
    /// The page whose outline arranges the favorites instead, if it is there.
    #[ts(as = "Option<crate::PageName>")]
    pub favorites_page: Option<String>,
    /// The page that opens first, instead of today.
    #[ts(as = "Option<crate::PageName>")]
    pub home: Option<String>,
    /// Named sorts in the original EDN. The query reader recognizes only its allowed forms.
    #[serde(default)]
    pub query_transforms: Option<String>,
    /// The user's own macros: their names, and what they become.
    pub macros: Vec<(String, String)>,
    /// There is a journal: Tine opens on today, and days begin with their template.
    pub journals: bool,
    /// The name of the template each day begins with.
    pub day_template: Option<String>,
    pub captures: Box<Captures>, // seldom asked for, and `News` is to stay small
    /// Open blocks with a date show with today (06): those of so many days to come, and what is overdue.
    pub dated_with_today: bool,
    pub days_ahead: usize,
    /// The queries that show with today, each as it is written there, in this order. What is no query is among them, as whoever
    /// runs it says what is wrong.
    pub queries_with_today: Vec<String>,
    /// Which pages are published (15).
    pub publishing: Publishing,
    // None for an unreadable map. In file order; a bad value is None, no key an empty list.
    pub shortcuts: Option<Shortcuts>,
}

/// Which pages are published, by what the settings file says (chapter 15). `public::` of a page goes before.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Publishing {
    /// Those marked as public.
    #[default]
    Marked,
    /// All but those marked as private.
    All,
    /// This entry of the file makes no sense, so nobody knows what is hidden or private: nothing is published (13).
    Unclear(String),
}

/// The properties whose lines no row shows, also while one writes there: what programs keep for themselves, and these besides (P9).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Quiet(pub Vec<PropertyName>);

impl Quiet {
    /// Of a graph whose settings name none.
    pub const USUAL: &'static Quiet = &Quiet(Vec::new());

    pub fn holds(&self, name: &PropertyName) -> bool {
        name.is_bookkeeping() || self.0.contains(name)
    }
}

/// Which properties lead to pages, by their names and by what stands in them (chapter 05).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PropertyLinks {
    /// The name of a property is a link to the page of that name.
    pub by_name: bool,
    /// But for these.
    pub not_by_name: Vec<PropertyName>,
    /// Values that are lists of names, as `tags` is.
    pub lists: Vec<PropertyName>,
    /// Links in these values don't count.
    pub without_links: Vec<PropertyName>,
}

impl PropertyLinks {
    /// Is the name of this property a link to the page of that name?
    pub fn leads_by_its_name(&self, name: &PropertyName) -> bool {
        self.by_name && !name.is_own() && !self.not_by_name.iter().any(|n| n == name)
    }

    /// The values of this property are lists of names, used in this way. `None`: they are texts.
    pub fn names_in(&self, property: &PropertyName) -> Option<How> {
        let is_one_of = |list: &[PropertyName]| list.contains(property);
        if is_one_of(&[PropertyName::ALIAS, PropertyName::ALIASES]) {
            Some(How::Alias)
        } else {
            (*property == PropertyName::TAGS || is_one_of(&self.lists)).then_some(How::InTags)
        }
    }
}

/// One entry of the settings file, as the user wants it. Each means what the field of its name in `Settings` means.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Setting {
    /// Headings among them are left out: only a page can have them.
    Favorites(Vec<Kept>),
    FavoritesPage(#[ts(as = "Option<crate::PageName>")] Option<String>),
    Home(#[ts(as = "Option<crate::PageName>")] Option<String>),
    Journals(bool),
    DayTitle(String),
    DayTemplate(Option<String>),
    PreferredKind(Kind),
    LaterNow(bool),
    LogicalOutdenting(bool),
    TimeTracking(bool),
    SplitsInDocumentMode(bool),
    ClockSeconds(bool),
    AccentsCount(bool),
    FirstWeekday(u8),
    DatedWithToday(bool),
    DaysAhead(usize),
    /// `:block-hidden-properties`.
    Quiet(Quiet),
    /// Change just one entry under :shortcuts. None removes the entry.
    Shortcut {
        command: String,
        keys: Option<Vec<String>>,
    },
}

/// Every entry with what these settings say. It does not compile while one is missing.
macro_rules! entries {
    ($settings:ident: $($entry:ident = $field:ident),+ $(,)?) => {{
        fn _none_is_missing(it: &Setting) {
            match it {
                $(Setting::$entry(_) => (),)+
                Setting::Shortcut { .. } => (),
            }
        }
        vec![$(Setting::$entry(Clone::clone(&$settings.$field))),+]
    }};
}

/// The settings file of a graph that has none, so that its names go on meaning the same (13).
pub const NEW_SETTINGS: &str = "{:file/name-format :triple-lowbar}\n";

impl Setting {
    /// The settings file with this entry; all else in it stays as it is. `None`: it is broken, or cut off.
    pub fn put_into(&self, config: &str) -> Option<String> {
        let new = match self {
            Setting::Favorites(all) => {
                let names: Vec<String> = all.iter().filter_map(Kept::in_list).map(edn::quoted).collect();
                edn::with(config, "favorites", Some(&format!("[{}]", names.join(" "))))?
            }
            Setting::FavoritesPage(page) => {
                edn::with(config, "tine/favorites-page", page.as_deref().map(edn::quoted).as_deref())?
            }
            // Logseq keeps more in there, as what its side panel shows
            Setting::Home(page) => {
                edn::within(config, "default-home", "page", page.as_deref().map(edn::quoted).as_deref())?
            }
            Setting::Journals(yes) => edn::with(config, "feature/enable-journals?", Some(word(*yes)))?,
            Setting::DayTitle(pattern) => edn::with(config, "journal/page-title-format", Some(&edn::quoted(pattern)))?,
            Setting::DayTemplate(name) => {
                edn::within(config, "default-templates", "journals", name.as_deref().map(edn::quoted).as_deref())?
            }
            Setting::PreferredKind(kind) => {
                let name = if *kind == Kind::Org { "\"Org\"" } else { "\"Markdown\"" };
                edn::with(config, "preferred-format", Some(name))?
            }
            Setting::LaterNow(yes) => {
                edn::with(config, "preferred-workflow", Some(if *yes { ":now" } else { ":todo" }))?
            }
            Setting::LogicalOutdenting(yes) => edn::with(config, "editor/logical-outdenting?", Some(word(*yes)))?,
            Setting::SplitsInDocumentMode(yes) => {
                edn::with(config, "shortcut/doc-mode-enter-for-new-block?", Some(word(*yes)))?
            }
            Setting::TimeTracking(yes) => edn::with(config, "feature/enable-timetracking?", Some(word(*yes)))?,
            Setting::ClockSeconds(yes) => {
                edn::within(config, "logbook/settings", "with-second-support?", Some(word(*yes)))?
            }
            Setting::AccentsCount(yes) => {
                edn::with(config, "feature/enable-search-remove-accents?", Some(word(!*yes)))?
            }
            Setting::DatedWithToday(yes) => {
                edn::with(config, "feature/disable-scheduled-and-deadline-query?", Some(word(!*yes)))?
            }
            Setting::DaysAhead(days) => edn::with(config, "scheduled/future-days", Some(&days.to_string()))?,
            // Logseq knows them by keywords alone, which can't have every sign
            Setting::Quiet(Quiet(names)) => {
                let is_keyword = |name: &str| {
                    name.chars().all(|c| c.is_alphanumeric() || "-./?!*+".contains(c)) && !name.starts_with(['/', '.'])
                };
                if !names.iter().all(|name| is_keyword(name.as_page())) {
                    return None;
                }
                let names: Vec<String> = names.iter().map(|name| format!(":{}", name.as_page())).collect();
                let set = (!names.is_empty()).then(|| format!("#{{{}}}", names.join(" ")));
                edn::with(config, "block-hidden-properties", set.as_deref())?
            }
            Setting::FirstWeekday(day) => edn::with(config, "start-of-week", Some(&day.to_string()))?,
            Setting::Shortcut { command, keys } => {
                if !can_have_keys(command) {
                    return None;
                }
                let old = shortcuts(&edn::read(config)?)?;
                let mut same = old.iter().filter(|(id, _)| id == command);
                if same.next().is_some_and(|(_, keys)| keys.is_none()) || same.next().is_some() {
                    return None;
                }
                let value = keys.as_deref().map(|list| match list {
                    [] => "false".to_owned(),
                    [key] => edn::quoted(key),
                    keys => format!("[{}]", keys.iter().map(|s| edn::quoted(s)).collect::<Vec<_>>().join(" ")),
                });
                edn::within(config, "shortcuts", command, value.as_deref())?
            }
        };
        (self.as_in(&Settings::read(&new)?) == *self).then_some(new)
    }

    /// The same entry as it is in these settings.
    pub fn as_in(&self, settings: &Settings) -> Setting {
        if let Setting::Shortcut { command, .. } = self {
            let entry = settings.shortcuts.iter().flatten().find(|(id, _)| id == command);
            let keys = entry.and_then(|(_, keys)| keys.clone());
            return Setting::Shortcut { command: command.clone(), keys };
        }
        let is_same = |other: &Setting| discriminant(other) == discriminant(self);
        Setting::all_in(settings).into_iter().find(is_same).expect("they are all there")
    }

    /// Every entry, as it is in these settings, always in the same order.
    fn all_in(settings: &Settings) -> Vec<Setting> {
        entries!(settings: Favorites = favorites, FavoritesPage = favorites_page, Home = home, Journals = journals, DayTitle = day_title, DayTemplate = day_template, PreferredKind = preferred_kind, LaterNow = later_now, LogicalOutdenting = logical_outdenting, TimeTracking = time_tracking, SplitsInDocumentMode = splits_in_document_mode, ClockSeconds = clock_seconds, AccentsCount = accents_count, FirstWeekday = first_weekday, DatedWithToday = dated_with_today, DaysAhead = days_ahead, Quiet = quiet)
    }

    /// What is otherwise in the second.
    pub fn differing(was: &Settings, is: &Settings) -> Vec<Setting> {
        let mut changes: Vec<_> =
            Setting::all_in(was).into_iter().zip(Setting::all_in(is)).filter(|(a, b)| a != b).map(|(_, b)| b).collect();
        if let (Some(was), Some(is)) = (&was.shortcuts, &is.shortcuts)
            && was != is
        {
            // As in as_in, only the first entry for a repeated command counts.
            let mut old: std::collections::HashMap<_, _> = was.iter().rev().map(|(id, v)| (id, v)).collect();
            let mut seen = std::collections::HashSet::new();
            for (id, keys) in is {
                if seen.insert(id) && old.remove(id) != Some(keys) && keys.is_some() {
                    changes.push(Setting::Shortcut { command: id.clone(), keys: keys.clone() });
                }
            }
            for (id, _) in was {
                if old.remove(id).is_some() {
                    changes.push(Setting::Shortcut { command: id.clone(), keys: None });
                }
            }
        }
        changes
    }
}

/// The name of a command stands in the file as a keyword, and Logseq, which reads the same file, takes none with a second `/` or
/// with a digit behind the first: it then reads nothing of the file (`parse-symbol` in clojure/tools.reader).
pub fn can_have_keys(command: &str) -> bool {
    let fits = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || "-_.?!".contains(c));
    command
        .split_once('/')
        .is_some_and(|(of, name)| fits(of) && fits(name) && !name.starts_with(|c: char| c.is_numeric()))
}

fn word(yes: bool) -> &'static str {
    if yes { "true" } else { "false" }
}

impl Default for Settings {
    /// Of a graph without a settings file.
    fn default() -> Self {
        Settings {
            pages_folder: "pages".to_owned(),
            journals_folder: "journals".to_owned(),
            hidden: vec![],
            preferred_kind: Kind::Markdown,
            triple_lowbar: true,
            day_title: "MMM do, yyyy".to_owned(),
            day_file: "yyyy_MM_dd".to_owned(),
            later_now: true,
            logical_outdenting: false,
            title_collapse: false,
            time_tracking: true,
            splits_in_document_mode: false,
            clock_seconds: true,
            accents_count: false,
            references_fold_from: 100,
            references_levels: 2,
            properties: PropertyLinks { by_name: true, not_by_name: vec![], lists: vec![], without_links: vec![] },
            quiet: Quiet::default(),
            first_weekday: 6,
            favorites: vec![],
            favorites_page: None,
            home: None,
            query_transforms: None,
            macros: vec![],
            journals: true,
            day_template: None,
            captures: Box::default(),
            dated_with_today: true,
            days_ahead: 7,
            queries_with_today: vec![],
            publishing: Publishing::Marked,
            shortcuts: Some(vec![]),
        }
    }
}

type Shortcuts = Vec<(String, Option<Vec<String>>)>;

/// A missing map leaves the defaults in force. A map we cannot read must not be edited.
fn shortcuts(all: &Edn) -> Option<Shortcuts> {
    let Edn::Map(entries) = all else { return None };
    let mut maps = entries.iter().filter(|(k, _)| k.key() == Some("shortcuts"));
    let Some((_, value)) = maps.next() else { return Some(vec![]) };
    if maps.next().is_some() {
        return None;
    }
    let rows = match value {
        Edn::Map(rows) => rows,
        Edn::Word(word) if word == "nil" => return Some(vec![]),
        _ => return None,
    };
    rows.iter()
        .map(|(id, value)| {
            let keys = match value {
                Edn::Text(s) => Some(vec![s.to_lowercase()]),
                // Logseq writes `[]` when the last key is taken away in its own window
                Edn::Row(list) => list.iter().map(|v| v.text().map(str::to_lowercase)).collect(),
                Edn::Word(word) if word == "false" || word == "nil" => Some(vec![]),
                _ => None,
            };
            Some((id.key()?.to_owned(), keys))
        })
        .collect()
}

impl Settings {
    /// `config` is the text of the settings file. `None` if it is cut off somewhere: then nobody knows what it hides.
    pub fn read(config: &str) -> Option<Self> {
        let all = edn::read(config)?;
        let usual = Settings::default();
        let text = |key| all.get(key).and_then(Edn::text);
        let yes = |key| all.get(key).and_then(Edn::yes);
        let properties = |key| match all.get(key) {
            Some(Edn::Row(names)) => names.iter().filter_map(|n| n.key().or(n.text())).map(PropertyName::of).collect(),
            _ => vec![],
        };
        let number = |key| all.get(key).and_then(Edn::number);
        let folder = |key, usual| text(key).and_then(folder).unwrap_or(usual);
        let pattern = |key| text(key).filter(|p| day::is_usable(p)).map(str::to_owned);
        let hidden = match all.get("hidden") {
            Some(Edn::Row(hidden)) => {
                hidden.iter().filter_map(|h| Some(h.text()?.trim_start_matches('/').to_owned())).collect()
            }
            _ => vec![],
        };
        let kind = match text("preferred-format").map(str::to_lowercase).as_deref() {
            Some("org") => Kind::Org,
            _ => usual.preferred_kind,
        };
        Some(Settings {
            publishing: if edn::is_one(config) { publishing(&all) } else { Publishing::Unclear("config.edn".into()) },
            shortcuts: shortcuts(&all),
            captures: Box::new(Captures::read(&all)),
            pages_folder: folder("pages-directory", usual.pages_folder),
            journals_folder: folder("journals-directory", usual.journals_folder),
            hidden,
            preferred_kind: kind,
            triple_lowbar: all.get("file/name-format").and_then(Edn::key) == Some("triple-lowbar"),
            day_title: pattern("journal/page-title-format")
                .or_else(|| pattern("date-formatter"))
                .unwrap_or(usual.day_title),
            day_file: pattern("journal/file-name-format").unwrap_or(usual.day_file),
            later_now: all.get("preferred-workflow").and_then(Edn::key) != Some("todo"),
            references_fold_from: number("ref/linked-references-collapsed-threshold")
                .unwrap_or(usual.references_fold_from),
            references_levels: number("ref/default-open-blocks-level").unwrap_or(usual.references_levels),
            properties: PropertyLinks {
                by_name: yes("property-pages/enabled?").unwrap_or(usual.properties.by_name),
                not_by_name: properties("property-pages/excludelist"),
                lists: properties("property/separated-by-commas"),
                without_links: properties("ignored-page-references-keywords"),
            },
            quiet: Quiet(properties("block-hidden-properties")),
            logical_outdenting: yes("editor/logical-outdenting?").unwrap_or(usual.logical_outdenting),
            title_collapse: yes("outliner/block-title-collapse-enabled?").unwrap_or(usual.title_collapse),
            time_tracking: yes("feature/enable-timetracking?").unwrap_or(usual.time_tracking),
            splits_in_document_mode: yes("shortcut/doc-mode-enter-for-new-block?")
                .unwrap_or(usual.splits_in_document_mode),
            clock_seconds: all
                .get("logbook/settings")
                .and_then(|s| s.get("with-second-support?"))
                .and_then(Edn::yes)
                .unwrap_or(usual.clock_seconds),
            accents_count: yes("feature/enable-search-remove-accents?") == Some(false),
            first_weekday: all
                .get("start-of-week")
                .and_then(Edn::number)
                .and_then(|n| u8::try_from(n).ok())
                .filter(|n| *n < 7)
                .unwrap_or(usual.first_weekday),
            favorites_page: text("tine/favorites-page").map(str::to_owned).filter(|p| !p.trim().is_empty()),
            favorites: match all.get("favorites") {
                Some(Edn::Row(names)) => names.iter().filter_map(|n| n.text().map(Kept::listed)).collect(),
                _ => vec![],
            },
            home: all.get("default-home").and_then(|h| h.get("page")).and_then(Edn::text).map(str::to_owned),
            query_transforms: edn::value(config, "query/result-transforms").map(str::to_owned),
            macros: match all.get("macros") {
                Some(Edn::Map(macros)) => {
                    let one = |(name, words): &(Edn, Edn)| {
                        Some((name.text().or(name.key())?.to_owned(), words.text()?.to_owned()))
                    };
                    macros.iter().filter_map(one).collect()
                }
                _ => vec![],
            },
            journals: yes("feature/enable-journals?").unwrap_or(usual.journals),
            day_template: all
                .get("default-templates")
                .and_then(|t| t.get("journals"))
                .and_then(Edn::text)
                .map(str::to_owned)
                .filter(|name| !name.trim().is_empty()),
            dated_with_today: yes("feature/disable-scheduled-and-deadline-query?") != Some(true),
            days_ahead: number("scheduled/future-days").filter(|n| *n <= FARTHEST).unwrap_or(usual.days_ahead),
            queries_with_today: queries_with_today(config),
        })
    }

    /// Files have the same names under these, days the same titles, and the same files are pages.
    pub fn names_as(&self, other: &Settings) -> bool {
        let names = |s: &Settings| {
            let Settings {
                pages_folder,
                journals_folder,
                hidden,
                preferred_kind,
                triple_lowbar,
                day_title,
                day_file,
                ..
            } = s.clone();
            ([pages_folder, journals_folder, day_title, day_file], hidden, preferred_kind, triple_lowbar)
        };
        names(self) == names(other)
    }

    /// Is a file of this path in the graph a page?
    pub fn is_page(&self, path: &str) -> bool {
        Kind::of(path).is_some() && self.is_among_notes(path) && !is_conflict_copy(path)
    }

    /// Can pages lie in this folder?
    pub fn has_pages(&self, folder: &str) -> bool {
        self.is_among_notes(&format!("{folder}/"))
    }

    fn is_among_notes(&self, path: &str) -> bool {
        let top = path.split('/').next().unwrap_or_default();
        let tools_own = ["assets", "publish", "published-queries"].contains(&top) && path != top
            || path.starts_with("logseq/bak/")
            || path.starts_with("logseq/version-files/");
        let skipped = |part: &str| part.starts_with('.') || part == "node_modules";
        !tools_own
            && !path.split('/').any(skipped)
            && !self.hidden.iter().any(|h| !h.is_empty() && path.starts_with(h.as_str()))
    }
}

/// What is hidden has to be certain too, as a file that `:hidden` names is no page only if that can be read.
fn publishing(all: &Edn) -> Publishing {
    const HIDDEN: &str = "hidden";
    const ALL: &str = "publishing/all-pages-public?";
    let unclear = |what: &str| Publishing::Unclear(format!(":{what}"));
    // a sign that isn't known here makes values of keys: then nobody knows what is a value of what
    let entries = match all {
        Edn::Map(entries) if entries.iter().all(|(key, _)| key.key().is_some()) => entries,
        _ => return Publishing::Unclear("config.edn".into()),
    };
    // `None`: it stands there twice
    let only = |key| {
        let mut values = entries.iter().filter(|(k, _)| k.key() == Some(key)).map(|(_, value)| value);
        let value = values.next().filter(|value| !matches!(value, Edn::Word(word) if word == "nil"));
        values.next().is_none().then_some(value)
    };
    match only(HIDDEN) {
        Some(None) => {}
        Some(Some(Edn::Row(hidden))) if hidden.iter().all(|one| one.text().is_some()) => {}
        _ => return unclear(HIDDEN),
    }
    match only(ALL).map(|value| value.map(Edn::yes)) {
        Some(None | Some(Some(false))) => Publishing::Marked,
        Some(Some(Some(true))) => Publishing::All,
        _ => unclear(ALL),
    }
}

/// More days than this nobody plans.
const FARTHEST: usize = 9_999;

/// `:default-queries {:journals [{…} …]}`. Something else in its place is one query, that can't be read.
fn queries_with_today(config: &str) -> Vec<String> {
    let Some(all) = edn::value(config, "default-queries").filter(|all| *all != "nil") else { return vec![] };
    let of_days = if all.starts_with('{') { edn::value(all, "journals") } else { Some(all) };
    let Some(these) = of_days.filter(|these| *these != "nil") else { return vec![] };
    let each = if all.starts_with('{') { edn::elements(these) } else { None };
    each.unwrap_or_else(|| vec![these]).into_iter().map(str::to_owned).collect()
}

/// The path without what means nothing; `None` if it leads out of the graph.
fn folder(path: &str) -> Option<String> {
    let parts: Vec<_> = path.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    (!parts.is_empty() && !parts.contains(&"..") && !path.starts_with('/')).then(|| parts.join("/"))
}

/// The mark of a sync tool in the file's name, and a date with it.
fn is_conflict_copy(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    // "20261201-101112" and "2026-12-01"
    let shape = |text: &str, form: &str| {
        text.len() >= form.len()
            && text.bytes().zip(form.bytes()).all(|(t, f)| if f == b'0' { t.is_ascii_digit() } else { t == f })
    };
    let syncthing = name.split(".sync-conflict-").skip(1).any(|rest| shape(rest, "00000000-000000"));
    let in_brackets = name.split('(').skip(1).filter_map(|p| p.split_once(')')).any(|(inside, _)| {
        let mark = inside.find("SFConflict").or_else(|| inside.find("conflicted copy"));
        mark.is_some_and(|at| {
            (at..inside.len()).any(|i| inside.is_char_boundary(i) && shape(&inside[i..], "0000-00-00"))
        })
    });
    let nextcloud = name.split("_conflict-").skip(1).any(|rest| shape(rest, "00000000-000000"));
    syncthing || nextcloud || in_brackets
}
