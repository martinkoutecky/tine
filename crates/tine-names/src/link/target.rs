//! Which local file or attachment an authored destination names: the one
//! owner of the route (page, web, attachment, graph file, drive file …), the
//! attachment identity and the PDF reader identity. The media kind is not its
//! question: `src/media.ts` answers it.
//!
//! Pure: it reads only the destination text and where it was written, costs
//! O(destination bytes) and does no I/O, so its answer cannot go stale. The
//! graph root (the only input that can) is applied later by [`resolve_file`].
//!
//! Rules already settled: only a folder literally written `assets` (any case)
//! makes an attachment, and a folder name spelled with escapes is an ordinary
//! path; file names are decoded once; decoding comes before normalizing, so an
//! escaped backslash (`%5C`) is a separator; a drive path never names an
//! attachment.

use std::collections::HashSet;
use std::path::Path;

use tine_text::editor_text::js_trim;
use tine_text::page_filename::decode_uri_component as strict_decode;

use super::scheme::{
    anchor_route, browser_href, drive_colon, is_ambiguous_drive, route as scheme_anchor_route,
    search_allows_page_ref, strip_file_scheme, AnchorRoute,
};

/// Where a destination was written. The route can depend on it (Markdown
/// embeds and Org links can open the outside PDF reader).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    MdLink,
    MdEmbed,
    OrgLink,
    OrgBare,
    /// The `img` macro: its URL is the first whitespace-separated token of the
    /// parser's first argument (the parser splits arguments on commas only).
    ImgMacro,
    /// A raw HTML or Hiccup resource attribute (`src`, `href`, `poster`).
    HtmlResource,
    PageIcon,
}

impl Origin {
    fn opens_pdf_reader(self) -> bool {
        matches!(self, Origin::MdEmbed | Origin::OrgLink | Origin::OrgBare)
    }
}

/// A parsed link destination (page ref, block ref, search link, or complex
/// `(protocol, link)` with optional source `full` slice so `Complex` URLs
/// preserve whether the author wrote `:` or `://`), or plain destination text
/// (a `File`/`EmbedData` link, macro argument, HTML attribute or page icon).
#[derive(Debug, Clone, Copy)]
pub enum Destination<'a> {
    PageRef(&'a str),
    BlockRef(&'a str),
    Search(&'a str),
    Complex(Option<&'a str>, Option<&'a str>, Option<&'a str>),
    Text(&'a str),
}

/// A name under the graph's `assets/` folder; empty means the folder itself.
/// Only this module constructs one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AssetName(String);

impl AssetName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The relative path inside a graph or export bundle (`assets/<name>`).
    pub fn export_path(&self) -> String {
        format!("assets/{}", self.0)
    }

    /// `../assets/<encoded>` for the published browser app, or `None` when
    /// `name` would leave the export's `assets/` folder. A `?` or `#` is part of
    /// the file's name, and encoded, unless a file extension comes before it
    /// (`a.png?rev=1`): then it starts a query, left out. Refuses remote schemes, backslashes,
    /// leading `/`, leading `.` and any `..` step, collapses empty and
    /// interior `.` steps, and percent-encodes each segment once.
    pub fn export_url(name: &str) -> Option<String> {
        let name = file_and_tail(name).0;
        if name.contains("://")
            || name.as_bytes().contains(&b'\\')
            || name.as_bytes().first() == Some(&b'/')
        {
            return None;
        }
        let mut first = true;
        let mut out = String::with_capacity(10 + name.len());
        out.push_str("../assets/");
        for segment in name.split('/') {
            if segment.is_empty() {
                continue;
            }
            if segment == ".." || (first && segment == ".") {
                return None;
            }
            if segment == "." {
                continue;
            }
            if !first {
                out.push('/');
            }
            first = false;
            push_uri_component(&mut out, segment);
        }
        (!first).then_some(out)
    }

    /// Normalize collected candidate asset names for static/live publication:
    /// drop a percent-encoded spelling when the name it decodes to is there
    /// too (a file whose own name holds an escape stays), drop ancestor directory markers, and return sorted [`AssetName`]s.
    pub fn export_list(mut names: HashSet<String>) -> Vec<Self> {
        let encoded: Vec<_> = names
            .iter()
            .filter(|name| name.contains('%'))
            .cloned()
            .collect();
        for name in encoded {
            let decoded = percent_decode(&name);
            if decoded != name && names.contains(&decoded) {
                names.remove(&name);
            }
        }
        let referenced: Vec<_> = names.iter().cloned().collect();
        for name in referenced {
            for parent in Path::new(&name).ancestors().skip(1) {
                if let Some(parent) = parent.to_str() {
                    names.remove(parent);
                }
            }
        }
        let mut out: Vec<_> = names.into_iter().map(Self).collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutsideReason {
    Absolute,
    Escapes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    PageRef {
        name: String,
    },
    BlockRef {
        id: String,
    },
    Web {
        url: String,
        path: String,
    },
    Mail,
    AppScheme {
        scheme: String,
    },
    Refused,
    /// Left to the browser or opener as authored: a fragment or relative link.
    Fragment {
        href: String,
    },
    Attachment {
        name: AssetName,
    },
    GraphFile {
        path: String,
    },
    OutsideFile {
        path: String,
        reason: OutsideReason,
    },
    Drive {
        path: String,
    },
    /// An explicit absolute `file:` URL, handed to the native `file:` gate as written.
    FileUrl {
        url: String,
    },
    /// A page icon path, resolved against the owning page's folder.
    PageRelative {
        path: String,
    },
    RefusedMalformed,
}

/// Why the static export shows a destination as its label only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unexported {
    /// A file on the author's computer, outside the graph.
    Outside,
    /// A graph file the export does not copy.
    NotCopied,
    /// A destination no surface opens, or one a browser may not be given.
    Refused,
}

impl Unexported {
    /// Whether the file missing from the export is outside the graph; `None`
    /// when no file is meant.
    pub fn outside(self) -> Option<bool> {
        match self {
            Self::Outside => Some(true),
            Self::NotCopied => Some(false),
            Self::Refused => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pdf {
    /// Tine's reader with highlights, keyed on this name.
    AssetReader {
        name: AssetName,
        label: String,
        page: Option<u32>,
    },
    /// The outside-file reader; `path` holds the resolved local or UNC path
    /// when openable (an explicit `file://` PDF, an absolute or drive path
    /// (GH #732), or a relative PDF resolved against a non-empty graph root); `fallback` is the asset reader used
    /// where the outside reader is unavailable.
    OutsideReader {
        path: String,
        fallback: Option<AssetName>,
        label: String,
        page: Option<u32>,
    },
}

/// Sealed link classification owned by `tine_names::link`. Only [`classify`]
/// and [`classify_in`] construct one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    dest: String,
    decision: AnchorRoute,
    route: Route,
    pdf: Option<Pdf>,
}

impl Link {
    /// The reading of a Markdown destination as written, `embed` for `![]()`.
    pub fn written(dest: &str, embed: bool) -> Self {
        let origin = match embed {
            true => Origin::MdEmbed,
            false => Origin::MdLink,
        };
        classify(Destination::Text(dest), origin)
    }
    /// The file name a link without a label shows.
    pub fn file_label(&self) -> String {
        pdf_asset_file(&self.dest)
    }
    /// [`Self::exported`] for a picture or recording: an attachment or the web.
    pub fn exported_media(&self) -> Result<String, Unexported> {
        match &self.route {
            Route::Attachment { .. } | Route::Web { .. } => self.exported(),
            Route::Fragment { .. } => Err(Unexported::NotCopied),
            _ => Err(self.exported().err().unwrap_or(Unexported::Refused)),
        }
    }
    pub fn dest(&self) -> &str {
        &self.dest
    }
    pub fn decision(&self) -> AnchorRoute {
        self.decision
    }
    pub fn route(&self) -> &Route {
        &self.route
    }
    pub fn pdf(&self) -> Option<&Pdf> {
        self.pdf.as_ref()
    }
    /// The attachment this destination keeps alive, if any.
    pub fn attachment(&self) -> Option<&AssetName> {
        match &self.route {
            Route::Attachment { name } => Some(name),
            _ => None,
        }
    }
    /// The URL a page of the static export gives this destination, or why it
    /// has none: attachments are the files the export copies, every other
    /// file stays with the author. A PDF keeps its page number. O(bytes).
    pub fn exported(&self) -> Result<String, Unexported> {
        let browser = |url: &str| browser_href(url).map(str::to_owned);
        match &self.route {
            Route::Attachment { name } => {
                let mut url = AssetName::export_url(name.as_str()).ok_or(Unexported::NotCopied)?;
                url.push_str(file_and_tail(name.as_str()).1);
                if let Some(Pdf::AssetReader { page: Some(n), .. }) = &self.pdf {
                    url.push_str(&format!("#page={n}"));
                }
                Ok(url)
            }
            Route::GraphFile { .. } | Route::PageRelative { .. } => Err(Unexported::NotCopied),
            Route::OutsideFile { .. } | Route::Drive { .. } | Route::FileUrl { .. } => {
                Err(Unexported::Outside)
            }
            Route::Web { url, .. } => browser(url).ok_or(Unexported::Refused),
            Route::Mail | Route::Fragment { .. } => browser(&self.dest).ok_or(Unexported::Refused),
            // Handed to the app that registered it, as a click in Tine is once
            // the user agrees; the reader's browser asks. `tine:` names the author's graph.
            Route::AppScheme { scheme } if scheme != "tine" && scheme != "file" => {
                let url = self.dest.trim();
                let inert = url.bytes().any(|b| b == b'\\' || b.is_ascii_control());
                (!inert).then(|| url.to_owned()).ok_or(Unexported::Refused)
            }
            _ => Err(Unexported::Refused),
        }
    }
    /// The JSON the TypeScript wrapper reads (`src/names/`). Written by
    /// hand for the route to keep the browser parser small. O(answer bytes).
    #[inline(never)]
    pub fn to_json(&self) -> String {
        let (head, value) = match &self.route {
            Route::PageRef { name } => (r#"page_ref","name":"#, Some(name.as_str())),
            Route::BlockRef { id } => (r#"block_ref","id":"#, Some(id.as_str())),
            Route::Web { path, .. } => (r#"web","path":"#, Some(path.as_str())),
            Route::Mail => (r#"mail""#, None),
            Route::AppScheme { scheme } => (r#"app_scheme","scheme":"#, Some(scheme.as_str())),
            Route::Refused => (r#"refused""#, None),
            Route::Fragment { href } => (r#"fragment","href":"#, Some(href.as_str())),
            Route::Attachment { name } => (r#"attachment","name":"#, Some(name.as_str())),
            Route::GraphFile { path } => (r#"graph_file","path":"#, Some(path.as_str())),
            Route::OutsideFile { path, .. } => (r#"outside_file","path":"#, Some(path.as_str())),
            Route::Drive { path } => (r#"drive","path":"#, Some(path.as_str())),
            Route::FileUrl { url } => (r#"file_url","url":"#, Some(url.as_str())),
            Route::PageRelative { path } => (r#"page_relative","path":"#, Some(path.as_str())),
            Route::RefusedMalformed => (r#"refused_malformed""#, None),
        };
        let mut out = String::from(r#"{"dest":"#);
        push_quoted(&mut out, &self.dest);
        out.push_str(r#","decision":""#);
        out.push_str(self.decision.as_str());
        out.push_str(r#"","route":{"kind":""#);
        out.push_str(head);
        if let Some(value) = value {
            push_quoted(&mut out, value);
        }
        if let Route::Web { url, .. } = &self.route {
            out.push_str(r#","url":"#);
            push_quoted(&mut out, url);
        }
        if let Route::OutsideFile { reason, .. } = &self.route {
            out.push_str(if *reason == OutsideReason::Absolute {
                r#","reason":"absolute""#
            } else {
                r#","reason":"escapes""#
            });
        }
        out.push_str(r#"},"pdf":"#);
        push_pdf(&mut out, self.pdf.as_ref());
        out.push('}');
        out
    }
}

/// The authored destination text of a parsed `Complex` URL (replacing the
/// window's `urlDest`). For an empty protocol, uses the bare link; when `full`
/// shows a single-letter drive written without `://` (`<C:docs>` or
/// `[[C:docs][x]]`, including percent-encoded letter `%43:docs`), preserves the
/// single `:` so the ambiguous drive is refused rather than turned into `C://`.
/// O(destination bytes).
#[inline(never)]
pub fn complex_destination(
    protocol: Option<&str>,
    link: Option<&str>,
    full: Option<&str>,
) -> String {
    match (protocol, link) {
        (Some(p), Some(l)) if !p.is_empty() => {
            let dbl = format!("{p}://{l}");
            if let Some(raw) = full.filter(|raw| !raw.contains(&dbl)) {
                let single = format!("{p}:{l}");
                if raw.contains(&single) && is_ambiguous_drive(&single) {
                    return single;
                }
            }
            dbl
        }
        (_, link) => link.unwrap_or_default().to_owned(),
    }
}

/// Decide the route and identities of one destination without a graph root.
/// O(destination bytes).
pub fn classify(dest: Destination<'_>, origin: Origin) -> Link {
    classify_in(dest, origin, "")
}

/// Decide the route, authored destination, anchor policy and PDF reader
/// identity of one destination, resolving relative outside PDFs against `root`
/// when non-empty. The single owner asked by the renderer, nearest-link,
/// raw-HTML sanitizer, PDF viewer, asset collector and export. O(bytes).
#[inline(never)]
pub fn classify_in(dest: Destination<'_>, origin: Origin, root: &str) -> Link {
    let text = match dest {
        Destination::Complex(p, l, full) if origin != Origin::PageIcon => {
            complex_destination(p, l, full)
        }
        Destination::Complex(..) => String::new(),
        Destination::BlockRef(_) if origin == Origin::PageIcon => String::new(),
        Destination::PageRef(v) | Destination::BlockRef(v) | Destination::Search(v) => v.to_owned(),
        Destination::Text(arg) if origin == Origin::ImgMacro => {
            arg.split_whitespace().next().unwrap_or_default().to_owned()
        }
        Destination::Text(t) => t.to_owned(),
    };
    let (decision, route, pdf) = 'out: {
        if origin == Origin::PageIcon {
            break 'out match icon_path(&text, true) {
                Some(path) => (AnchorRoute::Relative, Route::PageRelative { path }, None),
                None => (AnchorRoute::Drop, Route::RefusedMalformed, None),
            };
        }
        match dest {
            Destination::BlockRef(_) => {
                break 'out (
                    AnchorRoute::Relative,
                    Route::BlockRef { id: text.clone() },
                    None,
                );
            }
            Destination::PageRef(_)
                if matches!(origin, Origin::OrgBare | Origin::OrgLink)
                    && is_ambiguous_drive(&text) =>
            {
                break 'out (AnchorRoute::Drop, Route::RefusedMalformed, None);
            }
            Destination::PageRef(_) if !(origin == Origin::OrgBare && org_bare_image(&text)) => {
                break 'out (
                    AnchorRoute::Relative,
                    Route::PageRef { name: text.clone() },
                    None,
                );
            }
            Destination::Complex(_, None, _) => {
                break 'out (AnchorRoute::Drop, Route::RefusedMalformed, None);
            }
            _ => {}
        }
        if origin == Origin::HtmlResource {
            break 'out html_resource(&text);
        }
        if matches!(dest, Destination::Search(_))
            && search_allows_page_ref(&text)
            && search_target_is_page(&text)
        {
            break 'out (
                AnchorRoute::Relative,
                Route::PageRef { name: text.clone() },
                None,
            );
        }
        if is_ambiguous_drive(&text) {
            break 'out (AnchorRoute::Drop, Route::RefusedMalformed, None);
        }
        let mut scheme = String::new();
        match scheme_anchor_route(&text, Some(&mut scheme)) {
            AnchorRoute::Drop => (AnchorRoute::Drop, Route::Refused, None),
            AnchorRoute::Web => (AnchorRoute::Web, web(text.clone()), None),
            AnchorRoute::Mail => (AnchorRoute::Mail, Route::Mail, None),
            AnchorRoute::Defer => (AnchorRoute::Defer, Route::AppScheme { scheme }, None),
            anchor => path_target(&text, anchor, origin, root),
        }
    };
    Link {
        dest: text,
        decision,
        route,
        pdf,
    }
}

/// Parse an absolute `file://` PDF URL without touching the filesystem.
/// Returns the decoded local or UNC path when the URL is a valid `file://`
/// PDF without query, fragment, NUL, ambiguous drive, or invalid escapes.
#[inline(never)]
fn file_url_pdf_path(dest: &str) -> Option<String> {
    let after = after_file_slashes(dest)?;
    if before_suffix(after) != after {
        return None;
    }
    let slashed = slash(after);
    let (host, raw_path) = if slashed.starts_with('/') || drive_colon(&slashed, false).is_some() {
        ("", slashed.as_str())
    } else {
        let slash = slashed.find('/')?;
        (slashed.get(..slash)?, slashed.get(slash..)?)
    };
    let decoded = strict_decode(raw_path)?;
    if decoded.as_bytes().contains(&0) || !is_pdf(&decoded) {
        return None;
    }
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        let mut out = String::from("//");
        out.push_str(host);
        out.push_str(&decoded);
        return Some(out);
    }
    if let Some(rest) = decoded
        .strip_prefix('/')
        .filter(|r| drive_colon(r, false) == Some(Some(b'/')))
    {
        return Some(rest.to_owned());
    }
    Some(decoded)
}

/// Turn a resolved local or UNC filesystem path into a `file:` URL, encoding
/// literal percent/hash/question characters and spaces per segment while
/// keeping a leading Windows drive (`C:`) unencoded.
pub fn file_path_url(path: &str) -> String {
    let prefix = if path.starts_with("//") {
        "file:"
    } else if path.as_bytes().first() == Some(&b'/') {
        "file://"
    } else {
        "file:///"
    };
    let mut out = String::from(prefix);
    let mut first = true;
    for part in path.split('/') {
        if !first {
            out.push('/');
        }
        if first && drive_colon(part, false) == Some(None) {
            out.push_str(part);
        } else {
            push_uri_component(&mut out, part);
        }
        first = false;
    }
    out
}

/// Resolve a file route against the graph root bound when the user acted.
/// Parent steps above the root are kept; a drive root clamps them. O(path).
pub fn resolve_file(route: &Route, root: &str) -> Option<String> {
    let relative = match route {
        Route::Drive { path } => return Some(path.clone()),
        Route::OutsideFile {
            path,
            reason: OutsideReason::Absolute,
        } => return Some(path.clone()),
        Route::OutsideFile { path, .. } | Route::GraphFile { path } => path.clone(),
        Route::Attachment { name } if name.0.is_empty() => "assets".to_owned(),
        Route::Attachment { name } => format!("assets/{}", name.0),
        _ => return None,
    };
    Some(join_root(root, &relative))
}

#[inline(never)]
fn join_root(root: &str, relative: &str) -> String {
    let base = slash(root);
    let prefix = if base.starts_with("//") {
        "//"
    } else if base.as_bytes().first() == Some(&b'/') {
        "/"
    } else {
        ""
    };
    let mut segments: Vec<&str> = Vec::new();
    for path in [base.as_str(), relative] {
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    if segments
                        .last()
                        .is_some_and(|last| drive_colon(last, false) != Some(None))
                    {
                        segments.pop();
                    }
                }
                part => segments.push(part),
            }
        }
    }
    let mut out = String::from(prefix);
    out.push_str(&segments.join("/"));
    out
}

/// Whether `path` resolved against `root` falls inside `<root>/assets/` (any case).
#[inline(never)]
fn inside_root_assets(root: &str, joined: &str) -> bool {
    let mut assets = join_root(root, "assets");
    assets.push('/');
    joined
        .as_bytes()
        .get(..assets.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(assets.as_bytes()))
}

/// A scheme-less, file: or drive destination: attachment, graph file, drive
/// file or outside file, with its PDF identity.
#[inline(never)]
fn path_target(
    dest: &str,
    anchor: AnchorRoute,
    origin: Origin,
    root: &str,
) -> (AnchorRoute, Route, Option<Pdf>) {
    let frag = || {
        (
            anchor,
            Route::Fragment {
                href: dest.to_owned(),
            },
            None,
        )
    };
    let last = |s: &str| s.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
    let mut text = js_trim(dest);
    // Preserve T10 NBSP recheck: trimming non-ASCII whitespace (e.g. `\u00A0https://...`)
    // must not promote a non-local scheme into a local file route.
    let eff = if text.len() != dest.len() {
        anchor_route(text)
    } else {
        anchor
    };
    if eff == AnchorRoute::File {
        text = text.get(5..).unwrap_or_default();
        if matches!(text.as_bytes().first(), Some(b'/' | b'\\')) {
            return if anchor == AnchorRoute::File {
                file_url(dest, origin)
            } else {
                frag()
            };
        }
    } else if !eff.is_scheme_less() {
        return frag();
    }
    if matches!(text.as_bytes().first(), None | Some(b'#' | b'*')) {
        return frag();
    }
    let (page_text, page) = if eff == AnchorRoute::Relative {
        page_suffix(text)
    } else {
        (text, None)
    };
    let lossy = slash(&percent_decode(page_text));
    if eff == AnchorRoute::Relative && drive_colon(&lossy, false).is_none() {
        if let Some(name) = attachment_name(page_text) {
            let pdf = is_pdf(name.as_str()).then(|| Pdf::AssetReader {
                name: name.clone(),
                label: last(page_text),
                page,
            });
            return (anchor, Route::Attachment { name }, pdf);
        }
    }
    let slashed = slash(text);
    let decoded = strict_decode(&slashed).unwrap_or(slashed);
    let route = if drive_colon(&decoded, false) == Some(Some(b'/')) {
        Route::Drive { path: decoded }
    } else if decoded.starts_with('/') {
        Route::OutsideFile {
            path: decoded,
            reason: OutsideReason::Absolute,
        }
    } else if !decoded.as_bytes().contains(&b'.') {
        return frag();
    } else {
        graph_relative(&decoded)
    };
    let (path_str, is_graph, is_full) = match &route {
        Route::GraphFile { path } => (path.as_str(), true, false),
        Route::OutsideFile { path, reason } => {
            (path.as_str(), false, *reason == OutsideReason::Absolute)
        }
        Route::Drive { path } => (path.as_str(), false, true),
        _ => ("", false, false),
    };
    let has_sep = dest.bytes().any(|b| b == b'/' || b == b'\\');
    let mut pdf = None;
    if eff == AnchorRoute::Relative
        && is_graph
        && !lossy.as_bytes().contains(&b'/')
        && is_pdf(&lossy)
    {
        pdf = Some(Pdf::AssetReader {
            name: AssetName(lossy),
            label: last(page_text),
            page,
        });
    } else if origin.opens_pdf_reader() {
        let can_outside = (eff == AnchorRoute::File || has_sep)
            && !path_str.as_bytes().contains(&0)
            && is_pdf(path_str);
        let fallback = ((eff == AnchorRoute::Relative || origin == Origin::OrgLink)
            && is_graph
            && drive_colon(&lossy, false).is_none()
            && is_pdf(&lossy))
        .then(|| AssetName(last(&lossy)));
        let outside = (can_outside && (is_full || !root.is_empty()))
            .then(|| match is_full {
                true => path_str.to_owned(),
                false => join_root(root, path_str),
            })
            .filter(|p| root.is_empty() || !inside_root_assets(root, p));
        if outside.is_some()
            || (can_outside && root.is_empty())
            || (!can_outside && fallback.is_some())
        {
            let openable = outside.is_some();
            pdf = Some(Pdf::OutsideReader {
                path: outside.unwrap_or_default(),
                fallback,
                label: last(page_text),
                page: if openable { None } else { page },
            });
        }
    }
    let route = if pdf.is_none() && is_pdf(path_str) && !has_sep {
        if eff == AnchorRoute::File {
            Route::FileUrl {
                url: dest.to_owned(),
            }
        } else {
            Route::Fragment {
                href: dest.to_owned(),
            }
        }
    } else {
        route
    };
    (anchor, route, pdf)
}

/// The text after a leading `file://` (any case), if it has one.
fn after_file_slashes(url: &str) -> Option<&str> {
    strip_file_scheme(url).and_then(|rest| rest.strip_prefix("//"))
}

#[inline(never)]
fn file_url(dest: &str, origin: Origin) -> (AnchorRoute, Route, Option<Pdf>) {
    let trimmed = dest.trim();
    let pdf = origin
        .opens_pdf_reader()
        .then(|| {
            file_url_pdf_path(dest).map(|path| Pdf::OutsideReader {
                path,
                fallback: None,
                label: String::new(),
                page: None,
            })
        })
        .flatten();
    (
        AnchorRoute::File,
        Route::FileUrl {
            url: trimmed.to_owned(),
        },
        pdf,
    )
}

/// The name after the first folder literally written `assets` (any case). A
/// separator may be `/`, `\` or an escaped backslash; the remainder is decoded
/// once and normalized. None when no such folder occurs. O(bytes).
fn attachment_name(raw: &str) -> Option<AssetName> {
    let rest = slash(&percent_decode(attachment_path(raw)?));
    Some(AssetName(without_current_dir(rest.trim_end_matches('/'))))
}

// Interior empty segments must reach the backend's name check intact, including
// the two slashes in a Complex destination constructed from parser fields.
fn without_current_dir(path: &str) -> String {
    path.split('/')
        .filter(|part| *part != ".")
        .collect::<Vec<_>>()
        .join("/")
}

fn attachment_path(raw: &str) -> Option<&str> {
    let b = raw.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i <= b.len() {
        let sep = match b.get(i) {
            None => Some(0),
            Some(b'/') | Some(b'\\') => Some(1),
            Some(b'%')
                if b.get(i + 1) == Some(&b'5') && matches!(b.get(i + 2), Some(b'C' | b'c')) =>
            {
                Some(3)
            }
            _ => None,
        };
        let Some(len) = sep else {
            i += 1;
            continue;
        };
        if raw
            .get(start..i)
            .is_some_and(|folder| folder.eq_ignore_ascii_case("assets"))
        {
            return raw.get(i + len..);
        }
        i += len.max(1);
        start = i;
    }
    None
}

/// Push `path`'s `/`-separated segments, without empty and `.` ones. With
/// `parents`, a `..` removes the segment before it; one with nothing before
/// it to remove is kept when `segments` started empty and dropped otherwise
/// (a drive root clamps it). O(path bytes).
#[inline(never)]
pub fn push_segments<'a>(segments: &mut Vec<&'a str>, path: &'a str, parents: bool) {
    let floor = segments.len();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parents => {
                if segments.len() > floor && segments.last() != Some(&"..") {
                    segments.pop();
                } else if floor == 0 {
                    segments.push(part);
                }
            }
            part => segments.push(part),
        }
    }
}

fn graph_relative(path: &str) -> Route {
    let mut segments = Vec::new();
    push_segments(&mut segments, path, true);
    let path = segments.join("/");
    if segments.first() == Some(&"..") {
        Route::OutsideFile {
            path,
            reason: OutsideReason::Escapes,
        }
    } else {
        Route::GraphFile { path }
    }
}

/// Raw HTML and Hiccup resources: only an absolute local `<img src>` is read;
/// ambiguous drive paths are refused; everything else stays with the browser.
#[inline(never)]
fn html_resource(src: &str) -> (AnchorRoute, Route, Option<Pdf>) {
    if is_ambiguous_drive(src) {
        return (AnchorRoute::Drop, Route::RefusedMalformed, None);
    }
    let file = after_file_slashes(src);
    let local = src.starts_with('/') && !src.starts_with("//")
        || file.is_some()
        || src.starts_with("\\\\")
        || matches!(drive_colon(src, false), Some(Some(b'/' | b'\\')));
    if !local {
        let anchor = anchor_route(src);
        let route = match anchor {
            AnchorRoute::Web => web(src.to_owned()),
            AnchorRoute::Drop | AnchorRoute::Defer | AnchorRoute::Mail => Route::Refused,
            _ => Route::Fragment {
                href: src.to_owned(),
            },
        };
        return (anchor, route, None);
    }
    let path = file.unwrap_or(src);
    let path = strict_decode(path).unwrap_or_else(|| path.to_owned());
    // `/C:/x` names the drive path `C:/x`.
    let drive = path
        .strip_prefix('/')
        .filter(|rest| matches!(drive_colon(rest, false), Some(Some(b'/' | b'\\'))));
    let route = match drive {
        Some(drive) => Route::Drive {
            path: drive.to_owned(),
        },
        None if drive_colon(&path, false).is_some() => Route::Drive { path },
        None => Route::OutsideFile {
            path,
            reason: OutsideReason::Absolute,
        },
    };
    (AnchorRoute::File, route, None)
}

fn icon_path(value: &str, file: bool) -> Option<String> {
    let value = value
        .strip_prefix("file:")
        .filter(|_| file)
        .unwrap_or(value);
    let path = strict_decode(value)?;
    let forbidden = |b| matches!(b, b':' | b'\\' | 0 | b'?' | b'#');
    (!path.is_empty() && !path.starts_with('/') && !path.bytes().any(forbidden)).then_some(path)
}

/// Bind an icon to its physical owner. Only an Org File node admits `file:`.
pub fn icon_asset(value: &str, page: &str, file: bool) -> Option<String> {
    let path = icon_path(value, file)?;
    let mut parts = Vec::with_capacity(8);
    parts.extend(page.split('/'));
    parts.pop();
    for part in path.split('/').filter(|p| !matches!(*p, "" | ".")) {
        if part == ".." {
            parts.pop()?;
        } else {
            parts.push(part);
        }
    }
    let ["assets", names @ ..] = parts.as_slice() else {
        return None;
    };
    let rel = names.join("/");
    let ext = rel.rsplit('.').next()?;
    ["png", "jpg", "jpeg"]
        .iter()
        .any(|e| ext.eq_ignore_ascii_case(e))
        .then_some(rel)
}

#[inline(never)]
fn org_bare_image(target: &str) -> bool {
    let lead = target
        .bytes()
        .take_while(|b| matches!(b, b'.' | b'/'))
        .count();
    let local = target
        .as_bytes()
        .get(lead..)
        .is_some_and(|rest| rest.starts_with(b"assets"));
    let local_path;
    let path = if matches!(anchor_route(target), AnchorRoute::Web) {
        before_suffix(target)
    } else {
        local_path = percent_decode(page_suffix(js_trim(target)).0);
        &local_path
    };
    if is_pdf(path) {
        return false;
    }
    let ext = extension(path);
    let has = |list: &[&str]| list.iter().any(|known| known.eq_ignore_ascii_case(ext));
    (local || has(OG_ORG_MEDIA)) && !has(&["mp4", "ogg", "webm"])
}

const OG_ORG_MEDIA: &[&str] = &[
    "gif", "svg", "jpeg", "ico", "png", "jpg", "bmp", "webp", "mp3", "ogg", "mpeg", "wav", "m4a",
    "flac", "wma", "aac", "mp4", "webm", "mov", "flv", "avi", "mkv",
];

const ASSET_TAIL: [char; 2] = ['?', '#'];

fn web(url: String) -> Route {
    Route::Web {
        path: before_suffix(&url).to_owned(),
        url,
    }
}

fn page_suffix(text: &str) -> (&str, Option<u32>) {
    let Some((path, digits)) = text.rsplit_once("#page=") else {
        return (text, None);
    };
    match digits.parse::<u32>() {
        Ok(n @ 1..) if !digits.starts_with('+') => (path, Some(n)),
        _ => (text, None),
    }
}

/// Write a PDF pointer or crop destination, escaping literal percent signs.
pub fn asset_destination(name: &str) -> String {
    String::from("../assets/") + &name.replace('%', "%25")
}

/// Split before decoding so escaped delimiters remain filename characters.
pub fn before_suffix(url: &str) -> &str {
    url.split(ASSET_TAIL).next().unwrap_or_default()
}

/// An attachment's file name and the query or fragment written after it.
fn file_and_tail(name: &str) -> (&str, &str) {
    let bare = before_suffix(name);
    let mut file = bare.bytes().rev().take_while(|b| *b != b'/');
    let named = file.any(|b| b == b'.');
    name.split_at(if named { bare.len() } else { name.len() })
}

fn extension(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(_, ext)| ext)
}

pub fn is_pdf(name: &str) -> bool {
    let b = name.as_bytes();
    b.split_last_chunk::<4>()
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case(b".pdf"))
}

#[inline(never)]
pub(super) fn slash(s: &str) -> String {
    s.replace('\\', "/")
}

/// OG `search-link-cp`: a dotless search target is a page, unless blank, an
/// anchor (`#x`, `*x`) or a block reference. O(bytes).
fn search_target_is_page(v: &str) -> bool {
    // Byte tests: `#`, `*` and `.` are ASCII.
    let b = v.as_bytes();
    if js_trim(v).is_empty()
        || b.first() == Some(&b'#')
        || (b.first() == Some(&b'*') && b.last() != Some(&b'*'))
        || b.contains(&b'.')
    {
        return false;
    }
    !is_block_ref(v)
}

fn is_block_ref(v: &str) -> bool {
    v.strip_prefix("((")
        .and_then(|s| s.strip_suffix("))"))
        .and_then(tine_text::authored::AuthoredId::parse)
        .is_some()
}

/// Resolve a graph asset relative to `assets/`, normalizing separators and case
/// of the directory name. None when no asset directory occurs. O(URL bytes).
fn asset_rel_path(url: &str) -> Option<String> {
    let normalized = slash(url);
    let i = normalized.to_ascii_lowercase().find("assets/")?;
    normalized.get(i + "assets/".len()..).map(str::to_owned)
}

/// PDF identity is its path under `assets/` (case-insensitive directory name),
/// or the basename for paths outside that directory. Decode URL escapes,
/// normalize separators and omit current-directory components. O(path bytes).
pub fn pdf_asset_file(path: &str) -> String {
    let path = percent_decode(path);
    if let Some(rel) = asset_rel_path(&path).filter(|rel| !rel.is_empty()) {
        without_current_dir(&rel)
    } else {
        path.rsplit(['/', '\\'])
            .next()
            .filter(|part| !part.is_empty())
            .unwrap_or(&path)
            .to_owned()
    }
}

/// Decode `%XX` percent-escapes (UTF-8 aware, like JS `decodeURIComponent`). An
/// invalid or truncated escape is left literal rather than dropped.
#[inline(never)]
pub fn percent_decode(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        if let (b'%', Some(&[h, l])) = (c, b.get(i + 1..i + 3)) {
            if let (Some(h), Some(l)) = (hex_nibble(h), hex_nibble(l)) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

#[inline(never)]
fn push_pdf(out: &mut String, pdf: Option<&Pdf>) {
    use std::fmt::Write;
    let put = |out: &mut String, k: &str, v: &str| {
        out.push_str(k);
        push_quoted(out, v);
    };
    let page = match pdf {
        None => return out.push_str("null"),
        Some(Pdf::AssetReader { name, label, page }) => {
            out.push_str(r#"{"kind":"asset_reader""#);
            put(out, r#","name":"#, name.as_str());
            put(out, r#","label":"#, label);
            *page
        }
        Some(Pdf::OutsideReader {
            path,
            fallback,
            label,
            page,
        }) => {
            out.push_str(r#"{"kind":"outside_reader""#);
            if !path.is_empty() {
                put(out, r#","path":"#, path);
            }
            match fallback {
                Some(n) => put(out, r#","fallback":"#, n.as_str()),
                None => out.push_str(r#","fallback":null"#),
            }
            if !label.is_empty() {
                put(out, r#","label":"#, label);
            }
            *page
        }
    };
    if let Some(n) = page {
        let _ = write!(out, r#","page":{n}"#);
    }
    out.push('}');
}

#[inline(never)]
fn push_quoted(out: &mut String, v: &str) {
    out.push_str(&serde_json::to_string(v).unwrap_or_default());
}

/// ECMAScript `encodeURIComponent`: leaves `A-Z a-z 0-9 - _ . ! ~ * ' ( )`
/// literal and percent-encodes every other UTF-8 byte in uppercase hex.
#[inline(never)]
pub(super) fn push_uri_component(out: &mut String, s: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
}

#[cfg(test)]
#[path = "target_tests.rs"]
mod table;
