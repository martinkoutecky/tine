//! PDF targets, link classification, reader messages, and session-approved outside PDFs (design/24-pdf.md).
use crate::device::{Dress, InLanguage, PdfTone};
use crate::files::{MOST, part_of, version_from};
use crate::{File, NoFile};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use store::outside;
use ts_rs::TS;

/// Largest outside PDF we will serve through `store::outside::part` , as `MAX_FILE_BYTES` in limits.ts.
const MAX_OUTSIDE_BYTES: u64 = (1 << 31) - 1;
/// Maximum page number accepted from a `#page=N` fragment.
const MAX_PAGE: u32 = 10_000;

/// Which PDF a view shows (22, O5; design/24-pdf.md).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum PdfFile {
    /// Path relative to the graph folder (`assets/...`), read via `store::Parts`.
    Graph(String),
    /// Full path outside the graph; never read without explicit approval in this process.
    Outside(String),
}

/// Last remembered reading position for a PDF in this graph's drawer (never in the graph folder).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PdfPlace {
    pub file: PdfFile,
    pub kept: String,
}

/// How a link asks to be opened (17, frame.ts).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum OpenHow {
    #[default]
    Here,
    Tab,
    Front,
    Panel,
    Split,
}

/// Messages sent from the notes window to an isolated PDF reader view (17, H11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ToReader {
    /// Open or reload a PDF at this `tine-file://` address.
    Load {
        address: String,
        name: String,
        outside: bool,
        page: Option<u32>,
        kept: Option<String>,
        search: Option<String>,
        tone: PdfTone,
        dress: Dress,
        language: InLanguage,
        size: u32,
    },
    /// Jump an already-open document to a 1-based page number.
    Jump { page: u32 },
    /// Update visual appearance when device settings change. `size`: of everything but the pages, as `Device` has it.
    Dress { tone: PdfTone, dress: Dress, language: InLanguage, size: u32 },
    /// Run a reader-local action invoked from the notes window or command palette.
    Command(ReaderCommand),
    /// Focus the reader document.
    Focus,
}

/// Reader-local commands that can be triggered from the window or shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ReaderCommand {
    Find,
    FindNext,
    FindPrev,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    FitWidth,
    FitPage,
    ToggleOutline,
    Rotate,
    /// Back from a link inside it, and forward again.
    Back,
    Forward,
}

/// Messages sent from an isolated PDF reader view back to its notes window (17, H11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum FromReader {
    /// The reader page loaded and is ready to receive `ToReader::Load`.
    Ready,
    /// The target page finished rendering sharply (uncovers a renewed webview).
    Sharp,
    /// Reading position at rest; `calm` is true when safe to renew: all is drawn, elsewhere than where it was opened, nothing selected,
    /// no field focused. What isn't calm is told at once when it was before.
    Place { kept: String, calm: bool, search: Option<String> },
    /// Whether it can go back from a link inside it, and forward again.
    Ways { back: bool, forward: bool },
    /// It has done one `ToReader::Command`: what is typed from now on goes where that has led.
    Did,
    /// It has the keyboard now. On Linux the app sees that itself.
    Focused,
    /// Tab moved past the first or last focusable element inside the reader (17, H11).
    Leave { backward: bool },
    /// User changed the light/warm/dark page tone from the reader toolbar.
    SetTone(PdfTone),
    /// User asked to open a second view of the same PDF.
    SecondView,
    /// User asked to reload the PDF (e.g. after it changed on disk).
    Reload,
    /// Undo was pressed where nothing can be undone: it is for the notes. `again`: Redo.
    Undo { again: bool },
    /// He wants the file in the program that this computer has for it.
    OpenElsewhere,
    /// User clicked an external link inside the PDF: always confirm before opening.
    OpenExternal { address: String },
}

/// Logical rectangle of a child reader webview inside its notes window.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct ReaderBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Events delivered from `app` to a notes window about its child PDF reader webviews.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ReaderEvent {
    From { id: String, message: FromReader },
    Died { id: String },
}

/// Result of classifying a link address as a local PDF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PdfLink {
    pub(crate) file: PdfFile,
    pub(crate) page: Option<u32>,
}

/// Classifies a link target from a note as an in-graph PDF, an outside PDF, or neither (web/other file).
/// Never touches the filesystem (spec/11 Closed).
pub(crate) fn classify(graph_folder: &Path, address: &str) -> Option<PdfLink> {
    if address.is_empty() || address.chars().any(|c| c.is_control()) {
        return None;
    }
    let (base, page) = split_page_fragment(address);
    let (raw_path, from_file_scheme) = strip_scheme(base)?;
    let decoded = unescape_lenient(raw_path);
    let decoded = if from_file_scheme
        && let Some(stripped) = decoded.strip_prefix('/')
        && has_drive_prefix(stripped)
    {
        stripped.to_owned()
    } else {
        decoded
    };
    if decoded.is_empty() || decoded.chars().any(|c| c.is_control()) || !ends_with_pdf(&decoded) {
        return None;
    }
    if !is_absolute_path(&decoded) {
        if let Some(in_graph) = asset_path(&decoded) {
            return Some(PdfLink { file: PdfFile::Graph(in_graph), page });
        }
        let resolved = normalize_path(&graph_folder.join(&decoded));
        // A relative path like `../graph/assets/x.pdf` that resolves into graph/assets/ is still treated as outside
        // unless written as a clean `assets/...` link, so nothing bypasses M2 silently.
        return Some(PdfLink { file: PdfFile::Outside(resolved.display().to_string()), page });
    }
    let resolved = normalize_path(Path::new(&decoded));
    Some(PdfLink { file: PdfFile::Outside(resolved.display().to_string()), page })
}

/// Only a final `#page=N` counts; any other `#` is part of the file name (spec/11).
pub(crate) fn split_page_fragment(address: &str) -> (&str, Option<u32>) {
    let Some((before, frag)) = address.rsplit_once('#') else {
        return (address, None);
    };
    let Some((key, val)) = frag.split_once('=') else {
        return (address, None);
    };
    if !key.eq_ignore_ascii_case("page") || val.is_empty() || !val.bytes().all(|b| b.is_ascii_digit()) {
        return (address, None);
    }
    let page = val.parse::<u32>().unwrap_or(MAX_PAGE).clamp(1, MAX_PAGE);
    (before, Some(page))
}

/// Returns `(path, is_file_scheme)` if this address is a local path or `file:` URL, or `None` for any other scheme
/// (such as `https:`, `mailto:`, `javascript:`, `zotero:`).
fn strip_scheme(base: &str) -> Option<(&str, bool)> {
    let Some((scheme, rest)) = base.split_once(':') else {
        return Some((base, false));
    };
    let is_scheme = scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    if !is_scheme {
        // Plain path containing a colon (e.g. `paper:v2.pdf` or Windows `C:\...`).
        return Some((base, false));
    }
    if !scheme.eq_ignore_ascii_case("file") {
        return None;
    }
    if let Some(after) = rest.strip_prefix("///") {
        // `file:///path` -> `/path` (keep leading slash).
        return Some((&rest[2..], true)).filter(|_| !after.is_empty());
    }
    if let Some(after) = rest.strip_prefix("//") {
        // `file://localhost/path` -> `/path`; remote host `file://host/path` is not local.
        let (host, _) = after.split_once('/')?;
        return host.eq_ignore_ascii_case("localhost").then(|| (&after[host.len()..], true));
    }
    // Org `[[file:../assets/x.pdf]]` or `[[file:/tmp/x.pdf]]`
    (!rest.is_empty()).then_some((rest, true))
}

fn ends_with_pdf(path: &str) -> bool {
    path.len() > 4 && path.as_bytes()[path.len() - 4..].eq_ignore_ascii_case(b".pdf")
}

fn has_drive_prefix(path: &str) -> bool {
    path.len() >= 3
        && path.as_bytes()[0].is_ascii_alphabetic()
        && path.as_bytes()[1] == b':'
        && (path.as_bytes()[2] == b'/' || path.as_bytes()[2] == b'\\')
}

fn is_absolute_path(path: &str) -> bool {
    path.starts_with('/') || has_drive_prefix(path)
}

/// Dots and slashes at the front dropped (spec/03); must remain a clean `assets/...` PDF with no `..` inside.
fn asset_path(decoded: &str) -> Option<String> {
    let trimmed = decoded.trim_start_matches(['.', '/']);
    if !trimmed.starts_with("assets/") {
        return None;
    }
    if trimmed.split('/').any(|s| s.is_empty() || s == "." || s == "..") {
        return None;
    }
    (page::file_type(trimmed) == Some("application/pdf")).then(|| trimmed.to_owned())
}

/// Percent-decodes valid UTF-8 `%XX` sequences while leaving stray `%` untouched (as `page::names::unescape` does).
fn unescape_lenient(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

/// Lexically resolves `.` and `..` without touching the filesystem, keeping Unix `/` and Windows `C:` roots intact.
fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    let mut has_drive_root = false;
    for (idx, comp) in path.components().enumerate() {
        if idx == 0
            && let Component::Normal(s) = comp
            && let Some(text) = s.to_str()
            && text.len() == 2
            && text.as_bytes()[0].is_ascii_alphabetic()
            && text.as_bytes()[1] == b':'
        {
            has_drive_root = true;
            out.push(s);
            continue;
        }
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                let at_root = out.components().count() == 1
                    && (has_drive_root || matches!(out.components().next(), Some(Component::RootDir)));
                if !at_root && !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The PDFs outside the graph that the user has allowed since this process began (spec/11, Closed). Nothing of it is kept.
#[derive(Clone, Default)]
pub(crate) struct OutsidePdfs(Arc<Mutex<Vec<Arc<OutsidePdf>>>>);

/// Its place in the list is its name in addresses.
struct OutsidePdf {
    path: PathBuf,
    /// Held while one looks how it stands and says so: what is said last was seen last.
    looks: Mutex<()>,
}

impl OutsidePdfs {
    fn allowed(&self) -> MutexGuard<'_, Vec<Arc<OutsidePdf>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The user has seen the whole path and said yes. The file isn't touched here.
    pub(crate) fn approve(&self, path: &Path) {
        let mut allowed = self.allowed();
        if !allowed.iter().any(|pdf| pdf.path == path) {
            allowed.push(Arc::new(OutsidePdf { path: path.to_owned(), looks: Mutex::default() }));
        }
    }

    pub(crate) fn is_approved(&self, path: &Path) -> bool {
        self.allowed().iter().any(|pdf| pdf.path == path)
    }

    /// Tells by a thread of its own at which address (`.outside/NUMBER?VERSION`) it can be read now, as a drive may be slow or
    /// not answer at all (N15). `None`: not allowed, and then the file isn't touched; or it can't be read.
    pub(crate) fn stands(&self, path: &str, tells: impl FnOnce(Option<String>) + Send + 'static) {
        let found = self.allowed().iter().cloned().enumerate().find(|(_, pdf)| pdf.path == Path::new(path));
        let Some((number, pdf)) = found else { return tells(None) };
        std::thread::spawn(move || {
            let _one = pdf.looks.lock().unwrap_or_else(PoisonError::into_inner);
            tells(versioned(&pdf.path).map(|version| format!(".outside/{number}?{version}")));
        });
    }

    /// Serves a byte range of a session-approved outside PDF via `store::outside::part` (design/24-pdf.md).
    pub(crate) fn read_part(&self, address: &str, range: Option<&str>) -> Result<File, NoFile> {
        let (path_part, version) = address.strip_prefix('/').and_then(|a| a.split_once('?')).ok_or(NoFile::Nothing)?;
        let decoded = crate::files::decoded(path_part).ok_or(NoFile::Nothing)?;
        let number = decoded.strip_prefix(".outside/").and_then(|n| n.parse::<usize>().ok()).ok_or(NoFile::Nothing)?;
        let pdf = self.allowed().get(number).cloned().ok_or(NoFile::Nothing)?;
        let size = version.split_once('-').and_then(|(size, _)| size.parse::<u64>().ok()).ok_or(NoFile::Nothing)?;
        if size == 0 || size > MAX_OUTSIDE_BYTES {
            return Err(NoFile::Nothing);
        }
        let part = match range {
            Some(range) => Some(part_of(range, size).ok_or(NoFile::Beyond(size))?),
            None => None,
        };
        let (from, length) = part.unwrap_or((0, size));
        if part.is_none() && length > MOST {
            return Err(NoFile::Nothing);
        }
        let read = outside::part(&pdf.path, from, length).ok().ok_or(NoFile::Nothing)?;
        if version_from(read.size, read.time) != version || read.bytes.len() as u64 != length {
            return Err(NoFile::Nothing);
        }
        Ok(File { kind: "application/pdf", bytes: read.bytes, from: part.map(|(f, _)| f), size })
    }
}

fn versioned(path: &Path) -> Option<String> {
    let part = outside::part(path, 0, 0).ok()?;
    if part.size == 0 || part.size > MAX_OUTSIDE_BYTES {
        return None;
    }
    Some(version_from(part.size, part.time))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_graph_outside_and_web_pdf_links() {
        let graph = Path::new("/tmp/my-graph");
        // the ways outside are written as the system does
        let classify = |graph: &Path, address: &str| {
            let mut link = classify(graph, address)?;
            if let (true, PdfFile::Outside(path)) = (cfg!(windows), &mut link.file) {
                *path = path.replace('\\', "/");
            }
            Some(link)
        };
        assert_eq!(
            classify(graph, "../assets/Attention.pdf"),
            Some(PdfLink { file: PdfFile::Graph("assets/Attention.pdf".into()), page: None })
        );
        assert_eq!(
            classify(graph, "../assets/Attention.pdf#page=2"),
            Some(PdfLink { file: PdfFile::Graph("assets/Attention.pdf".into()), page: Some(2) })
        );
        assert_eq!(
            classify(graph, "assets/a%20b#1.pdf#page=17"),
            Some(PdfLink { file: PdfFile::Graph("assets/a b#1.pdf".into()), page: Some(17) })
        );
        assert_eq!(
            classify(graph, "assets/a#1.pdf"),
            Some(PdfLink { file: PdfFile::Graph("assets/a#1.pdf".into()), page: None })
        );
        assert_eq!(
            classify(graph, "file:../assets/Field%20study%20(v2).pdf#page=3"),
            Some(PdfLink { file: PdfFile::Graph("assets/Field study (v2).pdf".into()), page: Some(3) })
        );
        assert_eq!(
            classify(graph, "file:///home/ada/paper.pdf#page=5"),
            Some(PdfLink { file: PdfFile::Outside("/home/ada/paper.pdf".into()), page: Some(5) })
        );
        assert_eq!(
            classify(graph, "file:///C:/x.pdf"),
            Some(PdfLink { file: PdfFile::Outside("C:/x.pdf".into()), page: None })
        );
        assert_eq!(
            classify(graph, "file://localhost/C:/x.pdf#page=2"),
            Some(PdfLink { file: PdfFile::Outside("C:/x.pdf".into()), page: Some(2) })
        );
        assert_eq!(
            classify(graph, "file:///C%3A/a/../x.pdf"),
            Some(PdfLink { file: PdfFile::Outside("C:/x.pdf".into()), page: None })
        );
        assert_eq!(
            classify(graph, "file:///C:/../../x.pdf"),
            Some(PdfLink { file: PdfFile::Outside("C:/x.pdf".into()), page: None })
        );
        assert_eq!(
            classify(graph, "file:/home/ada/paper.pdf"),
            Some(PdfLink { file: PdfFile::Outside("/home/ada/paper.pdf".into()), page: None })
        );
        assert_eq!(
            classify(graph, "../other/secret.pdf"),
            Some(PdfLink { file: PdfFile::Outside("/tmp/other/secret.pdf".into()), page: None })
        );
        assert_eq!(
            classify(graph, "../assets/../../etc/secret.pdf"),
            Some(PdfLink { file: PdfFile::Outside("/etc/secret.pdf".into()), page: None })
        );
        assert_eq!(classify(graph, "https://example.org/paper.pdf"), None);
        assert_eq!(classify(graph, "http://example.org/paper.pdf#page=2"), None);
        assert_eq!(classify(graph, "javascript:alert(1).pdf"), None);
        assert_eq!(classify(graph, "file://remotehost/share/paper.pdf"), None);
        assert_eq!(classify(graph, "../assets/pic.png"), None);
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // the test puts files where the store finds them
    fn outside_pdfs_require_session_approval_and_detect_changes() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-outside-pdf");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("sample-{}.pdf", std::process::id()));
        std::fs::write(&file, b"%PDF-1.4\n0123456789abcdef").unwrap();

        let outside = OutsidePdfs::default();
        let stands = || {
            let (tell, hear) = std::sync::mpsc::channel();
            outside.stands(file.to_str().unwrap(), move |address| tell.send(address).unwrap());
            hear.recv().unwrap()
        };
        assert_eq!(stands(), None);
        outside.approve(&file);
        let addr = stands().unwrap();
        assert!(addr.starts_with(".outside/0?"));
        let full = format!("/{addr}");
        let part = outside.read_part(&full, Some("bytes=9-14")).unwrap();
        assert_eq!(part.bytes, b"012345");
        assert_eq!(part.from, Some(9));
        // Backward seek works too.
        let head = outside.read_part(&full, Some("bytes=0-4")).unwrap();
        assert_eq!(head.bytes, b"%PDF-");
        // Changing the file invalidates the old versioned address immediately.
        std::fs::write(&file, b"%PDF-1.4\nchanged-contents-longer").unwrap();
        assert_eq!(outside.read_part(&full, Some("bytes=0-4")), Err(NoFile::Nothing));
        let _ = std::fs::remove_file(&file);
    }
}
