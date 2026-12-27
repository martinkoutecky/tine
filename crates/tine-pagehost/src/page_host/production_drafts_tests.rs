use super::{encode, encode_marker, Marker};
use crate::page_host::{drafts_dir_empty, kept_drafts, Base, KeptDraftPage, Record};
use std::fs;

#[test]
fn every_kept_file_is_read_with_its_text_as_typed_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    assert!(kept_drafts(&dir.path().join("none")).unwrap().is_empty());
    let record = |page: &str, text: Option<&str>| Record {
        page: page.into(),
        wseq: 3,
        version: 1,
        base: Base::Unknown,
        bytes: text.map(|text| text.as_bytes().into()),
    };
    let put = |name: &str, bytes: &[u8]| {
        let file = dir.path().join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    };
    let md = "- base mine\r\n  id:: 1\n";
    let org = "* TODO typed\n:PROPERTIES:\n:END:\n";
    put("p-md.draft", &encode(&[record("pages/Notes.md", Some(md))]));
    put(
        "op-1.draft",
        &encode(&[
            record("pages/New.org\u{0}1", Some(org)),
            record("pages/Old.org", None),
        ]),
    );
    put("unreadable/abc-p-x.draft", b"damaged");
    let marker = Marker {
        page: "pages/Gone.md".into(),
        payload: "x".into(),
    };
    put("trash-custody/m", &encode_marker(&marker));

    let found = kept_drafts(dir.path()).unwrap();

    let held: Vec<_> = found
        .iter()
        .map(|draft| {
            let pages = draft.pages.as_ref().map(|pages| {
                let of = |p: &KeptDraftPage| (p.path.clone(), p.text.clone());
                pages.iter().map(of).collect::<Vec<_>>()
            });
            let name = draft.file.file_name().unwrap().to_str().unwrap();
            (name.to_owned(), pages)
        })
        .collect();
    let text = |path: &str, text: Option<&str>| {
        (path.to_owned(), text.map(|text| text.as_bytes().to_vec()))
    };
    assert_eq!(
        held,
        vec![
            (
                "op-1.draft".into(),
                Some(vec![
                    text("pages/New.org", Some(org)),
                    text("pages/Old.org", None)
                ])
            ),
            (
                "p-md.draft".into(),
                Some(vec![text("pages/Notes.md", Some(md))])
            ),
            ("m".into(), Some(vec![text("pages/Gone.md", None)])),
            ("abc-p-x.draft".into(), None),
        ]
    );
    assert_eq!(
        fs::read(dir.path().join("unreadable/abc-p-x.draft")).unwrap(),
        b"damaged"
    );
    assert!(!drafts_dir_empty(dir.path()).unwrap());
}
