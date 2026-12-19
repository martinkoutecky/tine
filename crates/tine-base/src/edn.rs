//! The bounded EDN reader and writer shared by config, queries and PDF sidecars.
//! The reader produces effective values with authored UTF-8 spans. Unknown or
//! unsupported EDN refuses the form. Reading does no I/O or graph work.

use std::collections::HashSet;
use std::fmt::Write as _;
mod equality;
use equality::FormKey;
mod javascript;

#[cfg(feature = "test-faults")]
mod observation;
#[cfg(feature = "test-faults")]
pub use observation::observe;

// A sidecar is user-controlled input opened by the native process. These limits
// are intentionally far above any realistic highlight file, but keep malformed
// or hostile EDN from consuming unbounded native memory or stack.
pub const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;
const MAX_DEPTH: usize = 128;
const MAX_NODES: usize = 1_000_000;
const MAX_COLLECTION_ITEMS: usize = 250_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Edn {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    /// A string containing an unpaired UTF-16 surrogate.
    Utf16(Vec<u16>),
    Keyword(String), // without the leading ':'
    /// A symbol, or an opaque token belonging to an existing adapter.
    Symbol(String),
    Vec(Vec<Edn>),
    /// `#{...}`: kept in source order (EDN sets are unordered).
    Set(Vec<Edn>),
    List(Vec<Edn>),
    Map(Vec<(Edn, Edn)>),
    Tagged(String, Box<Edn>),
}

impl Edn {
    pub fn symbol(&self) -> Option<&str> {
        match self {
            Self::Symbol(name) => Some(name),
            _ => None,
        }
    }

    pub fn keyword(&self) -> Option<&str> {
        match self {
            Self::Keyword(name) => Some(name),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Str(value) => Some(value),
            _ => None,
        }
    }

    pub fn exact_integer(&self) -> Option<i64> {
        let number = self.as_f64()?;
        let integer = number as i64;
        (number == integer as f64 && number < -(i64::MIN as f64)).then_some(integer)
    }

    fn string_units(&self) -> Vec<u16> {
        match self {
            Self::Str(text) => text.encode_utf16().collect(),
            Self::Utf16(units) => units.clone(),
            _ => unreachable!("string value"),
        }
    }

    /// Look up a keyword key in a map.
    pub fn get(&self, key: &str) -> Option<&Edn> {
        if let Edn::Map(pairs) = self {
            for (k, v) in pairs {
                if matches!(k, Edn::Keyword(s) if s == key) {
                    return Some(v);
                }
            }
        }
        None
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            // A bare symbol read as its text before symbols were modelled;
            // readers keep that answer.
            Edn::Str(s) | Edn::Symbol(s) => Some(s),
            Edn::Tagged(_, value) => value.as_str(),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Edn::Int(i) => Some(*i),
            Edn::Float(f) => Some(*f as i64),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Edn::Float(f) => Some(*f),
            Edn::Int(i) => Some(*i as f64),
            _ => None,
        }
    }
    pub fn as_vec(&self) -> Option<&[Edn]> {
        match self {
            Edn::Vec(v) | Edn::List(v) => Some(v),
            _ => None,
        }
    }
}

/// A value and its authored byte spans. The public serialization is the
/// existing query editor's span tree; scalar values stay inside the core.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Form {
    pub span: std::ops::Range<usize>,
    pub kind: Kind,
    pub children: Vec<Form>,
    #[serde(skip)]
    authored_start: usize,
    #[serde(skip)]
    pub leaf: Option<Edn>,
    #[serde(skip)]
    pub protected_trivia: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Map,
    Vector,
    List,
    Set,
    String,
    Atom,
    Tagged,
}

impl Form {
    /// The source range of the form, including any attached metadata.
    pub fn authored_span(&self) -> std::ops::Range<usize> {
        self.authored_start..self.span.end
    }

    pub(crate) fn is_symbol(&self) -> bool {
        matches!(&self.leaf, Some(Edn::Symbol(raw))
            if self.kind == Kind::Atom
                && !starts_numeric(raw)
                && !raw.starts_with(['\\', '#', '[']))
    }

    pub fn symbol(&self) -> Option<&str> {
        self.is_symbol()
            .then(|| self.leaf.as_ref().unwrap().as_str().unwrap())
    }

    pub fn keyword(&self) -> Option<&str> {
        match self.leaf.as_ref()? {
            Edn::Keyword(key) => Some(key),
            _ => None,
        }
    }

    fn tag(&self) -> Option<&str> {
        if self.kind == Kind::Tagged {
            self.leaf.as_ref()?.as_str()
        } else {
            None
        }
    }

    fn sequence(&self) -> Option<&[Form]> {
        match self.kind {
            Kind::Vector | Kind::List => Some(&self.children),
            Kind::Tagged if self.tag() == Some("queue") => Some(&self.children[0].children),
            _ => None,
        }
    }

    pub fn value(&self) -> Edn {
        self.value_with_tags(true)
    }

    pub fn value_with_tags(&self, decode_js: bool) -> Edn {
        let children = || {
            self.children
                .iter()
                .map(|form| form.value_with_tags(decode_js))
                .collect()
        };
        match self.kind {
            Kind::Map => Edn::Map(
                self.children
                    .chunks_exact(2)
                    .map(|pair| {
                        (
                            pair[0].value_with_tags(decode_js),
                            pair[1].value_with_tags(decode_js),
                        )
                    })
                    .collect(),
            ),
            Kind::Vector => Edn::Vec(children()),
            Kind::List => Edn::List(children()),
            Kind::Set => Edn::Set(children()),
            Kind::Tagged => {
                let tag = self.tag().unwrap();
                let mut value = self.children[0].value_with_tags(decode_js);
                if decode_js {
                    value = match (tag, value) {
                        ("js", Edn::Map(pairs)) => Edn::Map(javascript::properties(pairs)),
                        ("uuid", value) => {
                            let units = equality::lowercase_units(&value);
                            String::from_utf16(&units).map_or_else(|_| Edn::Utf16(units), Edn::Str)
                        }
                        (_, value) => value,
                    };
                }
                Edn::Tagged(tag.into(), Box::new(value))
            }
            Kind::String | Kind::Atom => self.leaf.clone().unwrap(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Edn,
    Query,
    // Refusal diagnostics can identify an explicitly authored option around
    // a nonsupported Clojure form without accepting it as a query value.
    QuerySyntax,
    // A simple-query macro can have Logseq [[page references]] and DSL tokens.
    // This mode locates the trailing map; the DSL parser validates the query.
    Macro,
    // Image braces admit unquoted CSS lengths and repeated top-level keys.
    ImageMetadata,
    // The span-only JS string-codec adapter uses UTF-8 strings.
    SpanCodec,
    // Existing PDF files and edits preserve CR-only comment lines and opaque
    // sidecar data. This dialect never supplies query or publication values.
    PdfSidecar,
    // Local config reading (EDN model R4b), for the whole input: a form upstream reads
    // to its end and refuses has that extent, so a completed discard of it stays trivia
    // and a root entry with it is skipped; reading stops where a form has none. Strict
    // framings refuse the whole input instead.
    Config,
    // Settings can repair a missing final value in a closed map.
    ConfigEdit,
}

pub const QUERY_BYTES: usize = 1024 * 1024;

pub fn js_whitespace(c: char) -> bool {
    c == '\u{feff}' || (c != '\u{0085}' && c.is_whitespace())
}

pub fn parse(input: &str) -> Option<Edn> {
    Some(first_form(input)?.map_or(Edn::Nil, |form| form.value()))
}

pub fn first_form(input: &str) -> Option<Option<Form>> {
    let mut reader = Reader::new(input, MAX_INPUT_BYTES, Mode::Edn)?;
    reader.trivia(0)?;
    if reader.byte().is_none() {
        return Some(None);
    }
    reader.form(0).map(Some)
}

pub fn read_config_edit(input: &str) -> Option<Option<Form>> {
    let mut reader = Reader::new(input, MAX_INPUT_BYTES, Mode::ConfigEdit)?;
    reader.trivia(0)?;
    if reader.byte().is_none() {
        return Some(None);
    }
    reader.one().filter(|form| form.kind == Kind::Map).map(Some)
}

pub fn parse_strict(input: &str) -> Option<Edn> {
    read(input, MAX_INPUT_BYTES, Mode::Edn).map(|form| form.value())
}

/// A single quoted string for the existing UTF-8 codec.
pub fn read_string(input: &str) -> Option<String> {
    let form = read(input, MAX_INPUT_BYTES, Mode::SpanCodec)?;
    match (form.kind, form.leaf) {
        (Kind::String, Some(Edn::Str(text))) => Some(text),
        _ => None,
    }
}

pub fn read(input: &str, limit: usize, mode: Mode) -> Option<Form> {
    Reader::new(input, limit, mode)?.one()
}

/// Authored spans for Logseq image metadata, including its bare CSS lengths.
/// The renderer selects sizes from the returned pairs in authored order.
pub fn read_image_metadata(input: &str) -> Option<Form> {
    read(input, QUERY_BYTES, Mode::ImageMetadata)
}

/// A BEGIN_QUERY read retains the duplicate root key for its refusal message.
pub fn read_query_map(input: &str) -> Result<Form, Option<&str>> {
    #[cfg(any(test, feature = "test-faults"))]
    STREAM_READS.with(|count| count.set(count.get() + 1));
    let mut reader = Reader::new(input, QUERY_BYTES, Mode::Query).ok_or(None)?;
    reader.one().ok_or(reader.duplicate_root_key)
}

pub fn forms(input: &str, mode: Mode, date_token: &dyn Fn(&str) -> bool) -> Option<Vec<Form>> {
    read_forms(input, mode, false, date_token)
}

pub fn query_macro_forms(input: &str, date_token: &dyn Fn(&str) -> bool) -> Option<Vec<Form>> {
    read_forms(input, Mode::Query, true, date_token)
}

fn read_forms(
    input: &str,
    mode: Mode,
    macro_head: bool,
    date_token: &dyn Fn(&str) -> bool,
) -> Option<Vec<Form>> {
    #[cfg(any(test, feature = "test-faults"))]
    STREAM_READS.with(|count| count.set(count.get() + 1));
    let mut reader = Reader::new(input, QUERY_BYTES, mode)?;
    reader.date_token = date_token;
    let mut forms = Vec::new();
    loop {
        reader.trivia(0)?;
        if reader.i == input.len() {
            return Some(forms);
        }
        if macro_head && forms.is_empty() {
            let rest = &input[reader.i..];
            // Advanced macro bodies are map or vector EDN. The simple DSL
            // also accepts bare [[page]] references and opaque forms.
            if !rest.starts_with(['{', '^'])
                && !rest.starts_with("#:")
                && !rest.starts_with("#^")
                && (!rest.starts_with('[') || rest.starts_with("[["))
            {
                reader.mode = Mode::Macro;
            }
        }
        forms.push(reader.form(0)?);
    }
}

#[cfg(any(test, feature = "test-faults"))]
thread_local! {
    pub static STREAM_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub type ConfigEntry = (Form, Option<Form>);

enum ConfigRoot<'a> {
    Ignore,
    Recover(&'a mut Vec<ConfigEntry>),
}

/// The role of an operand in its enclosing form, for [`Reader::operand`].
#[derive(Clone, Copy)]
enum Operand {
    /// A key or value of a local config root entry.
    Entry,
    /// A collection element, metadata or a tag, which more input follows.
    Inner,
    /// The form a `#_` drops.
    Discarded,
}

#[derive(Clone, Copy)]
pub struct UnreadableExclusion;

/// Recover local config entries within the reader bounds (EDN model R4b). After any
/// refusal or stop, the config excludes pages as read only when no `hidden` keyword
/// is unaccounted for; otherwise it is an unreadable exclusion.
pub fn config_entries(input: &str) -> Result<Vec<ConfigEntry>, UnreadableExclusion> {
    let mut reader =
        Reader::new(input, MAX_INPUT_BYTES, Mode::Config).ok_or(UnreadableExclusion)?;
    let mut entries = Vec::new();
    let read = reader.trivia(0).and_then(|()| {
        // Input that is only trivia reads as upstream's nil (R4a).
        if reader.byte().is_some() {
            reader.form_with_config_root(0, ConfigRoot::Recover(&mut entries))?;
            reader.trivia(0)?;
        }
        // A suffix is input that upstream's first-form read never reaches.
        reader.byte().is_none().then_some(())
    });
    if (read.is_none() || reader.refused) && unaccounted_exclusion(input, &entries) {
        return Err(UnreadableExclusion);
    }
    Ok(entries)
}

/// The exposure rule of EDN model R4b, the only answer to whether a damaged config
/// excludes pages as read: every `hidden` keyword occurrence must be the key of exactly
/// one admitted root entry with an admitted value. Entries and occurrences are both in
/// source order, so one merge pass checks them.
fn unaccounted_exclusion(input: &str, entries: &[ConfigEntry]) -> bool {
    let mut keys = entries
        .iter()
        .filter(|(_, value)| value.is_some())
        .map(|(key, _)| &key.span)
        .peekable();
    exclusion_occurrences(input).any(|occurrence| {
        while keys.next_if(|key| key.start < occurrence.start).is_some() {}
        keys.next_if(|key| **key == occurrence).is_none()
    })
}

#[cfg(test)]
thread_local! {
    pub(crate) static EXCLUSION_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The positions the occurrence scan has examined.
    pub(crate) static EXCLUSION_SCAN_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The byte spans of every keyword spelling named `hidden` (`:hidden`, `:_/hidden`,
/// `:ns/hidden`, also inside a longer token) in plain text. This is R4b's occurrence
/// scan: it lexes the whole input from byte 0 with its own total rules and never
/// resumes from a reader's cursor. One lazy forward pass that allocates nothing: the
/// caller stops it at the first occurrence it cannot account for.
pub(crate) fn exclusion_occurrences(
    input: &str,
) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    #[cfg(test)]
    EXCLUSION_SCANS.with(|count| count.set(count.get() + 1));
    let s = input.as_bytes();
    let line_end = move |at: usize| memchr::memchr(b'\n', &s[at..]).map_or(s.len(), |end| at + end);
    // An unterminated string makes the rest of the input plain text.
    let mut lexical = true;
    let mut i = 0;
    // The unchecked positions of the current colon run, and where its spellings end.
    let (mut run, mut run_end) = (0..0, 0);
    std::iter::from_fn(move || loop {
        // Each colon in the run begins a keyword spelling that ends where the run does.
        if let Some(at) = run.find(|&at| {
            let name = &s[at + 1..run_end];
            s[at] == b':' && (name == b"hidden" || name.ends_with(b"/hidden"))
        }) {
            return Some(at..run_end);
        }
        // Plain text up to the next colon run, in a loop of its own so ordinary bytes
        // cost what they cost before the scan was lazy.
        loop {
            if i >= s.len() {
                return None;
            }
            #[cfg(test)]
            EXCLUSION_SCAN_STEPS.with(|count| count.set(count.get() + 1));
            match s[i] {
                b'"' if lexical => {
                    let mut j = i + 1;
                    while j < s.len() && s[j] != b'"' {
                        j += if s[j] == b'\\' { 2 } else { 1 };
                    }
                    lexical = j < s.len();
                    i = if lexical { j + 1 } else { i + 1 };
                }
                b';' if lexical => i = line_end(i),
                // `#!` inside a symbol such as `x#!` is not a comment. Treating any other
                // spelling as plain text only finds more occurrences.
                b'#' if lexical
                    && s.get(i + 1) == Some(&b'!')
                    && (i == 0
                        || s[i - 1].is_ascii_whitespace()
                        || b",()[]{}\"^".contains(&s[i - 1])) =>
                {
                    i = line_end(i)
                }
                b'\\' if lexical => {
                    i += 1;
                    if let Some(c) = input[i..].chars().next() {
                        i += c.len_utf8();
                        if !(macro_terminator(c, false) || invalid_constituent(c)) {
                            i = token_end(input, i);
                        }
                    }
                }
                b':' => {
                    run_end = token_end(input, i + 1);
                    run = i..run_end;
                    i = run_end;
                    break;
                }
                _ => i += 1,
            }
        }
    })
}

/// The end of upstream's token scan: a token terminator or a non-constituent.
fn token_end(input: &str, from: usize) -> usize {
    input[from..]
        .find(|c| macro_terminator(c, false) || invalid_constituent(c))
        .map_or(input.len(), |end| from + end)
}

pub fn map_entries(form: Form) -> Option<Vec<ConfigEntry>> {
    if form.kind != Kind::Map {
        return None;
    }
    let mut children = form.children.into_iter();
    Some(std::iter::from_fn(|| Some((children.next()?, children.next()))).collect())
}

/// Decode the effective exclusion, preserving the existing vector bounds.
pub fn config_exclusions(entries: &[ConfigEntry]) -> Result<Vec<String>, UnreadableExclusion> {
    let Some((_, value)) = entries
        .iter()
        .find(|(key, _)| key.keyword() == Some("hidden"))
    else {
        return Ok(Vec::new());
    };
    let value = value.as_ref().ok_or(UnreadableExclusion)?;
    if value.kind == Kind::Vector && (value.span.len() > 64 * 1024 || value.children.len() > 256) {
        return Err(UnreadableExclusion);
    }
    Ok(strings_in_vector(Some(value)))
}

pub fn strings_in_vector(form: Option<&Form>) -> Vec<String> {
    form.filter(|form| form.kind == Kind::Vector)
        .map_or_else(Vec::new, |form| {
            form.children
                .iter()
                .filter_map(|item| match &item.leaf {
                    Some(Edn::Str(value)) => Some(value.clone()),
                    _ => None,
                })
                .collect()
        })
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
    src: &'a str,
    nodes: usize,
    trivia_seen: usize,
    mode: Mode,
    discarding: bool,
    // The form being read was refused at a known extent (local config reading only).
    invalid: bool,
    // Local config reading refused something, so the exposure rule applies.
    refused: bool,
    duplicate_root_key: Option<&'a str>,
    hash: std::collections::hash_map::RandomState,
    // Whether a token the number reader refuses is a query date token
    // (`-7d`, `2026-01-05`); consulted only in the query-syntax and macro modes.
    date_token: &'a dyn Fn(&str) -> bool,
}

impl<'a> Reader<'a> {
    fn new(src: &'a str, limit: usize, mode: Mode) -> Option<Self> {
        (src.len() <= limit).then(|| Self {
            s: src.as_bytes(),
            i: 0,
            src,
            nodes: 0,
            trivia_seen: 0,
            mode,
            discarding: false,
            invalid: false,
            refused: false,
            duplicate_root_key: None,
            hash: Default::default(),
            date_token: &|_| false,
        })
    }

    fn byte(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    /// The root map's entries in local reading. Admitted entries come before the point
    /// where reading stops; a refused key drops its entry, a refused value is `None`.
    fn recover_config_map(
        &mut self,
        depth: usize,
        namespace: Option<&str>,
        entries: &mut Vec<ConfigEntry>,
    ) -> Option<()> {
        let closed = self.recover_entries(depth, namespace, entries);
        let mut keys = HashSet::new();
        if !entries
            .iter()
            .all(|(key, _)| keys.insert(FormKey::new(key, &self.hash)))
        {
            // Upstream refuses a map with a duplicate key: no entry of it is admitted.
            entries.clear();
            self.refused = true;
        }
        closed
    }

    fn recover_entries(
        &mut self,
        depth: usize,
        namespace: Option<&str>,
        entries: &mut Vec<ConfigEntry>,
    ) -> Option<()> {
        loop {
            self.trivia(depth + 1)?;
            if self.byte()? == b'}' {
                self.i += 1;
                return Some(());
            }
            let key = self.operand(depth + 1, Operand::Entry)?;
            self.trivia(depth + 1)?;
            let value = if self.byte()? == b'}' {
                // An odd map: upstream reads it to its end, then refuses it.
                self.refused = true;
                None
            } else {
                self.operand(depth + 1, Operand::Entry)?
            };
            entries.extend(key.map(|key| (qualify_key(key, namespace), value)));
        }
    }

    fn one(&mut self) -> Option<Form> {
        let form = self.form(0)?;
        self.trivia(0)?;
        (self.i == self.src.len()).then_some(form)
    }

    /// Upstream reads the current form to its end and then refuses it, so the form
    /// has an extent (EDN model R4b). Strict framings refuse the whole input here;
    /// local config reading marks the form refused and goes on after it.
    fn refuse(&mut self) -> Option<()> {
        (self.mode == Mode::Config).then(|| {
            self.invalid = true;
            self.refused = true;
        })
    }

    /// Where reading resumes after an operand upstream refused: the one answer for
    /// every dispatch (EDN model R4b). A final operand (a tag's object, a metadata
    /// target, the operand of `##`) is read with `form`, so its refusal completes the
    /// enclosing form, which is refused at its own end. An inner operand is followed
    /// by input upstream's throw never reached: the enclosing form has no extent. A
    /// completed discard stays trivia, and a root entry is skipped at its extent.
    fn operand(&mut self, depth: usize, role: Operand) -> Option<Option<Form>> {
        let pending = std::mem::take(&mut self.invalid);
        let form = self.form(depth)?;
        let refused = std::mem::replace(&mut self.invalid, pending);
        match role {
            Operand::Inner if refused => None,
            Operand::Entry if refused => Some(None),
            _ => Some(Some(form)),
        }
    }

    fn trivia(&mut self, depth: usize) -> Option<()> {
        loop {
            if let Some(end) = comment_end(self.src, self.i, self.mode == Mode::PdfSidecar) {
                self.trivia_seen += 1;
                self.i = end;
            } else if self.s[self.i..].starts_with(b"#_") {
                self.trivia_seen += 1;
                self.i += 2;
                let outer = std::mem::replace(&mut self.discarding, true);
                let discarded = self.operand(depth + 1, Operand::Discarded);
                self.discarding = outer;
                discarded?;
            } else {
                match self.src[self.i..].chars().next() {
                    Some(c) if c == ',' || js_whitespace(c) => self.i += c.len_utf8(),
                    _ => return Some(()),
                }
            }
        }
    }

    fn form(&mut self, depth: usize) -> Option<Form> {
        self.form_with_config_root(depth, ConfigRoot::Ignore)
    }

    fn form_with_config_root(&mut self, depth: usize, config_root: ConfigRoot<'_>) -> Option<Form> {
        // Four enclosing forms are outside the advanced query's expression limit.
        let depth_limit = if matches!(self.mode, Mode::Query | Mode::QuerySyntax) {
            MAX_DEPTH + 4
        } else {
            MAX_DEPTH
        };
        if depth >= depth_limit || self.nodes >= MAX_NODES {
            return None;
        }
        self.trivia(depth)?;
        let start = self.i;
        let trivia_before = self.trivia_seen;
        self.nodes += 1;
        let mut children = Vec::new();
        let mut leaf = None;
        let kind = match self.byte()? {
            b'^' | b'#' if self.s[start] == b'^' || self.s[start..].starts_with(b"#^") => {
                if self.mode == Mode::PdfSidecar {
                    return None;
                }
                self.trivia_seen += 1;
                self.i += if self.s[start] == b'^' { 1 } else { 2 };
                let metadata = self.operand(depth + 1, Operand::Inner)??;
                // Upstream refuses other metadata before it reads a target.
                if !(metadata.kind == Kind::Map
                    || matches!(
                        metadata.leaf,
                        Some(Edn::Keyword(_) | Edn::Str(_) | Edn::Utf16(_))
                    )
                    || metadata.is_symbol())
                {
                    return None;
                }
                let mut target = self.form_with_config_root(depth + 1, config_root)?;
                if !(matches!(
                    target.kind,
                    Kind::List | Kind::Vector | Kind::Map | Kind::Set
                ) || target.is_symbol()
                    || target.tag() == Some("queue"))
                {
                    self.refuse()?;
                }
                target.authored_start = start;
                target.protected_trivia = true;
                return Some(target);
            }
            b'[' if self.mode == Mode::Macro && self.s[start..].starts_with(b"[[") => {
                let end = self.src[start + 2..].find("]]")?;
                self.i = start + end + 4;
                leaf = Some(Edn::Symbol(self.src[start..self.i].into()));
                Kind::Atom
            }
            b'{' => {
                self.i += 1;
                children = self.collection(depth, b'}', Kind::Map, None, config_root)?;
                Kind::Map
            }
            b'[' | b'(' => {
                let (kind, close) = match self.byte()? {
                    b'[' => (Kind::Vector, b']'),
                    _ => (Kind::List, b')'),
                };
                self.i += 1;
                children = self.collection(depth, close, kind, None, ConfigRoot::Ignore)?;
                kind
            }
            b'"' => {
                // Upstream throws inside a string it cannot read (`escape-char`).
                leaf = Some(self.string()?);
                Kind::String
            }
            b'\\' => {
                self.i += 1;
                let ch = self.src[self.i..].chars().next()?;
                self.i += ch.len_utf8();
                if !(macro_terminator(ch, false) || invalid_constituent(ch)) {
                    // Upstream's token scanner throws at a non-constituent.
                    if self.token(false, true) {
                        return None;
                    }
                }
                let raw = &self.src[start..self.i];
                leaf = match character(&raw[1..]) {
                    Some(c) if !self.legacy_values() => Some(Edn::Str(c.into())),
                    Some(c) if u32::from(c) <= 0xff || !raw.starts_with(r"\o") => {
                        Some(Edn::Symbol(raw.into()))
                    }
                    _ => {
                        self.refuse()?;
                        None
                    }
                };
                Kind::Atom
            }
            b'#' if self.s[start..].starts_with(b"#{") => {
                self.i += 2;
                children = self.collection(depth, b'}', Kind::Set, None, ConfigRoot::Ignore)?;
                Kind::Set
            }
            b'#' if self.s[start..].starts_with(b"#:") => {
                self.i += 2;
                let namespace_start = self.i;
                let invalid = self.token(false, true);
                let namespace = &self.src[namespace_start..self.i];
                if invalid
                    || !valid_name(namespace)
                    || (namespace.contains('/') && namespace != "/")
                {
                    return None;
                }
                while let Some(c) = self.src[self.i..].chars().next() {
                    if c != ',' && !js_whitespace(c) {
                        break;
                    }
                    self.i += c.len_utf8();
                }
                if self.byte()? != b'{' {
                    return None;
                }
                self.i += 1;
                children = self.collection(depth, b'}', Kind::Map, Some(namespace), config_root)?;
                Kind::Map
            }
            b'#' if matches!(self.mode, Mode::QuerySyntax | Mode::Macro)
                && matches!(self.s.get(start + 1), Some(b'(' | b'\'' | b'"')) =>
            {
                self.i += 1;
                match self.byte()? {
                    b'(' => {
                        self.form(depth + 1)?;
                    }
                    b'\'' => {
                        self.i += 1;
                        if !self.form(depth + 1)?.is_symbol() {
                            return None;
                        }
                    }
                    _ => self.i = string_end(self.src, self.i)?,
                }
                leaf = Some(Edn::Symbol(self.src[start..self.i].into()));
                Kind::Atom
            }
            b'#' if self.s[start..].starts_with(b"##") => {
                self.i += 2;
                let symbol = self.form(depth + 1)?;
                let raw = match symbol.leaf.as_ref().and_then(Edn::as_str) {
                    Some("NaN") if symbol.is_symbol() => Some("##NaN"),
                    Some("Inf") if symbol.is_symbol() => Some("##Inf"),
                    Some("-Inf") if symbol.is_symbol() => Some("##-Inf"),
                    _ => None,
                };
                leaf = match raw {
                    None => {
                        self.refuse()?;
                        None
                    }
                    Some(raw) if self.legacy_values() => Some(Edn::Symbol(raw.into())),
                    Some(raw) => Some(Edn::Float(match raw {
                        "##Inf" => f64::INFINITY,
                        "##-Inf" => f64::NEG_INFINITY,
                        _ => f64::NAN,
                    })),
                };
                Kind::Atom
            }
            b'#' if self.s[start..].starts_with(b"#<") => return None,
            b'#' => {
                // Upstream reads a tag and an object, then refuses a tag that is not
                // a symbol or that has no reader.
                self.i += 1;
                let tag = self.operand(depth + 1, Operand::Inner)??;
                let value = self.form(depth + 1)?;
                let name = tag.symbol().unwrap_or_default().to_owned();
                let supported = tag.is_symbol() && (!self.discarding || self.legacy_values()) && match name.as_str() {
                        "uuid" => value.kind == Kind::String
                            || !self.legacy_values() && matches!(value.leaf, Some(Edn::Str(_))),
                    "inst" => matches!(&value.leaf, Some(Edn::Str(text)) if instant(text).is_some()),
                    "queue" => value.kind == Kind::Vector,
                    "js" => match value.kind {
                        Kind::Vector => true,
                        Kind::Map => value.children.iter().step_by(2).all(|key| {
                            matches!(&key.leaf, Some(Edn::Str(_) | Edn::Utf16(_) | Edn::Keyword(_)))
                                || key.is_symbol()
                                || matches!(&key.leaf, Some(Edn::Symbol(raw)) if raw.starts_with('\\'))
                        }),
                        _ => false,
                    },
                    _ => false,
                };
                if !supported {
                    self.refuse()?;
                }
                children.push(value);
                leaf = Some(Edn::Symbol(name));
                Kind::Tagged
            }
            b')' | b']' | b'}' => return None,
            _ => {
                let keyword = self.byte() == Some(b':');
                self.i += usize::from(keyword);
                let token_start = self.i;
                // `read-keyword` throws on a colon before whitespace or the end of input.
                if keyword
                    && self.src[self.i..]
                        .chars()
                        .next()
                        .is_none_or(|c| c == ',' || js_whitespace(c))
                {
                    return None;
                }
                let numeric = !keyword && starts_numeric(&self.src[start..]);
                // The token scanner throws at a non-constituent; the number scanner reads past
                // it, and query macro splitting keeps an opaque symbol whatever it holds.
                let refusing = !numeric && (keyword || self.mode != Mode::Macro);
                if self.token(numeric, refusing) {
                    return None;
                }
                if self.i == start {
                    return None;
                }
                let token = &self.src[token_start..self.i];
                leaf = match token {
                    _ if keyword
                        && !token.starts_with(':')
                        && valid_name(token)
                        && !token.contains("::") =>
                    {
                        Some(Edn::Keyword(token.into()))
                    }
                    _ if keyword => None,
                    "nil" => Some(Edn::Nil),
                    "true" => Some(Edn::Bool(true)),
                    "false" => Some(Edn::Bool(false)),
                    _ if numeric => number(token)
                        .map(|value| {
                            // Keep the established write-back spelling and
                            // typed settings behavior for suffix literals.
                            if self.legacy_values() && token.ends_with(['N', 'M']) {
                                Edn::Symbol(token.into())
                            } else {
                                value
                            }
                        })
                        .or_else(|| {
                            (self.mode == Mode::ImageMetadata
                                || (matches!(self.mode, Mode::QuerySyntax | Mode::Macro)
                                    && (self.date_token)(token)))
                            .then(|| Edn::Symbol(token.into()))
                        }),
                    _ if valid_name(token) || self.mode == Mode::Macro => {
                        Some(Edn::Symbol(token.into()))
                    }
                    _ => None,
                };
                if leaf.is_none() {
                    self.refuse()?;
                }
                Kind::Atom
            }
        };
        Some(Form {
            span: start..self.i,
            kind,
            children,
            authored_start: start,
            leaf,
            protected_trivia: trivia_before != self.trivia_seen,
        })
    }

    /// Advances over one token. `refusing` is the caller's answer to whether a
    /// non-constituent ends the read (upstream's token scanner throws there): then the
    /// scanner stops at the first one and returns true. Otherwise (numbers, opaque macro
    /// symbols) it does not look for them.
    fn token(&mut self, numeric: bool, refusing: bool) -> bool {
        while let Some(c) = self.src[self.i..].chars().next() {
            if macro_terminator(c, numeric) {
                break;
            }
            if refusing && invalid_constituent(c) {
                return true;
            }
            self.i += c.len_utf8();
        }
        false
    }

    fn legacy_values(&self) -> bool {
        matches!(
            self.mode,
            Mode::PdfSidecar | Mode::ImageMetadata | Mode::SpanCodec
        )
    }

    fn collection(
        &mut self,
        depth: usize,
        close: u8,
        kind: Kind,
        namespace: Option<&str>,
        config_root: ConfigRoot<'_>,
    ) -> Option<Vec<Form>> {
        if let ConfigRoot::Recover(entries) = config_root {
            let recovered = self.recover_config_map(depth, namespace, entries);
            // The root caller gets its entries directly, including missing values.
            return recovered.map(|()| Vec::new());
        }
        let mut children = Vec::new();
        loop {
            self.trivia(depth + 1)?;
            if self.byte()? == close {
                self.i += 1;
                break;
            }
            if children.len() >= MAX_COLLECTION_ITEMS {
                return None;
            }
            let form = self.operand(depth + 1, Operand::Inner)??;
            children.push(if kind == Kind::Map && children.len() % 2 == 0 {
                qualify_key(form, namespace)
            } else {
                form
            });
        }
        let stride = match kind {
            Kind::Map => {
                if children.len() % 2 != 0 && self.mode != Mode::ConfigEdit {
                    self.refuse()?;
                }
                if namespace.is_none() && self.mode == Mode::ImageMetadata && depth == 0 {
                    return Some(children);
                }
                2
            }
            Kind::Set => 1,
            _ => return Some(children),
        };
        let mut seen = HashSet::new();
        if let Some(duplicate) = children
            .iter()
            .step_by(stride)
            .find(|child| !seen.insert(FormKey::new(child, &self.hash)))
        {
            if kind == Kind::Map && depth == 0 {
                self.duplicate_root_key = self.src.get(duplicate.span.clone());
            }
            self.refuse()?;
        }
        Some(children)
    }

    /// Decode a string with the escapes Clojure's `EdnReader.readString`
    /// accepts (`\t \r \n \\ \" \b \f`, `\uXXXX`, octal `\NNN`).
    /// Any other escape is not EDN and fails the parse: a byte-wise guess
    /// used to slice mid-character and panic on `"\é"`.
    fn string(&mut self) -> Option<Edn> {
        self.i += 1; // opening quote
        let first = memchr::memchr2(b'"', b'\\', &self.s[self.i..])?;
        let start = self.i;
        self.i += first;
        if self.byte()? == b'"' {
            self.i += 1;
            return Some(Edn::Str(self.src[start..self.i - 1].into()));
        }
        let mut out: Vec<u16> = self.src[start..self.i].encode_utf16().collect();
        while self.i < self.s.len() {
            let c = self.s[self.i];
            if c == b'\\' {
                self.i += 1;
                let n = *self.s.get(self.i)?;
                self.i += 1;
                out.push(match n {
                    b'n' => u16::from(b'\n'),
                    b't' => u16::from(b'\t'),
                    b'r' => u16::from(b'\r'),
                    b'b' => 8,
                    b'f' => 12,
                    b'"' | b'\\' => u16::from(n),
                    b'u' => self.hex4()?,
                    b'0'..=b'7' => {
                        let mut value = u32::from(n - b'0');
                        for _ in 0..2 {
                            let c = self.src.get(self.i..)?.chars().next()?;
                            if macro_terminator(c, true) {
                                break;
                            }
                            value = value * 8 + c.to_digit(8)?;
                            self.i += 1;
                        }
                        if self.legacy_values() && value > 0o377 {
                            return None;
                        }
                        value as u16
                    }
                    _ => return None,
                });
            } else if c == b'"' {
                self.i += 1;
                return match String::from_utf16(&out) {
                    Ok(text) => Some(Edn::Str(text)),
                    Err(_) if self.legacy_values() => None,
                    Err(_) => Some(Edn::Utf16(out)),
                };
            } else {
                // copy a full UTF-8 char; `self.i` is always on a char boundary
                let ch = self.src.get(self.i..)?.chars().next()?;
                out.extend_from_slice(ch.encode_utf16(&mut [0; 2]));
                self.i += ch.len_utf8();
            }
        }
        None
    }

    fn hex4(&mut self) -> Option<u16> {
        let digits = self.s.get(self.i..self.i + 4)?;
        let text = std::str::from_utf8(digits).ok()?;
        if !digits.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        self.i += 4;
        u16::from_str_radix(text, 16).ok()
    }
}

fn valid_name(token: &str) -> bool {
    if token.is_empty() || token.ends_with(':') || token.starts_with("::") {
        return false;
    }
    if token == "/" {
        return true;
    }
    token.split_once('/').is_none_or(|(namespace, name)| {
        !namespace.is_empty()
            && !namespace.ends_with(':')
            && !name.is_empty()
            && !name.as_bytes()[0].is_ascii_digit()
            && (name == "/" || !name.contains('/'))
    })
}

fn invalid_constituent(c: char) -> bool {
    matches!(c, '@' | '~' | '\x60')
}

/// A key as a namespaced map admits it (tools.reader `namespace-keys`).
fn qualify_key(mut key: Form, namespace: Option<&str>) -> Form {
    if let Some(namespace) = namespace {
        let symbol = key.is_symbol();
        match &mut key.leaf {
            Some(Edn::Keyword(name)) => qualify(name, namespace),
            Some(Edn::Symbol(name)) if symbol => qualify(name, namespace),
            _ => (),
        }
    }
    key
}

fn qualify(name: &mut String, namespace: &str) {
    match name.split_once('/') {
        Some(("_", local)) => *name = local.into(),
        Some((prefix, _)) if !prefix.is_empty() => (),
        _ => *name = format!("{namespace}/{name}"),
    }
}

fn macro_terminator(c: char, numeric: bool) -> bool {
    js_whitespace(c)
        || matches!(
            c,
            ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}' | '"' | '^' | '\\'
        )
        || (numeric && matches!(c, ':' | '#'))
}

fn character(token: &str) -> Option<char> {
    Some(match token {
        "newline" => '\n',
        "return" => '\r',
        "space" => ' ',
        "tab" => '\t',
        "backspace" => '\u{8}',
        "formfeed" => '\u{c}',
        _ if token.encode_utf16().count() == 1 => token.chars().next()?,
        _ if token.starts_with('u')
            && token.len() == 5
            && token.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit) =>
        {
            char::from_u32(u32::from_str_radix(&token[1..], 16).ok()?)?
        }
        _ if token.starts_with('o')
            && token.len() <= 4
            && token.as_bytes()[1..]
                .iter()
                .all(|digit| matches!(digit, b'0'..=b'7')) =>
        {
            char::from_u32(u32::from_str_radix(&token[1..], 8).ok()?)?
        }
        _ => return None,
    })
}

// tools.reader tries int-pattern first, then float-pattern, then ratio-pattern.
// ClojureScript decodes all three into JS Numbers, including N/M suffixes.
fn number(token: &str) -> Option<Edn> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let signed = token.strip_suffix('N').unwrap_or(token);
    let plain = signed.strip_prefix(['+', '-']).unwrap_or(signed);
    let sign = if signed.starts_with('-') { -1.0 } else { 1.0 };
    let integer = if digits(plain) {
        if plain.len() > 1 && plain.starts_with('0') {
            radix_number(plain, 8, true)
        } else {
            plain.parse().ok()
        }
    } else if let Some(hex) = plain
        .strip_prefix("0x")
        .or_else(|| plain.strip_prefix("0X"))
    {
        radix_number(hex, 16, true)
    } else if let Some((base, value)) = token
        .strip_prefix(['+', '-'])
        .unwrap_or(token)
        .split_once(['r', 'R'])
    {
        if base.len() > 2
            || base.starts_with('0')
            || !digits(base)
            || value.is_empty()
            || !value.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return None;
        }
        let base = base.parse::<u32>().ok()?;
        if !(2..=36).contains(&base) {
            return None;
        }
        let value = if base == 16 {
            value
                .strip_prefix("0x")
                .or_else(|| value.strip_prefix("0X"))
                .unwrap_or(value)
        } else {
            value
        };
        radix_number(value, base, false)
    } else {
        if signed.len() != token.len() {
            return None;
        }
        if let Some((numerator, denominator)) = plain.split_once('/') {
            return (digits(numerator) && digits(denominator)).then(|| {
                Edn::Float(
                    sign * numerator.parse::<f64>().unwrap() / denominator.parse::<f64>().unwrap(),
                )
            });
        }
        let decimal = signed.strip_suffix('M').unwrap_or(signed);
        return decimal.parse::<f64>().ok().map(Edn::Float);
    }? * sign;
    if integer == 0.0 && plain != "0" && integer.is_sign_negative() {
        Some(Edn::Float(integer))
    } else if integer.abs() < 9_007_199_254_740_992.0 {
        Some(Edn::Int(integer as i64))
    } else {
        Some(Edn::Float(integer))
    }
}

fn radix_number(source: &str, base: u32, exact: bool) -> Option<f64> {
    let end = source
        .bytes()
        .take_while(|b| char::from(*b).is_digit(base))
        .count();
    if end == 0 || (exact && end != source.len()) {
        return None;
    }
    let digits = &source[..end];
    if base == 10 {
        return digits.parse().ok();
    }
    let value = |byte| char::from(byte).to_digit(base).unwrap();
    if base.is_power_of_two() {
        // Retain enough leading bits for f64 to round once. A nonzero
        // discarded tail breaks an exact tie in the low bits of the prefix.
        let mut prefix = 0u64;
        for (index, byte) in digits.bytes().enumerate() {
            let digit = u64::from(value(byte));
            if let Some(next) = prefix.checked_mul(u64::from(base)) {
                prefix = next + digit;
            } else {
                let tail = &digits[index..];
                let sticky = u64::from(tail.bytes().any(|byte| byte != b'0'));
                let shift = tail.len() as i32 * base.trailing_zeros() as i32;
                return Some((prefix | sticky) as f64 * 2f64.powi(shift));
            }
        }
        return Some(prefix as f64);
    }
    // V8's parseInt approximates other radices using exact u32 chunks.
    let (mut total, mut part, mut scale) = (0.0, 0, 1);
    for byte in digits.trim_start_matches('0').bytes() {
        if scale * base > u32::MAX / 36 {
            total = total * f64::from(scale) + f64::from(part);
            (part, scale) = (0, 1);
        }
        part = part * base + value(byte);
        scale *= base;
    }
    Some(total * f64::from(scale) + f64::from(part))
}

fn instant(text: &str) -> Option<i64> {
    use chrono::Datelike as _;
    let decimal = |digits: &[u8]| {
        digits.iter().try_fold(0u32, |n, &byte| {
            byte.is_ascii_digit()
                .then(|| n * 10 + u32::from(byte - b'0'))
        })
    };
    let text = text.as_bytes();
    let (mut stamp, offset) = match text.split_last_chunk() {
        Some((stamp, [sign, h1, h2, b':', m1, m2])) if matches!(sign, b'+' | b'-') => {
            let minutes = decimal(&[*h1, *h2])? * 60 + decimal(&[*m1, *m2])?;
            (
                stamp,
                i64::from(minutes) * if *sign == b'-' { -1 } else { 1 },
            )
        }
        _ => (text.strip_suffix(b"Z").unwrap_or(text), 0),
    };
    let year = decimal(stamp.get(..4)?)? as i32;
    stamp = &stamp[4..];
    let mut fields = [1, 1, 0, 0, 0];
    let mut precision = 0;
    for (separator, field) in [b'-', b'-', b'T', b':', b':'].into_iter().zip(&mut fields) {
        let Some(rest) = stamp.strip_prefix(&[separator]) else {
            break;
        };
        *field = decimal(rest.get(..2)?)?;
        stamp = &rest[2..];
        precision += 1;
    }
    let [month, day, hour, minute, second] = fields;
    let date = chrono::NaiveDate::from_ymd_opt(year, month, day)?;
    if hour > 23 || minute > 59 || second > if minute == 59 { 60 } else { 59 } {
        return None;
    }
    let millis = if stamp.is_empty() {
        0
    } else {
        let fraction = stamp.strip_prefix(b".")?;
        if precision != fields.len()
            || fraction.is_empty()
            || !fraction.iter().all(u8::is_ascii_digit)
        {
            return None;
        }
        fraction
            .iter()
            .zip([100, 10, 1])
            .map(|(&digit, place)| u32::from(digit - b'0') * place)
            .sum()
    };
    // Date.UTC interprets years 0–99 as 1900–1999 after the reader validates
    // the authored date. It also rolls a leap second into the next minute.
    let days = if year < 100 {
        chrono::NaiveDate::from_ymd_opt(year + 1900, month, 1)?.num_days_from_ce() + day as i32 - 1
    } else {
        date.num_days_from_ce()
    };
    let minutes = (i64::from(days) * 24 + i64::from(hour)) * 60 + i64::from(minute) - offset;
    Some(minutes * 60_000 + i64::from(second * 1000 + millis))
}

/// End of a line comment in the EDN string reader. CR terminates a comment
/// only for the legacy PDF sidecar format.
pub(crate) fn comment_end(source: &str, at: usize, pdf_sidecar: bool) -> Option<usize> {
    let tail = source.get(at..)?;
    (tail.starts_with(';') || tail.starts_with("#!")).then(|| {
        tail.find(|c| c == '\n' || (pdf_sidecar && c == '\r'))
            .map_or(source.len(), |end| at + end)
    })
}

/// End of an authored string for consumers that only protect delimiters.
pub fn string_end(source: &str, at: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut i = at + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

fn starts_numeric(tok: &str) -> bool {
    let digits = tok.strip_prefix(['+', '-']).unwrap_or(tok);
    digits.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

/// Pretty-ish EDN writer. Logseq reads regardless of formatting; we emit a
/// compact, stable form.
pub fn to_string(e: &Edn) -> String {
    let mut out = String::new();
    write_edn(e, &mut out);
    out
}

fn write_seq(open: &str, items: &[Edn], close: char, out: &mut String) {
    out.push_str(open);
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        write_edn(it, out);
    }
    out.push(close);
}

/// Quote one string without constructing an EDN tree.
pub fn quote(text: &str) -> String {
    let mut out = String::new();
    write_string(text, &mut out);
    out
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            _ => out.push(ch),
        }
    }
    out.push('"');
}

fn write_edn(e: &Edn, out: &mut String) {
    match e {
        Edn::Nil => out.push_str("nil"),
        Edn::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Edn::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Edn::Float(f) if f.is_nan() => out.push_str("##NaN"),
        Edn::Float(f) if *f == f64::INFINITY => out.push_str("##Inf"),
        Edn::Float(f) if *f == f64::NEG_INFINITY => out.push_str("##-Inf"),
        Edn::Float(f) => {
            let _ = write!(out, "{f}");
        }
        Edn::Str(s) => write_string(s, out),
        Edn::Utf16(units) => {
            out.push('"');
            for unit in units {
                write!(out, "\\u{unit:04x}").unwrap();
            }
            out.push('"');
        }
        Edn::Keyword(k) => {
            out.push(':');
            out.push_str(k);
        }
        Edn::Symbol(raw) => out.push_str(raw),
        Edn::Set(items) => write_seq("#{", items, '}', out),
        Edn::Vec(items) => write_seq("[", items, ']', out),
        Edn::List(items) => write_seq("(", items, ')', out),
        Edn::Map(pairs) => {
            out.push('{');
            for (i, (k, v)) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                write_edn(k, out);
                out.push(' ');
                write_edn(v, out);
            }
            out.push('}');
        }
        Edn::Tagged(tag, value) => {
            out.push('#');
            out.push_str(tag);
            out.push(' ');
            write_edn(value, out);
        }
    }
}

#[cfg(test)]
mod tests;
