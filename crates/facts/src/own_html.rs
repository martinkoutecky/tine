//! HTML that somebody has written into a note, on a website (chapter 15): tables, drawings and styles are shown, and nothing of it
//! runs, asks somebody else for anything but a picture, or reaches beyond its place. So what comes out is written anew from what
//! is known to be harmless, and never what came in.
use crate::html::escape;
use crate::take::{AddressKind, address_kind};

/// What is in these is no text for readers.
const DROPPED: [&str; 12] = [
    "script", "style", "title", "template", "noscript", "iframe", "object", "textarea", "select", "xmp", "noembed",
    "noframes",
];
const EMPTY: [&str; 6] = ["br", "hr", "img", "col", "wbr", "stop"];
const KNOWN: &str = "a abbr article aside b bdi bdo big blockquote br caption center circle cite code col colgroup dd del details \
    dfn div dl dt ellipse em figcaption figure font footer g h1 h2 h3 h4 h5 h6 header hr i img ins kbd li line \
    mark ol p path polygon polyline pre q rect rp rt ruby s samp section small span strike strong sub summary \
    sup svg table tbody td text tfoot th thead time tr tspan tt u ul var";
/// Names of attributes whose values are words, numbers or colours.
const PLAIN: &str = "align alt bgcolor border cellpadding cellspacing class color colspan cx cy d dir dx dy face fill \
    fill-opacity fill-rule font-family font-size font-style font-weight headers height lang opacity open points \
    preserveaspectratio r reversed role rowspan rx ry scope size span start stroke stroke-dasharray \
    stroke-linecap stroke-linejoin stroke-opacity stroke-width text-anchor title transform type valign viewbox \
    width x x1 x2 y y1";
fn is_in(names: &str, name: &str) -> bool {
    names.split(' ').any(|one| one == name)
}

/// Deeper than anybody writes.
const DEEPEST: usize = 100;

/// `is_meant`: written for a page outside of Tine, so a style sheet in it is one. `in_link`: no link can stand there. `file`: where
/// a file beside the notes lies, if it goes along.
pub(crate) fn harmless(html: &str, is_meant: bool, in_link: bool, file: &dyn Fn(&str) -> Option<String>) -> String {
    let (mut out, mut open, mut rest) = (String::new(), Vec::<String>::new(), html);
    while let Some(at) = rest.find('<') {
        text(&mut out, &rest[..at]);
        rest = &rest[at..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let Some((tag, behind)) = Tag::read(rest) else {
            // `<!DOCTYPE`, `<?`: nothing to be read; else a sign like any other
            let end = if rest.starts_with("<!") || rest.starts_with("<?") { rest.find('>') } else { None };
            match end {
                Some(end) => rest = &rest[end + 1..],
                None => {
                    out.push_str("&lt;");
                    rest = &rest[1..];
                }
            }
            continue;
        };
        rest = behind;
        let name = tag.name.as_str();
        if tag.is_end {
            if let Some(at) = open.iter().rposition(|open| open == name) {
                open.drain(at..).rev().for_each(|open| out.push_str(&format!("</{open}>")));
            }
        } else if DROPPED.contains(&name) {
            let (inside, behind) = until_end_of(rest, name);
            match name {
                "style" if is_meant && is_harmless_style(inside) => {
                    out.push_str(&format!("<style>{inside}</style>"));
                }
                "iframe" if !in_link => {
                    if let Some(source) = tag.value("src").filter(|to| address_kind(to) == AddressKind::WebOrMail) {
                        let (to, words) = (escape(source, true), escape(source, false));
                        out.push_str(&format!("<a href=\"{to}\" rel=\"noreferrer\">{words}</a>"));
                    }
                }
                _ => {}
            }
            rest = behind;
        } else if is_in(KNOWN, name)
            && open.len() < DEEPEST
            && !(name == "a" && (in_link || open.iter().any(|o| o == "a")))
        {
            let attributes = tag.harmless(file);
            if name == "img" && !attributes.contains(" src=") {
                text(&mut out, tag.value("alt").unwrap_or_default());
                continue;
            }
            out.push_str(&format!("<{name}{attributes}>"));
            if !EMPTY.contains(&name) {
                open.push(name.to_owned());
                if tag.ends_itself && is_of_drawing(name) {
                    open.pop();
                    out.push_str(&format!("</{name}>"));
                }
            }
        }
    }
    text(&mut out, rest);
    open.iter().rev().for_each(|open| out.push_str(&format!("</{open}>")));
    out
}

/// In HTML a slash at the end means something only there.
fn is_of_drawing(name: &str) -> bool {
    ["circle", "ellipse", "g", "line", "path", "polygon", "polyline", "rect", "svg", "text", "tspan"].contains(&name)
}

/// Signs like `&nbsp;` stay what they are.
fn text(out: &mut String, text: &str) {
    for (i, part) in text.split('&').enumerate() {
        let is_sign = part.split_once(';').is_some_and(|(name, _)| {
            (1..=32).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#')
        });
        if i > 0 {
            out.push_str(if is_sign { "&" } else { "&amp;" });
        }
        out.push_str(&escape(part, false));
    }
}

/// What stands before `</name`, and what behind its `>`.
fn until_end_of<'t>(text: &'t str, name: &str) -> (&'t str, &'t str) {
    let end = format!("</{name}");
    let at = (0..text.len())
        .find(|at| text.as_bytes()[*at..].get(..end.len()).is_some_and(|s| s.eq_ignore_ascii_case(end.as_bytes())));
    let Some(at) = at else { return (text, "") };
    (&text[..at], text[at..].find('>').map_or("", |end| &text[at + end + 1..]))
}

/// It fetches nothing, and hides nothing from this reading.
fn is_harmless_style(style: &str) -> bool {
    let style = style.to_ascii_lowercase();
    !["url", "image", "@import", "@font-face", "src", "expression", "behavior", "binding", "\\", "<", "/*", "position"]
        .iter()
        .any(|sign| style.contains(sign))
}

struct Tag {
    name: String,
    is_end: bool,
    ends_itself: bool,
    /// As written, in order, the names in small letters.
    attributes: Vec<(String, String)>,
}

impl Tag {
    /// And what stands behind it. `None`: it is none, or isn't closed.
    fn read(text: &str) -> Option<(Tag, &str)> {
        let rest = text.strip_prefix('<')?;
        let (is_end, rest) = rest.strip_prefix('/').map_or((false, rest), |rest| (true, rest));
        if !rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return None;
        }
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric())?;
        let (name, mut rest) = rest.split_at(end);
        if !rest.starts_with(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>') {
            return None; // `<my-element`, `<a:b`
        }
        let (mut attributes, mut ends_itself) = (Vec::new(), false);
        loop {
            rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
            if let Some(behind) = rest.strip_prefix('>') {
                return Some((Tag { name: name.to_ascii_lowercase(), is_end, ends_itself, attributes }, behind));
            }
            ends_itself = rest.starts_with('/');
            if ends_itself {
                rest = &rest[1..];
                continue;
            }
            let end = rest.find(|c: char| c.is_ascii_whitespace() || "=/>".contains(c)).filter(|end| *end > 0)?;
            let (name, behind) = rest.split_at(end);
            let after = behind.trim_start_matches(|c: char| c.is_ascii_whitespace());
            let Some(value) = after.strip_prefix('=') else {
                attributes.push((name.to_ascii_lowercase(), String::new()));
                rest = behind;
                continue;
            };
            let value = value.trim_start_matches(|c: char| c.is_ascii_whitespace());
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
            let (value, behind) = match quote {
                Some(quote) => value[1..].split_once(quote)?,
                None => value.split_at(value.find(|c: char| c.is_ascii_whitespace() || c == '>')?),
            };
            attributes.push((name.to_ascii_lowercase(), value.to_owned()));
            rest = behind;
        }
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(own, _)| own == name).map(|(_, value)| value.as_str())
    }

    fn harmless(&self, file: &dyn Fn(&str) -> Option<String>) -> String {
        let mut out = String::new();
        for (i, (name, value)) in self.attributes.iter().enumerate() {
            // the first counts
            if self.attributes[..i].iter().any(|(before, _)| before == name) {
                continue;
            }
            // what a browser would read there, as far as it matters: a sign hides nothing
            let value = value.replace("&amp;", "&");
            let hides = value.split('&').skip(1).any(|part| {
                let name = part.split(|c: char| !c.is_ascii_alphanumeric() && c != '#').next().unwrap_or_default();
                name.starts_with('#') || part[name.len()..].starts_with(';')
            });
            let is_web = address_kind(&value) == AddressKind::WebOrMail;
            let value = match (name.as_str(), self.name.as_str()) {
                ("href", "a") if is_web && !hides => Some(value),
                ("href", "a") if !hides => file(&value).filter(|to| !to.starts_with("data:")),
                ("src", "img") if is_web && !hides && !value.starts_with("mailto:") => Some(value),
                ("src", "img") if !hides => file(&value),
                ("style", _) => Some(value).filter(|style| !hides && is_harmless_style(style)),
                (name, _) if is_in(PLAIN, name) => {
                    Some(value).filter(|value| !value.to_ascii_lowercase().contains("url("))
                }
                _ => None,
            };
            if let Some(value) = value {
                out.push_str(&format!(" {name}=\"{}\"", escape(&value, true)));
            }
        }
        if self.name == "img" {
            out.push_str(" loading=\"lazy\" referrerpolicy=\"no-referrer\"");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(html: &str) -> String {
        harmless(html, true, false, &|file| file.strip_prefix("../assets/").map(|name| format!("../assets/{name}")))
    }

    #[test]
    fn what_is_harmless_comes_through() {
        for html in [
            "<table class=\"t\"><tr><td colspan=\"2\">a &amp; b&nbsp;c</td></tr></table>",
            "<svg viewbox=\"0 0 9 9\"><path d=\"M0 0L9 9\" stroke=\"red\"></path></svg>",
            "<p style=\"color: red\">x<br>y</p>",
            "<style>.t td { color: red }</style>",
            "<a href=\"https://example.org/?a=1\">there</a>",
        ] {
            assert_eq!(of(html), html);
        }
        assert!(of("<img src='../assets/a.png'>").contains("src=\"../assets/a.png\""));
        assert_eq!(of("<circle r=\"1\"/>a"), "<circle r=\"1\"></circle>a");
    }

    #[test]
    fn nothing_runs_and_nothing_is_fetched() {
        for (html, is) in [
            ("a<script>alert(1)</script>b", "ab"),
            ("<SCRIPT\n>alert(1)</SCRIPT >b", "b"),
            ("<script>alert(1)", ""),
            ("<p onclick=alert(1) onmouseover='x'>a</p>", "<p>a</p>"),
            ("<a href=\"javascript:alert(1)\">a</a>", "<a>a</a>"),
            ("<a href=\" java&#115;cript:alert(1)\">a</a>", "<a>a</a>"),
            ("<a href=\"java\nscript:alert(1)\">a</a>", "<a>a</a>"),
            ("<a href=\"https&colon;//x\">a</a>", "<a>a</a>"),
            ("<img src=x onerror=alert(1)>", ""),
            ("<img src=../pages/Hidden.md alt=words>", "words"),
            ("<svg onload=alert(1)><animate onbegin=alert(1)><use href=x></svg>", "<svg></svg>"),
            ("<svg><foreignObject><script>a</script></foreignObject></svg>", "<svg></svg>"),
            ("<p style=\"background: url(https://x)\">a</p>", "<p>a</p>"),
            ("<p style=\"background: \\75rl(https://x)\">a</p>", "<p>a</p>"),
            ("<style>@import 'x'</style>a", "a"),
            ("<style>a{}</style><script></style>b", "<style>a{}</style>"),
            ("<!-- said --><!DOCTYPE html><?php x ?>a", "a"),
            ("<!-- never closed", ""),
            ("<form action=x><input name=a><button>b</button></form>", "b"),
            ("<meta http-equiv=refresh content=0><base href=x><link rel=stylesheet href=x>a", "a"),
            ("<math><mtext><img src=x onerror=a></mtext></math>", ""),
            ("1 < 2 & 3 <", "1 &lt; 2 &amp; 3 &lt;"),
            ("<p title='\"><script>'>a</p>", "<p title=\"&quot;&gt;&lt;script&gt;\">a</p>"),
        ] {
            assert_eq!(of(html), is, "{html}");
        }
        let framed = of("<iframe src=\"https://example.org\">x</iframe>");
        assert!(framed.starts_with("<a href=\"https://example.org\""), "{framed}");
    }

    /// What begins there ends there, and ends nothing else.
    #[test]
    fn it_stays_in_its_place() {
        assert_eq!(of("<div><b>a"), "<div><b>a</b></div>");
        assert_eq!(of("</div></main>a</p>"), "a");
        assert_eq!(of("<b><i>a</b>b</i>"), "<b><i>a</i></b>b");
        assert_eq!(harmless("<a href=\"https://x.org\">a</a>", true, true, &|_| None), "a");
        assert_eq!(harmless("<style>a{}</style>b", false, false, &|_| None), "b");
        let deep = of(&"<div>".repeat(1000));
        assert_eq!((deep.matches("<div>").count(), deep.matches("</div>").count()), (DEEPEST, DEEPEST));
    }
}
