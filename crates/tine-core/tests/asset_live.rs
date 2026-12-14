use std::collections::{BTreeSet, HashSet};
use tine_core::asset_refs::collect_live_asset_refs;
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

#[test]
fn liveness_sets() {
    let mut texts: Vec<String> = Vec::new();
    for d in DESTS {
        texts.extend(forms(d));
    }
    texts.extend(EXTRA_TEXTS.iter().map(|s| s.to_string()));
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/local-target-cases.json")).unwrap();
    texts.extend(
        fixtures["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["source"].as_str().unwrap().to_string()),
    );
    for t in &texts {
        println!(
            "LIVE {} => {}",
            serde_json::to_string(t).unwrap(),
            serde_json::to_string(&live(t)).unwrap()
        );
    }
}

#[test]
fn repeated_pdf_boundaries() {
    for n in [200, 800] {
        let text = format!("[x](../assets/{}end)", "a.pdf#".repeat(n));
        let names = live(&text);
        println!(
            "COST {n} {} {} {}",
            text.len(),
            names.len(),
            names.iter().map(String::len).sum::<usize>()
        );
    }
}
