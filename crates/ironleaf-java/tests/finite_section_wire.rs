//! Original finite metadata fixtures; numbers are not native registry facts.
use ironleaf_java::section_wire::*;
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn limits() -> SectionLimits {
    SectionLimits {
        maximum_bytes: 8192,
        maximum_cells: 4160,
        maximum_comparisons: MAXIMUM_FINITE_COMPARISONS,
    }
}
#[test]
fn literal_singletons_use_declared_air_identity_and_keep_legacy_strict() -> Result<(), String> {
    let catalogue = FiniteBlockCatalogue::new(73, &[73, 81, 99]).map_err(show)?;
    let encoded = encode_section_with_catalogue(
        SectionInput {
            blocks: &[73; 4096],
            biomes: &[6; 64],
        },
        &catalogue,
        limits(),
    )
    .map_err(show)?;
    assert_eq!(encoded, [0, 0, 0, 0, 0, 73, 0, 6]);
    let decoded = decode_section_with_catalogue(&encoded, &catalogue, limits()).map_err(show)?;
    assert_eq!(decoded.nonair_count, 0);
    assert_eq!(decoded.blocks, [73; 4096]);
    assert!(decode_section(&encoded, limits()).is_err());
    assert!(
        encode_section_with_fill_id(
            SectionInput {
                blocks: &[81; 4096],
                biomes: &[6; 64]
            },
            81,
            limits()
        )
        .is_err()
    );
    Ok(())
}
#[test]
fn fourteen_states_have_literal_nibbles_exact_counts_and_new_byte_work_bounds() -> Result<(), String>
{
    let ids: [i32; 14] = core::array::from_fn(|i| 268435456 + i as i32);
    let catalogue = FiniteBlockCatalogue::new(ids[0], &ids).map_err(show)?;
    let blocks = core::array::from_fn(|i| ids[i % 14]);
    let biomes = core::array::from_fn(|i| 268435456 + (i % 8) as i32);
    let encoded = encode_section_with_catalogue(
        SectionInput {
            blocks: &blocks,
            biomes: &biomes,
        },
        &catalogue,
        limits(),
    )
    .map_err(show)?;
    assert_eq!(encoded.len(), 2198);
    assert_eq!(MAXIMUM_FINITE_STATES, 256);
    assert_eq!(MAXIMUM_FINITE_SECTION_BYTES, 5456);
    assert_eq!(&encoded[..6], &[0x0e, 0xdb, 0, 0, 4, 14]); // 4096 cells less293 air cells.
    assert_eq!(&encoded[76..84], &0x10dcba9876543210u64.to_be_bytes());
    assert_eq!(catalogue.comparison_ceiling(), 238_656);
    let decoded = decode_section_with_catalogue(&encoded, &catalogue, limits()).map_err(show)?;
    assert_eq!(decoded.blocks, blocks);
    assert_eq!(decoded.biomes, biomes);
    assert_eq!(decoded.nonair_count, 3803);
    assert_eq!(decoded.fluid_count, 0);
    let mut short = limits();
    short.maximum_bytes = 2197;
    assert!(
        encode_section_with_catalogue(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes
            },
            &catalogue,
            short
        )
        .is_err()
    );
    short = limits();
    short.maximum_comparisons = catalogue.comparison_ceiling() - 1;
    assert!(decode_section_with_catalogue(&encoded, &catalogue, short).is_err());
    Ok(())
}
#[test]
fn malformed_truncated_unused_palette_and_incomplete_catalogues_refuse() -> Result<(), String> {
    let c = FiniteBlockCatalogue::new(0, &[0, 7, 9]).map_err(show)?;
    let mut blocks = [0; 4096];
    blocks[1] = 7;
    blocks[2] = 9;
    let good = encode_section_with_catalogue(
        SectionInput {
            blocks: &blocks,
            biomes: &[0; 64],
        },
        &c,
        limits(),
    )
    .map_err(show)?;
    for end in 0..good.len() {
        assert!(decode_section_with_catalogue(&good[..end], &c, limits()).is_err());
    }
    let mut bad = good.clone();
    bad.push(0);
    assert!(decode_section_with_catalogue(&bad, &c, limits()).is_err());
    let mut bad = good;
    bad[3] = 1;
    assert!(decode_section_with_catalogue(&bad, &c, limits()).is_err());
    let mut unused = vec![0, 0, 0, 0, 4, 2, 0, 7];
    unused.extend_from_slice(&[0; 2048]);
    unused.extend_from_slice(&[0, 0]);
    assert!(matches!(
        decode_section_with_catalogue(&unused, &c, limits()),
        Err(SectionError::NonCanonical)
    ));
    for (air, ids) in [
        (0, vec![]),
        (0, vec![0, 0]),
        (0, vec![7]),
        (0, vec![0, -1]),
        (0, (0..257).collect()),
    ] {
        assert!(FiniteBlockCatalogue::new(air, &ids).is_err());
    }
    assert!(
        encode_section_with_catalogue(
            SectionInput {
                blocks: &[8; 4096],
                biomes: &[0; 64]
            },
            &c,
            limits()
        )
        .is_err()
    );
    let ids: [i32; 14] = core::array::from_fn(|i| i as i32);
    let c = FiniteBlockCatalogue::new(0, &ids).map_err(show)?;
    let blocks = core::array::from_fn(|i| (i % 14) as i32);
    let biomes = core::array::from_fn(|i| (i % 8) as i32);
    let mut padding = encode_section_with_catalogue(
        SectionInput {
            blocks: &blocks,
            biomes: &biomes,
        },
        &c,
        limits(),
    )
    .map_err(show)?;
    let index = padding.len() - 8;
    padding[index] |= 0x80;
    assert!(decode_section_with_catalogue(&padding, &c, limits()).is_err());
    Ok(())
}

#[test]
fn sixty_four_states_use_six_bit_packing_within_maximum_bytes() -> Result<(), String> {
    let ids: [i32; 64] = core::array::from_fn(|i| 268_435_456 + i as i32);
    let catalogue = FiniteBlockCatalogue::new(ids[0], &ids).map_err(show)?;
    let blocks = core::array::from_fn(|i| ids[i % 64]);
    let biomes = core::array::from_fn(|i| 268_435_456 + (i % 8) as i32);
    let encoded = encode_section_with_catalogue(
        SectionInput {
            blocks: &blocks,
            biomes: &biomes,
        },
        &catalogue,
        limits(),
    )
    .map_err(show)?;
    assert!(encoded.len() <= MAXIMUM_FINITE_SECTION_BYTES);
    assert!(encoded.len() <= MAXIMUM_BYTES);
    assert_eq!(encoded[4], 6);
    assert_eq!(encoded[5], 64);
    let decoded = decode_section_with_catalogue(&encoded, &catalogue, limits()).map_err(show)?;
    assert_eq!(decoded.blocks, blocks);
    assert_eq!(decoded.biomes, biomes);
    assert_eq!(decoded.nonair_count, 4032);
    assert_eq!(decoded.fluid_count, 0);

    // Verify >64 distinct states (Wave 2: 75+ states) encode with 7-bit packing cleanly.
    let ids75: [i32; 75] = core::array::from_fn(|i| 1000 + i as i32);
    let cat75 = FiniteBlockCatalogue::new(ids75[0], &ids75).map_err(show)?;
    let blocks75 = core::array::from_fn(|i| ids75[i % 75]);
    let enc75 = encode_section_with_catalogue(
        SectionInput {
            blocks: &blocks75,
            biomes: &biomes,
        },
        &cat75,
        limits(),
    )
    .map_err(show)?;
    assert!(enc75.len() <= MAXIMUM_FINITE_SECTION_BYTES);
    assert_eq!(enc75[4], 7);
    assert_eq!(enc75[5], 75);
    let dec75 = decode_section_with_catalogue(&enc75, &cat75, limits()).map_err(show)?;
    assert_eq!(dec75.blocks, blocks75);
    Ok(())
}

#[test]
fn fluid_catalogue_tracks_fluid_count_and_rejects_invalid_headers() -> Result<(), String> {
    let base = FiniteBlockCatalogue::new(0, &[0, 1, 89]).map_err(show)?;
    assert_eq!(base.fluid_id(), None);
    assert!(base.with_fluid_id(-1).is_err());
    assert!(base.with_fluid_id(0).is_err());
    assert!(base.with_fluid_id(99).is_err());

    let catalogue = base.with_fluid_id(89).map_err(show)?;
    assert_eq!(catalogue.fluid_id(), Some(89));
    let mut blocks = [0_i32; 4096];
    blocks[..120].fill(89);
    blocks[120..200].fill(1);
    let encoded = encode_section_with_catalogue(
        SectionInput {
            blocks: &blocks,
            biomes: &[0; 64],
        },
        &catalogue,
        limits(),
    )
    .map_err(show)?;
    let decoded = decode_section_with_catalogue(&encoded, &catalogue, limits()).map_err(show)?;
    assert_eq!(decoded.nonair_count, 200);
    assert_eq!(decoded.fluid_count, 120);
    assert!(matches!(
        decode_section_with_catalogue(&encoded, &base, limits()),
        Err(SectionError::Count)
    ));
    let mut tampered = encoded;
    tampered[2..4].copy_from_slice(&121_i16.to_be_bytes());
    assert!(matches!(
        decode_section_with_catalogue(&tampered, &catalogue, limits()),
        Err(SectionError::Count)
    ));
    Ok(())
}

#[test]
fn extra_fluid_ids_count_waterlogged_flora_and_reject_invalid_extras() -> Result<(), String> {
    let base = FiniteBlockCatalogue::new(0, &[0, 1, 89, 105, 2370, 18419, 18445])
        .map_err(show)?
        .with_fluid_id(89)
        .map_err(show)?
        .with_secondary_fluid_id(105)
        .map_err(show)?;
    assert!(matches!(
        base.with_extra_fluid_id(-1),
        Err(SectionError::NegativeId)
    ));
    assert!(matches!(
        base.with_extra_fluid_id(0),
        Err(SectionError::UnsupportedBlock)
    ));
    assert!(matches!(
        base.with_extra_fluid_id(999),
        Err(SectionError::UnsupportedBlock)
    ));
    assert!(matches!(
        base.with_extra_fluid_id(89),
        Err(SectionError::DuplicateId)
    ));

    let cat = base
        .with_extra_fluid_id(2370)
        .map_err(show)?
        .with_extra_fluid_id(18419)
        .map_err(show)?
        .with_extra_fluid_id(18445)
        .map_err(show)?;
    assert!(cat.has_any_fluid());
    assert!(cat.is_fluid(2370));
    assert!(cat.is_fluid(18419));
    assert!(cat.is_fluid(18445));

    // Fill 8 extra-fluid capacity cleanly and reject the 9th.
    let extra_ids: [i32; 11] = [0, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19];
    let mut full = FiniteBlockCatalogue::new(0, &extra_ids).map_err(show)?;
    for id in 10..=17 {
        full = full.with_extra_fluid_id(id).map_err(show)?;
    }
    assert!(matches!(
        full.with_extra_fluid_id(18),
        Err(SectionError::PaletteLimit)
    ));

    let mut blocks = [0_i32; 4096];
    blocks[..50].fill(89);
    blocks[50..80].fill(2370);
    blocks[80..100].fill(18419);
    blocks[100..115].fill(18445);
    blocks[115..140].fill(1);
    let encoded = encode_section_with_catalogue(
        SectionInput {
            blocks: &blocks,
            biomes: &[0; 64],
        },
        &cat,
        limits(),
    )
    .map_err(show)?;
    let decoded = decode_section_with_catalogue(&encoded, &cat, limits()).map_err(show)?;
    assert_eq!(decoded.nonair_count, 140);
    assert_eq!(decoded.fluid_count, 115);
    Ok(())
}
