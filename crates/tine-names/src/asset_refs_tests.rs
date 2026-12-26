//! Asset-collector and liveness tests moved from `local_target_tests.rs`.

use std::collections::HashSet;

use crate::link::{
    classify, complex_destination, pdf_asset_file, percent_decode, Destination, Link, Origin,
    OutsideReason, Pdf, Route,
};
use lsdoc::ast::Url;
use serde_json::Value;

thread_local! {
    static INLINE_PARSES: std::cell::Cell<[usize; 2]> = const { std::cell::Cell::new([0; 2]) };
    static PROPERTY_PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn count_inline(org: bool) {
    INLINE_PARSES.with(|counts| {
        let mut n = counts.get();
        n[usize::from(org)] += 1;
        counts.set(n);
    });
}

pub(super) fn count_property() {
    PROPERTY_PARSES.with(|c| c.set(c.get() + 1));
}

fn collect_asset_targets(text: &str, into: &mut HashSet<String>) {
    if super::names_assets_folder(text) {
        super::collect(text, into, None);
    }
}

fn passthrough_html(html: &str) -> String {
    html.to_owned()
}

const TABLE: &str = include_str!("../../../fixtures/local-target-cases.json");

fn rows() -> Vec<Value> {
    let table: Value = serde_json::from_str(TABLE).unwrap();
    table["rows"].as_array().unwrap().clone()
}

fn find<'a>(node: &'a Value, k: &str) -> Option<&'a Value> {
    match node {
        Value::Object(map) if map.get("k").and_then(Value::as_str) == Some(k) => Some(node),
        Value::Object(map) => map.values().find_map(|v| find(v, k)),
        Value::Array(items) => items.iter().find_map(|v| find(v, k)),
        _ => None,
    }
}

fn parse_origin(name: &str) -> Origin {
    match name {
        "md-link" => Origin::MdLink,
        "md-embed" => Origin::MdEmbed,
        "org-link" => Origin::OrgLink,
        "org-bare" => Origin::OrgBare,
        "img-macro" => Origin::ImgMacro,
        "html-resource" => Origin::HtmlResource,
        "page-icon" => Origin::PageIcon,
        other => panic!("unknown origin {other}"),
    }
}

fn target_of(row: &Value) -> Link {
    target_as(row, parse_origin(row["origin"].as_str().unwrap()))
}

fn collected_attachment(row: &Value) -> Option<String> {
    let target = match row["origin"].as_str() {
        Some("page-icon") => target_as(row, Origin::MdEmbed),
        _ => target_of(row),
    };
    target
        .attachment()
        .map(|name| name.as_str().to_owned())
        .filter(|name| !name.is_empty())
}

fn dest_of<'a>(url: &'a Url, full: Option<&'a str>) -> Destination<'a> {
    match url {
        Url::PageRef { v } => Destination::PageRef(v),
        Url::BlockRef { v } => Destination::BlockRef(v),
        Url::Search { v } => Destination::Search(v),
        Url::File { v } | Url::EmbedData { v } => Destination::Text(v),
        Url::Complex { protocol, link } => {
            Destination::Complex(protocol.as_deref(), link.as_deref(), full)
        }
    }
}

fn target_as(row: &Value, origin: Origin) -> Link {
    if let Some(dest) = row.get("dest").and_then(Value::as_str) {
        return classify(Destination::Text(dest), origin);
    }
    let source = row["source"].as_str().unwrap();
    let nodes =
        tine_text::bound::parse_inline_bounded(source, row["format"].as_str().unwrap()).unwrap();
    let nodes = serde_json::to_value(&nodes).unwrap();
    if origin == Origin::ImgMacro {
        let macro_node = find(&nodes, "macro").unwrap();
        let args: Vec<String> = serde_json::from_value(macro_node["args"].clone()).unwrap();
        let first = &tine_text::render::img_args(&args)[0];
        return classify(Destination::Text(first), origin);
    }
    match find(&nodes, "link") {
        Some(link) => {
            let url = serde_json::from_value::<Url>(link["url"].clone()).unwrap();
            let full = link["full"].as_str();
            classify(dest_of(&url, full), origin)
        }
        None => classify(Destination::Text(source), origin),
    }
}

fn describe(t: &Link) -> String {
    let route = match t.route() {
        Route::PageRef { name } => format!("page:{name}"),
        Route::BlockRef { id } => format!("block:{id}"),
        Route::Web { .. } => "web".into(),
        Route::Mail => "mail".into(),
        Route::AppScheme { scheme } => format!("app:{scheme}"),
        Route::Refused => "refused".into(),
        Route::Fragment { href } => format!("fragment:{href}"),
        Route::Attachment { name } => format!("attachment:{}", name.as_str()),
        Route::GraphFile { path } => format!("graph-file:{path}"),
        Route::OutsideFile {
            path,
            reason: OutsideReason::Absolute,
        } => format!("outside-absolute:{path}"),
        Route::OutsideFile {
            path,
            reason: OutsideReason::Escapes,
        } => format!("outside-escapes:{path}"),
        Route::Drive { path } => format!("drive:{path}"),
        Route::FileUrl { url } => format!("file-url:{url}"),
        Route::PageRelative { path } => format!("page-relative:{path}"),
        Route::RefusedMalformed => "refused-malformed".into(),
    };
    let pdf = match t.pdf() {
        None => String::new(),
        Some(Pdf::AssetReader { name, .. }) => format!(" pdf=asset:{}", name.as_str()),
        Some(Pdf::OutsideReader { fallback: None, .. }) => " pdf=outside".into(),
        Some(Pdf::OutsideReader {
            fallback: Some(name),
            ..
        }) => format!(" pdf=outside>asset:{}", name.as_str()),
    };
    format!("{route}{pdf}")
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

fn asset_rel_path(url: &str) -> Option<String> {
    let normalized = url.replace('\\', "/");
    let i = normalized.to_ascii_lowercase().find("assets/")?;
    normalized.get(i + "assets/".len()..).map(str::to_owned)
}

#[test]
fn table_owner_and_collector() {
    let mut failures = Vec::new();
    for row in rows() {
        let id = row["id"].as_str().unwrap();
        let owner = target_of(&row);
        let source = row["source"].as_str().unwrap();
        let mut found = HashSet::new();
        super::collect_live_asset_refs(source, passthrough_html, &mut found);
        let mut collector: Vec<String> = found.iter().cloned().collect();
        collector.sort();
        let mut targets = HashSet::new();
        collect_asset_targets(source, &mut targets);
        let kept = collected_attachment(&row);
        if describe(&owner) != row["owner"].as_str().unwrap() {
            failures.push(format!(
                "{id}: owner {} != {}",
                describe(&owner),
                row["owner"]
            ));
        }
        let expected: HashSet<String> = kept.iter().cloned().collect();
        if targets != expected {
            failures.push(format!("{id}: targets {targets:?} != owner {expected:?}"));
        }
        let before = strings(&row["today"]["collector"]);
        // Collector now takes the union of the link owner's attachments and
        // develop's conservative plaintext mentions: never misses an owner attachment.
        let mut own = HashSet::new();
        super::collect_asset_refs(source, &mut own);
        if let Some(name) = &kept {
            if !own.contains(name) {
                failures.push(format!("{id}: collector {own:?} missed owner {name:?}"));
            }
        }
        let mut live: HashSet<String> = before.iter().cloned().collect();
        if let Some(name) = &kept {
            live.insert(name.clone());
            if let Some((folder, _)) = name.split_once('/') {
                live.insert(folder.to_owned());
            }
        }
        if !live.is_subset(&found) {
            let mut want: Vec<&String> = live.difference(&found).collect();
            want.sort();
            failures.push(format!(
                "{id}: liveness {collector:?} lost today + owner {want:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn collector_prefilter_admits_every_spelling_the_owner_reads() {
    for (text, name) in [
        ("![x](../ASSETS/a.png)", "a.png"),
        ("![x](../AsSeTs/b.png)", "b.png"),
        ("{{img ../Assets/c.png, 200}}", "c.png"),
        ("[[../ASSETS/d.png]]", "d.png"),
    ] {
        let mut targets = HashSet::new();
        collect_asset_targets(text, &mut targets);
        assert_eq!(targets, HashSet::from([name.to_owned()]), "{text}");
        let mut live = HashSet::new();
        super::collect_live_asset_refs(text, passthrough_html, &mut live);
        assert!(live.contains(name), "{text}: {live:?}");
    }
    for pad in 230..280 {
        let text = format!("{}![x](../AsSeTs/e.png)", "x".repeat(pad));
        let mut targets = HashSet::new();
        collect_asset_targets(&text, &mut targets);
        assert_eq!(targets, HashSet::from(["e.png".to_owned()]), "pad {pad}");
    }
}

#[test]
fn liveness_keeps_the_names_the_collector_kept_before_the_owner() {
    let failures = [
        ("![x](../assets/my%20file(1).png)", "my%20file(1).png"),
        ("![x](../assets/my%20file[1].png)", "my%20file[1].png"),
        ("![x](../assets/my%20a|b.png)", "my%20a|b.png"),
        ("![x](../myassets/x(1).png)", "x(1).png"),
        (r#"[x](file:assets/report.png "caption")"#, "report.png"),
        (r#"[x](assets/README "caption")"#, "README"),
    ]
    .into_iter()
    .filter_map(|(text, shown)| {
        let mut live = HashSet::new();
        super::collect_live_asset_refs(text, passthrough_html, &mut live);
        (!live.contains(shown)).then(|| format!("{text}: {shown} not kept in {live:?}"))
    })
    .collect::<Vec<_>>();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn liveness_only_adds_names_when_references_disagree() {
    let cases: [(&str, &[&str]); 6] = [
        (
            "- ![x](../assets/./x.png)\n- see ../assets/x.png/thumb.png",
            &["x.png"],
        ),
        (
            "- ![x](../ASSETS/x.png)\n- see ../assets/x.png/thumb.png",
            &["x.png"],
        ),
        (
            "- ![x](../assets/x.png/../x.png)\n- see ../assets/x.png/thumb.png",
            &["x.png"],
        ),
        (
            "- <img src=\"../assets/x.png/thumb.png\">\n- ![x](../assets/./x.png)",
            &["x.png"],
        ),
        (
            "- ![x](../ASSETS/Pic.png)\n- banner:: ../assets/pic.png",
            &["Pic.png", "pic.png"],
        ),
        (
            "- ![x](../Assets/Sub/Pic.png)\n- ![x](../assets/sub/pic.png)",
            &["Sub/Pic.png", "Sub", "sub/pic.png", "sub"],
        ),
    ];
    let mut failures = Vec::new();
    for (text, shown) in cases {
        let mut own = HashSet::new();
        super::collect_asset_refs(text, &mut own);
        let mut live = HashSet::new();
        super::collect_live_asset_refs(text, passthrough_html, &mut live);
        if let Some(lost) = own.difference(&live).next() {
            failures.push(format!(
                "{text:?}: liveness lost {lost} the collector keeps"
            ));
        }
        for name in shown {
            if !live.contains(*name) {
                failures.push(format!("{text:?}: {name} not kept in {live:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn is_live(text: &str, name: &str) -> bool {
    let mut live = HashSet::new();
    super::collect_live_asset_refs(text, passthrough_html, &mut live);
    super::is_live(name, |name| live.contains(name))
}

fn destinations_of(row: &Value) -> Vec<String> {
    if let Some(dest) = row.get("dest").and_then(Value::as_str) {
        return vec![dest.to_owned()];
    }
    let source = row["source"].as_str().unwrap();
    let nodes =
        tine_text::bound::parse_inline_bounded(source, row["format"].as_str().unwrap()).unwrap();
    let nodes = serde_json::to_value(&nodes).unwrap();
    if row["origin"] == "img-macro" {
        let args = find(&nodes, "macro").unwrap()["args"].clone();
        let args: Vec<String> = serde_json::from_value(args).unwrap();
        return tine_text::render::img_args(&args)
            .first()
            .cloned()
            .into_iter()
            .collect();
    }
    let Some(link) = find(&nodes, "link") else {
        return vec![source.to_owned()];
    };
    match serde_json::from_value::<Url>(link["url"].clone()).unwrap() {
        Url::Search { v } | Url::File { v } | Url::PageRef { v } => vec![v],
        Url::Complex { protocol, link: l } => {
            let raw_link = l.clone().unwrap_or_default();
            let full =
                complex_destination(protocol.as_deref(), l.as_deref(), link["full"].as_str());
            vec![raw_link, full]
        }
        _ => Vec::new(),
    }
}

#[test]
fn liveness_keeps_every_name_any_answerer_gives() {
    let mut failures = Vec::new();
    for row in rows() {
        let id = row["id"].as_str().unwrap();
        let source = row["source"].as_str().unwrap();
        let mut names: Vec<(String, &str)> = Vec::new();
        let owner = target_of(&row);
        if let Some(name) = owner.attachment() {
            names.push((name.as_str().to_owned(), "owner attachment"));
        }
        match owner.pdf() {
            Some(Pdf::AssetReader { name, .. })
            | Some(Pdf::OutsideReader {
                fallback: Some(name),
                ..
            }) => names.push((name.as_str().to_owned(), "owner pdf")),
            _ => (),
        }
        for name in strings(&row["today"]["collector"]) {
            names.push((name, "collector"));
        }
        let renderer = row["today"]["renderer"].as_str().unwrap();
        for prefix in ["attachment:", "image:", "media:", "icon:", "asset-pdf:"] {
            if let Some(name) = renderer.strip_prefix(prefix).filter(|n| *n != "none") {
                names.push((name.to_owned(), "reader"));
            }
        }
        let pdf = renderer.contains("pdf") || describe(&owner).contains("pdf=");
        for dest in destinations_of(&row) {
            if let Some(rel) = asset_rel_path(&dest) {
                names.push((percent_decode(&rel), "asset_rel_path decoded"));
                names.push((rel, "asset_rel_path"));
            }
            if pdf {
                names.push((pdf_asset_file(&dest), "pdf_asset_file"));
            }
        }
        for (name, who) in names {
            if !name.is_empty() && !is_live(source, &name) {
                failures.push(format!("{id} {source:?}: {who} {name:?} not live"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn liveness_keeps_the_files_develop_offered_for_trash() {
    let cases: &[(&str, &str)] = &[
        ("![x](../assets/Pic.png)", "pic.png"),
        ("![x](../assets/MASSE.png)", "Maße.png"),
        ("[x](guide.p%64f)", "guide.pdf"),
        ("icon:: ![](%2e%2e/%61ssets/i.png)", "i.png"),
        ("![](../ASSETS/my%20f.png)", "my%20f.png"),
        ("![](../ASSETS/a%20b.png?rev=1)", "a b.png"),
        ("![](../ASSETS/a%20b.png?rev=1)", "a%20b.png?rev=1"),
        ("![](../ASSETS/a%20b.png?rev=1)", "a%20b.png"),
        ("{{video ../assets/a.mp4}}", "a.mp4"),
        ("{{video ../Assets/b.mp4}}", "b.mp4"),
        ("[g](guide.pdf)", "guide.pdf"),
        ("![Guide](docs/guide.pdf)", "guide.pdf"),
        ("[[file:docs/a.pdf][x]]", "a.pdf"),
        ("![x](%43:%5Cdocs%5Cbad%ZZ.PDF)", "bad%ZZ.PDF"),
        ("{{img ../assets/a.png, 100}}", "a.png,"),
        ("<img src=\"..\\ASSETS\\x.png\">", "x.png"),
        ("<img src=\"..%5CAssets%5Cy.png\">", "y.png"),
        ("[:img {:src \"../\\u0061ssets/h.png\"}]", "h.png"),
        ("file-path:: ../ASSETS/my report.pdf", "my report.pdf"),
        ("file-path:: report.pdf", "report.pdf"),
        ("#+FILE-PATH: ../Assets/o.pdf", "o.pdf"),
        ("<img src=\"../ASSETS/a b(1).png\">", "a b(1).png"),
        ("![](../ASSETS/a%FF%20b.png)", "a%FF b.png"),
        ("![x](pics/photo.png)", "photo.png"),
    ];
    let failures: Vec<String> = cases
        .iter()
        .filter(|(text, name)| !is_live(text, name))
        .map(|(text, name)| format!("{text:?} leaves {name:?} trashable"))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn liveness_keeps_the_files_the_second_review_found_trashable() {
    let cases: &[(&str, &str)] = &[
        ("[blank](../assets/%20)", " "),
        ("[blank](../assets/%20%20)", "  "),
        ("[blank](../assets/%09)", "\t"),
        ("[blank](../assets/%0A)", "\n"),
        ("[blank](../assets/%C2%A0)", "\u{a0}"),
        ("[blank](../assets/%E3%80%80)", "\u{3000}"),
        ("File-Path:: ../assets/m.pdf", "m.pdf"),
        ("FILE-path:: report.pdf", "report.pdf"),
        ("#+File-Path: o.pdf", "o.pdf"),
        (":PROPERTIES:\n:file-path: d.pdf\n:END:\n", "d.pdf"),
        ("file-path:: /outside/report", "report"),
        ("{{img ../assets/x.png\u{feff}100}}", "x.png"),
        ("{{IMG ../ASSETS/y.png\u{feff}center}}", "y.png"),
        ("[x](%61ssets/../%61ssets/README)", "README"),
        ("[x](file:%61ssets/../%61ssets/NOTES)", "NOTES"),
        ("[[file:%61ssets/../%61ssets/LICENSE][x]]", "LICENSE"),
        ("[x](assets/sub/../../assets/CHANGES)", "CHANGES"),
    ];
    let failures: Vec<String> = cases
        .iter()
        .filter(|(text, name)| !is_live(text, name))
        .map(|(text, name)| format!("{text:?} leaves {name:?} trashable"))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn membership_keeps_the_exact_match_for_names_the_fold_empties() {
    let set: HashSet<String> = [" ".to_owned()].into();
    assert!(super::is_live(" ", |n| set.contains(n)));
    let empty_key: HashSet<String> = ["".to_owned()].into();
    assert!(!super::is_live("  ", |n| empty_key.contains(n)));
}

#[test]
fn liveness_parses_admitted_text_once_per_format() {
    let parses = |text: &str| {
        INLINE_PARSES.with(|n| n.set([0; 2]));
        super::collect_live_asset_refs(text, passthrough_html, &mut HashSet::new());
        INLINE_PARSES.with(|n| n.get())
    };
    for unit in ["[[a\n", "{{a\n", "[x](<a\n"] {
        let text = unit.repeat(4096);
        assert_eq!(parses(&text), [0, 0]);
        assert_eq!(parses(&format!("{text}.")), [1, 1]);
    }
    assert_eq!(parses("file://a%2Epdf"), [1, 1]);
    assert_eq!(parses("assets/x"), [1, 1]);
    assert_eq!(parses("<img src=\"&#97;ssets/x\">"), [0, 0]);
}

#[test]
fn the_file_path_read_parses_each_text_once_per_format() {
    let parses = |text: &str| {
        PROPERTY_PARSES.with(|n| n.set(0));
        let mut live = HashSet::new();
        super::collect_live_asset_refs(text, passthrough_html, &mut live);
        PROPERTY_PARSES.with(|n| n.get())
    };
    assert_eq!(parses("file-path:: ../assets/a.pdf"), 2);
    let pointers = "FILE-PATH:: a.pdf\nfile-path:: b.pdf\n".repeat(50);
    assert_eq!(parses(&pointers), 2);
    assert_eq!(parses(":PROPERTIES:\n:file-path: d.pdf\n:END:\n"), 2);
    let other_triggers = "![x](../assets/a.png) [[b.pdf]] 50% {{video v.mp4}}";
    assert_eq!(parses(other_triggers), 0);
    let doc = tine_text::doc::parse(&"- file-path:: a.pdf\n".repeat(7));
    PROPERTY_PARSES.with(|n| n.set(0));
    super::collect_document_live_asset_refs(&doc, passthrough_html, &mut HashSet::new());
    assert_eq!(PROPERTY_PARSES.with(|n| n.get()), 14);
}

#[test]
fn liveness_has_no_decoder_of_its_own() {
    let source = include_str!("asset_refs.rs");
    assert!(source.contains("decode_escapes_keeping_malformed"));
    assert!(!source.contains("utf8_chunks"));
    assert!(is_live("![](../ASSETS/A%ff%20B.png)", "A%ff B.png"));
}

#[test]
fn liveness_widens_by_one_decode_only() {
    assert!(is_live("![x](../assets/demo%2520v2.png)", "demo%20v2.png"));
    assert!(!is_live("![x](../assets/demo%2520v2.png)", "demo v2.png"));
    let html = "<img src=\"../assets/demo%2520v2.png\">";
    assert!(!is_live(html, "demo v2.png"));
    let mut live = HashSet::new();
    super::collect_live_asset_refs(
        "plain prose, a [[Page]] and #tag",
        passthrough_html,
        &mut live,
    );
    assert!(live.is_empty(), "{live:?}");
}

#[test]
fn liveness_keeps_name_bytes_linear_in_the_text() {
    let kept = |text: &str| {
        let mut live = HashSet::new();
        super::collect_live_asset_refs(text, passthrough_html, &mut live);
        live.iter().map(String::len).sum::<usize>()
    };
    for unit in [
        "<img src=\"../ASSETS/a b.png\"> ![x](../Assets/c%20d.png?x=1) ",
        "assets/",
        "[[x.pdf]] {{video ../assets/v.mp4}} [y](z.pdf) ",
    ] {
        let small = kept(&unit.repeat(200));
        let large = kept(&unit.repeat(800));
        assert!(small > 0, "{unit:?}");
        assert!(large <= small * 5, "{unit:?}: {small} -> {large}");
    }
}

#[test]
fn repeated_pdf_boundaries_keep_linear_name_bytes() {
    let kept = |n| {
        let mut live = HashSet::new();
        super::collect_live_asset_refs(
            &format!("[x](../assets/{}end)", "a.pdf#".repeat(n)),
            passthrough_html,
            &mut live,
        );
        live.iter().map(String::len).sum::<usize>()
    };
    let small = kept(200);
    let large = kept(800);
    assert!(small > 0 && large <= small * 5, "{small} -> {large}");
}

#[test]
fn live_legacy_pdf_prefixes_and_org_images() {
    let parsed = |source: &str, format: &str| {
        let nodes = tine_text::bound::parse_inline_bounded(source, format).unwrap();
        let nodes = serde_json::to_value(&nodes).unwrap();
        let link = find(&nodes, "link").unwrap();
        serde_json::from_value::<Url>(link["url"].clone()).unwrap()
    };
    let song = parsed("[[song.ogg?x]]", "org");
    assert_eq!(
        describe(&classify(
            dest_of(&song, Some("[[song.ogg?x]]")),
            Origin::OrgBare
        )),
        "page:song.ogg?x"
    );
    for (dest, name) in [
        ("part#2.pdf?download=1", "part#2.pdf"),
        ("part#2.pdf#t=5", "part#2.pdf"),
        ("a.pdf#x.pdf?y", "a.pdf#x.pdf"),
        ("a#b.pdf#page=2", "a#b.pdf"),
        ("x#page=2", "x"),
    ] {
        let d = format!("../assets/{dest}");
        for text in [
            format!("[x]({d})"),
            format!("![x]({d})"),
            format!("[[file:{d}]]"),
            format!("[[{d}][x]]"),
            format!("[[{d}]]"),
            format!("{{{{img {d}}}}}"),
        ] {
            assert!(is_live(&text, name), "{text}");
        }
    }
    for (text, name) in [
        ("[[photo.png?x=1]]", "photo.png"),
        ("[[photo.png#center]]", "photo.png"),
        ("[[photo.png?download=paper.pdf]]", "photo.png"),
        ("[[clip.mp3#t=5]]", "clip.mp3"),
        ("[[photo.png#page=2]]", "photo.png"),
        ("Org image [[pic.gif?raw=1]] in prose", "pic.gif"),
        ("[[sub/photo.png?x=1]]", "photo.png"),
    ] {
        assert!(is_live(text, name), "{text}");
    }
}
