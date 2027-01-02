//! What stands in a text for something that is seen: a picture or a formula (W9), an embedded block (W14).
use crate::code::{code_in, may_have_code};
use crate::edn::{self, Edn};
use crate::meaning::{own, parts_of};
use crate::names::unescape;
use crate::values::references_in_value;
use crate::{Beside, GivenId, Kind, Patch, PropertyName, calculate, math};
use lsdoc::ast::{self, Inline, Url};
pub(crate) use lsdoc::{Met, walk};
use rules::Block;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

/// A part of a text in whose place something else may be drawn, with all that belongs to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Slot {
    pub from: usize,
    pub to: usize,
    pub what: SlotKind,
}

impl Slot {
    /// Whether it is still there, if its part still has letters or not: a result stands behind a line and has none.
    pub fn is_in(&self, has_letters: bool) -> bool {
        match self.what {
            SlotKind::Calculated { .. }
            | SlotKind::Code { .. }
            | SlotKind::Worked(_)
            | SlotKind::Referred(_)
            | SlotKind::Hidden(_) => true,
            SlotKind::Picture { .. }
            | SlotKind::Media { .. }
            | SlotKind::Player { .. }
            | SlotKind::Moment(_)
            | SlotKind::Formula { .. }
            | SlotKind::Tree(_)
            | SlotKind::Upcoming(())
            | SlotKind::Reference(_) => has_letters,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum SlotKind {
    /// `file`: the way to it from the graph's folder. `name`: what the text calls it.
    Picture {
        file: String,
        name: String,
        size: Size,
        drawing: Option<DrawingKind>,
    },
    Media {
        file: String,
        video: bool,
        size: Size,
        grip: bool,
    },
    Player {
        site: String,
        source: String,
    },
    Moment(u32),
    /// Mathematics in LaTeX (chapter 03): `tex` without the signs around it; `display`: in the large form that stands on
    /// lines of its own. `opens` and `closes`: how many letters of the part are signs, with the blanks by them, at its
    /// beginning and at its end; between them one writes the mathematics.
    Formula {
        tex: String,
        display: bool,
        opens: usize,
        closes: usize,
    },
    /// Behind a line of a calculator, in the place of nothing: what comes out, or why nothing does. `line`: which line of the
    /// calculator, from 0.
    Calculated {
        line: usize,
        beside: Beside,
    },
    /// Behind the first line of a code block, in the place of nothing: what can be done with it (chapter 03). `asks_language`:
    /// it could have one, and none is written.
    Code {
        asks_language: bool,
    },
    /// The pages under this name, as a tree: `{{namespace Name}}` (chapter 04).
    Tree(#[ts(as = "crate::PageName")] String),
    /// The days to come on which something stands, or that are linked to: `{{upcoming}}` (chapter 06).
    Upcoming(()),
    /// Behind the first line of a row, in the place of nothing: how long a task has taken. No text says it, the row does;
    /// a span that runs is counted where it is drawn.
    Worked(Vec<crate::Worked>),
    /// A reference to a block that has no words of its own: the block's stand there (chapter 04).
    Reference(GivenId),
    /// Behind the first line of a row, as `Worked`: how many places refer to its block, by the block's own `id::`.
    Referred(GivenId),
    /// Behind the first line of a folded row, as `Worked`: how many blocks lie under it.
    Hidden(u32),
}

/// How large the text wants it: `{:width "50%"}` right behind the link, or Logseq's `{:height 300, :width 400}`. With a
/// width the height follows from the picture, so that it is never pressed out of shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Size {
    #[default]
    Own,
    /// In hundredths of the room that the row has.
    Part(u32),
    /// In points of the screen.
    Wide(u32),
    High(u32),
}

impl Size {
    /// More is no size of a picture, but would make a page without end.
    const MOST: u32 = 10_000;

    fn of(written: &str) -> Self {
        let Some(map) = edn::read(written) else { return Size::Own };
        let number =
            |s: &str| s.trim().parse::<f64>().ok().map(|n| n.round() as u32).filter(|n| (1..=Self::MOST).contains(n));
        let points = |v: &Edn| number(v.word()?.trim_end().trim_end_matches("px"));
        let part = |v: &Edn| number(v.text()?.trim_end().strip_suffix('%')?).map(|n| n.min(100));
        let wide = map.get("width").and_then(|v| part(v).map(Size::Part).or_else(|| points(v).map(Size::Wide)));
        wide.or_else(|| map.get("height").and_then(points).map(Size::High)).unwrap_or_default()
    }
}

/// The graph's folder of files that are no notes.
const ASSETS: &str = "assets";

/// The endings of the pictures that are shown, and what they are to a browser. An SVG can run as a page, so the door gives it
/// with nothing allowed.
const PICTURES: [(&str, &str); 8] = [
    ("avif", "image/avif"),
    ("bmp", "image/bmp"),
    ("gif", "image/gif"),
    ("jpeg", "image/jpeg"),
    ("jpg", "image/jpeg"),
    ("png", "image/png"),
    ("svg", "image/svg+xml"),
    ("webp", "image/webp"),
];

/// What a browser calls a picture of this name; `None` if it is none that is shown.
pub fn picture_type(file: &str) -> Option<&'static str> {
    among(&PICTURES, file)
}

/// A picture whose file holds a drawing that can still be edited in its own program (chapter 03).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum DrawingKind {
    Drawio,
    Excalidraw,
}

/// Which drawing program this file belongs to, by its double ending (`*.drawio.{svg,png}`, `*.excalidraw.{svg,png}`).
pub fn drawing_kind(file: &str) -> Option<DrawingKind> {
    let name = file.rsplit('/').next()?;
    let (stem, ending) = name.rsplit_once('.')?;
    if !(ending.eq_ignore_ascii_case("svg") || ending.eq_ignore_ascii_case("png")) {
        return None;
    }
    let (before, kind) = stem.rsplit_once('.')?;
    if before.is_empty() {
        return None;
    }
    if kind.eq_ignore_ascii_case("drawio") {
        Some(DrawingKind::Drawio)
    } else if kind.eq_ignore_ascii_case("excalidraw") {
        Some(DrawingKind::Excalidraw)
    } else {
        None
    }
}

/// What else a window may read of the graph, by its ending: sound, film and PDF.
const OTHERS: [(&str, &str); 15] = [
    ("aac", "audio/aac"),
    ("flac", "audio/flac"),
    ("m4a", "audio/mp4"),
    ("m4v", "video/mp4"),
    ("mkv", "video/x-matroska"),
    ("mov", "video/quicktime"),
    ("mp3", "audio/mpeg"),
    ("mp4", "video/mp4"),
    ("oga", "audio/ogg"),
    ("ogg", "audio/ogg"),
    ("ogv", "video/ogg"),
    ("opus", "audio/ogg"),
    ("pdf", "application/pdf"),
    ("wav", "audio/wav"),
    ("webm", "video/webm"),
];

/// What a browser calls this file of the graph; `None`: a window has nothing to read in it. `file`: its way from the graph's
/// folder; only what lies in the folder for files that are no notes counts.
pub fn file_type(file: &str) -> Option<&'static str> {
    file.strip_prefix(ASSETS)?.strip_prefix('/')?;
    picture_type(file).or_else(|| among(&OTHERS, file))
}

/// Documents that no browser runs as a page, and that so may lie on a website beside what `file_type` knows (chapter 15).
const DOCUMENTS: [&str; 25] = [
    "7z", "bib", "bz2", "csv", "doc", "docx", "epub", "gz", "ics", "json", "odp", "ods", "odt", "ppt", "pptx", "rtf",
    "srt", "tar", "tex", "tsv", "txt", "xls", "xlsx", "xz", "zip",
];

/// The file beside the notes to which an address in a text leads, if it is of a kind that a website may have; and the place in
/// it, `#page=3`. Anything else, as another note or a page of HTML, stays at home.
pub fn attachment(address: &str) -> Option<(String, String)> {
    let address = address.strip_prefix("file:").unwrap_or(address);
    let (way, place) =
        address.split_once('#').map_or((address, String::new()), |(way, place)| (way, format!("#{place}")));
    let file = unescape(way.trim_start_matches(['.', '/'])).0;
    let inside = file.strip_prefix(ASSETS)?.strip_prefix('/')?;
    let is_way = inside.split('/').all(|part| !part.is_empty() && !part.starts_with('.'));
    let ending = file.rsplit_once('.')?.1.to_ascii_lowercase();
    let is_known = file_type(&file).is_some() || DOCUMENTS.contains(&&*ending);
    (is_way && is_known).then_some((file, place))
}

fn among(known: &[(&str, &'static str)], file: &str) -> Option<&'static str> {
    let ending = file.rsplit('/').next()?.rsplit_once('.')?.1.to_ascii_lowercase();
    known.iter().find(|(known, _)| *known == ending).map(|(_, kind)| *kind)
}

/// What plays, by the ending of its name.
pub(crate) fn media_type(name: &str) -> Option<&'static str> {
    among(&OTHERS, name).filter(|kind| kind.starts_with("audio/") || kind.starts_with("video/"))
}

/// In bytes of the block's text, in order; none lies in another.
pub fn slots(block: &Block, kind: Kind) -> Vec<Slot> {
    let text = block.text();
    // most texts have none, and need not be read for it
    let has_pictures = text.contains(ASSETS);
    let has_formulas = has_formula_signs(text);
    let has_code = may_have_code(text);
    let has_macros = text.contains("{{");
    let has_players = has_macros || text.contains('<') || text.contains("[:") || text.contains("https://");
    let has_references = text.contains("((") || kind == Kind::Org && text.contains("id:");
    if text.len() > crate::paint::LONGEST
        || !(has_pictures || has_formulas || has_code || has_players || has_references)
    {
        return Vec::new();
    }
    let mut slots = Vec::new();
    walk(&parts_of(block, kind), &mut |met| {
        if has_pictures && let Met::Words(inline) = met {
            slots.extend(picture(inline, kind));
        }
        if has_players {
            slots.extend(crate::players::player(met, text));
        }
        if has_macros && let Met::Words(inline) = met {
            slots.extend(tree(inline).or_else(|| upcoming(inline)));
        }
        if has_references && let Met::Words(inline) = met {
            slots.extend(reference(inline, kind));
        }
        if has_references {
            match met {
                Met::Block(ast::Block::Properties { entries, .. }) => {
                    entries.iter().for_each(|e| references_in_value(text, own(e.value), kind, &mut slots));
                }
                Met::Block(ast::Block::Directive { key: Some(_), value_span: Some(value), .. }) => {
                    references_in_value(text, own(*value), kind, &mut slots);
                }
                _ => {}
            }
        }
        if has_formulas {
            slots.extend(math::formula(met, text));
        }
        if has_code {
            slots.extend(code_in(met, text).map(|code| {
                let what = SlotKind::Code { asks_language: code.takes_language && code.language.is_empty() };
                Slot { from: code.first.end, to: code.first.end, what }
            }));
            results(met, text, &mut slots);
        }
    });
    slots.retain(|s| s.is_in(s.from < s.to) && text.get(s.from..s.to).is_some());
    slots.sort_by_key(|s| (s.from, std::cmp::Reverse(s.to)));
    let mut end = 0;
    slots.retain(|s| {
        let outside = s.from >= end;
        end = end.max(s.to);
        outside
    });
    slots
}

/// What a `calc` block's lines come to, each behind its line.
fn results(met: Met<'_>, text: &str, found: &mut Vec<Slot>) {
    let Met::Block(ast::Block::Src { lang, code, span: Some(span), .. }) = met else { return };
    let whole = own(*span);
    let Some(written) = text.get(whole.clone()).filter(|_| lang.eq_ignore_ascii_case("calc")) else { return };
    // behind the fence each line of the code stands on one line of the text, indented or quoted as it may be; in a `>` quote
    // the parser tells no body, so the lines are those of the whole
    let mut lines = written.split_inclusive('\n');
    let mut at = whole.start + lines.next().map_or(0, str::len);
    for (line, (written, beside)) in lines.zip(calculate(code)).enumerate() {
        let end = at + written.trim_end_matches(['\n', '\r']).len();
        at += written.len();
        if beside != Beside::Nothing {
            found.push(Slot { from: end, to: end, what: SlotKind::Calculated { line, beside } });
        }
    }
}

pub(crate) fn reference(inline: &Inline, kind: Kind) -> Option<Slot> {
    let Inline::Link { url, label, span: Some(span), .. } = inline else { return None };
    let id = crate::reference::id_in(url, kind)?;
    let part = own(*span);
    let is_bare = crate::paint::covered(label).is_none();
    is_bare.then(|| Slot { from: part.start, to: part.end, what: SlotKind::Reference(id.into()) })
}

fn tree(inline: &Inline) -> Option<Slot> {
    let Inline::Macro { name, args, span: Some(span) } = inline else { return None };
    let [arg] = args.as_slice() else { return None };
    let arg = arg.trim();
    let under = arg.strip_prefix("[[").and_then(|a| a.strip_suffix("]]")).unwrap_or(arg).trim();
    let is_it = name.eq_ignore_ascii_case("namespace") && !under.is_empty();
    let part = own(*span);
    is_it.then(|| Slot { from: part.start, to: part.end, what: SlotKind::Tree(under.to_owned()) })
}

fn upcoming(inline: &Inline) -> Option<Slot> {
    let Inline::Macro { name, args, span: Some(span) } = inline else { return None };
    let is_it = name.eq_ignore_ascii_case("upcoming") && args.iter().all(|arg| arg.trim().is_empty());
    let part = own(*span);
    is_it.then_some(Slot { from: part.start, to: part.end, what: SlotKind::Upcoming(()) })
}

/// `$`, `\(`, `\[`, `\begin{` or an export block of Org: without one of them there is no formula.
fn has_formula_signs(text: &str) -> bool {
    text.contains('$')
        || text.contains("\\(")
        || text.contains("\\[")
        || text.contains("\\begin{")
        || text.contains("#+") && text.to_ascii_lowercase().contains("#+begin_export latex")
}

/// What is shown in this block: `{{embed ((id))}}` or `{{embed [[Name]]}}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Embed {
    pub part: Range<usize>,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub enum Source {
    /// The block with this `id::`.
    Block(GivenId),
    /// The page this name leads to.
    Page(#[ts(as = "crate::PageName")] String),
}

/// What a macro embeds, if it is one that does.
pub(crate) fn embedded(name: &str, args: &[String]) -> Option<Source> {
    let [arg] = args else { return None };
    let within = |from, to| arg.trim().strip_prefix(from)?.strip_suffix(to).map(str::trim).filter(|s| !s.is_empty());
    let source = || within("((", "))").map(|id| Source::Block(id.into()));
    let page = || within("[[", "]]").map(|name| Source::Page(name.into()));
    source().or_else(page).filter(|_| name.eq_ignore_ascii_case("embed"))
}

/// Does its text put something under the block, whatever children it has: what it embeds, or the answer of a query?
pub fn has_more_under(block: &Block, kind: Kind) -> bool {
    !embeds(block, kind).is_empty() || !crate::queries(block, kind).is_empty()
}

/// In order.
pub fn embeds(block: &Block, kind: Kind) -> Vec<Embed> {
    let text = block.text();
    if text.len() > crate::paint::LONGEST || !text.contains("{{") {
        return Vec::new();
    }
    let mut embeds = Vec::new();
    walk(&parts_of(block, kind), &mut |met| {
        let Met::Words(Inline::Macro { name, args, span: Some(span) }) = met else { return };
        embeds.extend(embedded(name, args).map(|source| Embed { part: own(*span), source }));
    });
    embeds.retain(|e| text.get(e.part.clone()).is_some());
    embeds
}

impl Slot {
    /// The block is a query, an embed, a grid or a highlight: something that counts only as a block of its own.
    pub fn is_whole_block(block: &Block, kind: Kind) -> bool {
        let said = crate::meaning(block, kind);
        let is_marked = ["tine.view", "ls-type", "hl-page", "hl-type"]
            .iter()
            .any(|name| said.property(&PropertyName::of(name)).is_some());
        is_marked || !crate::queries(block, kind).is_empty() || !embeds(block, kind).is_empty()
    }
}

pub(crate) fn picture(inline: &Inline, kind: Kind) -> Option<Slot> {
    let Inline::Link { url, label, image, metadata, span: Some(span), .. } = inline else { return None };
    let (Url::Search { v } | Url::File { v } | Url::PageRef { v }) = url else { return None };
    let name: String = label.iter().map(plain).collect();
    // Org has no sign for a picture: a link to one that has no words of its own is one
    let is_bare = kind == Kind::Org && (name.is_empty() || name == *v);
    let address = if kind == Kind::Org { v.strip_prefix("file:").unwrap_or(v) } else { v };
    let (file, media) = asset(address)?;
    if media != "image" && (*image || kind == Kind::Org) {
        let part = own(*span);
        let video = media == "video";
        let what = SlotKind::Media { file, video, size: Size::of(metadata), grip: video };
        return Some(Slot { from: part.start, to: part.end, what });
    }
    if media != "image" || !(*image || is_bare) {
        return None;
    }
    let part = own(*span);
    let name = if is_bare { String::new() } else { name };
    let drawing = drawing_kind(&file);
    Some(Slot {
        from: part.start,
        to: part.end,
        what: SlotKind::Picture { file, name, size: Size::of(metadata), drawing },
    })
}

/// The size of the picture whose link, with all that belongs to it, is this part of the text: this many hundredths of the room
/// that its row has, or its own. Whatever else stands there stays. Nothing: it is so already. `None`: that part is no picture.
pub fn resized(block: &Block, kind: Kind, part: &Range<usize>, width: Option<u32>) -> Option<Vec<Patch>> {
    let size = width.map_or(Size::Own, Size::Part);
    let (_, now, metadata) = picture_at(block, kind, part)?;
    if now == size {
        return Some(vec![]);
    }
    let place = part.end - metadata.len()..part.end;
    let width = width.map(|part| format!(":width \"{part}%\""));
    let others = if metadata.is_empty() { Some(String::new()) } else { edn::with(&metadata, "width", None) };
    let others = others.and_then(|map| if map.is_empty() { Some(map) } else { edn::with(&map, "height", None) });
    let Some(others) = others else {
        // it can't be read, so it says no size, and stays
        let new = width.map(|width| Patch { part: place.start..place.start, text: format!("{{{width}}}") });
        return Some(new.into_iter().collect());
    };
    let others = others.trim_matches(['{', '}', ' ', ',']);
    let entries: Vec<&str> = width.as_deref().into_iter().chain(Some(others).filter(|all| !all.is_empty())).collect();
    let map = if entries.is_empty() { String::new() } else { format!("{{{}}}", entries.join(", ")) };
    Some(vec![Patch { part: place, text: map }])
}

/// The picture goes out of the text: with one of two blanks around it, and with its line if that was its own. `None`: that part
/// is no picture, or of another file.
pub fn without_picture(block: &Block, kind: Kind, part: &Range<usize>, file: &str) -> Option<Patch> {
    picture_at(block, kind, part).filter(|picture| picture.0 == file)?;
    let (before, after) = (&block.text()[..part.start], &block.text()[part.end..]);
    let begins = before.is_empty() || before.ends_with('\n');
    let ends = after.is_empty() || after.starts_with('\n');
    let (more_before, more_after) = match () {
        () if begins && ends => (before.ends_with('\n'), before.is_empty() && !after.is_empty()),
        () => (before.ends_with(' ') && (ends || after.starts_with(' ')), begins && after.starts_with(' ')),
    };
    Some(Patch { part: part.start - usize::from(more_before)..part.end + usize::from(more_after), text: String::new() })
}

/// Its file, its size, and what is written behind its link.
fn picture_at(block: &Block, kind: Kind, part: &Range<usize>) -> Option<(String, Size, String)> {
    let mut found = None;
    walk(&parts_of(block, kind), &mut |met| {
        if let Met::Words(inline @ Inline::Link { metadata, .. }) = met
            && let Some(Slot {
                from,
                to,
                what: SlotKind::Picture { file, size, .. } | SlotKind::Media { file, size, grip: true, .. },
            }) = picture(inline, kind)
            && (from..to) == *part
        {
            found = Some((file, size, metadata.clone()));
        }
    });
    found
}

fn plain(inline: &Inline) -> &str {
    if let Inline::Plain { text, .. } = inline { text } else { "" }
}

/// Read from the graph's folder, dots and slashes at the front dropped (chapter 03). A `%` that is no sign is itself.
pub(crate) fn picture_in_graph(address: &str) -> Option<String> {
    asset(address).filter(|(_, kind)| *kind == "image").map(|(file, _)| file)
}

pub(crate) fn asset(address: &str) -> Option<(String, &'static str)> {
    let (file, _) = unescape(address.trim_start_matches(['.', '/']));
    let (kind, _) = file_type(&file)?.split_once('/')?;
    matches!(kind, "image" | "audio" | "video").then_some((file, kind))
}
