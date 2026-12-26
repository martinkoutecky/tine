use lsdoc::ast::{Inline, Url};
use std::collections::{BTreeSet, HashSet};
use tine_names::asset_refs::{collect_live_asset_refs, is_live};
use tine_names::link::{classify, complex_destination, Destination, Origin, Pdf};

const DESTS: &[&str] = &[
    "../assets/doc.pdf",
    "../assets/doc.pdf#page=2",
    "../assets/doc.pdf?x=1",
    "../assets/doc.pdf?v=1.5",
    "../assets/dir#2/doc.pdf",
    "../assets/dir%232/doc.pdf",
    "../assets/photo.png?download=paper.pdf",
    "../assets/part#2.pdf",
    "../assets/part%232.pdf",
    "../assets/part%232.pdf#page=3",
    "../assets/part.pdf#2.pdf",
    "../assets/Invoice_#12_1700000000000_0.pdf",
    "../assets/a?b.pdf",
    "../assets/doc.PDF",
    "../assets/p.png",
    "../assets/p.png#x",
    "../assets/p.png?x=1",
    "../assets/a#b.png",
    "../assets/a%23b.png",
    "../assets/clip.mp4#t=5",
    "..\\assets\\doc.pdf",
    "..\\assets\\p.png",
    "../assets/my file.pdf",
    "../assets/100%25.pdf",
    // checker's extra destinations
    "../assets/part#2.pdf?download=1",
    "../assets/part#2.pdf#t=5",
    "../assets/a.pdf#x.pdf?y",
    "../assets/a#b.pdf#page=2",
    "../assets/x#page=2",
    "../assets/my%20photo.png",
    "../assets/100%-photo.png",
    // Amendment 1 (G3): Logseq-dropped names with # or ? (audio, video, document)
    "../assets/song#1_1700000000000_0.mp3",
    "../assets/clip#2_1700000000000_0.mp4",
    "../assets/report#1_1700000000000_0.docx",
    "../assets/song?2_1700000000000_0.mp3",
];

fn forms(d: &str) -> Vec<String> {
    vec![
        format!("[x]({d})"),
        format!("![x]({d})"),
        format!("[[file:{d}]]"),
        format!("[[{d}][x]]"),
        format!("[[{d}]]"),
        format!("{{{{img {d}}}}}"),
    ]
}

const EXTRA_TEXTS: &[&str] = &[
    // bare Org references with no `assets` folder and no escape
    "[[photo.png?x=1]]",
    "[[photo.png#center]]",
    "[[photo.png?download=paper.pdf]]",
    "[[clip.mp3#t=5]]",
    "[[song.ogg?x]]",
    "[[photo.png#page=2]]",
    "Org image [[pic.gif?raw=1]] in prose",
    "[[sub/photo.png?x=1]]",
];

fn live(text: &str) -> BTreeSet<String> {
    let mut set = HashSet::new();
    collect_live_asset_refs(
        text,
        |html| tine_names::html_sanitize::sanitize(html, false),
        &mut set,
    );
    set.into_iter().collect()
}

fn missing(text: &str, set: &BTreeSet<String>) -> Vec<String> {
    let mut failures = Vec::new();
    for format in ["md", "org"] {
        for node in parse(text, format) {
            let target = match node {
                Inline::Link {
                    ref url,
                    ref full,
                    image,
                    label,
                    ..
                } => {
                    let origin = match (format, image, label.is_empty()) {
                        ("md", true, _) => Origin::MdEmbed,
                        ("md", false, _) => Origin::MdLink,
                        (_, _, true) => Origin::OrgBare,
                        _ => Origin::OrgLink,
                    };
                    let dest = match url {
                        Url::PageRef { v } => Destination::PageRef(v),
                        Url::BlockRef { v } => Destination::BlockRef(v),
                        Url::Search { v } => Destination::Search(v),
                        Url::File { v } | Url::EmbedData { v } => Destination::Text(v),
                        Url::Complex { protocol, link } => {
                            Destination::Complex(protocol.as_deref(), link.as_deref(), Some(full))
                        }
                    };
                    classify(dest, origin)
                }
                // PDF macros use argument widening, not the img owner route.
                Inline::Macro { name, args, .. } if name == "pdf" => {
                    for arg in args {
                        let basename = arg.trim().rsplit('/').next().unwrap();
                        if !basename.is_empty() && !is_live(basename, |key| set.contains(key)) {
                            failures.push(format!("{format} {text:?} lost {basename:?}"));
                        }
                    }
                    continue;
                }
                Inline::Macro { name, args, .. }
                    if tine_text::render::builtin_macro(&name, false) == Some("img")
                        && !args.is_empty() =>
                {
                    let first = &tine_text::render::img_args(&args)[0];
                    classify(Destination::Text(first), Origin::ImgMacro)
                }
                _ => continue,
            };
            let pdf = match target.pdf() {
                Some(Pdf::AssetReader { name, .. })
                | Some(Pdf::OutsideReader {
                    fallback: Some(name),
                    ..
                }) => Some(name),
                _ => None,
            };
            for name in target.attachment().into_iter().chain(pdf) {
                let name = name.as_str();
                if !name.is_empty() && !is_live(name, |key| set.contains(key)) {
                    failures.push(format!("{format} {text:?} opens {name:?}, kept {set:?}"));
                }
            }
        }
    }
    failures
}

fn parse(text: &str, format: &str) -> Vec<Inline> {
    tine_text::bound::parse_inline_bounded(text, format).unwrap()
}

fn fixtures() -> Vec<serde_json::Value> {
    let table: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/local-target-cases.json")).unwrap();
    table["rows"].as_array().unwrap().clone()
}

#[test]
fn isolated_destinations_keep_owner_assets() {
    let mut destinations: Vec<_> = DESTS.iter().map(|d| d.to_string()).collect();
    for row in fixtures() {
        let source = row["source"].as_str().unwrap();
        let nodes = parse(source, row["format"].as_str().unwrap());
        let dest = row["dest"].as_str().map(str::to_owned).or_else(|| {
            nodes.into_iter().find_map(|node| match node {
                Inline::Link { url, full, .. } => match url {
                    Url::Search { v } | Url::File { v } | Url::PageRef { v } => Some(v),
                    Url::Complex { protocol, link } => Some(complex_destination(
                        protocol.as_deref(),
                        link.as_deref(),
                        Some(&full),
                    )),
                    _ => None,
                },
                Inline::Macro { args, .. } => {
                    Some(args[0].split_whitespace().next().unwrap().to_owned())
                }
                _ => None,
            })
        });
        destinations.push(dest.unwrap_or_else(|| source.to_owned()));
    }
    for stem in ["part#2", "a?b", "a#b?c", "dir#2/doc", "dir?2/a#b"] {
        for ext in ["pdf", "PdF", "p%64f"] {
            for page in ["", "#page=2"] {
                destinations.push(format!("{stem}.{ext}{page}"));
            }
        }
    }
    let mut failures = Vec::new();
    for dest in destinations {
        for text in forms(&dest) {
            failures.extend(missing(&text, &live(&text)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn reader_assets_survive_ambiguous_spans() {
    let mut failures = Vec::new();
    for text in [
        "[x](my part#2.pdf)",
        "![x](\ta?b.PdF#page=2)",
        "[x](a %23.PdF#page=2)",
        "[[ [x](part#2.pdf)",
        "[[file:a.pdf]]",
        "[[file:a%2Epdf]]",
        "![x](dir#2/doc.p%64f#page=2)",
        "{{img a#b.p%64f#page=2}}",
    ] {
        assert!(!missing(text, &BTreeSet::new()).is_empty(), "{text:?}");
        failures.extend(missing(text, &live(text)));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn widening_keeps_html_entities_and_pdf_macro_arguments() {
    for (text, name) in [
        ("<img src=\"&#97;ssets/x\">", "x"),
        ("{{pdf a.pdf}}", "a.pdf"),
    ] {
        let kept = live(text);
        assert!(is_live(name, |key| kept.contains(key)), "{text}");
    }
}

#[test]
fn generated_destinations_keep_owner_assets() {
    fn check(stem: &str) {
        for ext in [".pdf", ".PdF", ".png", ".p%64f"] {
            for tail in ["#page=2", "?x=1", ""] {
                let d = format!("{stem}{ext}{tail}");
                let mut inputs = forms(&d);
                inputs.extend([
                    format!("[x](<{d}>)"),
                    format!("file://{d}"),
                    format!("{{{{pdf {d}}}}}"),
                ]);
                for input in inputs {
                    for prefix in ["", "[[ ", "]( ", "{{ ", "[[\n", "](\n", "{{\n"] {
                        let text = format!("{prefix}{input}");
                        let failures = missing(&text, &live(&text));
                        assert!(failures.is_empty(), "{}", failures.join("\n"));
                    }
                }
            }
        }
        if stem.len() < 3 {
            for c in ['a', ' ', '\t', '#', '?', '%', '.'] {
                check(&format!("{stem}{c}"));
            }
        }
    }
    for stem in ["", "dir#2/doc", "dir?2/a#b"] {
        check(stem);
    }
}

#[test]
fn liveness_sets() {
    let mut texts: Vec<String> = Vec::new();
    for d in DESTS {
        texts.extend(forms(d));
    }
    texts.extend(EXTRA_TEXTS.iter().map(|s| s.to_string()));
    texts.extend(
        fixtures()
            .iter()
            .map(|r| r["source"].as_str().unwrap().to_string()),
    );
    for t in &texts {
        let kept = live(t);
        assert_eq!(missing(t, &kept), Vec::<String>::new());
        println!(
            "LIVE {} => {}",
            serde_json::to_string(t).unwrap(),
            serde_json::to_string(&kept).unwrap()
        );
    }
}

#[test]
fn repeated_pdf_boundaries() {
    let mut small = 0;
    for n in [200, 800] {
        let text = format!("[x](../assets/{}end)", "a.pdf#".repeat(n));
        let names = live(&text);
        assert_eq!(missing(&text, &names), Vec::<String>::new());
        let bytes = names.iter().map(String::len).sum::<usize>();
        if n == 200 {
            small = bytes;
        } else {
            assert!(bytes <= small * 5);
        }
        println!("COST {n} {} {} {}", text.len(), names.len(), bytes);
    }
}

#[test]
fn liveness_decodes_html_entities_through_sanitizer() {
    for (text, name) in [
        ("<img src=\"../assets/r&#101;al.png\">", "real.png"),
        ("<img src=\"../&#97;ssets/e.png\">", "e.png"),
    ] {
        let kept = live(text);
        assert!(
            is_live(name, |n| kept.contains(n)),
            "{text:?} missed {name:?}"
        );
    }
}
