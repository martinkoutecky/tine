//! Property-key comparison fold shared across text, query, names, render and store.
//! Trim Unicode whitespace, lowercase ASCII and replace ASCII spaces and
//! underscores with hyphens. O(key bytes); no graph or parser state.

fn fold_key_byte(byte: u8) -> u8 {
    match byte {
        b' ' | b'_' => b'-',
        _ => byte.to_ascii_lowercase(),
    }
}

/// A key's comparison form. Trim Unicode whitespace, lowercase ASCII and
/// replace spaces and underscores with hyphens. O(key bytes).
pub fn fold_property_key(key: &str) -> String {
    String::from_utf8(folded_property_key_bytes(key).collect())
        .expect("ASCII byte fold preserves UTF-8")
}

/// The same folded key as UTF-8 bytes, without allocating.
pub fn folded_property_key_bytes(key: &str) -> impl ExactSizeIterator<Item = u8> + Clone + '_ {
    key.trim().bytes().map(fold_key_byte)
}

/// Compare a raw key with an already folded key, without allocating.
pub fn normalized_property_key_eq(key: &str, folded: &str) -> bool {
    let key = key.trim();
    key.len() == folded.len() && key.bytes().map(fold_key_byte).eq(folded.bytes())
}
