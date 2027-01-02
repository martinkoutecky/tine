//! What the clipboard of a Linux desktop has, asked of the program that has it. It answers later, on the thread that draws. And a
//! picture that is copied from here.
use doors::Given;
use gtk::gdk::{Atom, SELECTION_CLIPBOARD};
use gtk::gdk_pixbuf::Pixbuf;
use gtk::{Clipboard, TargetEntry, TargetFlags, glib};
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct Found {
    pub(crate) text: Option<String>,
    pub(crate) html: Option<String>,
    /// Files, or a picture if there is nothing else: a large one takes its time.
    pub(crate) given: Vec<Given>,
}

/// The first that is there is taken: as it is, never drawn anew. The ending is that of its file.
const PICTURES: [(&str, &str); 6] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/gif", "gif"),
    ("image/webp", "webp"),
    ("image/svg+xml", "svg"),
    ("image/bmp", "bmp"),
];

pub(crate) fn ask(tell: impl FnOnce(Found) + 'static) {
    let clipboard = Clipboard::get(&SELECTION_CLIPBOARD);
    clipboard.request_contents(&Atom::intern("TARGETS"), move |clipboard, kinds| {
        let kinds: Vec<String> = kinds.targets().unwrap_or_default().iter().map(|kind| kind.name().into()).collect();
        clipboard.request_text(move |clipboard, text| {
            let text = text.filter(|text| !text.is_empty()).map(str::to_owned);
            clipboard.request_contents(&Atom::intern("text/html"), move |clipboard, html| {
                let html = Some(words(&html.data())).filter(|html| !html.is_empty());
                clipboard.request_uris(move |clipboard, uris| {
                    let files = uris.iter().filter_map(|uri| glib::filename_from_uri(uri).ok());
                    let given: Vec<_> = files.map(|(path, _)| Given::File(path)).collect();
                    let picture = PICTURES.iter().find(|(kind, _)| kinds.iter().any(|k| k == kind));
                    match picture {
                        Some((kind, ending)) if text.is_none() && given.is_empty() => {
                            clipboard.request_contents(&Atom::intern(kind), move |_, picture| {
                                let (name, bytes) = (format!("image.{ending}"), picture.data());
                                let given = if bytes.is_empty() { vec![] } else { vec![Given::Bytes { name, bytes }] };
                                tell(Found { text, html, given });
                            });
                        }
                        _ => tell(Found { text, html, given }),
                    }
                });
            });
        });
    });
}

/// How a file is put on the clipboard: for whoever takes files, by its own type (`None`: of that no program knows), and as an
/// image drawn anew for those who take only that.
enum As {
    Files,
    FilesOfGnome,
    Itself,
    Drawn,
}

/// The picture is given as it is in its file, at the moment when somebody takes it. `false`: the clipboard is not to be had.
pub(crate) fn put(picture: PathBuf, kind: &str) -> bool {
    let mut ways = vec![("text/uri-list", As::Files), ("x-special/gnome-copied-files", As::FilesOfGnome)];
    ways.push((kind, As::Itself));
    if kind != "image/png" {
        ways.push(("image/png", As::Drawn));
    }
    let entry = |(i, (kind, _)): (usize, &(&str, As))| TargetEntry::new(kind, TargetFlags::empty(), i as u32);
    let entries: Vec<TargetEntry> = ways.iter().enumerate().map(entry).collect();
    let ways: Vec<As> = ways.into_iter().map(|(_, way)| way).collect();
    Clipboard::get(&SELECTION_CLIPBOARD).set_with_data(&entries, move |_, selection, asked| {
        let Ok(uri) = glib::filename_to_uri(&picture, None) else { return };
        let target = selection.target();
        match ways.get(asked as usize) {
            Some(As::Files) => _ = selection.set_uris(&[&uri]),
            Some(As::FilesOfGnome) => selection.set(&target, 8, format!("copy\n{uri}").as_bytes()),
            Some(As::Itself) => {
                if let Some(bytes) = doors::content(&picture) {
                    selection.set(&target, 8, &bytes);
                }
            }
            Some(As::Drawn) => {
                let drawn = Pixbuf::from_file(&picture).ok().and_then(|drawn| drawn.save_to_bufferv("png", &[]).ok());
                if let Some(bytes) = drawn {
                    selection.set(&target, 8, &bytes);
                }
            }
            None => {}
        }
    })
}

/// Some programs write UTF-16.
fn words(bytes: &[u8]) -> String {
    if !bytes.starts_with(&[0xff, 0xfe]) {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let units = bytes[2..].chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]]));
    char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
}
