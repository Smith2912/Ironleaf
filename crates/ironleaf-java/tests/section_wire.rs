//! Original finite vectors from relayed layouts; arbitrary IDs below are fictional.
use ironleaf_java::section_wire::*;
use ironleaf_wire::{WireError, primitive::encode_varint};
fn limits() -> SectionLimits {
    SectionLimits {
        maximum_bytes: MAXIMUM_BYTES,
        maximum_cells: MAXIMUM_CELLS,
        maximum_comparisons: MAXIMUM_COMPARISONS,
    }
}
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn varint(value: i32) -> Vec<u8> {
    let (bytes, len) = encode_varint(value);
    bytes[..len].to_vec()
}

#[test]
fn explicit_cobblestone_profile_has_literal_counts_and_keeps_legacy_stone_strict()
-> Result<(), String> {
    let blocks = [14; BLOCK_CELLS];
    let biomes = [0; BIOME_CELLS];
    let literal = [0x10, 0, 0, 0, 0, 14, 0, 0];
    assert_eq!(
        encode_section_with_fill_id(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes
            },
            14,
            limits()
        )
        .map_err(show)?,
        literal
    );
    let decoded = decode_section_with_fill_id(&literal, 14, limits()).map_err(show)?;
    assert_eq!(decoded.blocks, blocks);
    assert_eq!((decoded.nonair_count, decoded.fluid_count), (4096, 0));
    assert_eq!(
        decode_section(&literal, limits()).err(),
        Some(SectionError::UnsupportedBlock)
    );
    assert_eq!(
        encode_section(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes
            },
            limits()
        )
        .err(),
        Some(SectionError::UnsupportedBlock)
    );
    for fill in [-1, 0, 2, 13, 15, i32::MAX] {
        assert_eq!(
            decode_section_with_fill_id(&literal, fill, limits()).err(),
            Some(SectionError::UnsupportedBlock)
        );
        assert_eq!(
            encode_section_with_fill_id(
                SectionInput {
                    blocks: &blocks,
                    biomes: &biomes
                },
                fill,
                limits()
            )
            .err(),
            Some(SectionError::UnsupportedBlock)
        );
    }
    for end in 0..literal.len() {
        assert!(decode_section_with_fill_id(&literal[..end], 14, limits()).is_err());
    }
    let mut wrong_count = literal;
    wrong_count[0] = 0;
    assert_eq!(
        decode_section_with_fill_id(&wrong_count, 14, limits()).err(),
        Some(SectionError::Count)
    );
    let mut mixed = blocks;
    mixed[0] = 1;
    assert_eq!(
        encode_section_with_fill_id(
            SectionInput {
                blocks: &mixed,
                biomes: &biomes
            },
            14,
            limits()
        )
        .err(),
        Some(SectionError::UnsupportedBlock)
    );
    let mut air_and_cobble = [0; BLOCK_CELLS];
    air_and_cobble[0] = 14;
    air_and_cobble[4095] = 14;
    let bytes = encode_section_with_fill_id(
        SectionInput {
            blocks: &air_and_cobble,
            biomes: &biomes,
        },
        14,
        limits(),
    )
    .map_err(show)?;
    assert_eq!(&bytes[..8], &[0, 2, 0, 0, 4, 2, 14, 0]);
    assert_eq!(
        decode_section_with_fill_id(&bytes, 14, limits())
            .map_err(show)?
            .blocks,
        air_and_cobble
    );
    Ok(())
}

#[test]
fn exact_air_stone_sections_and_mixed_counts_have_no_word_count_field() -> Result<(), String> {
    let biomes = [0; BIOME_CELLS]; // Fictional caller-supplied biome, no stock ID claim.
    for (blocks, literal, count) in [
        ([0; BLOCK_CELLS], [0, 0, 0, 0, 0, 0, 0, 0], 0),
        ([1; BLOCK_CELLS], [0x10, 0, 0, 0, 0, 1, 0, 0], 4096),
    ] {
        let bytes = encode_section(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes,
            },
            limits(),
        )
        .map_err(show)?;
        assert_eq!(bytes, literal);
        let result = decode_section(&literal, limits()).map_err(show)?;
        assert_eq!(result.blocks, blocks);
        assert_eq!(result.biomes, biomes);
        assert_eq!(result.nonair_count, count);
        assert_eq!(result.fluid_count, 0);
        for end in 0..literal.len() {
            assert_eq!(
                decode_section(&literal[..end], limits()).err(),
                Some(SectionError::Wire(WireError::Incomplete))
            );
        }
        let mut extra = literal.to_vec();
        extra.push(0);
        assert_eq!(
            decode_section(&extra, limits()).err(),
            Some(SectionError::TrailingPayload)
        );
    }
    let mut blocks = [0; BLOCK_CELLS];
    blocks[0] = 1;
    blocks[4095] = 1;
    let raw = encode_section(
        SectionInput {
            blocks: &blocks,
            biomes: &biomes,
        },
        limits(),
    )
    .map_err(show)?;
    assert_eq!(&raw[..8], &[0, 2, 0, 0, 4, 2, 1, 0]); // First-occurrence palette: stone, air.
    assert_eq!(decode_section(&raw, limits()).map_err(show)?.blocks, blocks);
    Ok(())
}

#[test]
fn indirect_blocks_pin_four_and_five_bit_non_crossing_word_lanes() -> Result<(), String> {
    let mut blocks = [100; BLOCK_CELLS];
    for (index, cell) in blocks.iter_mut().take(16).enumerate() {
        *cell = 100 + index as i32;
    }
    let raw = encode_block_palette(&blocks, limits()).map_err(show)?;
    assert_eq!(&raw[..2], &[4, 16]);
    assert_eq!(raw.len(), 18 + 256 * 8);
    assert_eq!(&raw[18..26], &0xfedc_ba98_7654_3210_u64.to_be_bytes());
    assert_eq!(decode_block_palette(&raw, limits()).map_err(show)?, blocks);
    blocks[16] = 116;
    let raw = encode_block_palette(&blocks, limits()).map_err(show)?;
    assert_eq!(&raw[..2], &[5, 17]);
    assert_eq!(raw.len(), 19 + 342 * 8);
    let mut expected = 0_u64;
    for index in 0..12 {
        expected |= (index as u64) << (index * 5);
    }
    assert_eq!(&raw[19..27], &expected.to_be_bytes());
    let next = 12_u64 | (13 << 5) | (14 << 10) | (15 << 15) | (16 << 20);
    assert_eq!(&raw[27..35], &next.to_be_bytes());
    assert_eq!((expected >> 55) & 31, 11);
    assert_eq!(expected >> 60, 0);
    assert_eq!(decode_block_palette(&raw, limits()).map_err(show)?, blocks);
    Ok(())
}

#[test]
fn biome_two_three_bits_and_singleton_max_ids_preserve_exact_cells() -> Result<(), String> {
    let mut biomes = [10; BIOME_CELLS];
    for (index, cell) in biomes.iter_mut().take(4).enumerate() {
        *cell = 10 + index as i32;
    }
    let raw = encode_biome_palette(&biomes, limits()).map_err(show)?;
    assert_eq!(&raw[..6], &[2, 4, 10, 11, 12, 13]);
    assert_eq!(raw.len(), 6 + 2 * 8);
    assert_eq!(&raw[6..14], &0xe4_u64.to_be_bytes());
    assert_eq!(decode_biome_palette(&raw, limits()).map_err(show)?, biomes);
    biomes[4] = 14;
    let raw = encode_biome_palette(&biomes, limits()).map_err(show)?;
    assert_eq!(&raw[..7], &[3, 5, 10, 11, 12, 13, 14]);
    assert_eq!(raw.len(), 7 + 4 * 8);
    assert_eq!(
        &raw[7..15],
        &(1_u64 << 3 | 2 << 6 | 3 << 9 | 4 << 12).to_be_bytes()
    );
    assert_eq!(decode_biome_palette(&raw, limits()).map_err(show)?, biomes);
    let literal = [0, 0xff, 0xff, 0xff, 0xff, 7];
    assert_eq!(
        encode_block_palette(&[i32::MAX; BLOCK_CELLS], limits()).map_err(show)?,
        literal
    );
    assert_eq!(
        encode_biome_palette(&[i32::MAX; BIOME_CELLS], limits()).map_err(show)?,
        literal
    );
    assert_eq!(
        decode_biome_palette(&literal, limits()).map_err(show)?,
        [i32::MAX; BIOME_CELLS]
    );
    Ok(())
}

#[test]
fn malformed_descriptors_indices_padding_and_counts_are_refused() -> Result<(), String> {
    for bits in [1, 2, 3, 9, 16, 255] {
        assert_eq!(
            decode_block_palette(&[bits], limits()).err(),
            Some(SectionError::UnsupportedBits)
        );
    }
    for bits in [4, 5, 8, 16, 255] {
        assert_eq!(
            decode_biome_palette(&[bits], limits()).err(),
            Some(SectionError::UnsupportedBits)
        );
    }
    for (bytes, error) in [
        (&[0, 0x80, 0][..], SectionError::NonCanonical),
        (&[4, 0][..], SectionError::PaletteLimit),
        (&[4, 17][..], SectionError::PaletteLimit),
        (&[4, 2, 0, 0][..], SectionError::DuplicateId),
    ] {
        assert_eq!(decode_block_palette(bytes, limits()).err(), Some(error));
    }
    let mut negative = vec![0];
    negative.extend_from_slice(&varint(-1));
    assert_eq!(
        decode_block_palette(&negative, limits()).err(),
        Some(SectionError::NegativeId)
    );
    let mut cells = [0; BLOCK_CELLS];
    for (index, cell) in cells.iter_mut().take(17).enumerate() {
        *cell = index as i32;
    }
    let raw = encode_block_palette(&cells, limits()).map_err(show)?;
    let mut high = raw.clone();
    high[19] |= 0x80; // Unused high bits in a full 5-bit word.
    assert_eq!(
        decode_block_palette(&high, limits()).err(),
        Some(SectionError::Padding)
    );
    let mut bad = raw.clone();
    bad[26] = (bad[26] & !31) | 31;
    assert_eq!(
        decode_block_palette(&bad, limits()).err(),
        Some(SectionError::PaletteIndex)
    );
    let mut last = raw.clone();
    let offset = last.len() - 8; // Last word has four cells; bit20 is unused.
    last[offset..].copy_from_slice(&(1_u64 << 20).to_be_bytes());
    assert_eq!(
        decode_block_palette(&last, limits()).err(),
        Some(SectionError::Padding)
    );
    for end in [0, 1, 2, 18, 19, raw.len() - 1] {
        assert!(decode_block_palette(&raw[..end], limits()).is_err());
    }
    let mut trailing = raw.clone();
    trailing.push(0);
    assert_eq!(
        decode_block_palette(&trailing, limits()).err(),
        Some(SectionError::TrailingPayload)
    );
    for (literal, error) in [
        ([0, 1, 0, 0, 0, 0, 0, 0], SectionError::Count),
        ([0, 0, 0, 1, 0, 0, 0, 0], SectionError::Count),
        ([0xff, 0xff, 0, 0, 0, 0, 0, 0], SectionError::Count),
        ([0, 0, 0, 0, 0, 2, 0, 0], SectionError::UnsupportedBlock),
    ] {
        assert_eq!(decode_section(&literal, limits()).err(), Some(error));
    }
    Ok(())
}

#[test]
fn palette_capacity_and_independent_resource_limits_refuse_without_partial_output()
-> Result<(), String> {
    let mut blocks = [0; BLOCK_CELLS];
    for (index, cell) in blocks.iter_mut().take(256).enumerate() {
        *cell = index as i32;
    }
    let raw = encode_block_palette(&blocks, limits()).map_err(show)?;
    assert_eq!(raw[0], 8);
    assert_eq!(decode_block_palette(&raw, limits()).map_err(show)?, blocks);
    blocks[256] = 256;
    assert_eq!(
        encode_block_palette(&blocks, limits()).err(),
        Some(SectionError::PaletteLimit)
    );
    let mut biomes = [0; BIOME_CELLS];
    for (index, cell) in biomes.iter_mut().take(8).enumerate() {
        *cell = index as i32;
    }
    assert_eq!(encode_biome_palette(&biomes, limits()).map_err(show)?[0], 3);
    biomes[8] = 8;
    assert_eq!(
        encode_biome_palette(&biomes, limits()).err(),
        Some(SectionError::PaletteLimit)
    );
    blocks[0] = -1;
    assert_eq!(
        encode_block_palette(&blocks, limits()).err(),
        Some(SectionError::NegativeId)
    );
    let blocks = [1; BLOCK_CELLS];
    let biomes = [0; BIOME_CELLS];
    let exact = SectionLimits {
        maximum_bytes: 8,
        ..limits()
    };
    assert_eq!(
        encode_section(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes
            },
            exact
        )
        .map_err(show)?
        .len(),
        8
    );
    assert!(decode_section(&[0x10, 0, 0, 0, 0, 1, 0, 0], exact).is_ok());
    for (policy, error) in [
        (
            SectionLimits {
                maximum_bytes: 7,
                ..limits()
            },
            SectionError::ByteLimit,
        ),
        (
            SectionLimits {
                maximum_cells: MAXIMUM_CELLS - 1,
                ..limits()
            },
            SectionError::CellLimit,
        ),
        (
            SectionLimits {
                maximum_comparisons: MAXIMUM_COMPARISONS - 1,
                ..limits()
            },
            SectionError::ComparisonLimit,
        ),
        (
            SectionLimits {
                maximum_bytes: MAXIMUM_BYTES + 1,
                ..limits()
            },
            SectionError::InvalidLimits,
        ),
        (
            SectionLimits {
                maximum_cells: MAXIMUM_CELLS + 1,
                ..limits()
            },
            SectionError::InvalidLimits,
        ),
        (
            SectionLimits {
                maximum_comparisons: MAXIMUM_COMPARISONS + 1,
                ..limits()
            },
            SectionError::InvalidLimits,
        ),
    ] {
        assert_eq!(
            encode_section(
                SectionInput {
                    blocks: &blocks,
                    biomes: &biomes
                },
                policy
            )
            .err(),
            Some(error)
        );
        assert_eq!(
            decode_section(&[0x10, 0, 0, 0, 0, 1, 0, 0], policy).err(),
            Some(error)
        );
    }
    assert_eq!(
        encode_section(
            SectionInput {
                blocks: &[2; BLOCK_CELLS],
                biomes: &biomes
            },
            limits()
        )
        .err(),
        Some(SectionError::UnsupportedBlock)
    );
    Ok(())
}
