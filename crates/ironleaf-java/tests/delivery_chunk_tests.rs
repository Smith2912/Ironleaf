//! Typed candidate construction to owned delivery; source assertions only.
use ironleaf_java::{
    chunk_builder::ChunkInput, chunk_builder_frame::encode_candidate_chunk_outer_frame,
    configuration_nested::NestedLimits, delivery::*, play::PlayLimits,
};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::frame::FrameLimits;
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
fn input() -> ChunkInput<'static> {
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
fn owner() -> Result<DeliveryOwner, String> {
    DeliveryOwner::new(DeliveryLimits {
        maximum_frames: 16,
        maximum_retained_bytes: 65536,
        frame: FRAME,
    })
    .map_err(show)
}
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
#[test]
fn typed_outer_frame_keeps_its_allocation_until_whole_reported_completion() -> Result<(), String> {
    let bytes = encode_candidate_chunk_outer_frame(&input(), FRAME, limits()).map_err(show)?;
    let pointer = bytes.as_ptr();
    let capacity = bytes.capacity();
    let mut owner = owner()?;
    let token = owner.push(bytes).map_err(show)?;
    assert_eq!(owner.front().ok_or("missing")?.remaining.as_ptr(), pointer);
    assert_eq!(owner.front().ok_or("missing")?.total_bytes, 19);
    assert_eq!(owner.retained_bytes(), capacity);
    assert_eq!(owner.acknowledge(token, 5).map_err(show)?, None);
    let front = owner.front().ok_or("missing")?;
    assert_eq!((front.offset, front.remaining.len()), (5, 14));
    assert_eq!(owner.retained_bytes(), capacity);
    assert_eq!(
        owner.acknowledge(token, 15).err(),
        Some(DeliveryError::OverAcknowledgement)
    );
    assert_eq!(owner.front().ok_or("missing")?.offset, 5);
    let receipt = owner
        .acknowledge(token, 14)
        .map_err(show)?
        .ok_or("missing receipt")?;
    assert_eq!(
        receipt,
        DeliveryReceipt {
            token,
            total_bytes: 19,
            released_capacity: capacity
        }
    );
    assert!(owner.is_empty());
    assert_eq!(owner.retained_bytes(), 0);
    assert_eq!(
        owner.acknowledge(token, 0).err(),
        Some(DeliveryError::StaleToken)
    );
    Ok(())
}
#[test]
fn typed_partial_frame_disconnect_reports_remaining_bytes_and_rejects_reuse() -> Result<(), String>
{
    let bytes = encode_candidate_chunk_outer_frame(&input(), FRAME, limits()).map_err(show)?;
    let capacity = bytes.capacity();
    let mut owner = owner()?;
    let token = owner.push(bytes).map_err(show)?;
    owner.acknowledge(token, 7).map_err(show)?;
    assert_eq!(
        owner.abort(),
        DiscardReceipt {
            frames: 1,
            original_bytes: 19,
            remaining_bytes: 12,
            released_capacity: capacity
        }
    );
    assert!(owner.is_closed());
    assert_eq!(
        owner.acknowledge(token, 1).err(),
        Some(DeliveryError::StaleToken)
    );
    let replacement =
        encode_candidate_chunk_outer_frame(&input(), FRAME, limits()).map_err(show)?;
    let pointer = replacement.as_ptr();
    let capacity = replacement.capacity();
    let refusal = owner.push(replacement).err().ok_or("expected refusal")?;
    assert_eq!(refusal.error, DeliveryError::Closed);
    assert_eq!(refusal.frame.as_ptr(), pointer);
    assert_eq!(
        (refusal.frame.len(), refusal.frame.capacity()),
        (19, capacity)
    );
    Ok(())
}
