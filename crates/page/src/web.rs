//! What is pasted from a web page, as an outline: words and their form, nothing that could run (chapter 02).
use crate::format::link_signs;
use crate::look::Look;
use crate::write::emit_text;
use crate::{Kind, PropertyName, is_address, set_property};
use rules::{Block, BlockId, Stamp};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A part of a web page, as the window has read it; what is none of these is its words alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Web {
    Text(String),
    Part {
        form: WebForm,
        /// Where a link leads or a picture lies; the language of code.
        about: String,
        inside: Vec<Web>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum WebForm {
    Paragraph,
    /// A new line.
    Break,
    Heading(u8),
    List,
    Numbered,
    Point,
    Quote,
    Table,
    Row,
    Cell,
    /// Its lines and blanks count.
    CodeBlock,
    Code,
    Bold,
    Italic,
    Strike,
    Highlight,
    Link,
    /// Inside: what is said in its place.
    Picture,
}
use WebForm::{
    Bold, Break, Cell, Code, CodeBlock, Heading, Highlight, Italic, Link, List, Numbered, Paragraph, Picture, Point,
    Quote, Row, Strike, Table,
};

impl WebForm {
    fn is_within_words(self) -> bool {
        matches!(self, Break | Code | Bold | Italic | Strike | Highlight | Link | Picture)
    }
}

/// The outline as a text for a page of this kind. `None`: nothing in it has a form, so the plain text says all.
pub fn from_web(parts: &[Web], kind: Kind) -> Option<String> {
    if !parts.iter().any(has_form) {
        return None;
    }
    let mut taken = Taken { kind, blocks: Vec::new(), headings: Vec::new() };
    taken.all(parts, 0);
    let mut blocks = taken.blocks;
    if let [only] = &mut blocks[..]
        && only.form == Paragraph
    {
        return Some(std::mem::take(&mut only.text));
    }
    let of = |depth, text| Block::new(NOBODY, depth, text, NOBODY.0);
    let row: Vec<Block> =
        std::iter::once(of(0, String::new())).chain(blocks.into_iter().map(|b| of(b.depth, b.text))).collect();
    let mut text = String::new();
    emit_text(&mut text, row.iter(), &Look::new(kind));
    Some(text.trim_end_matches('\n').to_owned()).filter(|t| !t.is_empty())
}

const NOBODY: BlockId = BlockId(Stamp::new(0, 0));

fn has_form(part: &Web) -> bool {
    match part {
        Web::Text(_) => false,
        Web::Part { form: Paragraph | Break, inside, .. } => inside.iter().any(has_form),
        Web::Part { .. } => true,
    }
}

struct Taken {
    kind: Kind,
    blocks: Vec<New>,
    /// The sizes of the headings under which one is.
    headings: Vec<u8>,
}

struct New {
    depth: u16,
    text: String,
    form: WebForm,
}

fn with_property(text: &str, kind: Kind, name: &PropertyName, value: &str) -> String {
    let block = Block::new(NOBODY, 0, text.to_owned(), NOBODY.0);
    let mut text = text.to_owned();
    for patch in set_property(&block, kind, name, Some(value)) {
        text.replace_range(patch.part, &patch.text);
    }
    text
}

impl Taken {
    /// `depth`: without the headings.
    fn all(&mut self, parts: &[Web], depth: u16) {
        let mut rest = parts;
        while let Some(first) = rest.first() {
            let is_word =
                |p: &Web| matches!(p, Web::Text(_)) || matches!(p, Web::Part { form, .. } if form.is_within_words());
            let words = rest.iter().take_while(|p| is_word(p)).count();
            if words > 0 {
                self.add(depth, words_of(&rest[..words], self.kind), Paragraph);
                rest = &rest[words..];
                continue;
            }
            if let Web::Part { form, about, inside } = first {
                self.part(*form, about, inside, depth);
            }
            rest = &rest[1..];
        }
    }

    fn part(&mut self, form: WebForm, about: &str, inside: &[Web], depth: u16) {
        match form {
            Heading(size) => {
                let words = words_of(inside, self.kind).replace('\n', " ");
                if !words.is_empty() {
                    self.headings.retain(|above| *above < size);
                    let text = if self.kind == Kind::Org {
                        with_property(&words, self.kind, &PropertyName::HEADING, &size.to_string())
                    } else {
                        "#".repeat(size.into()) + " " + &words
                    };
                    self.add(depth, text, form);
                    self.headings.push(size);
                }
            }
            List | Numbered => self.list(form, inside, depth),
            CodeBlock => {
                let code = plain(inside);
                self.add(depth, code_block(code.trim_matches('\n'), about, self.kind), form);
            }
            Quote => {
                let mut quoted = Taken { kind: self.kind, blocks: Vec::new(), headings: Vec::new() };
                quoted.all(inside, 0);
                let of = |b: New| if b.form == Point { format!("- {}", b.text) } else { b.text };
                let texts: Vec<String> = quoted.blocks.into_iter().map(of).collect();
                self.add(depth, quote(&texts.join("\n\n"), self.kind), form);
            }
            Table => match table(inside, self.kind) {
                Some(text) => self.add(depth, text, form),
                None => self.all(inside, depth), // it only arranges the page
            },
            _ => self.all(inside, depth),
        }
    }

    fn list(&mut self, list: WebForm, inside: &[Web], depth: u16) {
        let mut has_point = false;
        for part in inside {
            match part {
                Web::Part { form: Point, inside, .. } => {
                    self.point(list, inside, depth);
                    has_point = true;
                }
                // some programs put the list under a point beside it
                Web::Part { form: form @ (List | Numbered), inside, .. } => {
                    self.list(*form, inside, depth + u16::from(has_point));
                }
                other => self.all(std::slice::from_ref(other), depth),
            }
        }
    }

    /// The first words in it are the block, the rest stands under it.
    fn point(&mut self, list: WebForm, inside: &[Web], depth: u16) {
        let at = self.blocks.len();
        self.blocks.push(New { depth: self.depth(depth), text: String::new(), form: Point });
        let headings = std::mem::take(&mut self.headings);
        let under = self.blocks[at].depth + 1;
        self.all(inside, under);
        self.headings = headings;
        if self.blocks.get(at + 1).is_some_and(|b| b.form != Point) {
            let first = self.blocks.remove(at + 1);
            self.blocks[at].text = first.text;
            if let Heading(_) = first.form {
                for block in self.blocks[at + 1..].iter_mut().filter(|b| b.depth > under) {
                    block.depth -= 1; // it has moved up, and takes with it what stands under it
                }
            }
        } else if self.blocks.len() == at + 1 {
            self.blocks.pop(); // an empty point
            return;
        }
        if list == Numbered {
            let text = &mut self.blocks[at].text;
            *text = with_property(text, self.kind, &PropertyName::NUMBERED, "number");
        }
    }

    fn depth(&self, depth: u16) -> u16 {
        depth + self.headings.len() as u16
    }

    fn add(&mut self, depth: u16, text: String, form: WebForm) {
        if !text.is_empty() {
            self.blocks.push(New { depth: self.depth(depth), text, form });
        }
    }
}

/// The words with their form, blanks as a browser shows them.
fn words_of(parts: &[Web], kind: Kind) -> String {
    let mut words = String::new();
    add_words(&mut words, parts, kind, &[]);
    let lines: Vec<&str> = words.split('\n').map(str::trim).collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

fn add_words(out: &mut String, parts: &[Web], kind: Kind, within: &[WebForm]) {
    for part in parts {
        match part {
            Web::Text(text) => {
                for c in text.chars().filter(|c| !matches!(c, '\u{200b}' | '\u{feff}')) {
                    if !c.is_whitespace() {
                        out.push(c);
                    } else if !out.ends_with([' ', '\n']) {
                        out.push(' ');
                    }
                }
            }
            Web::Part { form: Break, .. } => out.push('\n'),
            Web::Part { form: Code, inside, .. } => {
                let code = plain(inside).replace('\n', " ");
                let sign = match kind {
                    Kind::Org => "~",
                    Kind::Markdown if code.contains('`') => "``",
                    Kind::Markdown => "`",
                };
                between(out, &code, sign, sign);
            }
            Web::Part { form, about, inside } => {
                let mut words = String::new();
                add_words(&mut words, inside, kind, &[within, &[*form]].concat());
                let sign = match (form, kind) {
                    (form, _) if within.contains(form) => "",
                    (Bold, Kind::Markdown) => "**",
                    (Bold, Kind::Org) | (Italic, Kind::Markdown) => "*",
                    (Italic, Kind::Org) => "/",
                    (Strike, Kind::Markdown) => "~~",
                    (Strike, Kind::Org) => "+",
                    (Highlight, Kind::Markdown) => "==",
                    (Highlight, Kind::Org) => "^^",
                    (Link | Picture, _) => {
                        add_link(out, &words, about.trim(), *form == Picture, kind);
                        continue;
                    }
                    _ => "",
                };
                between(out, &words, sign, sign);
            }
        }
    }
}

/// Signs stand close to the words, and end in the line in which they begin.
fn between(out: &mut String, words: &str, before: &str, behind: &str) {
    for (i, line) in words.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let core = line.trim();
        if line.starts_with(char::is_whitespace) && !out.ends_with([' ', '\n']) {
            out.push(' ');
        }
        if !core.is_empty() {
            out.extend([before, core, behind]);
            if line.ends_with(char::is_whitespace) {
                out.push(' ');
            }
        }
    }
}

/// A link to anything but an address in the web stays as its words: nothing that is pasted may run.
fn add_link(out: &mut String, words: &str, to: &str, is_picture: bool, kind: Kind) {
    let is_of_web =
        ["http://", "https://", "mailto:"].iter().any(|s| to.get(..s.len()).is_some_and(|t| t.eq_ignore_ascii_case(s)));
    let Some((before, behind)) = (is_of_web && is_address(to)).then(|| link_signs(kind, to)) else {
        return between(out, words, "", "");
    };
    let said = words.trim();
    match (is_picture, kind) {
        (true, Kind::Markdown) => between(out, &format!("![{}{behind}", said.replace('\n', " ")), "", ""),
        (true, Kind::Org) => between(out, &format!("[[{to}]]"), "", ""),
        (false, _) if said.is_empty() => between(out, words, "", ""),
        (false, _) if said == to => between(out, words, "", ""),
        // a picture that is a link: a link in a link is none in Org
        (false, Kind::Org) if said.contains("]]") => between(out, words, "", ""),
        (false, _) => between(out, words, &before, &behind),
    }
}

/// Every letter as it is.
fn plain(parts: &[Web]) -> String {
    let mut text = String::new();
    for part in parts {
        match part {
            Web::Text(words) => text.push_str(words),
            Web::Part { form: Break, .. } => text.push('\n'),
            Web::Part { form, inside, .. } => {
                if !form.is_within_words() && !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&plain(inside));
            }
        }
    }
    text
}

fn code_block(code: &str, language: &str, kind: Kind) -> String {
    if code.trim().is_empty() {
        return String::new();
    }
    let language: String = language.chars().take_while(|c| c.is_alphanumeric() || "+-#_.".contains(*c)).collect();
    if kind == Kind::Org {
        return format!("#+BEGIN_SRC {language}\n{code}\n#+END_SRC").replacen(
            " \n",
            "\n",
            usize::from(language.is_empty()),
        );
    }
    let mut fence = "```".to_owned();
    while code.contains(&fence) {
        fence.push('`');
    }
    format!("{fence}{language}\n{code}\n{fence}")
}

fn quote(text: &str, kind: Kind) -> String {
    if text.is_empty() {
        return String::new();
    }
    if kind == Kind::Org {
        return format!("#+BEGIN_QUOTE\n{text}\n#+END_QUOTE");
    }
    let lines: Vec<String> =
        text.split('\n').map(|l| if l.is_empty() { ">".to_owned() } else { format!("> {l}") }).collect();
    lines.join("\n")
}

/// `None`: it is no table of words.
fn table(inside: &[Web], kind: Kind) -> Option<String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    if !add_rows(&mut rows, inside, kind) {
        return None;
    }
    let width = rows.iter().map(Vec::len).max().filter(|w| *w > 1)?;
    let line = |cells: &[String]| {
        let cells: Vec<&str> = (0..width).map(|i| cells.get(i).map_or("", String::as_str)).collect();
        format!("| {} |", cells.join(" | "))
    };
    let mut lines: Vec<String> = rows.iter().map(|cells| line(cells)).collect();
    let rule = if kind == Kind::Org {
        format!("|{}|", vec!["---"; width].join("+"))
    } else {
        line(&vec!["---".to_owned(); width])
    };
    lines.insert(1, rule);
    Some(lines.join("\n"))
}

/// False: a cell has more in it than words.
fn add_rows(rows: &mut Vec<Vec<String>>, parts: &[Web], kind: Kind) -> bool {
    parts.iter().all(|part| match part {
        Web::Part { form: Row, inside, .. } => {
            rows.push(Vec::new());
            add_rows(rows, inside, kind)
        }
        Web::Part { form: Cell, inside, .. } => {
            let mut words = Vec::new();
            let is_plain = add_cell(&mut words, inside, kind);
            let cell =
                words.join(" ").replace('\n', " ").replace('|', if kind == Kind::Org { "\\vert{}" } else { "\\|" });
            if let Some(row) = rows.last_mut() {
                row.push(cell);
            }
            is_plain
        }
        Web::Part { form: Paragraph, inside, .. } => add_rows(rows, inside, kind),
        Web::Part { .. } => false,
        Web::Text(text) => text.trim().is_empty(),
    })
}

fn add_cell(words: &mut Vec<String>, parts: &[Web], kind: Kind) -> bool {
    let mut row = Vec::new();
    for part in parts {
        match part {
            Web::Part { form: Paragraph, inside, .. } => {
                words.push(words_of(&row, kind));
                row.clear();
                if !add_cell(words, inside, kind) {
                    return false;
                }
            }
            Web::Part { form, .. } if !form.is_within_words() => return false,
            other => row.push(other.clone()),
        }
    }
    words.push(words_of(&row, kind));
    words.retain(|w| !w.is_empty());
    true
}
