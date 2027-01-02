//! What another program would get that pastes now.
use arboard::{Clipboard, Error};

/// `""`: it has no words. `None`: it can't be reached.
pub fn text() -> Option<String> {
    match Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
        Ok(text) => Some(text),
        Err(Error::ContentNotAvailable) => Some(String::new()),
        Err(_) => None,
    }
}

/// The picture in this file. `false`: the system can't read it.
#[cfg(target_os = "macos")]
pub fn puts_picture(file: &std::path::Path) -> bool {
    use objc2::AnyThread;
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{NSImage, NSPasteboard};
    use objc2_foundation::{NSArray, NSString};
    let Some(path) = file.to_str() else { return false };
    let Some(picture) = NSImage::initWithContentsOfFile(NSImage::alloc(), &NSString::from_str(path)) else {
        return false;
    };
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    board.writeObjects(&NSArray::from_retained_slice(&[ProtocolObject::from_retained(picture)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the real clipboard, which all tests share: so they are one. It loses what was there; on the machines that run this, nothing.
    #[test]
    fn what_was_put_there_is_read_back() {
        let mut clipboard = Clipboard::new().unwrap();
        for put in ["- one\n\t- two", "ž 中文 🙂 \u{200f}فارسی", " "] {
            clipboard.set_text(put).unwrap();
            assert_eq!(text().as_deref(), Some(put));
        }
        clipboard.clear().unwrap();
        assert_eq!(text().as_deref(), Some(""));
    }
}
