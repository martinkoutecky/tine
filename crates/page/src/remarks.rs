//! What somebody wrote for himself into a text: comments of HTML and of Org. They are taken out before a page is published, so that
//! nobody who draws it has to know them.
use crate::hidden::closed;
use crate::{MarkKind, Quiet, meaning, paint, text_in_file};
use rules::{Block, Kind};
use std::ops::Range;
use std::sync::Arc;

/// The block without them; `None`: it has none. What stands in code is no comment but what the code says.
pub fn without_remarks(block: &Arc<Block>, kind: Kind, quiet: &Quiet) -> Option<Block> {
    let all = block.whole_text();
    if !all.contains("<!--") && !all.contains('#') {
        return None;
    }
    // what it hides stays hidden, but for the remarks there
    let whole = &block.saying(text_in_file(block, kind));
    let text = whole.text();
    let mut code: Vec<_> = meaning(whole, kind).code.into_iter().map(|code| code.lines).collect();
    code.extend(paint(whole, kind).into_iter().filter(|m| m.kind == MarkKind::Code).map(|m| m.from..m.to));
    let without = without(text, kind, block.is_head(), &code);
    (without != text).then(|| closed(whole.saying(without), kind, quiet))
}

/// Of a piece that is no block: a name, or what a macro becomes.
pub fn text_without_remarks(text: &str) -> String {
    without(text, Kind::Markdown, false, &[])
}

/// All of this block and what stands under it is one: `* COMMENT …` in Org.
pub fn is_remark(block: &Block, kind: Kind) -> bool {
    let rest = || block.text().get(meaning(block, kind).title..).unwrap_or_default().trim_start();
    let is_it =
        || rest().strip_prefix("COMMENT").is_some_and(|more| more.is_empty() || more.starts_with(char::is_whitespace));
    kind == Kind::Org && !block.is_head() && block.text().contains("COMMENT") && is_it()
}

fn without(text: &str, kind: Kind, is_head: bool, code: &[Range<usize>]) -> String {
    let in_code = |at: usize| code.iter().any(|part| part.contains(&at));
    let (mut out, mut at) = (String::new(), 0);
    while at < text.len() {
        let rest = &text[at..];
        let line = rest.split_inclusive('\n').next().unwrap_or(rest);
        let begins_line = at == 0 || text[..at].ends_with('\n');
        if begins_line && !in_code(at) {
            // in the first line of a block `# a` is its text
            let may_be_org = kind == Kind::Org && (is_head || at > 0);
            if let Some(signs) = remark_in_line(line, may_be_org) {
                let begins = line[signs..].trim_start().get(..BEGINS.len());
                let is_block = begins.is_some_and(|begins| begins.eq_ignore_ascii_case(BEGINS));
                let end = if is_block { end_of_block(rest) } else { line.len() };
                out.push_str(&line[..signs]);
                if signs > 0 && line.ends_with('\n') {
                    out.push('\n');
                }
                at += end;
                continue;
            }
        }
        let html = line.match_indices("<!--").map(|(from, _)| at + from).find(|from| !in_code(*from));
        let Some(from) = html else {
            out.push_str(line);
            at += line.len();
            continue;
        };
        out.push_str(&text[at..from]);
        // one that nothing ends goes on to the end, as browsers have it
        at = text[from + 4..].find("-->").map_or(text.len(), |end| from + 4 + end + 3);
        if out.is_empty() || out.ends_with('\n') {
            let left = &text[at..];
            at += left
                .find(|c| c != ' ')
                .filter(|blanks| left[*blanks..].starts_with('\n'))
                .map_or(0, |blanks| blanks + 1);
        }
    }
    // the line end before one that stood last
    let was_cut = out.len() < text.len() && !text.ends_with('\n');
    out.truncate(if was_cut { out.trim_end_matches('\n').len() } else { out.len() });
    out
}

const BEGINS: &str = "#+begin_comment";

/// Where it begins in the line: an entry of a list keeps its sign.
fn remark_in_line(line: &str, may_be_org: bool) -> Option<usize> {
    let bare = line.trim_start();
    let item = bare.split_once(' ').filter(|(sign, _)| {
        matches!(*sign, "-" | "+" | "*") || sign.strip_suffix(['.', ')']).is_some_and(|n| n.parse::<u32>().is_ok())
    });
    let (begins, said) = match item {
        Some((_, said)) => (line.len() - said.trim_start().len(), said.trim_start()),
        None => (0, bare),
    };
    let lower = said.get(..BEGINS.len()).unwrap_or(said).to_ascii_lowercase();
    let is_org = may_be_org && (said.starts_with("# ") || said.trim_end() == "#");
    (is_org || lower == BEGINS || lower.starts_with("#+comment:")).then_some(begins)
}

fn end_of_block(text: &str) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        at += line.len();
        if line.trim().eq_ignore_ascii_case("#+end_comment") {
            break;
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    use rules::Stamps;

    fn of(text: &str, kind: Kind) -> String {
        let mut stamps = Stamps::of(1);
        let id = stamps.block();
        let block =
            Arc::new(closed(Block::new(id, 0, text.to_owned(), stamps.take(text.len()).first), kind, Quiet::USUAL));
        text_in_file(&without_remarks(&block, kind, Quiet::USUAL).map_or(block, Arc::new), kind)
    }

    #[test]
    fn they_go_and_all_else_stays() {
        for (text, left) in [
            ("a <!-- x --> b", "a  b"),
            ("a\n<!-- x\n\ny -->\nb", "a\nb"),
            ("a\n<!-- x -->", "a"),
            ("a <!-- x", "a "),
            ("a\ntine.author:: b <!-- x -->", "a\ntine.author:: b "),
            ("a <!-- x -->\nheading:: true\nid:: 1", "a \nheading:: true\nid:: 1"),
            ("p:: a <!-- x -->\nq:: b", "p:: a \nq:: b"),
            ("{{m a <!-- x -->}}", "{{m a }}"),
            ("a\n#+BEGIN_COMMENT\nx\n#+END_COMMENT\nb", "a\nb"),
            ("a\n#+COMMENT: x\nb", "a\nb"),
            ("`<!-- a -->` and\n```html\n<!-- b -->\n```", "`<!-- a -->` and\n```html\n<!-- b -->\n```"),
            ("# a heading #tag", "# a heading #tag"),
            ("a\n\nb #c\n", "a\n\nb #c\n"),
        ] {
            assert_eq!(of(text, Kind::Markdown), left, "{text:?}");
        }
        for (text, left) in [
            ("a\n# x\nb", "a\nb"),
            ("a\n- # x\n- b", "a\n- \n- b"),
            ("a\n#+comment: x", "a"),
            ("# a", "# a"),
            ("- a\n  #+BEGIN_COMMENT\n  x\n  #+END_COMMENT\n- b", "- a\n- b"),
        ] {
            assert_eq!(of(text, Kind::Org), left, "{text:?}");
        }
    }
}
