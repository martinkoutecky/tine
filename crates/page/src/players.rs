//! A player draws only the link or the named source. No markup crosses into the window.
use crate::edn::{self, Edn};
use crate::meaning::own;
use crate::slots::{Met, Size, Slot, SlotKind, asset, media_type};
use lsdoc::ast::{Block, Inline, Url};

pub(crate) fn player(met: Met<'_>, text: &str) -> Option<Slot> {
    let (span, what) = match met {
        Met::Words(Inline::Macro { name, args, span: Some(span) }) => {
            let [arg] = args.as_slice() else { return None };
            let site = name.to_ascii_lowercase();
            let source = arg.trim();
            let what = match site.as_str() {
                "youtube-timestamp" => SlotKind::Moment(source.parse().ok()?),
                "youtube" | "video" | "vimeo" | "loom" | "bilibili" => SlotKind::Player { site, source: source.into() },
                _ => return None,
            };
            (span, what)
        }
        Met::Block(Block::RawHtml { span: Some(span), .. })
        | Met::Words(Inline::InlineHtml { span: Some(span), .. }) => {
            let (tag, src) = crate::html::source(text.get(own(*span))?.trim())?;
            (span, element(tag, src)?)
        }
        Met::Block(Block::Hiccup { span: Some(span), .. }) | Met::Words(Inline::Hiccup { span: Some(span), .. }) => {
            let Edn::Row(row) = edn::read(text.get(own(*span))?)? else { return None };
            // behind them may stand what is said where it can't be played
            let [Edn::Key(tag), attrs, ..] = row.as_slice() else { return None };
            (span, element(tag, attrs.get("src")?.text()?)?)
        }
        // the address of a recording alone; with words of its own it is a link
        Met::Words(Inline::Link {
            url: Url::Complex { protocol: Some(protocol), link: Some(link) },
            image,
            span: Some(span),
            ..
        }) if protocol == "https" && media_type(link.split(['?', '#']).next()?).is_some() => {
            let written = text.get(own(*span))?;
            let source = format!("https://{link}");
            if !(*image || written == source) {
                return None;
            }
            (span, SlotKind::Player { site: "recording".into(), source })
        }
        _ => return None,
    };
    let part = own(*span);
    Some(Slot { from: part.start, to: part.end, what })
}

fn element(tag: &str, src: &str) -> Option<SlotKind> {
    let site = tag.to_ascii_lowercase();
    if site == "iframe" && src.starts_with("https://") {
        return Some(SlotKind::Player { site, source: src.into() });
    }
    let (file, kind) = asset(src)?;
    (matches!(site.as_str(), "audio" | "video") && kind == site).then_some(SlotKind::Media {
        file,
        video: kind == "video",
        size: Size::Own,
        grip: false,
    })
}
