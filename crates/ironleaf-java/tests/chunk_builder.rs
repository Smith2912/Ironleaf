//! Prospective typed construction assertions; source only.
use ironleaf_java::{chunk_builder::*, configuration_nested::NestedLimits, play::*};
use ironleaf_nbt::NbtLimits;
fn limits() -> PlayLimits {
    PlayLimits {
        nested: NestedLimits {
            maximum_payload_bytes: 65536,
            maximum_entries: 4096,
            maximum_text_bytes: 4096,
            maximum_nbt_bytes: 4096,
            maximum_nbt_nodes: 128,
            maximum_work_units: 1_000_000,
            nbt: NbtLimits {
                maximum_bytes: 1024,
                maximum_depth: 8,
                maximum_tags: 128,
                maximum_collection_length: 4096,
                maximum_string_bytes: 4096,
            },
        },
        maximum_sections_bytes: 8192,
        maximum_light_array_bytes: 2048,
    }
}
fn empty<'a>() -> ChunkInput<'a> {
    ChunkInput {
        x: 0,
        z: 0,
        heightmaps: &[],
        sections: &[],
        entities: &[],
        masks: [&[]; 4],
        sky_arrays: &[],
        block_arrays: &[],
    }
}
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn decode(raw: &[u8]) -> Result<ChunkData<'_>, String> {
    match decode_clientbound(0x2e, raw, limits()).map_err(show)? {
        ClientboundPlay::ChunkWithLight(v) => Ok(v),
        _ => Err("family".into()),
    }
}
#[test]
fn minimum_typed_outer_is_exactly_seventeen_zero_bytes() -> Result<(), String> {
    let raw = encode_chunk_outer(&empty(), limits()).map_err(show)?;
    assert_eq!(raw, [0; 17]);
    let c = decode(&raw)?;
    assert_eq!((c.x(), c.z()), (0, 0));
    assert_eq!(c.sections(), &[]);
    assert!(c.entities().is_empty());
    assert!(c.heightmaps().is_empty());
    assert!(c.sky_arrays().is_empty());
    assert!(c.block_arrays().is_empty());
    Ok(())
}
#[test]
fn explicit_multifields_match_independent_literal_outer() -> Result<(), String> {
    let words = [i64::MIN];
    let heights = [HeightmapInput {
        kind: 5,
        words: &words,
    }];
    let entities = [
        EntityInput {
            packed_xz: 0xab,
            y: i16::MIN,
            type_id: -1,
            compound: None,
        },
        EntityInput {
            packed_xz: 0,
            y: i16::MAX,
            type_id: 0,
            compound: Some(&[10, 0]),
        },
    ];
    let sky = [&[][..], &[3, 4][..]];
    let block = [&[5][..]];
    let input = ChunkInput {
        x: i32::MIN,
        z: i32::MAX,
        heightmaps: &heights,
        sections: &[0xaa, 0xbb, 0xcc],
        entities: &entities,
        masks: [&[0x80], &[1, 2], &[], &[]],
        sky_arrays: &sky,
        block_arrays: &block,
    };
    let raw = encode_chunk_outer(&input, limits()).map_err(show)?;
    assert_eq!(
        raw,
        [
            0x80, 0, 0, 0, 0x7f, 0xff, 0xff, 0xff, 1, 5, 1, 0x80, 0, 0, 0, 0, 0, 0, 0, 3, 0xaa,
            0xbb, 0xcc, 2, 0xab, 0x80, 0, 0xff, 0xff, 0xff, 0xff, 0x0f, 0, 0, 0x7f, 0xff, 0, 10, 0,
            1, 0x80, 2, 1, 2, 0, 0, 2, 0, 2, 3, 4, 1, 1, 5
        ]
    );
    let c = decode(&raw)?;
    assert_eq!((c.x(), c.z()), (i32::MIN, i32::MAX));
    assert_eq!(c.entities().len(), 2);
    assert_eq!(c.masks(), input.masks);
    Ok(())
}
#[test]
fn optional_entity_compound_has_no_boolean_and_requires_exact_structure() -> Result<(), String> {
    let entities = [EntityInput {
        packed_xz: 0,
        y: 0,
        type_id: 0,
        compound: None,
    }];
    let input = ChunkInput {
        entities: &entities,
        ..empty()
    };
    let absent = encode_chunk_outer(&input, limits()).map_err(show)?;
    assert_eq!(absent[15], 0);
    assert_eq!(
        decode(&absent)?
            .entities()
            .iter()
            .next()
            .ok_or("entity")?
            .map_err(show)?
            .compound,
        None
    );
    let entities = [EntityInput {
        compound: Some(&[10, 0]),
        ..entities[0]
    }];
    let input = ChunkInput {
        entities: &entities,
        ..empty()
    };
    let present = encode_chunk_outer(&input, limits()).map_err(show)?;
    assert_eq!(&present[15..17], &[10, 0]);
    for bad in [&[0][..], &[1, 0][..], &[8, 0, 0][..]] {
        let e = [EntityInput {
            compound: Some(bad),
            ..entities[0]
        }];
        let input = ChunkInput {
            entities: &e,
            ..empty()
        };
        assert!(matches!(
            encode_chunk_outer(&input, limits()).err(),
            Some(PlayError::EntityRoot(_))
        ));
    }
    let e = [EntityInput {
        compound: Some(&[10, 0, 0]),
        ..entities[0]
    }];
    assert_eq!(
        encode_chunk_outer(
            &ChunkInput {
                entities: &e,
                ..empty()
            },
            limits()
        )
        .err(),
        Some(PlayError::TrailingPayload)
    );
    Ok(())
}
#[test]
fn duplicate_physical_order_signed_ids_and_canonical_lengths_are_preserved() -> Result<(), String> {
    let words = [-1, 0];
    let heights = [
        HeightmapInput {
            kind: 0,
            words: &words,
        },
        HeightmapInput {
            kind: 0,
            words: &[],
        },
    ];
    let entities = [
        EntityInput {
            packed_xz: 0xff,
            y: -1,
            type_id: i32::MIN,
            compound: None,
        },
        EntityInput {
            packed_xz: 0xff,
            y: -1,
            type_id: i32::MIN,
            compound: None,
        },
    ];
    let sections = [7; 128];
    let input = ChunkInput {
        heightmaps: &heights,
        sections: &sections,
        entities: &entities,
        ..empty()
    };
    let raw = encode_chunk_outer(&input, limits()).map_err(show)?;
    assert_eq!(&raw[29..31], &[0x80, 1]);
    let c = decode(&raw)?;
    let h = c
        .heightmaps()
        .iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(show)?;
    assert_eq!(h.len(), 2);
    assert_eq!(h[0].words.iter().collect::<Vec<_>>(), words);
    let e = c
        .entities()
        .iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(show)?;
    assert_eq!(
        e.iter().map(|e| e.type_id).collect::<Vec<_>>(),
        [i32::MIN, i32::MIN]
    );
    Ok(())
}
#[test]
fn field_limits_and_payload_admission_do_not_modify_borrowed_inputs() -> Result<(), String> {
    let raw = [1, 2, 3];
    let original = raw;
    let input = ChunkInput {
        sections: &raw,
        ..empty()
    };
    let mut p = limits();
    p.maximum_sections_bytes = 2;
    assert_eq!(
        encode_chunk_outer(&input, p).err(),
        Some(PlayError::SectionsLimit)
    );
    let mut p = limits();
    p.nested.maximum_payload_bytes = 16;
    p.nested.maximum_nbt_bytes = 16;
    p.nested.maximum_text_bytes = 16;
    p.nested.nbt.maximum_bytes = 16;
    p.maximum_sections_bytes = 16;
    assert_eq!(
        encode_chunk_outer(&empty(), p).err(),
        Some(PlayError::PayloadLimit)
    );
    assert_eq!(raw, original);
    let heights = [HeightmapInput {
        kind: 6,
        words: &[],
    }];
    assert_eq!(
        encode_chunk_outer(
            &ChunkInput {
                heightmaps: &heights,
                ..empty()
            },
            limits()
        )
        .err(),
        Some(PlayError::HeightmapKind(6))
    );
    Ok(())
}
#[test]
fn light_update_limit_is_at_most2048_not_an_invented_exact_size() -> Result<(), String> {
    let light = [9; 2048];
    let arrays = [&light[..], &[][..]];
    let input = ChunkInput {
        sky_arrays: &arrays,
        ..empty()
    };
    let raw = encode_chunk_outer(&input, limits()).map_err(show)?;
    let c = decode(&raw)?;
    assert_eq!(
        c.sky_arrays()
            .iter()
            .collect::<Result<Vec<_>, _>>()
            .map_err(show)?,
        arrays
    );
    let oversized = [0; 2049];
    let arrays = [&oversized[..]];
    assert_eq!(
        encode_chunk_outer(
            &ChunkInput {
                block_arrays: &arrays,
                ..empty()
            },
            limits()
        )
        .err(),
        Some(PlayError::LightArrayLimit)
    );
    let mut p = limits();
    p.maximum_light_array_bytes = 2049;
    assert_eq!(
        encode_chunk_outer(&empty(), p).err(),
        Some(PlayError::InvalidLimits)
    );
    Ok(())
}
#[test]
fn entries_and_work_are_aggregate_and_two_pass_work_is_not_reset() -> Result<(), String> {
    let words = [0];
    let heights = [HeightmapInput {
        kind: 0,
        words: &words,
    }];
    let input = ChunkInput {
        heightmaps: &heights,
        ..empty()
    };
    let mut p = limits();
    p.nested.maximum_entries = 1;
    assert_eq!(
        encode_chunk_outer(&input, p).err(),
        Some(PlayError::EntryLimit)
    );
    let mut p = limits();
    p.nested.maximum_work_units = 19;
    assert_eq!(
        encode_chunk_outer(&input, p).err(),
        Some(PlayError::WorkLimit)
    );
    p.nested.maximum_work_units = 20;
    let raw = encode_chunk_outer(&input, p).map_err(show)?;
    assert_eq!(raw.len(), 27);
    assert_eq!(decode(&raw)?.heightmaps().len(), 1);
    let arrays = [&[][..]];
    p.nested.maximum_entries = 2;
    assert_eq!(
        encode_chunk_outer(
            &ChunkInput {
                block_arrays: &arrays,
                ..input
            },
            p
        )
        .err(),
        Some(PlayError::EntryLimit)
    );
    Ok(())
}
#[test]
fn compound_text_nodes_bytes_and_depth_use_current_shared_validation() -> Result<(), String> {
    let root = [10, 8, 0, 1, b'x', 0, 2, 0xc0, 0x80, 0];
    let e = [EntityInput {
        packed_xz: 0,
        y: 0,
        type_id: 0,
        compound: Some(&root),
    }];
    let input = ChunkInput {
        entities: &e,
        ..empty()
    };
    let raw = encode_chunk_outer(&input, limits()).map_err(show)?;
    assert!(
        decode(&raw)?
            .entities()
            .iter()
            .next()
            .ok_or("entity")?
            .map_err(show)?
            .compound
            .is_some()
    );
    let mut p = limits();
    p.nested.maximum_text_bytes = 2;
    assert_eq!(
        encode_chunk_outer(&input, p).err(),
        Some(PlayError::TextLimit)
    );
    let mut p = limits();
    p.nested.maximum_nbt_nodes = 0;
    assert_eq!(
        encode_chunk_outer(&input, p).err(),
        Some(PlayError::NbtNodeLimit)
    );
    let mut p = limits();
    p.nested.maximum_nbt_bytes = 0;
    assert_eq!(
        encode_chunk_outer(&input, p).err(),
        Some(PlayError::NbtByteLimit)
    );
    let nested = [10, 10, 0, 0, 0, 0];
    let e = [EntityInput {
        compound: Some(&nested),
        ..e[0]
    }];
    let mut p = limits();
    p.nested.nbt.maximum_depth = 1;
    assert!(matches!(
        encode_chunk_outer(
            &ChunkInput {
                entities: &e,
                ..empty()
            },
            p
        )
        .err(),
        Some(PlayError::Nbt(_))
    ));
    Ok(())
}
