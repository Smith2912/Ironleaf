//! Typed outbound connected assertions; source only, never execute here.
use ironleaf_java::{
    chunk_builder::*, chunk_builder_frame::*, configuration_nested::NestedLimits, play::*,
    play_frame::*,
};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::{WireError, frame::FrameLimits};
const FRAME: FrameLimits = FrameLimits {
    maximum_body_bytes: 1024,
    maximum_length_prefix_bytes: 3,
};
fn limits() -> PlayLimits {
    PlayLimits {
        nested: NestedLimits {
            maximum_payload_bytes: 1024,
            maximum_entries: 64,
            maximum_text_bytes: 1024,
            maximum_nbt_bytes: 1024,
            maximum_nbt_nodes: 64,
            maximum_work_units: 131072,
            nbt: NbtLimits {
                maximum_bytes: 1024,
                maximum_depth: 8,
                maximum_tags: 64,
                maximum_collection_length: 64,
                maximum_string_bytes: 512,
            },
        },
        maximum_sections_bytes: 1024,
        maximum_light_array_bytes: 2048,
    }
}
fn empty() -> ChunkInput<'static> {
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
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
#[test]
fn typed_empty_chunk_connects_to_literal_candidate_frame_and_decode() -> Result<(), String> {
    let wire = encode_candidate_chunk_outer_frame(&empty(), FRAME, limits()).map_err(show)?;
    let mut expected = vec![18, 0x2e];
    expected.extend_from_slice(&[0; 17]);
    assert_eq!(wire, expected);
    let decoded = decode_candidate_clientbound_play_frame(&wire, FRAME, limits())
        .map_err(show)?
        .ok_or("missing")?;
    assert_eq!(decoded.consumed, 19);
    let ClientboundPlay::ChunkWithLight(chunk) = decoded.payload else {
        return Err("family".into());
    };
    assert_eq!(
        (
            chunk.x(),
            chunk.z(),
            chunk.sections().len(),
            chunk.entities().len()
        ),
        (0, 0, 0, 0)
    );
    Ok(())
}
#[test]
fn typed_chunk_frame_refuses_input_and_frame_caps_without_partial_output() -> Result<(), String> {
    let bad = [HeightmapInput {
        kind: 6,
        words: &[],
    }];
    let input = ChunkInput {
        heightmaps: &bad,
        ..empty()
    };
    assert_eq!(
        encode_candidate_chunk_outer_frame(&input, FRAME, limits()).err(),
        Some(CandidatePlayFrameError::Payload(PlayError::HeightmapKind(
            6
        )))
    );
    assert_eq!(
        encode_candidate_chunk_outer_frame(
            &empty(),
            FrameLimits {
                maximum_body_bytes: 17,
                ..FRAME
            },
            limits()
        )
        .err(),
        Some(CandidatePlayFrameError::Wire(WireError::LimitExceeded))
    );
    let opaque = [0xff, 0x00, 0xfe];
    let input = ChunkInput {
        x: -1,
        z: i32::MAX,
        sections: &opaque,
        ..empty()
    };
    let wire = encode_candidate_chunk_outer_frame(&input, FRAME, limits()).map_err(show)?;
    let decoded = decode_candidate_clientbound_play_frame(&wire, FRAME, limits())
        .map_err(show)?
        .ok_or("missing")?;
    let ClientboundPlay::ChunkWithLight(chunk) = decoded.payload else {
        return Err("family".into());
    };
    assert_eq!((chunk.x(), chunk.z()), (-1, i32::MAX));
    assert_eq!(chunk.sections(), opaque);
    assert_eq!(input.sections, opaque);
    Ok(())
}
