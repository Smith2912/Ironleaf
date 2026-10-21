//! Original finite metadata fixtures; numbers are not native registry facts.
use ironleaf_java::section_wire::*;
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn limits() -> SectionLimits {
    SectionLimits {
        maximum_bytes: 8192,
        maximum_cells: 4160,
        maximum_comparisons: MAXIMUM_COMPARISONS,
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
    assert_eq!(MAXIMUM_FINITE_SECTION_BYTES, 2198);
    assert_eq!(&encoded[..6], &[0x0e, 0xdb, 0, 0, 4, 14]); // 4096 cells less293 air cells.
    assert_eq!(&encoded[76..84], &0x10dcba9876543210u64.to_be_bytes());
    assert_eq!(catalogue.comparison_ceiling(), 173316);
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
    short.maximum_comparisons = 173315;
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
        (0, (0..15).collect()),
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
