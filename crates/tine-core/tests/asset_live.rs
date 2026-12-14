use std::collections::{BTreeSet, HashSet};
use tine_core::asset_refs::{collect_live_asset_refs, is_live};
use tine_core::local_target::{complex_destination, local_target, Destination, Origin, Pdf};
use tine_core::lsdoc::ast::{Inline, Url};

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
    collect_live_asset_refs(text, &mut set);
    set.into_iter().collect()
}

fn missing(text: &str, set: &BTreeSet<String>) -> Vec<String> {
    let mut failures = Vec::new();
    for format in ["md", "org"] {
        for node in parse(text, format) {
            let target = match node {
                Inline::Link {
                    ref url,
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
                    local_target(Destination::Link { url }, origin)
                }
                Inline::Macro { args, .. } if !args.is_empty() => {
                    local_target(Destination::Text(&args[0]), Origin::ImgMacro)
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
                Inline::Link { url, .. } => match url {
                    Url::Search { v } | Url::File { v } | Url::PageRef { v } => Some(v),
                    Url::Complex {
                        protocol: Some(p),
                        link: Some(l),
                    } => Some(complex_destination(&p, &l)),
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
