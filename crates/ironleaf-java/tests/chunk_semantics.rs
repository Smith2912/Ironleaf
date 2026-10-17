//! Original finite normalized heightmap and candidate light fixtures, no client.
use ironleaf_java::chunk_semantics::*;
use ironleaf_wire::primitive::encode_varint;

fn show(error: SemanticError) -> String {
    format!("{error:?}")
}
fn geometry() -> Result<ChunkGeometry, String> {
    ChunkGeometry::new(-64, 384).map_err(show)
}
fn limits() -> SemanticLimits {
    SemanticLimits {
        maximum_bytes: MAXIMUM_SEMANTIC_BYTES,
    }
}
fn int(output: &mut Vec<u8>, value: i32) {
    let (bytes, count) = encode_varint(value);
    output.extend_from_slice(&bytes[..count]);
}

#[test]
fn aligned_geometry_and_normalized_height_values_have_finite_bounds() -> Result<(), String> {
    let standard = geometry()?;
    assert_eq!(
        (
            standard.min_y(),
            standard.height(),
            standard.sections(),
            standard.light_layers(),
            standard.height_bits()
        ),
        (-64, 384, 24, 26, 9)
    );
    for height in (16..=384).step_by(16) {
        let geo = ChunkGeometry::new(-64, height).map_err(show)?;
        let mut values = [0; 256];
        for (index, value) in values.iter_mut().enumerate() {
            *value = (index as u16) % (height + 1);
        }
        values[255] = height;
        for kind in [1, 4, 5] {
            let map = pack_heightmap(kind, &values, geo).map_err(show)?;
            assert_eq!(map.kind(), kind);
            assert_eq!(map.values(geo).map_err(show)?, values);
            assert!(map.words().len() <= 37);
        }
    }
    for (y, height) in [
        (-63, 384),
        (0, 0),
        (0, 15),
        (0, 17),
        (0, 400),
        (i32::MAX - 15, 16),
    ] {
        assert_eq!(ChunkGeometry::new(y, height), Err(SemanticError::Geometry));
    }
    assert!(ChunkGeometry::new(i32::MIN, 16).is_ok());
    let mut values = [0; 256];
    values[8] = 385;
    assert_eq!(
        pack_heightmap(1, &values, standard),
        Err(SemanticError::HeightValue)
    );
    for kind in [-1, 0, 2, 3, 6, i32::MAX] {
        assert_eq!(
            pack_heightmap(kind, &[0; 256], standard),
            Err(SemanticError::HeightmapKind)
        );
    }
    Ok(())
}

#[test]
fn heightmap_low_lanes_word_boundaries_and_complete_map_literals() -> Result<(), String> {
    let geo = geometry()?;
    let mut values = [0; 256];
    values[0] = 1;
    values[1] = 2;
    values[6] = 384;
    values[7] = 3;
    values[255] = 384;
    let map = pack_heightmap(1, &values, geo).map_err(show)?;
    assert_eq!(map.words().len(), 37);
    assert_eq!(map.words()[0], 1 | (2 << 9) | (384_u64 << 54));
    assert_eq!(map.words()[1], 3);
    assert_eq!(map.words()[36], 384_u64 << 27);
    let encoded = encode_heightmaps(&[map], geo, limits()).map_err(show)?;
    let mut literal = vec![1, 1, 37];
    for word in map.words() {
        literal.extend_from_slice(&word.to_be_bytes());
    }
    assert_eq!(encoded, literal);
    let decoded = decode_heightmaps(&literal, geo, limits()).map_err(show)?;
    assert_eq!(decoded.maps(), &[map]);
    assert_eq!(decoded.maps()[0].values(geo).map_err(show)?, values);
    let maps = [
        pack_heightmap(1, &values, geo).map_err(show)?,
        pack_heightmap(4, &values, geo).map_err(show)?,
        pack_heightmap(5, &values, geo).map_err(show)?,
    ];
    let bytes = encode_heightmaps(&maps, geo, limits()).map_err(show)?;
    assert_eq!(
        decode_heightmaps(&bytes, geo, limits())
            .map_err(show)?
            .maps(),
        &maps
    );
    assert_eq!(encode_heightmaps(&[], geo, limits()).map_err(show)?, [0]);
    assert!(
        decode_heightmaps(&[0], geo, limits())
            .map_err(show)?
            .maps()
            .is_empty()
    );
    assert_eq!(
        encode_heightmaps(&[map, map], geo, limits()),
        Err(SemanticError::DuplicateKind)
    );
    assert_eq!(
        encode_heightmaps(&[map; 4], geo, limits()),
        Err(SemanticError::HeightmapCount)
    );
    assert_eq!(
        map.values(ChunkGeometry::new(0, 16).map_err(show)?),
        Err(SemanticError::WordCount)
    );
    Ok(())
}

#[test]
fn heightmap_raw_counts_padding_ranges_canonicality_and_exact_caps() -> Result<(), String> {
    let geo = geometry()?;
    let map = pack_heightmap(1, &[0; 256], geo).map_err(show)?;
    let bytes = encode_heightmaps(&[map], geo, limits()).map_err(show)?;
    let exact = SemanticLimits {
        maximum_bytes: bytes.len(),
    };
    assert_eq!(encode_heightmaps(&[map], geo, exact).map_err(show)?, bytes);
    assert!(decode_heightmaps(&bytes, geo, exact).is_ok());
    assert_eq!(
        encode_heightmaps(
            &[map],
            geo,
            SemanticLimits {
                maximum_bytes: bytes.len() - 1
            }
        ),
        Err(SemanticError::ByteLimit)
    );
    assert!(matches!(
        decode_heightmaps(
            &bytes,
            geo,
            SemanticLimits {
                maximum_bytes: bytes.len() - 1
            }
        ),
        Err(SemanticError::ByteLimit)
    ));
    for end in 0..bytes.len() {
        assert!(decode_heightmaps(&bytes[..end], geo, limits()).is_err());
    }
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(matches!(
        decode_heightmaps(&trailing, geo, limits()),
        Err(SemanticError::TrailingPayload)
    ));
    for field in 0..3 {
        let mut raw = bytes.clone();
        raw[field] |= 0x80;
        raw.insert(field + 1, 0);
        assert!(matches!(
            decode_heightmaps(&raw, geo, limits()),
            Err(SemanticError::NonCanonical)
        ));
    }
    let mut raw = bytes.clone();
    raw[2] = 36;
    assert!(matches!(
        decode_heightmaps(&raw, geo, limits()),
        Err(SemanticError::WordCount)
    ));
    let mut raw = bytes.clone();
    raw[3] = 0x80;
    assert!(matches!(
        decode_heightmaps(&raw, geo, limits()),
        Err(SemanticError::Padding)
    ));
    let mut raw = bytes.clone();
    raw[10] = 0x81;
    raw[9] = 1; // First 9-bit value385.
    assert!(matches!(
        decode_heightmaps(&raw, geo, limits()),
        Err(SemanticError::HeightValue)
    ));
    let mut raw = bytes.clone();
    let last = raw.len() - 8;
    raw[last] = 1; // Last word has only4 used lanes.
    assert!(matches!(
        decode_heightmaps(&raw, geo, limits()),
        Err(SemanticError::Padding)
    ));
    let mut raw = bytes.clone();
    raw[0] = 2;
    raw.extend_from_slice(&bytes[1..]);
    assert!(matches!(
        decode_heightmaps(&raw, geo, limits()),
        Err(SemanticError::DuplicateKind)
    ));
    for count in [-1, 4, i32::MAX] {
        let mut raw = Vec::new();
        int(&mut raw, count);
        assert!(matches!(
            decode_heightmaps(&raw, geo, limits()),
            Err(SemanticError::HeightmapCount)
        ));
    }
    assert!(matches!(
        decode_heightmaps(
            &bytes,
            geo,
            SemanticLimits {
                maximum_bytes: MAXIMUM_SEMANTIC_BYTES + 1
            }
        ),
        Err(SemanticError::InvalidLimits)
    ));
    Ok(())
}

#[test]
fn light_sparse_bits_zero_masks_array_order_and_fixed_width_literals() -> Result<(), String> {
    let geo = geometry()?;
    let sky = [[0x12; 2048], [0x34; 2048]];
    let block = [[0x56; 2048]];
    let input = LightInput {
        masks: [0x101, 2, 4, 8],
        sky: &sky,
        block: &block,
    };
    let bytes = encode_light(input, geo, limits()).map_err(show)?;
    assert_eq!(&bytes[..9], &[2, 1, 1, 1, 2, 1, 4, 1, 8]); // bit0/8 mask020101.
    let decoded = decode_light(&bytes, geo, limits()).map_err(show)?;
    assert_eq!(decoded.masks(), [0x101, 2, 4, 8]);
    assert_eq!((decoded.sky_count(), decoded.block_count()), (2, 1));
    assert_eq!(
        decoded.sky_arrays().collect::<Vec<_>>(),
        vec![sky[0].as_slice(), sky[1].as_slice()]
    );
    assert_eq!(
        decoded.block_arrays().collect::<Vec<_>>(),
        vec![block[0].as_slice()]
    );
    assert_eq!(&bytes[9..12], &[2, 0x80, 0x10]); // two exact2048-byte arrays.
    let empty = encode_light(
        LightInput {
            masks: [0; 4],
            sky: &[],
            block: &[],
        },
        geo,
        limits(),
    )
    .map_err(show)?;
    assert_eq!(empty, [0, 0, 0, 0, 0, 0]);
    let parsed = decode_light(&empty, geo, limits()).map_err(show)?;
    assert_eq!(parsed.sky_arrays().count(), 0);
    assert_eq!(parsed.block_arrays().count(), 0);
    // Present sky and present block at the same index are different namespaces.
    assert!(
        encode_light(
            LightInput {
                masks: [1, 1, 0, 0],
                sky: &sky[..1],
                block: &block
            },
            geo,
            limits()
        )
        .is_ok()
    );
    Ok(())
}

#[test]
fn uniform_candidate_light_all_twenty_six_layers_and_independent_byte_caps() -> Result<(), String> {
    let geo = geometry()?;
    let bytes = encode_uniform_light(geo, limits()).map_err(show)?;
    assert_eq!(
        &bytes[..12],
        &[4, 0xff, 0xff, 0xff, 3, 0, 0, 4, 0xff, 0xff, 0xff, 3]
    );
    assert_eq!(bytes.len(), 12 + 1 + 26 * 2050 + 1);
    let decoded = decode_light(&bytes, geo, limits()).map_err(show)?;
    assert_eq!(decoded.masks(), [0x03ff_ffff, 0, 0, 0x03ff_ffff]);
    assert_eq!(decoded.sky_count(), 26);
    assert_eq!(decoded.block_count(), 0);
    for array in decoded.sky_arrays() {
        assert_eq!(array.len(), 2048);
        assert!(array.iter().all(|byte| *byte == 0xff));
    }
    let exact = SemanticLimits {
        maximum_bytes: bytes.len(),
    };
    assert_eq!(encode_uniform_light(geo, exact).map_err(show)?, bytes);
    assert!(decode_light(&bytes, geo, exact).is_ok());
    assert_eq!(
        encode_uniform_light(
            geo,
            SemanticLimits {
                maximum_bytes: bytes.len() - 1
            }
        ),
        Err(SemanticError::ByteLimit)
    );
    assert!(matches!(
        decode_light(
            &bytes,
            geo,
            SemanticLimits {
                maximum_bytes: bytes.len() - 1
            }
        ),
        Err(SemanticError::ByteLimit)
    ));
    for height in (16..=384).step_by(16) {
        let geo = ChunkGeometry::new(-64, height).map_err(show)?;
        let raw = encode_uniform_light(geo, limits()).map_err(show)?;
        assert_eq!(
            decode_light(&raw, geo, limits()).map_err(show)?.sky_count(),
            geo.light_layers()
        );
    }
    assert_eq!(
        encode_uniform_light(
            geo,
            SemanticLimits {
                maximum_bytes: MAXIMUM_SEMANTIC_BYTES + 1
            }
        ),
        Err(SemanticError::InvalidLimits)
    );
    Ok(())
}

#[test]
fn light_overlap_high_padding_nonminimal_counts_and_trailing_are_refused() -> Result<(), String> {
    let geo = geometry()?;
    let sky = [[0x12; 2048]];
    for masks in [
        [1, 0, 1, 0],
        [0, 1, 0, 1],
        [1 << 26, 0, 0, 0],
        [0, 0, 0, 1 << 26],
    ] {
        let expected = if masks[0] & masks[2] != 0 || masks[1] & masks[3] != 0 {
            SemanticError::MaskOverlap
        } else {
            SemanticError::MaskRange
        };
        assert_eq!(
            encode_light(
                LightInput {
                    masks,
                    sky: &sky,
                    block: &[]
                },
                geo,
                limits()
            ),
            Err(expected)
        );
    }
    assert_eq!(
        encode_light(
            LightInput {
                masks: [1, 0, 0, 0],
                sky: &[],
                block: &[]
            },
            geo,
            limits()
        ),
        Err(SemanticError::ArrayCount)
    );
    let bytes = encode_light(
        LightInput {
            masks: [1, 0, 0, 0],
            sky: &sky,
            block: &[],
        },
        geo,
        limits(),
    )
    .map_err(show)?;
    for end in 0..bytes.len() {
        assert!(decode_light(&bytes[..end], geo, limits()).is_err());
    }
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(matches!(
        decode_light(&trailing, geo, limits()),
        Err(SemanticError::TrailingPayload)
    ));
    let mut raw = bytes.clone();
    raw[1] = 0;
    assert!(matches!(
        decode_light(&raw, geo, limits()),
        Err(SemanticError::MaskEncoding)
    ));
    let mut raw = bytes.clone();
    raw[0] = 2;
    raw.insert(2, 0);
    assert!(matches!(
        decode_light(&raw, geo, limits()),
        Err(SemanticError::MaskEncoding)
    ));
    let mut raw = bytes.clone();
    raw[0] = 4;
    raw.splice(1..2, [0, 0, 0, 4]);
    assert!(matches!(
        decode_light(&raw, geo, limits()),
        Err(SemanticError::MaskRange)
    ));
    let mut raw = bytes.clone();
    raw[2] = 1;
    raw.insert(3, 1); // block-present1 but no block arrays.
    assert!(matches!(
        decode_light(&raw, geo, limits()),
        Err(SemanticError::ArrayCount)
    ));
    let mut raw = bytes.clone();
    raw[3] = 1;
    raw.insert(4, 1); // sky-empty overlaps sky-present.
    assert!(matches!(
        decode_light(&raw, geo, limits()),
        Err(SemanticError::MaskOverlap)
    ));
    let mut raw = bytes.clone();
    raw[5] = 0;
    assert!(matches!(
        decode_light(&raw, geo, limits()),
        Err(SemanticError::ArrayCount)
    ));
    let mut raw = bytes.clone();
    raw[6] = 0xff;
    raw[7] = 0x0f;
    assert!(matches!(
        decode_light(&raw, geo, limits()),
        Err(SemanticError::ArrayLength)
    ));
    for field in [0, 5] {
        let mut raw = bytes.clone();
        raw[field] |= 0x80;
        raw.insert(field + 1, 0);
        assert!(matches!(
            decode_light(&raw, geo, limits()),
            Err(SemanticError::NonCanonical)
        ));
    }
    let mut raw = bytes.clone();
    raw[7] |= 0x80;
    raw.insert(8, 0);
    assert!(matches!(
        decode_light(&raw, geo, limits()),
        Err(SemanticError::NonCanonical)
    ));
    Ok(())
}
