//! In-memory representation of a stored value, compressed when that helps.
//!
//! Large values are held as an LZ4 block so they take less memory. This is
//! invisible outside the store: reading a value always gives back the exact
//! bytes that were written. Compressing and decompressing are O(n) in the
//! length of the value.

use bytes::Bytes;

/// Shortest value, in bytes, that is worth trying to compress. Lock owners,
/// statuses, and other small coordination values stay below it.
const MIN_COMPRESS_LEN: usize = 1024;

/// A compressed value is kept only if it saves at least this fraction of the
/// original (1/8), so that every later read is not decompressing for a few
/// bytes of savings.
const MIN_SAVING_DIVISOR: usize = 8;

/// A value as the store holds it. Cloning is O(1): both forms share their
/// bytes.
#[derive(Debug, Clone)]
pub(crate) enum Packed {
    /// The value as written, for values that are short or do not compress.
    Raw(Bytes),
    /// The value as an LZ4 block.
    Lz4 {
        /// Compressed bytes, allocated at exactly their own length.
        block: Bytes,
        /// Length of the original value.
        len: usize,
    },
}

impl Packed {
    /// Compresses `raw` if it is long enough and shrinks enough, and keeps it
    /// as is otherwise.
    pub(crate) fn new(raw: Bytes) -> Self {
        if raw.len() < MIN_COMPRESS_LEN {
            return Self::Raw(raw);
        }
        let block = lz4_flex::block::compress(&raw);
        if block.len() > raw.len() - raw.len() / MIN_SAVING_DIVISOR {
            return Self::Raw(raw);
        }
        Self::Lz4 {
            // The compressor reserves room for the worst case. Shrinking that
            // buffer in place is not enough, because macOS keeps the whole
            // allocation unless it shrinks by more than half. Copying into a
            // new one is what actually frees the memory.
            block: Bytes::copy_from_slice(&block),
            len: raw.len(),
        }
    }

    /// The original bytes.
    ///
    /// # Panics
    ///
    /// Panics if the block does not decompress, which would take memory
    /// corruption: blocks are only built by [`Packed::new`] and never leave
    /// the process.
    pub(crate) fn unpack(&self) -> Bytes {
        match self {
            Self::Raw(raw) => raw.clone(),
            Self::Lz4 { block, len } => Bytes::from(
                lz4_flex::block::decompress(block, *len).expect("stored LZ4 block is valid"),
            ),
        }
    }

    /// Whether the original value equals `expected` byte for byte.
    ///
    /// A length mismatch is answered in O(1) without decompressing.
    pub(crate) fn matches(&self, expected: &[u8]) -> bool {
        match self {
            Self::Raw(raw) => raw == expected,
            Self::Lz4 { len, .. } => *len == expected.len() && self.unpack() == expected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `len` bytes of repetitive text, which compresses well.
    fn text(len: usize) -> Bytes {
        b"status=running agent=7\n"
            .iter()
            .copied()
            .cycle()
            .take(len)
            .collect()
    }

    /// `len` pseudo-random bytes, which do not compress.
    fn noise(len: usize) -> Bytes {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 24) as u8
            })
            .collect()
    }

    /// Packs values of 0, 1, and 1023 bytes and expects each to be stored as
    /// is.
    ///
    /// Values below the 1024-byte threshold must never pay for compression,
    /// even when they would shrink.
    #[test]
    fn short_values_stay_raw() {
        for len in [0, 1, MIN_COMPRESS_LEN - 1] {
            assert!(matches!(Packed::new(text(len)), Packed::Raw(_)), "{len}");
        }
    }

    /// Packs exactly 1024 bytes of repetitive text, the shortest length that is
    /// compressed.
    ///
    /// Expects an LZ4 block that records the original length and is less than
    /// half its size.
    #[test]
    fn long_compressible_values_are_compressed() {
        let packed = Packed::new(text(MIN_COMPRESS_LEN));
        let Packed::Lz4 { block, len } = packed else {
            panic!("expected a compressed value");
        };
        assert_eq!(len, MIN_COMPRESS_LEN);
        assert!(block.len() < MIN_COMPRESS_LEN / 2);
    }

    /// Packs 64 KiB of pseudo-random bytes and expects them to be stored as is.
    ///
    /// Keeping a block that saves nothing would make every later read
    /// decompress for no benefit.
    #[test]
    fn incompressible_values_stay_raw() {
        assert!(matches!(Packed::new(noise(64 * 1024)), Packed::Raw(_)));
    }

    /// Packs and unpacks text, random, and half-and-half values at lengths from
    /// 0 bytes to 1 MiB.
    ///
    /// Every result must equal the input byte for byte, whether or not it was
    /// compressed on the way. The lengths sit on both sides of the compression
    /// threshold and of 64 KiB.
    #[test]
    fn unpack_returns_the_original_bytes() {
        for len in [0, 1, 1023, 1024, 1025, 4096, 65_535, 65_536, 1 << 20] {
            // Half text and half noise exercises both matches and literals.
            let mut mixed = text(len / 2).to_vec();
            mixed.extend_from_slice(&noise(len - len / 2));
            for raw in [text(len), noise(len), Bytes::from(mixed)] {
                assert_eq!(Packed::new(raw.clone()).unpack(), raw, "{len}");
            }
        }
    }

    /// Compares a compressed value against candidates, as `if_value` does.
    ///
    /// Only the exact original matches. A candidate of the same length with one
    /// byte changed, one a byte shorter, and one a byte longer are all
    /// rejected.
    #[test]
    fn matches_compares_the_original_bytes() {
        let raw = text(4096);
        let packed = Packed::new(raw.clone());
        assert!(matches!(packed, Packed::Lz4 { .. }));
        assert!(packed.matches(&raw));

        let mut last_byte_differs = raw.to_vec();
        last_byte_differs[4095] ^= 1;
        assert!(!packed.matches(&last_byte_differs));
        assert!(!packed.matches(&raw[..4095]));
        assert!(!packed.matches(&text(4097)));
    }
}
