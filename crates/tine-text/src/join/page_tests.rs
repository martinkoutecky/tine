//! The join on example pages: `cases.txt` holds for each its name, then the older text, the user's, the other one and
//! the joined page, parted by `=` lines (without an older text: the page was begun in two places), and at its end how
//! many blocks stand twice.
use super::*;
use tine_base::format::Format;

/// `page`, written in Markdown, as a page of `org` or Markdown with `end` after its lines.
fn page(page: &str, org: bool, end: &str) -> Document {
    let mut text: String = page.trim_matches('\n').to_owned() + "\n";
    if text == "\n" {
        text.clear();
    }
    if org {
        text = in_org(&text);
    }
    let format = if org { Format::Org } else { Format::Md };
    crate::doc::parse_page(format, &text.replace('\n', end), false).0
}

/// The same outline as an Org page: stars for bullets, properties in a drawer.
fn in_org(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut drawer: Vec<String> = Vec::new();
    let mut inside = false;
    let end_drawer = |lines: &mut Vec<String>, drawer: &mut Vec<String>| {
        if !drawer.is_empty() {
            // Dates stand before the drawer.
            let headline = lines.iter().rposition(|l| l.starts_with('*')).unwrap_or(0);
            let dates = (lines[headline + 1..].iter())
                .take_while(|l| l.starts_with("SCHEDULED") || l.starts_with("DEADLINE"))
                .count();
            let properties = [":PROPERTIES:".to_owned()]
                .into_iter()
                .chain(drawer.drain(..))
                .chain([":END:".to_owned()]);
            let at = headline + 1 + dates;
            lines.splice(at..at, properties);
        }
    };
    for line in text.lines() {
        let bare = line.trim_start_matches('\t');
        if let Some(block) = bare.strip_prefix("- ").or((bare == "-").then_some("")) {
            end_drawer(&mut lines, &mut drawer);
            inside = true;
            lines.push(format!(
                "{} {block}",
                "*".repeat(line.len() - bare.len() + 1)
            ));
        } else if let Some((key, value)) = bare.trim_start().split_once(":: ") {
            match inside {
                true => drawer.push(format!(":{key}: {value}")),
                false => lines.push(format!("#+{key}: {value}")),
            }
        } else {
            lines.push(bare.strip_prefix("  ").unwrap_or(bare).to_owned());
        }
    }
    end_drawer(&mut lines, &mut drawer);
    lines.join("\n") + "\n"
}

fn written_page(document: &Document) -> String {
    if document.org {
        crate::org::serialize_org_detect(document, None)
    } else {
        crate::doc::serialize_with(document, &Default::default())
    }
}

#[test]
fn the_example_pages_are_joined_as_written() {
    let mut wrong = Vec::new();
    for case in include_str!("cases.txt").trim_end().split("\n\n") {
        let (name, pages) = case.split_once('\n').unwrap();
        let (pages, twice) = pages.rsplit_once("\n= twice ").unwrap();
        let pages: Vec<&str> = format!("\n{pages}\n").leak().split("\n=\n").collect();
        let [old, mine, theirs, joined] = pages[..] else {
            panic!("{name}")
        };
        for (org, end) in [(false, "\n"), (false, "\r\n"), (true, "\n"), (true, "\r\n")] {
            let of = |text| page(text, org, end);
            let old = (!old.trim().is_empty()).then(|| of(old));
            let got = join_page(old.as_ref(), &of(mine), &of(theirs));
            let (got_text, want) = (written_page(&got.document), written_page(&of(joined)));
            if got_text != want || got.twice.len().to_string() != twice {
                wrong.push(format!(
                    "{name} (org {org}, {end:?}): {} twice\n{got_text}--- not\n{want}",
                    got.twice.len()
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
