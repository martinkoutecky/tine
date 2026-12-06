//! Stable FNV-1a/64 over caller-supplied bytes. The caller owns framing and output
//! encoding. Both functions take O(bytes) time and constant space without I/O.

pub const FNV1A64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// Hash one byte slice from the standard offset basis.
#[inline]
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    fnv1a64_extend(FNV1A64_OFFSET_BASIS, bytes)
}

/// Continue a hash across byte slices or start from an explicit seed.
#[inline]
pub fn fnv1a64_extend(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_across_byte_slices_and_chunks() {
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64(b"foobar"), 0x8594_4171_f739_67e8);
        assert_eq!(fnv1a64(b"\x00\xff"), 0x0831_c907_b4ea_2b60);
        assert_eq!(
            fnv1a64_extend(fnv1a64(b"\x00"), b"\xff"),
            0x0831_c907_b4ea_2b60,
        );
    }
}
