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

use lsdoc::ast::Url;
use tine_text::editor_text::js_blank;
use tine_text::editor_text::js_trim;
use tine_text::page_filename::decode_uri_component as strict_decode;

use super::scheme::{anchor_route, scheme_route, AnchorRoute, SchemeRoute};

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
    pub fn parse(name: &str) -> Option<Origin> {
        Some(match name {
            "md-link" => Origin::MdLink,
            "md-embed" => Origin::MdEmbed,
            "org-link" => Origin::OrgLink,
            "org-bare" => Origin::OrgBare,
            "img-macro" => Origin::ImgMacro,
            "html-resource" => Origin::HtmlResource,
            "page-icon" => Origin::PageIcon,
            _ => return None,
        })
    }

    fn opens_pdf_reader(self) -> bool {
        matches!(self, Origin::MdEmbed | Origin::OrgLink | Origin::OrgBare)
    }
}

/// A parser link node's `url`, or the text of a macro argument, HTML
/// attribute or page icon value. A link's destination is the parser's `v`,
/// or for a `Complex` URL [`complex_destination`] of its fields; the link's
/// source text is never read.
#[derive(Debug, Clone, Copy)]
pub enum Destination<'a> {
    Link { url: &'a Url },
    Text(&'a str),
}

/// A name under the graph's `assets/` folder; empty means the folder itself.
/// Only this module constructs one.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct AssetName(String);

impl AssetName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The relative path inside a graph or export bundle (`assets/<name>`).
    pub fn export_path(&self) -> String {
        format!("assets/{}", self.0)
    }

    /// Read a local `assets/<file>` reference from an export `data-asset`
    /// attribute (e.g. `../assets/cat.png`) for single-page print inlining.
    /// Rejects remote/data URLs and non-assets prefixes; decodes once.
    pub fn from_export_attr(src: &str) -> Option<Self> {
        if src.contains("://") || src.starts_with("data:") {
            return None;
        }
        let raw = src
            .strip_prefix("../assets/")
            .or_else(|| src.strip_prefix("assets/"))?;
        Some(Self(percent_decode(raw)))
    }

    /// `../assets/<encoded>` for the published browser app, or `None` when
    /// `name` would leave the export's `assets/` folder. Drops any `?` query
    /// or `#` fragment, refuses remote schemes, backslashes, leading `/`,
    /// leading `.` and any `..` step, collapses empty and interior `.` steps,
    /// and percent-encodes each segment once.
    pub fn export_url(name: &str) -> Option<String> {
        let bare = before_suffix(name);
        if bare.contains("://")
            || bare.as_bytes().contains(&b'\\')
            || bare.as_bytes().first() == Some(&b'/')
        {
            return None;
        }
        let mut first = true;
        let mut out = String::with_capacity(10 + bare.len());
        out.push_str("../assets/");
        for segment in bare.split('/') {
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
    /// drop raw percent-encoded spellings when their decoded form differs,
    /// drop ancestor directory markers, and return sorted [`AssetName`]s.
    pub fn export_list(mut names: HashSet<String>) -> Vec<Self> {
        let encoded: Vec<_> = names
            .iter()
            .filter(|name| name.contains('%'))
            .cloned()
            .collect();
        for name in encoded {
            if percent_decode(&name) != name {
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

/// A classified local file-link target (in-graph relative or explicitly outside).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileTarget {
    Graph { path: String },
    Outside { reason: OutsideReason, path: String },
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pdf {
    /// Tine's reader with highlights, keyed on this name.
    AssetReader {
        name: AssetName,
        label: String,
        page: Option<u32>,
    },
    /// The outside-file reader; `fallback` is the asset reader used where the
    /// outside reader is unavailable (mobile, or no graph root).
    OutsideReader {
        fallback: Option<AssetName>,
        label: String,
        page: Option<u32>,
    },
}

/// Sealed link classification owned by `tine_names::link`. Only [`classify`]
/// constructs one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    route: Route,
    pdf: Option<Pdf>,
}

impl Link {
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
    /// For an [`Origin::HtmlResource`] link, the local filesystem image path,
    /// or `None` for non-local resources.
    pub fn local_image_path(&self) -> Option<&str> {
        match &self.route {
            Route::Drive { path }
            | Route::OutsideFile {
                path,
                reason: OutsideReason::Absolute,
            } => Some(path.as_str()),
            _ => None,
        }
    }
    /// The JSON the TypeScript wrapper reads (`src/names/`). Written by
    /// hand for the route to keep the browser parser small. O(answer bytes).
    pub fn to_json(&self) -> String {
        // The kind with its closing quote, then the field's key when it has one.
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
        let mut out = String::from(r#"{"route":{"kind":""#);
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
        match &self.pdf {
            None => out.push_str("null"),
            Some(pdf) => {
                let (label, page) = match pdf {
                    Pdf::AssetReader { name, label, page } => {
                        out.push_str(r#"{"kind":"asset_reader","name":"#);
                        push_quoted(&mut out, &name.0);
                        (Some(label.as_str()), *page)
                    }
                    Pdf::OutsideReader {
                        fallback,
                        label,
                        page,
                    } => {
                        out.push_str(r#"{"kind":"outside_reader","fallback":"#);
                        match fallback {
                            Some(name) => push_quoted(&mut out, &name.0),
                            None => out.push_str("null"),
                        }
                        ((!label.is_empty()).then_some(label.as_str()), *page)
                    }
                };
                if let Some(label) = label {
                    out.push_str(r#","label":"#);
                    push_quoted(&mut out, label);
                }
                if let Some(p) = page {
                    use std::fmt::Write;
                    let _ = write!(out, r#","page":{p}"#);
                }
                out.push('}');
            }
        }
        out.push('}');
        out
    }
    fn of(route: Route) -> Link {
        Link { route, pdf: None }
    }
}

/// Decide the route and identities of one destination. O(destination bytes).
#[inline(never)]
pub fn classify(dest: Destination<'_>, origin: Origin) -> Link {
    if origin == Origin::PageIcon {
        return match dest {
            Destination::Link {
                url: Url::Search { v } | Url::File { v } | Url::PageRef { v },
                ..
            } => page_icon(v),
            Destination::Text(text) => page_icon(text),
            _ => Link::of(Route::RefusedMalformed),
        };
    }
    let (text, search) = match dest {
        Destination::Link { url } => match url {
            Url::BlockRef { v } => return Link::of(Route::BlockRef { id: v.clone() }),
            // OG `show-link?`: a bare Org reference to an asset or media file
            // is an image, so a file rather than a page.
            Url::PageRef { v } if origin == Origin::OrgBare && org_bare_image(v) => {
                (v.clone(), false)
            }
            // Design: a bare Org drive link names the drive file, not a page.
            Url::PageRef { v }
                if origin == Origin::OrgBare && is_drive(&decode_once(js_trim(v))) =>
            {
                return path_target(v, SchemeRoute::Drive, origin);
            }
            Url::PageRef { v } => return Link::of(Route::PageRef { name: v.clone() }),
            Url::Search { v } => (v.clone(), true),
            Url::File { v } | Url::EmbedData { v } => (v.clone(), false),
            Url::Complex {
                protocol: Some(p),
                link: Some(l),
            } => (complex_destination(p, l), false),
            // The parser always fills both fields.
            Url::Complex { .. } => return Link::of(Route::RefusedMalformed),
        },
        Destination::Text(arg) if origin == Origin::ImgMacro => {
            let url = arg.split_whitespace().next().unwrap_or_default();
            (url.to_owned(), false)
        }
        Destination::Text(text) => (text.to_owned(), false),
    };
    if origin == Origin::HtmlResource {
        return html_resource(&text);
    }
    let decision = scheme_route(&text);
    // Dotless scheme-less search targets, `C:/folder` included, are page references.
    if search
        && matches!(decision, SchemeRoute::Relative | SchemeRoute::Drive)
        && search_target_is_page(&text)
    {
        return Link::of(Route::PageRef { name: text });
    }
    match decision {
        SchemeRoute::Drop => Link::of(Route::Refused),
        SchemeRoute::Web => Link::of(web(text)),
        SchemeRoute::Mail => Link::of(Route::Mail),
        SchemeRoute::Defer(scheme) => Link::of(Route::AppScheme { scheme }),
        _ => path_target(&text, decision, origin),
    }
}

/// Classify a graph-relative or outside file link from an authored destination
/// and its already-computed anchor route (when known). Schemes, absolute
/// `file://` URLs, anchors, and dotless page-like destinations return `None`.
/// O(destination bytes).
pub fn file_link_target(dest: &str, decision: Option<AnchorRoute>) -> Option<FileTarget> {
    let mut path = js_trim(dest);
    let route = match decision {
        Some(d) if dest.as_bytes().first() == path.as_bytes().first() => d,
        _ => anchor_route(path),
    };
    if route == AnchorRoute::File {
        path = path.get(5..).unwrap_or_default();
        if matches!(path.as_bytes().first(), Some(b'/' | b'\\')) {
            return None;
        }
    } else if !route.is_scheme_less() {
        return None;
    }
    if matches!(path.as_bytes().first(), None | Some(b'#' | b'*')) {
        return None;
    }
    let slashed = slash(path);
    let decoded = strict_decode(&slashed).unwrap_or(slashed);
    if decoded.as_bytes().first() == Some(&b'/') || is_drive_slash(&decoded) {
        return Some(FileTarget::Outside {
            reason: OutsideReason::Absolute,
            path: decoded,
        });
    }
    if !decoded.as_bytes().contains(&b'.') {
        return None;
    }
    Some(match graph_relative(&decoded) {
        Route::OutsideFile { path, reason } => FileTarget::Outside { reason, path },
        Route::GraphFile { path } => FileTarget::Graph { path },
        _ => return None,
    })
}

/// Parse an absolute `file://` PDF URL without touching the filesystem.
/// Returns the decoded local or UNC path when the URL is a valid `file://`
/// PDF without query, fragment, NUL or invalid percent-escapes. O(URL bytes).
pub fn external_pdf_path(dest: &str) -> Option<String> {
    let after = after_file_slashes(dest)?;
    if before_suffix(after) != after {
        return None;
    }
    let slashed = slash(after);
    let (host, raw_path) = if slashed.starts_with('/') || is_drive(&slashed) {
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
    if let Some(rest) = decoded.strip_prefix('/').filter(|r| is_drive_slash(r)) {
        return Some(rest.to_owned());
    }
    Some(decoded)
}

/// The absolute `file:` URL a relative PDF file link names, or `None` to keep
/// its existing opener (bare `x.pdf`, paths resolving into `assets/`, plain
/// absolute paths, or missing graph root). O(path segments).
pub fn relative_pdf_file_url(dest: &str, target: &FileTarget, root: &str) -> Option<String> {
    let (absolute, target_path) = match target {
        FileTarget::Outside {
            reason: OutsideReason::Absolute,
            path,
        } => (true, path.as_str()),
        FileTarget::Outside { path, .. } | FileTarget::Graph { path } => (false, path.as_str()),
    };
    relative_pdf_url_parts(dest, absolute, target_path, root)
}

pub fn relative_pdf_url_parts(
    dest: &str,
    absolute: bool,
    target_path: &str,
    root: &str,
) -> Option<String> {
    if root.is_empty() || absolute {
        return None;
    }
    let trimmed = js_trim(dest);
    let has_file_or_sep = anchor_route(trimmed) == AnchorRoute::File
        || trimmed.bytes().any(|b| b == b'/' || b == b'\\');
    if !has_file_or_sep {
        return None;
    }
    let path = join_root(root, target_path);
    if path.as_bytes().contains(&0) || !is_pdf(&path) {
        return None;
    }
    let mut assets = join_root(root, "assets");
    assets.push('/');
    if path
        .as_bytes()
        .get(..assets.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(assets.as_bytes()))
    {
        return None;
    }
    Some(file_path_url(&path))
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
        if first && is_drive_root(part) {
            out.push_str(part);
        } else {
            push_uri_component(&mut out, part);
        }
        first = false;
    }
    out
}

/// The destination of a parser `Complex` URL, built from its fields as
/// Logseq does (`frontend/components/block.cljs`, `string-of-url`): the bare
/// `link` for the protocol `file` (exact case), otherwise
/// `protocol://link`. The parser drops what stood between `protocol:` and
/// `link`, so `C:x` and `C://x` (and `file://` and `file:////`) arrive alike
/// and are read alike, as in Logseq. O(link bytes).
pub fn complex_destination(protocol: &str, link: &str) -> String {
    if protocol == "file" {
        link.to_owned()
    } else {
        let mut out = String::with_capacity(protocol.len() + 3 + link.len());
        out.push_str(protocol);
        out.push_str("://");
        out.push_str(link);
        out
    }
}

/// Resolve a [`FileTarget`] against a POSIX or Windows graph root. O(path).
pub fn resolve_file_target(target: &FileTarget, root: &str) -> String {
    match target {
        FileTarget::Outside {
            reason: OutsideReason::Absolute,
            path,
        } => path.clone(),
        FileTarget::Outside { path, .. } | FileTarget::Graph { path } => join_root(root, path),
    }
}

/// Resolve a file target given its absoluteness flag and path.
pub fn resolve_target_path(absolute: bool, path: &str, root: &str) -> String {
    if absolute {
        path.to_owned()
    } else {
        join_root(root, path)
    }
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
                    if segments.last().is_some_and(|last| !is_drive_root(last)) {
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

/// A scheme-less, file: or drive destination: attachment, graph file, drive
/// file or outside file, with its PDF identity.
fn path_target(dest: &str, decision: SchemeRoute, origin: Origin) -> Link {
    let mut text = js_trim(dest);
    if matches!(decision, SchemeRoute::File) {
        text = text.get(5..).unwrap_or_default();
        if matches!(text.as_bytes().first(), Some(b'/' | b'\\')) {
            return file_url(dest.trim(), origin);
        }
    }
    if matches!(text.as_bytes().first(), None | Some(b'#' | b'*')) {
        return Link::of(Route::Fragment {
            href: dest.to_owned(),
        });
    }
    let (text, page) = if decision == SchemeRoute::Relative {
        page_suffix(text)
    } else {
        (text, None)
    };
    let attachment = (decision == SchemeRoute::Relative)
        .then(|| attachment_name(text))
        .flatten();
    let decoded = slash(&decode_once(text));
    let mut target = if is_drive(&decoded) {
        if decoded.as_bytes().get(2) != Some(&b'/') {
            // `C:docs` is relative to a drive's current folder: never opened.
            return Link::of(Route::RefusedMalformed);
        }
        Link::of(Route::Drive {
            path: normalize_drive(&decoded),
        })
    } else if let Some(name) = attachment {
        Link::of(Route::Attachment { name })
    } else if decoded.starts_with('/') {
        Link::of(Route::OutsideFile {
            path: decoded.clone(),
            reason: OutsideReason::Absolute,
        })
    } else if !decoded.contains('.') {
        return Link::of(Route::Fragment {
            href: dest.to_owned(),
        });
    } else {
        Link::of(graph_relative(&decoded))
    };
    if is_pdf(target.attachment().map_or(&decoded, AssetName::as_str)) {
        let last = |s: &str| s.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
        let reader = |name| Pdf::AssetReader {
            name,
            label: last(text),
            page,
        };
        let graph = matches!(target.route, Route::GraphFile { .. });
        target.pdf = if let Some(name) = target.attachment() {
            Some(reader(name.clone()))
        } else if graph && !decoded.contains('/') {
            Some(reader(AssetName(decoded)))
        } else if origin.opens_pdf_reader() {
            let fallback = graph.then(|| AssetName(last(&decoded)));
            Some(Pdf::OutsideReader {
                fallback,
                label: last(text),
                page,
            })
        } else {
            None
        };
    }
    target
}

/// The text after a leading `file://` (any case), if it has one.
fn after_file_slashes(url: &str) -> Option<&str> {
    url.get(..7)
        .filter(|p| p.eq_ignore_ascii_case("file://"))
        .and(url.get(7..))
}

fn file_url(url: &str, origin: Origin) -> Link {
    let mut target = Link::of(Route::FileUrl {
        url: url.to_owned(),
    });
    // A `file://` URL names a PDF when its path ends in `.pdf` and it carries
    // no query or fragment (no URL parser: it would double the wasm module).
    let pdf = after_file_slashes(url).is_some()
        && before_suffix(url) == url
        && !url.contains("%00")
        && is_pdf(&percent_decode(url));
    if origin.opens_pdf_reader() && pdf {
        target.pdf = Some(Pdf::OutsideReader {
            fallback: None,
            label: String::new(),
            page: None,
        });
    }
    target
}

/// The name after the first folder literally written `assets` (any case). A
/// separator may be `/`, `\` or an escaped backslash; the remainder is decoded
/// once and normalized. None when no such folder occurs. O(bytes).
fn attachment_name(raw: &str) -> Option<AssetName> {
    let rest = slash(&decode_once(attachment_path(raw)?));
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

fn normalize_drive(path: &str) -> String {
    let (drive, rest) = path.split_at_checked(2).unwrap_or((path, ""));
    let mut segments = vec![drive];
    push_segments(&mut segments, rest, true);
    let mut out = segments.join("/");
    if segments.len() == 1 {
        out.push('/');
    }
    out
}

/// Raw HTML and Hiccup resources: only an absolute local `<img src>` is read;
/// everything else stays with the browser.
fn html_resource(src: &str) -> Link {
    let file = after_file_slashes(src);
    let local = src.starts_with('/') && !src.starts_with("//")
        || file.is_some()
        || src.starts_with("\\\\")
        || is_drive(src) && matches!(src.as_bytes().get(2), Some(b'/' | b'\\'));
    if !local {
        return Link::of(match anchor_route(src) {
            AnchorRoute::Web => web(src.to_owned()),
            AnchorRoute::Drop | AnchorRoute::Defer | AnchorRoute::Mail => Route::Refused,
            _ => Route::Fragment {
                href: src.to_owned(),
            },
        });
    }
    let path = file.unwrap_or(src);
    let path = strict_decode(path).unwrap_or_else(|| path.to_owned());
    // `/C:/x` names the drive path `C:/x`.
    let drive = path
        .strip_prefix('/')
        .filter(|rest| is_drive(rest) && matches!(rest.as_bytes().get(2), Some(b'/' | b'\\')));
    Link::of(match drive {
        Some(drive) => Route::Drive {
            path: drive.to_owned(),
        },
        None if is_drive(&path) => Route::Drive { path },
        None => Route::OutsideFile {
            path,
            reason: OutsideReason::Absolute,
        },
    })
}

/// Page icons keep their page-relative rule; a malformed escape or a `:`, `\`,
/// `?`, `#` or leading `/` refuses the icon.
fn page_icon(value: &str) -> Link {
    match icon_path(value, true) {
        Some(path) => Link::of(Route::PageRelative { path }),
        None => Link::of(Route::RefusedMalformed),
    }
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
        local_path = decode_once(page_suffix(js_trim(target)).0);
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

fn extension(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(_, ext)| ext)
}

pub fn is_pdf(name: &str) -> bool {
    let b = name.as_bytes();
    b.split_last_chunk::<4>()
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case(b".pdf"))
}

fn is_drive(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn is_drive_slash(path: &str) -> bool {
    is_drive(path) && path.as_bytes().get(2) == Some(&b'/')
}

#[inline(never)]
fn slash(s: &str) -> String {
    s.replace('\\', "/")
}

fn is_drive_root(segment: &str) -> bool {
    segment.len() == 2 && is_drive(segment)
}

/// OG `search-link-cp`: a dotless search target is a page, unless blank, an
/// anchor (`#x`, `*x`) or a block reference. O(bytes).
fn search_target_is_page(v: &str) -> bool {
    // Byte tests: `#`, `*` and `.` are ASCII.
    let b = v.as_bytes();
    if js_blank(v)
        || b.first() == Some(&b'#')
        || (b.first() == Some(&b'*') && b.last() != Some(&b'*'))
        || b.contains(&b'.')
    {
        return false;
    }
    !is_block_ref(v)
}

fn is_block_ref(v: &str) -> bool {
    // `((` + a hyphenated 8-4-4-4-12 hex id + `))`.
    let [b'(', b'(', id @ .., b')', b')'] = v.as_bytes() else {
        return false;
    };
    id.len() == 36
        && id.iter().enumerate().all(|(i, &c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

/// The one decoder of file names: an invalid escape stays literal.
fn decode_once(s: &str) -> String {
    percent_decode(s)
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
fn push_quoted(out: &mut String, v: &str) {
    out.push_str(&serde_json::to_string(v).unwrap_or_default());
}

/// ECMAScript `encodeURIComponent`: leaves `A-Z a-z 0-9 - _ . ! ~ * ' ( )`
/// literal and percent-encodes every other UTF-8 byte in uppercase hex.
#[inline(never)]
fn push_uri_component(out: &mut String, s: &str) {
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
