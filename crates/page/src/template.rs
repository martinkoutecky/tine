//! What a template gives where it is used (05): its blocks without what makes them a template, and what stands in its blanks.
use crate::card::{head_in_first, said_at_head};
use crate::hidden::opened;
use crate::in_kind::text_in_kind;
use crate::meaning::{that_count, words_in_head};
use crate::own_lines::way_back;
use crate::patch::property_line;
use crate::{Day, Kind, Moment, OwnLine, Patch, Property, PropertyName, Settings, link_to, meaning, set_property};
use rules::{Block, BlockId, Page, Stamp, Stamps, TYPED_BEFORE};
use serde::Serialize;
use std::borrow::Cow;
use std::ops::Range;
use ts_rs::TS;

/// What a block says of itself as a template.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct OwnTemplate {
    pub name: Option<String>,
    /// The block itself is inserted, too.
    pub with_parent: bool,
    /// Something stands under it.
    pub has_children: bool,
}

/// What only one block can say: a copy of it says none of this.
pub const OF_ONE_BLOCK: [PropertyName; 3] =
    [PropertyName::TEMPLATE, PropertyName::TEMPLATE_WITH_PARENT, PropertyName::ID];

/// What it is called as a template; `None`: it is none, as one without a name can't be inserted.
pub fn template_name(block: &Block, kind: Kind) -> Option<String> {
    if !has_sign(&block.whole_text(), "template:") {
        return None; // most blocks
    }
    meaning(block, kind).value(&PropertyName::TEMPLATE).filter(|name| !name.is_empty()).map(str::to_owned)
}

/// The parts of the row that stand in a template, each with the block that bears its name: they wait to be inserted. What Tine
/// lists, counts or moves by itself leaves them out; a query of the user's finds them (Q-TASKS-IN-TEMPLATES).
pub fn templates_in(page: &Page) -> Vec<Range<usize>> {
    let (row, kind) = (page.row(), page.kind());
    let mut found: Vec<Range<usize>> = Vec::new();
    for (at, block) in row.iter().enumerate().filter(|(_, block)| block.is_here()) {
        let is_new = found.last().is_none_or(|part| part.end <= at);
        if is_new && template_name(block, kind).is_some() {
            found.push(at..if at == 0 { row.len() } else { page.end_of(at) }); // the page's own is all of it
        }
    }
    found
}

/// Is this there, which ends with a colon, in capitals or not? Asked of every block, so without the parser.
pub(crate) fn has_sign(text: &str, sign: &str) -> bool {
    let ends = text.match_indices(':').map(|(at, _)| &text.as_bytes()[..=at]);
    ends.into_iter().any(|before| {
        before.len() >= sign.len() && before[before.len() - sign.len()..].eq_ignore_ascii_case(sign.as_bytes())
    })
}

pub fn own_template(page: &Page, root: usize) -> OwnTemplate {
    let kind = page.kind();
    let said = meaning(&block_of(page, root), kind);
    OwnTemplate {
        name: template_name(&page.row()[root], kind),
        with_parent: said.value(&PropertyName::TEMPLATE_WITH_PARENT) != Some("false"),
        has_children: page.row()[root + 1..page.end_of(root)].iter().any(|b| b.is_here()),
    }
}

/// This block of the row as it is where it goes along alone. What the head says of the page in a form that only a head has, it
/// says as a block would.
pub fn block_of(page: &Page, at: usize) -> Cow<'_, Block> {
    let (block, kind) = (&page.row()[at], page.kind());
    if !block.hides_any() {
        return if at > 0 { Cow::Borrowed(block) } else { head_as_block(block, kind) };
    }
    // these letters stand on no page
    let whole = opened(block, kind, &mut Stamps::of(TYPED_BEFORE));
    Cow::Owned(if at > 0 { Block::clone(&whole) } else { head_as_block(&whole, kind).into_owned() })
}
pub(crate) fn head_as_block(head: &Block, kind: Kind) -> Cow<'_, Block> {
    let said = meaning(head, kind).properties;
    let is_of_blocks = |p: &Property| kind == Kind::Markdown && head.text()[p.line.clone()].contains("::");
    if said.iter().all(is_of_blocks) {
        return Cow::Borrowed(head);
    }
    // each line, also of those of one name that don't count
    let lines: Vec<_> = said.iter().map(|p| property_line(kind, &p.name, p.value.trim())).collect();
    let lines = lines.join("\n");
    let words = words_in_head(head, kind);
    let what = if kind == Kind::Org { OwnLine::InDrawer } else { OwnLine::Property };
    let patch = way_back(&words, kind, what, &lines).map(|room| room.with(&lines));
    let Patch { part, text } = patch.unwrap_or_else(|| Patch { part: 0..0, text: lines + "\n" });
    Cow::Owned(words.saying([&words.text()[..part.start], &text, &words.text()[part.end..]].concat()))
}

/// Where and when it is used.
pub struct Filling<'a> {
    pub now: Moment,
    /// The page it comes to.
    pub page: &'a str,
    pub kind: Kind,
    pub settings: &'a Settings,
}

/// The depth and the text of each new block; the row's number of the template is `root`.
pub fn from_template(page: &Page, root: usize, filling: &Filling) -> Vec<(u16, String)> {
    let kind = page.kind();
    let template = &page.row()[root];
    let alone = !own_template(page, root).with_parent;
    let inside = (root..page.end_of(root)).filter(|at| page.row()[*at].is_here());
    let first = u16::from(alone);
    let given = inside.skip(usize::from(alone)).map(|at| {
        let block = block_of(page, at);
        // also of one within it: a copy that bore the name would claim it
        let text = text_in_kind(without(&block, kind, &OF_ONE_BLOCK).text(), kind, filling.kind);
        (block.depth - template.depth - first, ready(filled(&text, filling), filling.kind))
    });
    given.collect()
}

/// What a template says of the page that begins with it, and its blocks without that (Q-TEMPLATES).
#[derive(Debug, Default)]
pub struct Beginning {
    pub properties: Vec<Property>,
    /// The page keeps its name: the lines that would give it another one.
    pub left_out: Vec<String>,
    pub blocks: Vec<(u16, String)>,
}

/// First blocks that say nothing but properties say them of the page, and what stood under them stands by itself.
pub fn as_beginning(mut blocks: Vec<(u16, String)>, kind: Kind) -> Beginning {
    const NAMES: [PropertyName; 3] = [PropertyName::TITLE, PropertyName::ALIAS, PropertyName::ALIASES];
    let mut begins = Beginning::default();
    while let Some(words) = blocks.first().and_then(|(_, text)| head_in_first(text, kind)) {
        let (_, text) = blocks.remove(0);
        blocks.iter_mut().take_while(|(depth, _)| *depth > 0).for_each(|(depth, _)| *depth -= 1);
        let said = said_at_head(&text[words.clone()], kind);
        for line in that_count(&said) {
            if NAMES.contains(&line.name) {
                begins.left_out.push(text[words.clone()][line.line.clone()].trim().to_owned());
            } else {
                begins.properties.push(line.clone());
            }
        }
    }
    begins.blocks = blocks;
    begins
}

/// An empty property can be filled at once (05), as when its name is chosen from the menu.
fn ready(mut text: String, kind: Kind) -> String {
    let id = BlockId(Stamp::new(0, 0));
    for end in without_blank(&Block::new(id, 0, text.clone(), id.0), kind).into_iter().rev() {
        text.insert(end, ' ');
    }
    text
}

/// Behind `name::`, in Org `:name:`, a value counts only after a blank: the ends of the empty properties that have none.
pub fn without_blank(block: &Block, kind: Kind) -> Vec<usize> {
    let text = block.text();
    let is_bare = |p: &&Property| p.value.is_empty() && text[p.line.clone()].ends_with(':');
    let lines = meaning(block, kind).properties;
    lines.iter().filter(is_bare).filter(|p| !text[p.line.clone()].starts_with("#+")).map(|p| p.line.end).collect()
}

/// The block without these properties.
pub(crate) fn without(block: &Block, kind: Kind, names: &[PropertyName]) -> Block {
    names.iter().fold(block.clone(), |block, name| with(&block, kind, name, None))
}

fn with(block: &Block, kind: Kind, name: &PropertyName, value: Option<&str>) -> Block {
    let mut text = block.text().to_owned();
    for patch in set_property(block, kind, name, value).into_iter().rev() {
        text.replace_range(patch.part, &patch.text);
    }
    Block::new(block.id, 0, text, block.id.0)
}

/// `<% … %>`: what nobody understands stays as it is.
fn filled(text: &str, filling: &Filling) -> String {
    let (mut new, mut rest) = (String::new(), text);
    while let Some(start) = rest.find("<%") {
        let (before, blank) = rest.split_at(start);
        let Some(len) = blank.find("%>") else { break };
        new.push_str(before);
        let (whole, behind) = blank.split_at(len + 2);
        new.push_str(&said_in(&whole[2..len], filling).unwrap_or_else(|| whole.to_owned()));
        rest = behind;
    }
    new + rest
}

fn said_in(blank: &str, filling: &Filling) -> Option<String> {
    let said = blank.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    match said.as_str() {
        "time" => return Some(format!("{:02}:{:02}", filling.now.hour, filling.now.minute)),
        "current page" => return Some(link_to(filling.page)),
        _ => {}
    }
    let said = said.strip_prefix("date:").map_or(said.as_str(), str::trim);
    let day = day_in_words(said, filling.now.day, &filling.settings.day_title)?;
    Some(link_to(&day.name(filling.settings)))
}

/// A day in English words, in lower case, as Logseq reads them: a week begins with Sunday there, "next monday" is the one of
/// the next week, and "monday" the nearest.
fn day_in_words(said: &str, today: Day, pattern: &str) -> Option<Day> {
    if let Some(day) = Day::named(said, pattern) {
        return Some(day);
    }
    let words: Vec<&str> = said.split([' ', ',']).filter(|w| !w.is_empty()).collect();
    match words[..] {
        ["today" | "now"] => Some(today),
        ["tomorrow"] => Some(today.plus(1)),
        ["yesterday"] => Some(today.plus(-1)),
        ["in", n, unit] | [n, unit, "from", "now"] | [n, unit, "later"] => later(today, count(n)?, unit),
        [n, unit, "ago"] => later(today, -count(n)?, unit),
        ["next", word] => weekday(word).map_or_else(|| later(today, 1, word), |w| Some(of_week(today, w, 1))),
        ["last" | "past", word] => {
            weekday(word).map_or_else(|| later(today, -1, word), |w| Some(of_week(today, w, -1)))
        }
        ["this", word] => Some(of_week(today, weekday(word)?, 0)),
        ["on", word] | [word] => {
            let away = weekday(word)? - day_of_week(today);
            Some(today.plus(if away < -3 {
                away + 7
            } else if away > 3 {
                away - 7
            } else {
                away
            }))
        }
        [a, b, year] if year.len() == 4 => day_and_month(a, b, year.parse().ok()?),
        [a, b] => {
            let years = [today.year, today.year + 1, today.year - 1];
            let away = |d: &Day| (d.count() - today.count()).abs();
            years.into_iter().filter_map(|year| day_and_month(a, b, year)).min_by_key(away)
        }
        _ => None,
    }
}

/// `dec 24th`, `24 december`.
fn day_and_month(a: &str, b: &str, year: u16) -> Option<Day> {
    let (month, day) = if a.starts_with(|c: char| c.is_ascii_digit()) { (b, a) } else { (a, b) };
    let month = crate::day::MONTHS.iter().position(|m| is_name(month, m))? as u8 + 1;
    let digits = day.len() - day.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, end) = day.split_at(digits);
    ["", "st", "nd", "rd", "th"].contains(&end).then(|| Day::new(year, month, number.parse().ok()?))?
}

/// The whole name in lower case, or at least three letters of it.
fn is_name(said: &str, name: &str) -> bool {
    said.len() >= 3 && name.to_lowercase().starts_with(said.trim_end_matches('.'))
}

/// 0 for Sunday.
fn weekday(said: &str) -> Option<i64> {
    let at = crate::day::WEEKDAYS.iter().position(|name| is_name(said, name))?;
    Some((at as i64 + 1) % 7)
}

fn day_of_week(day: Day) -> i64 {
    weekday(&day.weekday().to_lowercase()).expect("each day is one of the week")
}

fn of_week(today: Day, weekday: i64, weeks: i64) -> Day {
    today.plus(weekday - day_of_week(today) + 7 * weeks)
}

fn later(today: Day, n: i64, unit: &str) -> Option<Day> {
    match unit.strip_suffix('s').unwrap_or(unit) {
        "day" => Some(today.plus(n)),
        "week" => Some(today.plus(7 * n)),
        "month" => today.months_later(n),
        "year" => today.months_later(12 * n),
        _ => None,
    }
}

/// Never more than some hundred years.
fn count(said: &str) -> Option<i64> {
    const WORDS: [&str; 12] =
        ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
    if ["a", "an"].contains(&said) {
        return Some(1);
    }
    let in_words = WORDS.iter().position(|w| *w == said).map(|i| i as i64 + 1);
    in_words.or_else(|| said.parse().ok().filter(|n| (0..=9999).contains(n)))
}
