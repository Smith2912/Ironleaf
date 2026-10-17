//! Prospective source assertions only: no helpers/scenarios executed.
use ironleaf_java::{configuration_nested::NestedLimits, play::*};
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
fn empty() -> Vec<u8> {
    vec![0; 17]
}
fn chunk(data: &[u8]) -> Result<ChunkData<'_>, String> {
    match decode_clientbound(0x2e, data, limits()).map_err(|e| format!("{e:?}"))? {
        ClientboundPlay::ChunkWithLight(v) => Ok(v),
        _ => Err("wrong family".into()),
    }
}
fn with_entity(root: &[u8]) -> Vec<u8> {
    let mut v = vec![0; 10];
    v.push(1);
    v.extend_from_slice(&[0xab, 0x80, 0, 0]);
    v.extend_from_slice(root);
    v.extend_from_slice(&[0; 6]);
    v
}

#[test]
fn signed_keepalive_roles_are_big_endian_and_strictly_directional() -> Result<(), String> {
    let raw = [0x80, 0, 0, 0, 0, 0, 0, 0];
    let c = decode_clientbound(0x2d, &raw, limits()).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(c, ClientboundPlay::KeepAlive(i64::MIN)));
    assert_eq!(
        encode_clientbound(&c, limits()).map_err(|e| format!("{e:?}"))?,
        raw
    );
    let s = decode_serverbound(0x1c, &raw, limits()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(s, ServerboundPlay::KeepAlive(i64::MIN));
    assert_eq!(
        encode_serverbound(&s, limits()).map_err(|e| format!("{e:?}"))?,
        raw
    );
    assert_eq!(
        decode_serverbound(0x2d, &raw, limits()).err(),
        Some(PlayError::UnknownPacketId(0x2d))
    );
    assert_eq!(
        decode_clientbound(0x1c, &raw, limits()).err(),
        Some(PlayError::UnknownPacketId(0x1c))
    );
    Ok(())
}
#[test]
fn correction_preserves_nan_infinity_signed_zero_flags_and_signed_teleport() -> Result<(), String> {
    let mut raw = vec![0xff, 0xff, 0xff, 0xff, 0x0f];
    let p = [
        0x7ff8_0000_0000_1234_u64,
        0x8000_0000_0000_0000,
        0x7ff0_0000_0000_0000,
    ];
    let d = [0xfff0_0000_0000_0000_u64, 1, 0];
    let r = [0x7fc0_1234_u32, 0x8000_0000];
    for v in p {
        raw.extend_from_slice(&v.to_be_bytes())
    }
    for v in d {
        raw.extend_from_slice(&v.to_be_bytes())
    }
    for v in r {
        raw.extend_from_slice(&v.to_be_bytes())
    }
    raw.extend_from_slice(&[0xff, 0, 0x80, 1]);
    let packet = decode_clientbound(0x49, &raw, limits()).map_err(|e| format!("{e:?}"))?;
    match packet {
        ClientboundPlay::Position(v) => assert_eq!(
            v,
            PositionCorrection {
                teleport_id: -1,
                position_bits: p,
                delta_bits: d,
                rotation_bits: r,
                flags: 0xff00_8001
            }
        ),
        _ => return Err("family".into()),
    }
    assert_eq!(
        encode_clientbound(&packet, limits()).map_err(|e| format!("{e:?}"))?,
        raw
    );
    assert_eq!(raw.len(), 65);
    Ok(())
}
#[test]
fn acceptance_payload_has_no_delta_or_flags_and_canonicalizes_constructed_varint()
-> Result<(), String> {
    let packet = ServerboundPlay::AcceptPosition(AcceptedPosition {
        teleport_id: -1,
        position_bits: [0, 0x8000_0000_0000_0000, 0x7ff8_0000_0000_0001],
        rotation_bits: [0x7f80_0000, 0xff80_0000],
    });
    let raw = encode_serverbound(&packet, limits()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(raw.len(), 37);
    assert_eq!(&raw[..5], &[0xff, 0xff, 0xff, 0xff, 0x0f]);
    assert_eq!(
        decode_serverbound(0, &raw, limits()).map_err(|e| format!("{e:?}"))?,
        packet
    );
    let mut extra = raw.clone();
    extra.push(0);
    assert_eq!(
        decode_serverbound(0, &extra, limits()).err(),
        Some(PlayError::TrailingPayload)
    );
    Ok(())
}
#[test]
fn literal_outer_chunk_exposes_borrowed_fields_without_interpreting_sections() -> Result<(), String>
{
    let raw = [
        0x80, 0, 0, 0, 0x7f, 0xff, 0xff, 0xff, 1, 5, 1, 0x80, 0, 0, 0, 0, 0, 0, 0, 3, 0xaa, 0xbb,
        0xcc, 2, 0xab, 0x80, 0, 0xff, 0xff, 0xff, 0xff, 0x0f, 0, 0, 0x7f, 0xff, 0, 10, 0, 1, 0x80,
        2, 1, 2, 0, 0, 2, 0, 2, 3, 4, 1, 1, 5,
    ];
    let c = chunk(&raw)?;
    assert_eq!((c.x(), c.z()), (i32::MIN, i32::MAX));
    assert_eq!(c.sections(), &[0xaa, 0xbb, 0xcc]);
    assert_eq!(c.sections().as_ptr(), raw[20..].as_ptr());
    let hm = c
        .heightmaps()
        .iter()
        .next()
        .ok_or("heightmap")?
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(hm.kind, 5);
    assert_eq!(hm.words.iter().collect::<Vec<_>>(), [i64::MIN]);
    let entities = c
        .entities()
        .iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        (
            entities[0].packed_xz,
            entities[0].y,
            entities[0].type_id,
            entities[0].compound
        ),
        (0xab, i16::MIN, -1, None)
    );
    assert_eq!(entities[1].compound, Some(&[10, 0][..]));
    assert_eq!(c.masks(), [&[0x80][..], &[1, 2][..], &[][..], &[][..]]);
    assert_eq!(
        c.sky_arrays()
            .iter()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("{e:?}"))?,
        [&[][..], &[3, 4][..]]
    );
    assert_eq!(
        c.block_arrays()
            .iter()
            .next()
            .ok_or("light")?
            .map_err(|e| format!("{e:?}"))?,
        &[5]
    );
    assert_eq!(
        encode_clientbound(&ClientboundPlay::ChunkWithLight(c), limits())
            .map_err(|e| format!("{e:?}"))?,
        raw
    );
    Ok(())
}
#[test]
fn entity_nbt_uses_end_absence_or_compound_and_validates_modified_utf8() -> Result<(), String> {
    let absent = with_entity(&[0]);
    assert_eq!(
        chunk(&absent)?
            .entities()
            .iter()
            .next()
            .ok_or("entity")?
            .map_err(|e| format!("{e:?}"))?
            .compound,
        None
    );
    for bad in [1, 8, 9, 11] {
        assert_eq!(
            decode_clientbound(0x2e, &with_entity(&[bad]), limits()).err(),
            Some(PlayError::EntityRoot(bad))
        );
    }
    let raw = with_entity(&[10, 8, 0, 1, b'x', 0, 2, 0xc0, 0x80, 0]);
    assert!(
        chunk(&raw)?
            .entities()
            .iter()
            .next()
            .ok_or("entity")?
            .map_err(|e| format!("{e:?}"))?
            .compound
            .is_some()
    );
    let mut policy = limits();
    policy.nested.maximum_text_bytes = 2;
    assert_eq!(
        decode_clientbound(0x2e, &raw, policy).err(),
        Some(PlayError::TextLimit)
    );
    let bad = with_entity(&[10, 8, 0, 1, b'x', 0, 4, 0xf0, 0x9f, 0x98, 0x80, 0]);
    assert!(matches!(
        decode_clientbound(0x2e, &bad, limits()).err(),
        Some(PlayError::Mutf8(_))
    ));
    Ok(())
}
#[test]
fn heightmap_enum_nonnegative_counts_and_light_cap_are_independent() -> Result<(), String> {
    let mut hm = vec![0; 8];
    hm.extend_from_slice(&[1, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        decode_clientbound(0x2e, &hm, limits()).err(),
        Some(PlayError::HeightmapKind(6))
    );
    let mut negative = vec![0; 8];
    negative.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0x0f]);
    assert_eq!(
        decode_clientbound(0x2e, &negative, limits()).err(),
        Some(PlayError::Wire(ironleaf_wire::WireError::NegativeLength))
    );
    let mut raw = vec![0; 15];
    raw.extend_from_slice(&[1, 0x80, 0x10]);
    raw.extend_from_slice(&[0; 2048]);
    raw.push(0);
    assert_eq!(chunk(&raw)?.sky_arrays().len(), 1);
    let mut too = vec![0; 15];
    too.extend_from_slice(&[1, 0x81, 0x10]);
    too.extend_from_slice(&[0; 2049]);
    too.push(0);
    assert_eq!(
        decode_clientbound(0x2e, &too, limits()).err(),
        Some(PlayError::LightArrayLimit)
    );
    let mut policy = limits();
    policy.maximum_light_array_bytes = 0;
    assert_eq!(
        decode_clientbound(0x2e, &raw, policy).err(),
        Some(PlayError::LightArrayLimit)
    );
    Ok(())
}
#[test]
fn shared_entries_and_current_writer_payload_policy_refuse_before_parseahead() -> Result<(), String>
{
    let mut raw = vec![0; 8];
    raw.extend_from_slice(&[1, 0, 1]);
    raw.extend_from_slice(&[0; 8]);
    raw.extend_from_slice(&[0; 8]);
    let c = chunk(&raw)?;
    let mut policy = limits();
    policy.nested.maximum_entries = 1;
    assert_eq!(
        decode_clientbound(0x2e, &raw, policy).err(),
        Some(PlayError::EntryLimit)
    );
    assert_eq!(
        encode_clientbound(&ClientboundPlay::ChunkWithLight(c), policy).err(),
        Some(PlayError::EntryLimit)
    );
    let mut tiny = limits();
    tiny.nested.maximum_payload_bytes = 1;
    tiny.nested.maximum_nbt_bytes = 1;
    tiny.nested.maximum_text_bytes = 1;
    tiny.nested.nbt.maximum_bytes = 1;
    tiny.maximum_sections_bytes = 1;
    tiny.nested.maximum_work_units = 0;
    assert_eq!(
        encode_clientbound(&ClientboundPlay::ChunkWithLight(c), tiny).err(),
        Some(PlayError::PayloadLimit)
    );
    Ok(())
}
#[test]
fn chunk_two_pass_work_is_shared_and_validated_representation_is_preserved() -> Result<(), String> {
    let mut raw = vec![0; 8];
    raw.extend_from_slice(&[1, 0, 1]);
    raw.extend_from_slice(&[0; 8]);
    raw.extend_from_slice(&[0; 8]);
    let mut p = limits();
    p.nested.maximum_work_units = 10;
    let c = match decode_clientbound(0x2e, &raw, p).map_err(|e| format!("{e:?}"))? {
        ClientboundPlay::ChunkWithLight(v) => v,
        _ => return Err("family".into()),
    };
    p.nested.maximum_work_units = 9;
    assert_eq!(
        decode_clientbound(0x2e, &raw, p).err(),
        Some(PlayError::WorkLimit)
    );
    p.nested.maximum_work_units = 19;
    assert_eq!(
        encode_clientbound(&ClientboundPlay::ChunkWithLight(c), p).err(),
        Some(PlayError::WorkLimit)
    );
    p.nested.maximum_work_units = 20;
    assert_eq!(
        encode_clientbound(&ClientboundPlay::ChunkWithLight(c), p).map_err(|e| format!("{e:?}"))?,
        raw
    );
    let mut noncanonical = vec![0; 8];
    noncanonical.extend_from_slice(&[0x80, 0]);
    noncanonical.extend_from_slice(&[0; 8]);
    let c = chunk(&noncanonical)?;
    assert_eq!(
        encode_clientbound(&ClientboundPlay::ChunkWithLight(c), limits())
            .map_err(|e| format!("{e:?}"))?,
        noncanonical
    );
    Ok(())
}
#[test]
fn aggregate_nbt_nodes_bytes_and_current_depth_caps_revalidate_private_views() -> Result<(), String>
{
    let raw = with_entity(&[10, 10, 0, 0, 0, 0]);
    let c = chunk(&raw)?;
    let mut p = limits();
    p.nested.nbt.maximum_depth = 1;
    assert!(matches!(
        encode_clientbound(&ClientboundPlay::ChunkWithLight(c), p).err(),
        Some(PlayError::Nbt(_))
    ));
    let mut p = limits();
    p.nested.maximum_nbt_nodes = 0;
    assert_eq!(
        decode_clientbound(0x2e, &raw, p).err(),
        Some(PlayError::NbtNodeLimit)
    );
    let mut p = limits();
    p.nested.maximum_nbt_bytes = 0;
    assert_eq!(
        decode_clientbound(0x2e, &raw, p).err(),
        Some(PlayError::NbtByteLimit)
    );
    Ok(())
}
#[test]
fn every_truncated_prefix_and_trailing_input_returns_no_packet_or_mutation() -> Result<(), String> {
    let raw = empty();
    for end in 0..raw.len() {
        assert!(decode_clientbound(0x2e, &raw[..end], limits()).is_err());
    }
    let original = raw.clone();
    let mut trailing = raw.clone();
    trailing.push(0);
    assert_eq!(
        decode_clientbound(0x2e, &trailing, limits()).err(),
        Some(PlayError::TrailingPayload)
    );
    assert_eq!(raw, original);
    for id in [0x32, 0x43, 0x48] {
        assert_eq!(
            decode_clientbound(id, &raw, limits()).err(),
            Some(PlayError::UnknownPacketId(id))
        );
    }
    let mut bad = limits();
    bad.maximum_light_array_bytes = 2049;
    assert_eq!(
        decode_clientbound(0x2e, &raw, bad).err(),
        Some(PlayError::InvalidLimits)
    );
    let mut bad = limits();
    bad.maximum_sections_bytes = 65537;
    assert_eq!(
        decode_clientbound(0x2e, &raw, bad).err(),
        Some(PlayError::InvalidLimits)
    );
    Ok(())
}
