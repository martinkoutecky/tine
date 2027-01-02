//! The styles that the user has written for a graph (chapter 17): what stands in its `logseq/custom.css`, for its windows. Nobody here
//! reads CSS; only whether the file ends in the middle, and whether it names something of the web, which a window fetches for no style.
use authority::{Running, STYLES, Touched};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use ts_rs::TS;

/// When a graph that has styles was open last, in seconds.
const LAST: &str = "styles";
/// Whoever starts Tine again so soon, in seconds, may see nothing because of them: he is asked. It decides nothing else.
const SOON: u64 = 120;

/// What a window hears of them, at first and whenever it is otherwise.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
pub struct OwnStyles {
    /// `null`: there are none. While the file can't be used: as it was when it last could.
    pub text: Option<String>,
    /// He has switched them off, until Tine is started again.
    pub are_off: bool,
    pub trouble: Option<StylesTrouble>,
    /// They name something of the web, which is not fetched; that is said once, by one window.
    pub name_the_web: bool,
    /// This device has not had any in this graph before: one window says once how they are switched off, before he needs it.
    pub are_new: bool,
}

/// Why the file is not in force as it stands now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub enum StylesTrouble {
    Unread(String),
    /// It ends in the middle of a rule: another program is still writing it, or a bracket is missing.
    CutOff,
}

#[derive(Default)]
struct Known {
    is_read: bool,
    text: Option<String>,
    trouble: Option<StylesTrouble>,
    names_the_web: bool,
}

/// Those of one graph.
pub(crate) struct Styles {
    graph: Running,
    known: Mutex<Known>,
    /// Of the whole process.
    are_off: Arc<AtomicBool>,
    is_web_told: AtomicBool,
    are_new: AtomicBool,
    /// Tine was ended just before this start, and had them.
    is_soon: bool,
}

impl Styles {
    /// `heard`: they are otherwise now.
    pub(crate) fn of(graph: &Running, are_off: Arc<AtomicBool>, heard: impl Fn(&Self) + Send + 'static) -> Arc<Self> {
        let last = graph.own().remembered(LAST).and_then(|bytes| String::from_utf8(bytes).ok()?.parse::<u64>().ok());
        let styles = Arc::new(Styles {
            graph: graph.clone(),
            known: Mutex::default(),
            are_off,
            is_web_told: AtomicBool::new(false),
            are_new: AtomicBool::new(last.is_none()),
            is_soon: last.is_some_and(|last| now().checked_sub(last).is_some_and(|since| since <= SOON)),
        });
        let (touched, own) = (graph.touched(), styles.clone());
        thread::spawn(move || {
            own.are_seen(); // also if Tine is killed
            let may_be = |touched: &Touched| !matches!(touched, Touched::File(file) if file != STYLES);
            for _ in touched.into_iter().filter(may_be).filter(|_| own.looks()) {
                heard(&own);
                own.are_seen();
            }
        });
        styles
    }

    /// For a window, and the first that hears it says what is said once.
    pub(crate) fn said(&self) -> OwnStyles {
        let known = self.known();
        let name_the_web = known.names_the_web && !self.is_web_told.swap(true, Relaxed);
        let are_new = known.text.is_some() && self.are_new.swap(false, Relaxed);
        let (text, trouble) = (known.text.clone(), known.trouble.clone());
        OwnStyles { text, are_off: self.are_off.load(Relaxed), trouble, name_the_web, are_new }
    }

    /// He may have ended Tine because of them.
    pub(crate) fn may_lock_out(&self) -> bool {
        self.is_soon && self.known().text.is_some()
    }

    /// Said at the start, and when Tine ends or lets the graph go.
    pub(crate) fn are_seen(&self) {
        if self.known().text.is_some() {
            let _ = self.graph.own().remember(LAST, now().to_string().as_bytes()); // without it he is not asked, no more
        }
    }

    /// Read by whoever asks first, so that the first picture of the first window has them.
    fn known(&self) -> MutexGuard<'_, Known> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if !known.is_read {
            self.reads(&mut known);
        }
        known
    }

    fn looks(&self) -> bool {
        self.reads(&mut self.known.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Whether anything is otherwise.
    fn reads(&self, known: &mut Known) -> bool {
        known.is_read = true;
        let came = match self.graph.styles() {
            Ok(None) => {
                known.is_read = false; // it changes just now, so it is heard of again
                return false;
            }
            Ok(Some(Some(bytes))) => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                match is_whole(&text) {
                    false => Err(StylesTrouble::CutOff),
                    true if without_comments(&text).trim().is_empty() => Ok(None), // it says nothing, so nobody has to do without
                    true => Ok(Some(text)),
                }
            }
            // a folder that is away takes no styles with it
            Ok(Some(None)) if !self.graph.is_there() => return false,
            Ok(Some(None)) => Ok(None),
            Err(why) => Err(StylesTrouble::Unread(why.to_string())),
        };
        let is_other = match &came {
            Ok(text) => known.trouble.is_some() || *text != known.text,
            Err(trouble) => known.trouble.as_ref() != Some(trouble),
        };
        known.trouble = came.as_ref().err().cloned();
        if let Ok(text) = came {
            known.names_the_web = text.as_deref().is_some_and(names_the_web);
            known.text = text;
        }
        is_other
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// No comment, no text in quotes and no bracket is open at the end, by the rules of CSS for these. Whoever reads CSS closes them
/// by himself, and so would take half a rule for a whole one.
fn is_whole(css: &str) -> bool {
    let mut open = Vec::new();
    let mut rest = css.chars();
    while let Some(sign) = rest.next() {
        match sign {
            '\\' => _ = rest.next(),
            '/' if rest.as_str().starts_with('*') => match rest.as_str()[1..].split_once("*/") {
                Some((_, behind)) => rest = behind.chars(),
                None => return false,
            },
            '"' | '\'' => loop {
                match rest.next() {
                    Some('\\') => _ = rest.next(),
                    Some('\n') => break, // it ends with its line, as a mistake
                    Some(other) if other == sign => break,
                    Some(_) => {}
                    None => return false,
                }
            },
            '(' if is_bare_address(rest.as_str(), css) => match rest.as_str().split_once(')') {
                Some((_, behind)) => rest = behind.chars(),
                None => return false,
            },
            '{' => open.push('}'),
            '(' => open.push(')'),
            '[' => open.push(']'),
            '}' | ')' | ']' if open.last() == Some(&sign) => _ = open.pop(),
            _ => {}
        }
    }
    open.is_empty()
}

/// In `url(data:…)` without quotes no sign means anything but the bracket that closes it. `rest` is what stands in `css` behind the `(`.
fn is_bare_address(rest: &str, css: &str) -> bool {
    let before = &css.as_bytes()[..css.len() - rest.len() - 1];
    let is_address = before.len() >= 3 && before[before.len() - 3..].eq_ignore_ascii_case(b"url");
    is_address && !rest.trim_start().starts_with(['"', '\''])
}

fn without_comments(css: &str) -> String {
    let mut said = String::new();
    let mut rest = css;
    while let Some((before, comment)) = rest.split_once("/*") {
        said += before;
        rest = comment.split_once("*/").map_or("", |(_, behind)| behind);
    }
    said + rest
}

/// An address there, or another sheet. Only for what he is told: what is fetched, the window's own rule decides (`app/tauri.conf.json`).
fn names_the_web(css: &str) -> bool {
    let said = without_comments(css).to_ascii_lowercase();
    let is_far = |address: &str| {
        let address = address.trim_start().trim_start_matches(['"', '\'']).trim_start();
        ["http:", "https:", "//"].iter().any(|begins| address.starts_with(begins))
    };
    said.contains("@import") || said.split("url(").skip(1).any(is_far)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_ends_in_the_middle() {
        for whole in [
            "",
            "a { color: red }",
            "/* { */ a::before { content: \"}\\\"{\" }",
            "a { background: url(data:x;'{) }",
            "a[b='{'] { c: d('(') }\n\\{",
            "} a { }",
            "a { content: \"x\n } b { }",
        ] {
            assert!(is_whole(whole), "{whole}");
        }
        for half in [
            "a {",
            "a { color: red",
            "a { } /* b",
            "a { } b { content: '",
            "@media print { a { }",
            "a { b: url(x",
            "a[",
        ] {
            assert!(!is_whole(half), "{half}");
        }
    }

    #[test]
    fn what_names_the_web() {
        for named in [
            "@import 'x.css';",
            "a { background: url( \"https://a.b/c\") }",
            "@font-face { src: URL(//a.b/c) }",
            "/* a */ a { b: url(http://c) }",
        ] {
            assert!(names_the_web(named), "{named}");
        }
        for not in ["", "/* @import url(https://a) */", "a { b: url(data:x), url('#c') } /* https://a.b */"] {
            assert!(!names_the_web(not), "{not}");
        }
    }
}
