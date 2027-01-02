use page::{Kind, Size, Slot, SlotKind, resized, slots};
use rules::{Block, BlockId, Stamp};

fn row(text: &str) -> Block {
    Block::new(BlockId(Stamp::new(1, 1)), 1, text.into(), Stamp::new(1, 2))
}

#[test]
fn players() {
    for (text, kind) in [
        ("![](../assets/a.wav)", Kind::Markdown),
        ("[[../assets/a.mp3][my song]]", Kind::Org),
        ("<audio src=\"../assets/a.wav\"></audio>", Kind::Markdown),
        ("[:audio {:src \"assets/a.wav\"}]", Kind::Markdown),
        ("{{youtube-timestamp 45}}", Kind::Markdown),
        ("{{video https://youtu.be/abcd1234567}}", Kind::Markdown),
        ("<iframe src=\"https://example.org/\"></iframe>", Kind::Markdown),
    ] {
        let found = slots(&row(text), kind);
        assert_eq!(found.len(), 1, "{text}");
        assert_eq!(&text[found[0].from..found[0].to], text);
    }
    for text in ["`{{video foo}}`", "<iframe src=\"http://example.org\"></iframe>", "![](../assets/a.pdf)"] {
        assert!(slots(&row(text), Kind::Markdown).is_empty());
    }
}

#[test]
fn movie_width() {
    let text = "![](../assets/a.mp4){:width 320}";
    let block = row(text);
    assert!(matches!(
        slots(&block, Kind::Markdown)[0].what,
        SlotKind::Media { video: true, size: Size::Wide(320), .. }
    ));
    assert_eq!(resized(&block, Kind::Markdown, &(0..text.len()), Some(50)).unwrap()[0].text, "{:width \"50%\"}");
}

/// It is fetched as a player of another site is, never into our own page.
#[test]
fn a_recording_on_the_web() {
    let address = "https://example.org/a/talk.MP3?x=1";
    for (text, kind) in [
        (address.to_owned(), Kind::Markdown),
        (format!("so: {address}"), Kind::Markdown),
        (address.to_owned(), Kind::Org),
        (format!("![]({address})"), Kind::Markdown),
    ] {
        let found = slots(&row(&text), kind);
        let is_it =
            |s: &Slot| matches!(&s.what, SlotKind::Player { site, source } if site == "recording" && source == address);
        assert!(matches!(&found[..], [one] if is_it(one)), "{text}: {found:?}");
    }
    for text in ["[the talk](https://example.org/talk.mp3)", "https://example.org/talk", "http://example.org/talk.mp3"]
    {
        assert_eq!(slots(&row(text), Kind::Markdown), [], "{text}");
    }
}

#[test]
fn an_org_link_to_a_file_with_a_name() {
    let found = slots(&row("[[file:../assets/talk.mp3][lecture]]"), Kind::Org);
    assert!(
        matches!(&found[..], [s] if matches!(&s.what, SlotKind::Media { file, .. } if file == "assets/talk.mp3")),
        "{found:?}"
    );
}

#[test]
fn what_is_said_where_it_cannot_be_played() {
    let found = slots(&row("[:audio {:src \"../assets/talk.mp3\"} \"Lecture\"]"), Kind::Markdown);
    assert!(found.iter().any(|s| matches!(s.what, SlotKind::Media { video: false, .. })), "{found:?}");
}
