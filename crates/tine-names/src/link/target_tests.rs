//! Pure link-owner tests moved from `tine-core/src/local_target_tests.rs`,
//! plus coverage for export asset names, local file targets, external/relative
//! PDF paths, raw HTML local images, and Org file-reference stems.

use super::*;
use serde_json::Value;

const TABLE: &str = include_str!("../../../../fixtures/local-target-cases.json");

#[test]
fn icon_names_are_bound_after_one_strict_decode() {
    let bind = |value: &str, file| icon_asset(value, "pages/sub/A.org", file);
    for (value, expected) in [
        ("../../assets/png", "png"),
        ("../../assets/.JPG", ".JPG"),
        ("%2E%2E/../assets//./a%2Fb%2520.Jpeg", "a/b%20.Jpeg"),
        ("../../assets/null.png", "null.png"),
    ] {
        assert_eq!(bind(value, false).as_deref(), Some(expected));
        let prefixed = format!("file:{value}");
        assert_eq!(bind(&prefixed, false), None);
        assert_eq!(bind(&prefixed, true).as_deref(), Some(expected));
    }
    for value in [
        "",
        "../../../assets/a.png",
        "../../Assets/a.jpg",
        "../../assets/a.gif",
        "FILE:../../assets/a.png",
        "file:file:../../assets/a.png",
        "%2F../../assets/a.png",
        "../../assets/a%00.png",
        "../../assets/a%23.png",
        "../../assets/a%3F.png",
        "../../assets/a%5C.png",
        "../../assets/a%3A.png",
        "../../assets/%zz.jpg",
    ] {
        assert_eq!(bind(value, true), None, "{value:?}");
    }
}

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

fn dest_of<'a>(url: &'a lsdoc::ast::Url, full: Option<&'a str>) -> Destination<'a> {
    match url {
        lsdoc::ast::Url::PageRef { v } => Destination::PageRef(v),
        lsdoc::ast::Url::BlockRef { v } => Destination::BlockRef(v),
        lsdoc::ast::Url::Search { v } => Destination::Search(v),
        lsdoc::ast::Url::File { v } | lsdoc::ast::Url::EmbedData { v } => Destination::Text(v),
        lsdoc::ast::Url::Complex { protocol, link } => {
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
            let url = serde_json::from_value::<lsdoc::ast::Url>(link["url"].clone()).unwrap();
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

fn parse_origin(name: &str) -> Option<Origin> {
    Some(match name {
        "md-link" => Origin::MdLink,
        "md-embed" => Origin::MdEmbed,
        "org-link" => Origin::OrgLink,
        "org-bare" => Origin::OrgBare,
        "img-macro" => Origin::ImgMacro,
        "html-resource" => Origin::HtmlResource,
        "page-icon" => Origin::PageIcon,
        _ => return None,
    })
}

#[test]
fn table_owner_matches_all_recorded_rows() {
    let mut failures = Vec::new();
    for row in rows() {
        let id = row["id"].as_str().unwrap();
        let origin = parse_origin(row["origin"].as_str().unwrap()).unwrap();
        let owner = target_as(&row, origin);
        if describe(&owner) != row["owner"].as_str().unwrap() {
            failures.push(format!(
                "{id}: owner {} != {}",
                describe(&owner),
                row["owner"]
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Principle 2: pure and O(destination bytes). Times the owner alone over the
/// whole table (parsing excluded) and bounds it loosely against hangs.
#[test]
fn table_cost() {
    let rows = rows();
    let inputs: Vec<(lsdoc::ast::Url, Option<String>, Origin)> = rows
        .iter()
        .filter(|row| row.get("dest").is_none() && row["origin"] != "img-macro")
        .filter_map(|row| {
            let nodes = tine_text::bound::parse_inline_bounded(
                row["source"].as_str()?,
                row["format"].as_str()?,
            )?;
            let nodes = serde_json::to_value(&nodes).ok()?;
            let link = find(&nodes, "link")?;
            let url = serde_json::from_value::<lsdoc::ast::Url>(link["url"].clone()).ok()?;
            let full = link["full"].as_str().map(str::to_owned);
            Some((url, full, parse_origin(row["origin"].as_str()?)?))
        })
        .collect();
    let started = std::time::Instant::now();
    const ROUNDS: u32 = 1000;
    for _ in 0..ROUNDS {
        for (url, full, origin) in &inputs {
            std::hint::black_box(classify(dest_of(url, full.as_deref()), *origin));
        }
    }
    let per_table = started.elapsed() / ROUNDS;
    println!(
        "local target: {} link rows in {per_table:?} per table",
        inputs.len()
    );
    assert!(inputs.len() > 100);
    assert!(
        per_table < std::time::Duration::from_millis(50),
        "{per_table:?}"
    );
}

/// Only the owner can make an `AssetName` or a `Link`: their fields are
/// private, so any other module fails to compile when it tries.
#[test]
fn asset_name_and_link_are_built_only_by_the_owner() {
    let own = include_str!("target.rs");
    assert!(
        own.contains("pub struct AssetName(String);"),
        "AssetName's field must stay private"
    );
    let target = own.split("pub struct Link {").nth(1).unwrap();
    let fields = &target[..target.find('}').unwrap()];
    assert!(
        !fields.contains("pub "),
        "Link's fields must stay private: {fields}"
    );
}

/// The strict percent-decoder and the ECMAScript trim set each have one Rust
/// answer, in `tine-text`; the owner asks them and holds neither.
#[test]
fn owner_holds_no_decoder_or_whitespace_set() {
    let own = include_str!("target.rs");
    let own = &own[..own.find("#[cfg(test)]").unwrap()];
    for (needle, what) in [
        ("fn js_trim", "a trim of its own"),
        ("fn strict_decode", "a strict decoder of its own"),
        ("fn decode_uri_component", "a strict decoder of its own"),
        ("from_utf8(", "a strict UTF-8 decode of its own"),
        ("\\u{feff}", "a whitespace set of its own"),
        ("\\u{FEFF}", "a whitespace set of its own"),
        ("\\u{3000}", "a whitespace set of its own"),
    ] {
        assert!(!own.contains(needle), "the owner holds {what}: `{needle}`");
    }
    assert!(own.contains("use tine_text::editor_text::js_trim;"));
    assert!(own.contains("use tine_text::page_filename::decode_uri_component as strict_decode;"));
    assert_eq!(strict_decode("caf%C3%A9").as_deref(), Some("café"));
    for bad in ["50%", "%E", "%zz", "%C3", "%FF"] {
        assert_eq!(strict_decode(bad), None, "{bad}");
    }
    assert_eq!(js_trim("\r\n\u{a0}\u{feff}a\u{3000} "), "a");
    assert_eq!(js_trim("\u{85}a"), "\u{85}a");
}

fn parsed(source: &str, format: &str) -> (lsdoc::ast::Url, Option<String>) {
    let nodes = tine_text::bound::parse_inline_bounded(source, format).unwrap();
    let nodes = serde_json::to_value(&nodes).unwrap();
    let link = find(&nodes, "link").unwrap();
    (
        serde_json::from_value::<lsdoc::ast::Url>(link["url"].clone()).unwrap(),
        link["full"].as_str().map(str::to_owned),
    )
}

fn owner_of((url, full): &(lsdoc::ast::Url, Option<String>), origin: Origin) -> String {
    describe(&classify(dest_of(url, full.as_deref()), origin))
}

#[test]
fn link_destination_and_ambiguous_drive_refusal() {
    for suffix in ["3", "search", "page=4"] {
        let link = parsed(&format!("[[../assets/a.pdf::{suffix}][x]]"), "org");
        assert_eq!(
            owner_of(&link, Origin::OrgLink),
            format!("attachment:a.pdf://:{suffix}")
        );
    }
    let cases = [
        (
            "[x](C://docs/note.txt \"see C:docs/note.txt here\")",
            Origin::MdLink,
            "drive:C://docs/note.txt",
        ),
        (
            "[x](C://docs/a\\(1\\).txt)",
            Origin::MdLink,
            "drive:C://docs/a(1).txt",
        ),
        (
            "[x](C\\://docs/n.txt)",
            Origin::MdLink,
            "drive:C://docs/n.txt",
        ),
        (
            "[x](C:\\/\\/docs/n.txt)",
            Origin::MdLink,
            "drive:C://docs/n.txt",
        ),
        (
            "[x](C://docs\\\\n.txt)",
            Origin::MdLink,
            "drive:C://docs/n.txt",
        ),
        (
            "[x](<C://docs/n.txt>)",
            Origin::MdLink,
            "drive:C://docs/n.txt",
        ),
        (
            "![x](file:///tmp/a.txt \"file:////tmp/a.txt\")",
            Origin::MdEmbed,
            "file-url:file:///tmp/a.txt",
        ),
        (
            "[file:////s/x](file:///tmp/a.txt)",
            Origin::MdLink,
            "file-url:file:///tmp/a.txt",
        ),
        (
            "<file:///tmp/a\\_b.txt>",
            Origin::MdLink,
            "file-url:file:///tmp/a_b.txt",
        ),
        ("[x](https://e.test/a\\_b \"t\")", Origin::MdLink, "web"),
        // D-20261218-DRL: drive letter without slash after colon is refused everywhere.
        ("<C:docs/note.txt>", Origin::MdLink, "refused-malformed"),
        ("<c:docs/note.txt>", Origin::MdLink, "refused-malformed"),
        ("<C:docs/note>", Origin::MdLink, "refused-malformed"),
        ("[x](C:docs/note.txt)", Origin::MdLink, "refused-malformed"),
        (
            "[x](C%3Adocs/note.txt)",
            Origin::MdLink,
            "refused-malformed",
        ),
        (
            "[x](%43:docs/note.txt)",
            Origin::MdLink,
            "refused-malformed",
        ),
        (
            "[x](file:C:docs/note.txt)",
            Origin::MdLink,
            "refused-malformed",
        ),
        (
            "[x](file:/C:docs/note.txt)",
            Origin::MdLink,
            "refused-malformed",
        ),
        (
            "[x](file://C:docs/note.txt)",
            Origin::MdLink,
            "refused-malformed",
        ),
        (
            "[x](file:///C:docs/note.txt)",
            Origin::MdLink,
            "refused-malformed",
        ),
        (
            "[x](file:////C:docs/note.txt)",
            Origin::MdLink,
            "refused-malformed",
        ),
        ("[x](file:///C:)", Origin::MdLink, "refused-malformed"),
        ("[x](file:///C|)", Origin::MdLink, "refused-malformed"),
        (
            "[x](file:///a/../C:docs/note.txt)",
            Origin::MdLink,
            "refused-malformed",
        ),
        (
            "[x](docs/../C:docs/note.txt)",
            Origin::MdLink,
            "refused-malformed",
        ),
        (
            "![x](C:docs/note.pdf)",
            Origin::MdEmbed,
            "refused-malformed",
        ),
        (
            "![x](file:///C:docs/note.pdf)",
            Origin::MdEmbed,
            "refused-malformed",
        ),
    ];
    let mut failures = Vec::new();
    for (source, origin, want) in cases {
        let owner = owner_of(&parsed(source, "md"), origin);
        if owner != want {
            failures.push(format!("{source}: {owner} != {want}"));
        }
    }
    for (source, origin, want) in [
        (
            "[[C:docs/note.txt][x]]",
            Origin::OrgLink,
            "refused-malformed",
        ),
        (
            "[[C:docs/note.txt][C://evil]]",
            Origin::OrgLink,
            "refused-malformed",
        ),
        (
            "[[%43:docs/note.txt][x]]",
            Origin::OrgLink,
            "refused-malformed",
        ),
        ("[[C:docs/note.txt]]", Origin::OrgBare, "refused-malformed"),
        ("[[file:C:docs]]", Origin::OrgBare, "refused-malformed"),
        ("[[file:C:docs][x]]", Origin::OrgLink, "refused-malformed"),
        (
            "[[file:C:docs/note.txt][x]]",
            Origin::OrgLink,
            "refused-malformed",
        ),
        (
            "[[file:///C:docs/note.txt][x]]",
            Origin::OrgLink,
            "refused-malformed",
        ),
        (
            "[[C://docs/note.txt][x]]",
            Origin::OrgLink,
            "drive:C://docs/note.txt",
        ),
    ] {
        let owner = owner_of(&parsed(source, "org"), origin);
        if owner != want {
            failures.push(format!("{source}: {owner} != {want}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn link_destination_distinguishes_ambiguous_drive_from_slashed_drive() {
    assert_eq!(
        complex_destination(Some("C"), Some("docs/n.txt"), Some("<C:docs/n.txt>")),
        "C:docs/n.txt"
    );
    assert_eq!(
        complex_destination(Some("C"), Some("docs/n.txt"), Some("[[C:docs/n.txt][x]]")),
        "C:docs/n.txt"
    );
    assert_eq!(
        complex_destination(Some("C"), Some("docs/n.txt"), Some("[[C://docs/n.txt][x]]")),
        "C://docs/n.txt"
    );
    assert_eq!(
        complex_destination(Some("https"), Some("e.test/a_b"), None),
        "https://e.test/a_b"
    );
    assert_eq!(complex_destination(Some(""), Some("x"), None), "x");
    assert_eq!(complex_destination(Some("x"), None, None), "");
}

#[test]
fn asset_destination_round_trips() {
    fn check(name: &str, expected: &str, page: Option<u32>) {
        let written = asset_destination(name);
        assert_eq!(pdf_asset_file(&written), name);
        for origin in [Origin::MdLink, Origin::MdEmbed, Origin::OrgLink] {
            for (dest, file, number) in [
                (written.clone(), expected, page),
                (format!("{written}#page=3"), name, Some(3)),
            ] {
                assert_eq!(page_suffix(js_trim(&dest)).1, number);
                let target = classify(Destination::Text(&dest), origin);
                assert_eq!(
                    target.attachment().map(AssetName::as_str),
                    Some(file),
                    "{origin:?} {dest}"
                );
                if is_pdf(file) {
                    assert!(
                        matches!(target.pdf(), Some(Pdf::AssetReader { page, .. }) if *page == number)
                    );
                }
            }
        }
    }
    fn visit(name: &mut String) -> usize {
        let mut count = 0;
        if !name.ends_with(' ') && name.split('/').all(|s| !matches!(s, "" | "." | "..")) {
            check(name, name, None);
            count += 1;
        }
        if name.len() < 5 {
            for c in "a#?%23./ ".chars() {
                name.push(c);
                count += visit(name);
                name.pop();
            }
        }
        count
    }
    assert_eq!(visit(&mut String::new()), 43537);
    check("a.pdf#page=2", "a.pdf", Some(2));
    check("a ", "a", None);
}

#[test]
fn export_asset_helpers_preserve_contract() {
    assert_eq!(
        AssetName::export_url("my file.png").as_deref(),
        Some("../assets/my%20file.png")
    );
    assert_eq!(
        AssetName::export_url("a/./b/c#1?.png").as_deref(),
        Some("../assets/a/b/c%231%3F.png")
    );
    assert_eq!(
        AssetName::export_url("data:plot.png").as_deref(),
        Some("../assets/data%3Aplot.png")
    );
    for (name, url) in [
        ("p.png?rev=1", "../assets/p.png"),
        ("clip.mp4#t=5", "../assets/clip.mp4"),
        ("song?2_17.mp3", "../assets/song%3F2_17.mp3"),
        ("a#b.png", "../assets/a%23b.png"),
        ("v1.2/a#b.png", "../assets/v1.2/a%23b.png"),
    ] {
        assert_eq!(AssetName::export_url(name).as_deref(), Some(url));
    }
    for bad in [
        "",
        "../secret.png",
        "./a.png",
        "/abs.png",
        "a\\b.png",
        "https://x/a.png",
        "a/../b.png",
    ] {
        assert_eq!(AssetName::export_url(bad), None, "{bad:?}");
    }
}

/// What a page of the static export links to: the file it carries, percent
/// encoded once, or the reason it has none.
#[test]
fn an_exported_page_gets_the_attachment_or_the_reason() {
    use Unexported::{NotCopied, Outside, Refused};
    let cases: &[(&str, Result<&str, Unexported>)] = &[
        ("../assets/a b.png", Ok("../assets/a%20b.png")),
        ("../assets/a%20b.png", Ok("../assets/a%20b.png")),
        ("../assets/100%.png", Ok("../assets/100%25.png")),
        ("../assets/clip.mp4#t=5", Ok("../assets/clip.mp4#t=5")),
        ("../assets/a#b.png", Ok("../assets/a%23b.png")),
        ("../assets/a%2520b.png", Ok("../assets/a%2520b.png")),
        ("../assets/a%23b.png", Ok("../assets/a%23b.png")),
        ("../ASSETS/a.png", Ok("../assets/a.png")),
        ("..\\assets\\a.png", Ok("../assets/a.png")),
        ("../assets/a.pdf#page=3", Ok("../assets/a.pdf#page=3")),
        ("../assets/../secret.md", Err(NotCopied)),
        ("../assets/", Err(NotCopied)),
        ("docs/a.txt", Err(NotCopied)),
        ("Other.md", Err(NotCopied)),
        ("../out.txt", Err(Outside)),
        ("/home/u/a.pdf", Err(Outside)),
        ("//host/share/a.txt", Err(Outside)),
        ("C:/docs/a.txt", Err(Outside)),
        ("file:///etc/passwd", Err(Outside)),
        ("file:../docs/a.txt", Err(Outside)),
        ("https://ok.test/a?b=1#c", Ok("https://ok.test/a?b=1#c")),
        ("mailto:a@b.c", Ok("mailto:a@b.c")),
        ("zotero://select/items/1", Ok("zotero://select/items/1")),
        ("#part", Ok("#part")),
        ("tine://graph/x", Err(Refused)),
        ("zotero://a\u{1}b", Err(Refused)),
        ("javascript:steal()", Err(Refused)),
        ("data:text/html,x", Err(Refused)),
        ("C:docs/a.txt", Err(Refused)),
        ("", Err(Refused)),
    ];
    for (dest, want) in cases {
        let got = classify(Destination::Text(dest), Origin::MdEmbed).exported();
        assert_eq!(got.as_deref(), want.as_ref().copied(), "{dest:?}");
    }
}

/// GH #732: a PDF outside the graph written as a bare path has the reader its
/// `file:` URL has, from the same positions, whether or not a root is known.
#[test]
fn a_bare_full_path_to_a_pdf_opens_the_outside_reader() {
    for (dest, path) in [
        ("/home/u/a.pdf", "/home/u/a.pdf"),
        ("/home/u/a%20b.pdf", "/home/u/a b.pdf"),
        ("C:/docs/a.pdf", "C:/docs/a.pdf"),
        ("C:\\docs\\a.pdf", "C:/docs/a.pdf"),
    ] {
        for root in ["", "/graph"] {
            for origin in [Origin::MdEmbed, Origin::OrgLink] {
                match classify_in(Destination::Text(dest), origin, root).pdf() {
                    Some(Pdf::OutsideReader {
                        path: got,
                        fallback: None,
                        ..
                    }) => assert_eq!(got, path, "{dest} {root:?}"),
                    other => panic!("{dest} {root:?} {origin:?}: {other:?}"),
                }
            }
            let plain = classify_in(Destination::Text(dest), Origin::MdLink, root);
            assert_eq!(plain.pdf(), None, "a plain Markdown link keeps its opener");
        }
    }
    let own = classify_in(
        Destination::Text("/graph/assets/a.pdf"),
        Origin::MdEmbed,
        "/graph",
    );
    assert!(
        matches!(own.pdf(), Some(Pdf::AssetReader { name, .. }) if name.as_str() == "a.pdf"),
        "the graph's own attachment keeps its reader"
    );
}

#[test]
fn file_target_pdf_and_org_stem_rules() {
    assert_eq!(
        classify(Destination::Text("file:../a.txt"), Origin::MdLink).route(),
        &Route::OutsideFile {
            reason: OutsideReason::Escapes,
            path: "../a.txt".into(),
        }
    );
    assert_eq!(
        classify(Destination::Text("C:\\a.txt"), Origin::MdLink).route(),
        &Route::Drive {
            path: "C:/a.txt".into(),
        }
    );
    assert!(matches!(
        classify(Destination::Text("file:///tmp/a.txt"), Origin::MdLink).route(),
        Route::FileUrl { .. }
    ));
    assert!(matches!(
        classify(Destination::Text("https://x/a.txt"), Origin::MdLink).route(),
        Route::Web { .. }
    ));

    let pdf_path = |url: &str| match classify(Destination::Text(url), Origin::MdEmbed).pdf() {
        Some(Pdf::OutsideReader { path, .. }) if !path.is_empty() => Some(path.clone()),
        _ => None,
    };
    assert_eq!(
        pdf_path("file:///tmp/paper.pdf").as_deref(),
        Some("/tmp/paper.pdf")
    );
    assert_eq!(
        pdf_path("file:///C:\\My%20papers\\paper.pdf").as_deref(),
        Some("C:/My papers/paper.pdf")
    );
    assert_eq!(
        pdf_path("file://server/share/paper.pdf").as_deref(),
        Some("//server/share/paper.pdf")
    );
    assert_eq!(pdf_path("file:///tmp/a%00.pdf"), None);
    assert_eq!(pdf_path("file:///tmp/a%zz.pdf"), None);
    assert_eq!(pdf_path("file:///tmp/paper.pdf#section"), None);
    assert_eq!(pdf_path("file:///C:docs/paper.pdf"), None);

    let rel_pdf = |dest: &str| match classify_in(
        Destination::Text(dest),
        Origin::MdEmbed,
        "/home/user/graph",
    )
    .pdf()
    {
        Some(Pdf::OutsideReader { path, .. }) if !path.is_empty() => Some(file_path_url(path)),
        _ => None,
    };
    assert_eq!(
        rel_pdf("file:../papers/a%20b.pdf").as_deref(),
        Some("file:///home/user/papers/a%20b.pdf")
    );
    assert_eq!(rel_pdf("file:assets/a.pdf"), None);
    assert_eq!(rel_pdf("C:docs/paper.pdf"), None);

    let html_local = classify(
        Destination::Text("file:///C:/pics/a.png"),
        Origin::HtmlResource,
    );
    assert!(matches!(
        html_local.route(),
        Route::Drive { path }
            | Route::OutsideFile {
                path,
                reason: OutsideReason::Absolute,
            } if path == "C:/pics/a.png"
    ));
    assert_eq!(
        classify(
            Destination::Text("file://C:pics/a.png"),
            Origin::HtmlResource
        )
        .route(),
        &Route::RefusedMalformed
    );
    assert_eq!(
        classify(
            Destination::Text("file:///C:pics/a.png"),
            Origin::HtmlResource
        )
        .route(),
        &Route::RefusedMalformed
    );
}
