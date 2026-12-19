//! MIME for graph assets and opted-in local images, shared by native and wasm.
//!
//! `from_path` answers from the final case-insensitive extension in O(path bytes).
//! Unknown extensions return `application/octet-stream`; no I/O or codec probing.
//! Callers do not maintain MIME tables or need to know the transport in use.

const GROUPS: &[(&str, &[&str])] = &[
    ("image/png", &["png"]),
    ("image/jpeg", &["jpg", "jpeg"]),
    ("image/gif", &["gif"]),
    ("image/svg+xml", &["svg"]),
    ("image/webp", &["webp"]),
    ("image/bmp", &["bmp"]),
    ("image/avif", &["avif"]),
    ("image/x-icon", &["ico"]),
    ("image/apng", &["apng"]),
    ("video/mp4", &["mp4", "m4v"]),
    ("video/webm", &["webm"]),
    ("video/ogg", &["ogv"]),
    ("video/quicktime", &["mov"]),
    ("video/x-matroska", &["mkv"]),
    ("video/x-flv", &["flv"]),
    ("video/x-msvideo", &["avi"]),
    ("audio/mpeg", &["mp3", "mpeg"]),
    ("audio/mp4", &["m4a", "aac"]),
    ("audio/wav", &["wav"]),
    ("audio/ogg", &["ogg", "oga"]),
    ("audio/opus", &["opus"]),
    ("audio/flac", &["flac"]),
    ("audio/x-ms-wma", &["wma"]),
];

/// Every recognized `(extension, mime)` pair in the single shared table.
pub fn entries() -> impl Iterator<Item = (&'static str, &'static str)> {
    GROUPS
        .iter()
        .flat_map(|&(mime, exts)| exts.iter().map(move |&ext| (ext, mime)))
}

pub fn from_path(name: &str) -> &'static str {
    from_extension(name.rsplit_once('.').map_or("", |(_, ext)| ext))
}

pub fn from_extension(ext: &str) -> &'static str {
    entries()
        .find_map(|(e, mime)| ext.eq_ignore_ascii_case(e).then_some(mime))
        .unwrap_or("application/octet-stream")
}
