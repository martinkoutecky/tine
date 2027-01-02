//! What stands about a block or a page in each field (chapter 09): by it results are sorted, grouped and counted, and it stands
//! in the cells of a table.
use crate::answer::{Cell, Piece};
use crate::compared::{One, Weight, values};
use crate::formula::{Value, in_cell};
use crate::lens::Lens;
use page::{
    DateKind, Field, GivenId, How, Moment, Priority, PropertyName, Reading, Said, Settings, State, When, as_read,
    name_key, visible,
};
use queries::Key;
use rules::Block;
use std::ops::Range;
use std::rc::Rc;

/// So many letters of a text stand in a cell on the screen.
pub(crate) const LONGEST: usize = 500;

/// The words of the block that has this id.
type Quoting<'q> = &'q dyn Fn(&GivenId) -> Option<Reading>;
fn as_written(_: &GivenId) -> Option<Reading> {
    None
}

/// Of what: a block on the page of this lens, or a page.
pub(crate) enum Of<'l, 'a> {
    Block(&'l mut Lens<'a>, usize),
    Page { name: &'l str, said: &'l [Said], settings: &'l Settings },
}

impl Of<'_, '_> {
    fn settings(&self) -> &Settings {
        match self {
            Of::Block(lens, _) => lens.settings,
            Of::Page { settings, .. } => settings,
        }
    }
    fn page(&self) -> &str {
        match self {
            Of::Block(lens, _) => lens.name,
            Of::Page { name, .. } => name,
        }
    }
    /// Does something with all its properties.
    fn with_said<T>(&mut self, does: impl FnOnce(&[Said], &Settings) -> T) -> T {
        match self {
            Of::Block(lens, row) => {
                let said: Rc<Vec<Said>> = lens.said(*row);
                does(&said, lens.settings)
            }
            Of::Page { said, settings, .. } => does(said, settings),
        }
    }
    pub(crate) fn state(&mut self) -> Option<State> {
        if let Of::Block(lens, row) = self { lens.state(*row) } else { None }
    }
    fn priority(&mut self) -> Option<Priority> {
        if let Of::Block(lens, row) = self { lens.priority(*row) } else { None }
    }
    fn date(&mut self, kind: DateKind) -> Option<When> {
        if let Of::Block(lens, row) = self { lens.date(*row, kind) } else { None }
    }

    fn when(&mut self, field: &Field) -> Option<When> {
        match field {
            Field::Scheduled => self.date(DateKind::Scheduled),
            Field::Deadline => self.date(DateKind::Deadline),
            Field::Due => {
                let both = [self.date(DateKind::Scheduled), self.date(DateKind::Deadline)];
                both.into_iter().flatten().min_by_key(|when| (when.day, when.time.map(|t| (t.hour, t.minute))))
            }
            _ => None,
        }
    }

    /// By what it is sorted; the first, if there are several.
    pub(crate) fn sort_weight(&mut self, by: &queries::OrderBy) -> Option<Weight> {
        match (&by.what, &by.fallback) {
            (Key::Priority, Some(queries::Fallback::Priority(default))) => {
                let key = self.priority().map_or_else(|| default.clone(), |p| format!("{p:?}"));
                Some(Weight::Text(key))
            }
            (Key::Date(kind), Some(queries::Fallback::Date(default))) => {
                let value = self.date(*kind).map_or(*default, |date| {
                    let d = date.day;
                    i64::from(d.year) * 10000 + i64::from(d.month) * 100 + i64::from(d.day)
                });
                Some(Weight::Number(value as f64))
            }
            _ => self.weight(&by.what),
        }
    }

    pub(crate) fn weight(&mut self, by: &Key) -> Option<Weight> {
        match by {
            Key::Formula(_) => None,
            Key::Page => Some(Weight::of_name(self.page(), self.settings())),
            Key::Priority => self.priority().map(|p| Weight::Number(3.0 - f64::from(p as u8))),
            Key::State => self.state().map(|s| Weight::Number(f64::from(s as u8))),
            Key::Date(_) | Key::Due => {
                let When { day, time, .. } = self.when(&by.field()?)?;
                Some(Weight::Day(day, time.map(|t| (t.hour, t.minute))))
            }
            Key::Text => match self {
                Of::Block(lens, row) => Some(Weight::Text(name_key(&lens.page.row()[*row].whole_text()))),
                Of::Page { .. } => None,
            },
            Key::Title => Some(Weight::of_name(&self.title(&as_written).words, self.settings())),
            Key::Tags => {
                let first = self.tags().into_iter().next()?;
                Some(Weight::of_name(&first, self.settings()))
            }
            Key::Property(name) => self.with_said(|said, settings| {
                values(said, name).next().map(|one| {
                    let (One::Name(text) | One::Text(text)) = one;
                    Weight::of(text, settings)
                })
            }),
        }
    }

    /// Under what it stands when results are grouped by this: under each of several values. A name as it is written there: to
    /// which page it leads can change without this page.
    pub(crate) fn groups(&mut self, by: &Field) -> Vec<(Weight, Cell)> {
        let name = |name: &str, settings: &Settings| (Weight::of_name(name, settings), link(name.to_owned()));
        match by {
            Field::Tags => {
                let tags = self.tags();
                tags.iter().map(|tag| name(tag, self.settings())).collect()
            }
            Field::Property(property) => self.with_said(|said, settings| {
                let one = |one: One| match one {
                    One::Name(text) => name(text, settings),
                    One::Text(text) => (Weight::of(text, settings), words(text.to_owned())),
                };
                values(said, property).map(one).collect()
            }),
            // of the priorities the highest group comes first
            Field::Priority => {
                let priority = self.priority().map(|p| Weight::Number(f64::from(p as u8)));
                priority.map(|weight| (weight, self.cell(by, LONGEST))).into_iter().collect()
            }
            _ => {
                let weight = Key::of(by).and_then(|key| self.weight(&key));
                // those of one day belong together, whatever the hour
                let whole_day = |weight| if let Weight::Day(day, _) = weight { Weight::Day(day, None) } else { weight };
                let cell = match weight {
                    Some(Weight::Day(day, _)) if matches!(by, Field::Scheduled | Field::Deadline | Field::Due) => {
                        name(&day.name(self.settings()), self.settings()).1
                    }
                    _ => self.cell(by, LONGEST),
                };
                weight.map(|weight| (whole_day(weight), cell)).into_iter().collect()
            }
        }
    }

    /// What is counted and added.
    pub(crate) fn value(&mut self, field: &Field) -> Value {
        let text = |text: String| if text.is_empty() { Value::Nothing } else { Value::Text(text) };
        match field {
            Field::Title => text(self.title(&as_written).words),
            Field::State => self.state().map_or(Value::Nothing, |s| Value::Text(s.word().into())),
            Field::Priority => self.priority().map_or(Value::Nothing, |p| Value::Text(p.word().into())),
            Field::Scheduled | Field::Deadline | Field::Due => self.when(field).map_or(Value::Nothing, |when| {
                let (hour, minute) = when.time.map_or((0, 0), |t| (t.hour, t.minute));
                Value::Date { at: Moment { day: when.day, hour, minute, second: 0 }, has_time: when.time.is_some() }
            }),
            Field::Tags => Value::List(self.tags()),
            Field::Page => in_cell(self.page(), &self.settings().day_title),
            Field::Property(name) => self.with_said(|said, settings| {
                let one = said.iter().find(|s| s.name == *name);
                one.map_or(Value::Nothing, |s| in_cell(&s.value, &settings.day_title))
            }),
            Field::Formula(_) => Value::Nothing,
        }
    }

    /// `longest`: what has more letters is cut, and says so.
    pub(crate) fn cell(&mut self, field: &Field, longest: usize) -> Cell {
        match field {
            Field::Title if matches!(self, Of::Block(..)) => self.title_cell(&as_written, longest),
            Field::Title | Field::Page => {
                vec![Piece {
                    wrong: None,
                    words: self.page().to_owned(),
                    page: Some(self.page().to_owned()),
                    covered: false,
                }]
            }
            Field::State => self.state().map(|s| words(s.word().into())).unwrap_or_default(),
            Field::Priority => self.priority().map(|p| words(p.word().into())).unwrap_or_default(),
            Field::Scheduled | Field::Deadline | Field::Due => {
                let Some(When { day, time, .. }) = self.when(field) else { return vec![] };
                let time = time.map(|t| format!(" {:02}:{:02}", t.hour, t.minute)).unwrap_or_default();
                words(day.name(self.settings()) + &time)
            }
            Field::Tags => {
                let mut pieces = Vec::new();
                for tag in self.tags() {
                    if !pieces.is_empty() {
                        pieces.push(Piece { wrong: None, words: ", ".into(), page: None, covered: false });
                    }
                    pieces.push(Piece { wrong: None, words: tag.clone(), page: Some(tag), covered: false });
                }
                pieces
            }
            Field::Property(name) => self
                .with_said(|said, _| said.iter().find(|s| s.name == *name).map(|s| pieces(s, longest)))
                .unwrap_or_default(),
            Field::Formula(_) => vec![],
        }
    }

    /// As it is to be changed there.
    pub(crate) fn written(&self, field: &Field) -> Option<page::InCell> {
        match self {
            Of::Block(lens, row) if *row > 0 => {
                page::written(&lens.page.row()[*row], lens.kind(), field, &lens.settings.properties)
            }
            Of::Block(lens, _) => page::written_of_page(lens.page, field),
            Of::Page { .. } => None,
        }
    }

    /// The fields in which it has something; of the properties only the user's own.
    pub(crate) fn fields(&mut self) -> Vec<Field> {
        let mut found = Vec::new();
        found.extend(self.state().map(|_| Field::State));
        found.extend(self.priority().map(|_| Field::Priority));
        found.extend(self.date(DateKind::Scheduled).map(|_| Field::Scheduled));
        found.extend(self.date(DateKind::Deadline).map(|_| Field::Deadline));
        if !self.tags().is_empty() {
            found.push(Field::Tags);
        }
        self.with_said(|said, _| {
            let own = said.iter().filter(|s| !s.name.is_own());
            found.extend(own.map(|s| Field::Property(s.name.clone())));
        });
        found
    }

    /// `#x`, and what its `tags` name.
    fn tags(&mut self) -> Vec<String> {
        let mut tags: Vec<String> = match self {
            Of::Block(lens, row) => {
                let has_sign = lens.page.row()[*row].whole_text().contains(['#', ':']);
                let links = if has_sign { lens.links(*row) } else { Rc::default() };
                links.iter().filter(|(how, _)| *how == How::Tag).map(|(_, name)| name.clone()).collect()
            }
            Of::Page { .. } => vec![],
        };
        self.with_said(|said, _| {
            for one in values(said, &PropertyName::TAGS) {
                let (One::Name(name) | One::Text(name)) = one;
                tags.push(name.to_owned());
            }
        });
        let mut known = Vec::new();
        tags.retain(|tag| {
            let key = name_key(tag);
            let is_new = !known.contains(&key);
            known.push(key);
            is_new
        });
        tags
    }

    /// With the words of the blocks to which it refers. For sorting and grouping a reference is as it is written: they rest on
    /// this page alone.
    pub(crate) fn title_cell(&self, quoted: Quoting, longest: usize) -> Cell {
        let Reading { words, covered, .. } = self.title(quoted);
        in_pieces(&cut(words, longest), &covered)
    }

    /// The words of the block, without what has a field of its own; of a page its name.
    fn title(&self, quoted: Quoting) -> Reading {
        let Of::Block(lens, row) = self else { return Reading { words: self.page().to_owned(), ..Default::default() } };
        let block = &lens.page.row()[*row];
        let (kind, said) = (lens.kind(), page::meaning(block, lens.kind()));
        let text = block.text();
        let (mut left, mut from) = (String::with_capacity(text.len()), 0);
        for part in page::beside_words(&said, text, |_| false) {
            left.push_str(&text[from..part.start]);
            from = part.end;
        }
        left.push_str(&text[from..]);
        let alone = Block::new(block.id, block.depth, left.trim().to_owned(), block.id.0);
        debug_assert!(visible(&alone, kind).len() <= text.len());
        as_read(&alone, kind, &lens.settings.properties, quoted, |_| vec![])
    }
}

pub(crate) fn link(name: String) -> Cell {
    vec![Piece { wrong: None, words: name.clone(), page: Some(name), covered: false }]
}
pub(crate) fn words(words: String) -> Cell {
    if words.is_empty() { vec![] } else { vec![Piece { wrong: None, words, page: None, covered: false }] }
}

/// Words with what is covered apart.
pub(crate) fn in_pieces(text: &str, covered: &[Range<usize>]) -> Cell {
    let (mut all, mut at) = (vec![], 0);
    for part in covered {
        let (from, to) = (part.start.max(at), part.end.min(text.len()));
        let (Some(before), Some(own)) = (text.get(at..from), text.get(from..to)) else { continue };
        all.extend(words(before.to_owned()));
        all.extend(words(own.to_owned()).into_iter().map(|piece| Piece { covered: true, ..piece }));
        at = to;
    }
    all.extend(words(text[at..].to_owned()));
    all
}

/// It says that there is more of it.
pub(crate) fn cut(text: String, longest: usize) -> String {
    match text.char_indices().nth(longest) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text,
    }
}

/// The value as it stands there, and each name in it as a link to its page.
fn pieces(said: &Said, longest: usize) -> Cell {
    let (mut found, mut rest) = (Vec::new(), said.value.as_str());
    for name in &said.names {
        let written = [format!("#[[{name}]]"), format!("[[{name}]]"), format!("#{name}"), name.clone()];
        let at = written
            .iter()
            .filter_map(|w| Some((rest.find(w.as_str())?, w.len())))
            .min_by_key(|(at, len)| (*at, usize::MAX - len));
        let Some((at, len)) = at else { continue };
        found.extend(words(rest[..at].to_owned()));
        found.push(Piece { wrong: None, words: name.clone(), page: Some(name.clone()), covered: false });
        rest = &rest[at + len..];
    }
    found.extend(words(cut(rest.to_owned(), longest)));
    found
}

/// A total as it is said.
pub(crate) fn as_words(value: &Value, settings: &Settings) -> String {
    match value {
        // without what only the way of reckoning adds: 0.1 + 0.2 is 0.3
        Value::Number(n) => format!("{n:.14e}").parse::<f64>().unwrap_or(*n).to_string(),
        Value::Text(text) => text.clone(),
        Value::Bool(is) => is.to_string(),
        Value::Date { at, has_time } => {
            let time = if *has_time { format!(" {:02}:{:02}", at.hour, at.minute) } else { String::new() };
            at.day.name(settings) + &time
        }
        Value::List(all) => all.join(", "),
        Value::Nothing => String::new(),
    }
}
