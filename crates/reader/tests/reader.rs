//! What the window of a published site is told.
#![allow(clippy::disallowed_types)] // what the window gets, as it reads it
use facts::{Clock, Material, MaterialPage};
use page::{Day, Moment};
use reader::{Reader, Said};
use serde_json::{Value, json};

fn clock() -> Clock {
    let day = Day::new(2026, 11, 2).unwrap();
    Clock { now: Moment { day, hour: 10, minute: 0, second: 0 }, since_1970: |_| 0 }
}

fn reader() -> Reader {
    let page = |name: &str, rows: &[(u16, &str)]| MaterialPage {
        name: name.into(),
        way: format!("pages/{name}.html"),
        is_org: false,
        rows: rows.iter().map(|(depth, text)| (*depth, (*text).to_owned())).collect(),
    };
    let material = Material {
        pages: vec![
            page("First", &[(0, ""), (0, "a word [[Second]]"), (1, "under [[Not there]]")]),
            page("Second", &[(0, ""), (0, "TODO another word")]),
        ],
        home: Some(1),
        favourites: vec![0],
        files: [("assets/a.png".to_owned(), None), ("assets/b.svg".to_owned(), Some("data:b".to_owned()))].into(),
        ..Material::default()
    };
    Reader::new(material, clock)
}

/// As the worker does it.
fn told(reader: &mut Reader, said: Value) -> Vec<Value> {
    let said: Vec<Said> = serde_json::from_value(said).unwrap();
    let mut told = vec![];
    reader.hear(said, &mut |one| told.push(serde_json::to_value(one).unwrap()));
    told
}

#[test]
fn pages_come_and_can_only_be_read() {
    let mut reader = reader();
    let settings = reader.hello().settings;
    assert_eq!((settings.home.as_deref(), settings.favorites.len()), (Some("Second"), 1));
    let named = told(&mut reader, json!([{ "PageOf": "first" }]));
    let page = named[0]["News"]["Named"]["page"].clone();
    let news = told(&mut reader, json!([{ "Listen": [page] }]));
    let news: Value = serde_json::from_str(news[0]["NearPage"]["news"].as_str().unwrap()).unwrap();
    assert_eq!(news["Page"]["read_only"], "Published");
    assert!(news.to_string().contains("a word [[Second]]"));
    // a wish is answered, or the window would ask for ever
    let refused = told(&mut reader, json!([{ "Submit": { "number": 1, "wish": {} } }]));
    assert!(refused[0]["Near"].as_str().unwrap().contains("Refused"));
}

/// An empty page to look at, which no question knows, however often it is asked for.
#[test]
fn a_name_without_a_page_leads_to_nothing() {
    let mut reader = reader();
    let ask = |typed: &str| json!({ "Ask": { "number": 1, "question": { "Names": { "typed": typed } }, "most": 99, "instead_of": null } });
    let before = told(&mut reader, json!([ask("not")]));
    let named = told(&mut reader, json!([{ "PageOf": "Not there" }, { "PageOf": "not there" }]));
    assert_eq!(named[0]["News"]["Named"]["page"], named[1]["News"]["Named"]["page"]);
    let page = named[0]["News"]["Named"]["page"].clone();
    assert_eq!(told(&mut reader, json!([{ "Listen": [page] }])).len(), 1);
    assert!(!before[0].to_string().contains("Not there"), "{before:?}");
    let all = |most: u64| json!({ "Ask": { "number": 2, "question": { "Pages": { "under": null } }, "most": most, "instead_of": null } });
    for (most, rows, more) in [(9, 2, 0), (1, 1, 1)] {
        let answer = told(&mut reader, json!([all(most)]))[0]["Answer"]["answer"].clone();
        assert_eq!(
            (answer["rows"]["Names"].as_array().unwrap().len(), &answer["more"]),
            (rows, &json!(more)),
            "{answer}"
        );
    }
    assert_eq!(told(&mut reader, json!([{ "AskedNoMore": 1 }, ask("not")])), before);
}

#[test]
fn what_is_asked_together_is_answered_together_and_then_it_stands() {
    let mut reader = reader();
    let words = |number: u64, typed: &str, old: Option<u64>| json!({ "Ask": { "number": number, "question": { "Words": { "typed": typed, "on": null } }, "most": 9, "instead_of": old } });
    let all = told(&mut reader, json!([words(1, "word", None), { "DoAnswersStand": 5 }, words(2, "another", None)]));
    let last = |number: u64| all.iter().rfind(|one| one["Answer"]["number"] == number).unwrap().to_string();
    assert!(last(1).contains("a word") && last(2).contains("another word"), "{all:?}");
    assert_eq!(all.last().unwrap()["AnswersStand"], 5);
    let more = told(&mut reader, json!([words(3, "under", Some(1))]));
    assert!(more.iter().all(|one| one["Answer"]["number"] == 3) && !more.is_empty(), "{more:?}");
}

#[test]
fn files_and_addresses() {
    let mut reader = reader();
    let all =
        json!([{ "FileShown": "assets/a.png" }, { "FileShown": "assets/b.svg" }, { "FileShown": "assets/c.png" }]);
    let versions: Vec<Value> = told(&mut reader, all).iter().map(|one| one["File"]["version"].clone()).collect();
    assert_eq!(versions, [json!(""), json!("data:b"), Value::Null]);
    for (address, goes) in [
        ("https://example.org", "Opens"),
        ("../assets/a.png", "Opens"),
        ("../assets/b.svg", "NotOpened"),
        ("javascript:a()", "NotOpened"),
        ("file:///etc", "NotOpened"),
    ] {
        let told = told(&mut reader, json!([{ "OpenAddress": { "address": address, "is_sure": true } }]));
        assert!(told[0].get(goes).is_some(), "{address}: {told:?}");
    }
}

/// The same as on the plain pages, so that one can go from there to here and back.
#[test]
fn addresses_of_the_plain_pages() {
    let mut reader = reader();
    let seek = |way: &str, sign: &str| json!([{ "Seek": { "way": way, "sign": sign } }]);
    let block = told(&mut reader, seek("pages/First.html", "b2"))[0]["Leads"][1].clone();
    assert!(block.is_number());
    let back = told(&mut reader, json!([{ "AddressOf": { "page": "First", "block": block } }]));
    assert_eq!(back[0]["Address"], json!({ "way": "pages/First.html", "sign": "b2" }));
    for (way, sign, leads) in [
        ("pages/Second.html", "", json!(["Second", null])),
        ("pages/Second.html", "b99", json!(["Second", null])),
        ("pages/Not there.html", "", Value::Null),
    ] {
        assert_eq!(told(&mut reader, seek(way, sign))[0]["Leads"], leads);
    }
    assert!(told(&mut reader, json!([{ "AddressOf": { "page": "Not there", "block": null } }])).is_empty());
}
