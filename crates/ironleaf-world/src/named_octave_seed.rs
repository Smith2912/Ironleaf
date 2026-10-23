//! Original bounded octave-label arithmetic from the mathematical MD5
//! specification and pinned finite 26.3/Guava33.6 facts. No public string hasher,
//! world stream selection, Java execution equivalence or native parity claim.

use crate::{positional_random::PositionalXoroshiro, xoroshiro::Xoroshiro128PlusPlus};

pub const MIN_OCTAVE_INDEX: i32 = -32;
pub const MAX_OCTAVE_INDEX: i32 = 31;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OctaveIndexError {
    pub index: i32,
}

/// An index in the complete finite domain reachable by the existing bounded
/// unadjusted plan. Its decimal label is ASCII and at most ten bytes long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OctaveIndex(i32);

impl OctaveIndex {
    pub fn new(index: i32) -> Result<Self, OctaveIndexError> {
        if !(MIN_OCTAVE_INDEX..=MAX_OCTAVE_INDEX).contains(&index) {
            return Err(OctaveIndexError { index });
        }
        Ok(Self(index))
    }

    pub const fn value(self) -> i32 {
        self.0
    }

    /// One standard MD5 digest of the generated UTF-8 label, split into two
    /// big-endian words. MD5's own little-endian32 output is a separate step.
    pub fn seed_words(self) -> [u64; 2] {
        words_from_digest(digest_one_block(self.padded_label()))
    }

    /// Hash independently on every call. Corresponding raw factory words are
    /// XORed before direct child construction; only that child normalizes zero.
    pub fn child(self, factory: &PositionalXoroshiro) -> Xoroshiro128PlusPlus {
        let [name_low, name_high] = self.seed_words();
        let [factory_low, factory_high] = factory.state();
        Xoroshiro128PlusPlus::from_state(name_low ^ factory_low, name_high ^ factory_high)
    }

    fn padded_label(self) -> [u8; 64] {
        let mut block = [0_u8; 64];
        block[..7].copy_from_slice(b"octave_");
        let mut length = 7;
        if self.0 < 0 {
            block[length] = b'-';
            length += 1;
        }
        // The private admitted index proves magnitude <=32 and each digit <=9.
        let magnitude = self.0.unsigned_abs() as u8;
        if magnitude >= 10 {
            block[length] = b'0' + magnitude / 10;
            length += 1;
        }
        block[length] = b'0' + magnitude % 10;
        length += 1;
        block[length] = 0x80;
        block[56..].copy_from_slice(&((length as u64) * 8).to_le_bytes());
        block
    }
}

fn words_from_digest(digest: [u8; 16]) -> [u64; 2] {
    let mut low = [0_u8; 8];
    let mut high = [0_u8; 8];
    low.copy_from_slice(&digest[..8]);
    high.copy_from_slice(&digest[8..]);
    [u64::from_be_bytes(low), u64::from_be_bytes(high)]
}

// Original fixed single-block implementation of RFC1321 sections3.1..3.5.
// The constants were derived from floor(2^32*abs(sin(i))), i=1..64, using the
// separately retained standard-library preparation, not an implementation body.
// Callers construct padded ASCII octave labels or <=55-byte resource keys.
pub(crate) fn digest_one_block(block: [u8; 64]) -> [u8; 16] {
    const INITIAL: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    const ROTATIONS: [[u32; 4]; 4] = [
        [7, 12, 17, 22],
        [5, 9, 14, 20],
        [4, 11, 16, 23],
        [6, 10, 15, 21],
    ];
    const SINE_WORDS: [u32; 64] = [
        0xd76a_a478,
        0xe8c7_b756,
        0x2420_70db,
        0xc1bd_ceee,
        0xf57c_0faf,
        0x4787_c62a,
        0xa830_4613,
        0xfd46_9501,
        0x6980_98d8,
        0x8b44_f7af,
        0xffff_5bb1,
        0x895c_d7be,
        0x6b90_1122,
        0xfd98_7193,
        0xa679_438e,
        0x49b4_0821,
        0xf61e_2562,
        0xc040_b340,
        0x265e_5a51,
        0xe9b6_c7aa,
        0xd62f_105d,
        0x0244_1453,
        0xd8a1_e681,
        0xe7d3_fbc8,
        0x21e1_cde6,
        0xc337_07d6,
        0xf4d5_0d87,
        0x455a_14ed,
        0xa9e3_e905,
        0xfcef_a3f8,
        0x676f_02d9,
        0x8d2a_4c8a,
        0xfffa_3942,
        0x8771_f681,
        0x6d9d_6122,
        0xfde5_380c,
        0xa4be_ea44,
        0x4bde_cfa9,
        0xf6bb_4b60,
        0xbebf_bc70,
        0x289b_7ec6,
        0xeaa1_27fa,
        0xd4ef_3085,
        0x0488_1d05,
        0xd9d4_d039,
        0xe6db_99e5,
        0x1fa2_7cf8,
        0xc4ac_5665,
        0xf429_2244,
        0x432a_ff97,
        0xab94_23a7,
        0xfc93_a039,
        0x655b_59c3,
        0x8f0c_cc92,
        0xffef_f47d,
        0x8584_5dd1,
        0x6fa8_7e4f,
        0xfe2c_e6e0,
        0xa301_4314,
        0x4e08_11a1,
        0xf753_7e82,
        0xbd3a_f235,
        0x2ad7_d2bb,
        0xeb86_d391,
    ];
    let message: [u32; 16] = std::array::from_fn(|slot| {
        let offset = slot * 4;
        u32::from_le_bytes([
            block[offset],
            block[offset + 1],
            block[offset + 2],
            block[offset + 3],
        ])
    });
    let mut registers = INITIAL;
    for (round, rotations) in ROTATIONS.iter().enumerate() {
        for step in 0..16 {
            let [a, b, c, d] = registers;
            let (selection, word) = match round {
                0 => ((b & c) | (!b & d), step),
                1 => ((b & d) | (c & !d), (5 * step + 1) % 16),
                2 => (b ^ c ^ d, (3 * step + 5) % 16),
                _ => (c ^ (b | !d), (7 * step) % 16),
            };
            let mixed = a
                .wrapping_add(selection)
                .wrapping_add(message[word])
                .wrapping_add(SINE_WORDS[round * 16 + step]);
            registers = [
                d,
                b.wrapping_add(mixed.rotate_left(rotations[step % 4])),
                b,
                c,
            ];
        }
    }
    let mut digest = [0_u8; 16];
    for (slot, (&result, &initial)) in registers.iter().zip(&INITIAL).enumerate() {
        digest[slot * 4..slot * 4 + 4].copy_from_slice(&result.wrapping_add(initial).to_le_bytes());
    }
    digest
}

#[cfg(test)]
mod tests {
    use super::{OctaveIndex, digest_one_block, words_from_digest};

    #[test]
    fn standard_short_md5_vectors_use_independent_literal_digests() {
        let cases: [(&[u8], &str); 5] = [
            (b"", "d41d8cd98f00b204e9800998ecf8427e"),
            (b"a", "0cc175b9c0f1b6a831c399e269772661"),
            (b"abc", "900150983cd24fb0d6963f7d28e17f72"),
            (b"message digest", "f96b697d7cb7938d525a2f31aaf161d0"),
            (
                b"abcdefghijklmnopqrstuvwxyz",
                "c3fcd3d76192e4007dfb496cca67e13b",
            ),
        ];
        for (input, expected) in cases {
            let mut block = [0_u8; 64];
            block[..input.len()].copy_from_slice(input);
            block[input.len()] = 0x80;
            block[56..].copy_from_slice(&((input.len() as u64) * 8).to_le_bytes());
            let mut actual = String::with_capacity(32);
            const HEX: &[u8; 16] = b"0123456789abcdef";
            for byte in digest_one_block(block) {
                actual.push(char::from(HEX[usize::from(byte >> 4)]));
                actual.push(char::from(HEX[usize::from(byte & 15)]));
            }
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn digest_halves_are_big_endian_with_high_bits_preserved() {
        let digest = [
            0x80, 1, 2, 3, 4, 5, 6, 0xff, 0xfe, 9, 10, 11, 12, 13, 14, 15,
        ];
        assert_eq!(
            words_from_digest(digest),
            [0x8001_0203_0405_06ff, 0xfe09_0a0b_0c0d_0e0f]
        );
        assert_eq!(words_from_digest([0xff; 16]), [u64::MAX; 2]);
    }

    #[test]
    fn bounded_labels_have_exact_ascii_and_bit_length() -> Result<(), String> {
        for (index, label) in [
            (-32, "octave_-32"),
            (-1, "octave_-1"),
            (0, "octave_0"),
            (31, "octave_31"),
        ] {
            let admitted = OctaveIndex::new(index).map_err(|error| format!("{error:?}"))?;
            let block = admitted.padded_label();
            assert_eq!(&block[..label.len()], label.as_bytes());
            assert_eq!(block[label.len()], 0x80);
            assert!(block[label.len() + 1..56].iter().all(|&byte| byte == 0));
            assert_eq!(&block[56..], &((label.len() as u64) * 8).to_le_bytes());
        }
        Ok(())
    }
}
