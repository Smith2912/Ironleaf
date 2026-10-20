//! Original single-world record vectors; no filesystem, auth or reference process.
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack},
    playable::{
        IdentityEntry, MotionEntry, PlayableError, PlayableLimits, PlayableRecord,
        decode_playable_record, encode_playable_record, validate_encoded_playable_record,
        validate_playable_record,
    },
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};
const LIMITS: PlayableLimits = PlayableLimits {
    maximum_bytes: 1_048_576,
    maximum_identities: 256,
    world: SnapshotLimits {
        maximum_bytes: 1_048_576,
        maximum_entries: 4096,
    },
    actors: ActorRecordLimits {
        maximum_bytes: 1_048_576,
        maximum_actors: 256,
        maximum_slots_per_actor: 4096,
        maximum_total_slots: 4096,
    },
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn record() -> PlayableRecord {
    PlayableRecord {
        world_id: [3; 16],
        world: ChunkSnapshot {
            position: ChunkPos { x: -1, z: 1 },
            default_state: BlockState(0),
            entries: vec![(LocalBlockPos { x: 0, y: -4, z: 1 }, BlockState(9))],
        },
        actors: ActorRecord {
            entries: vec![StoredActor {
                slot: 7,
                revision: 12,
                position: BlockPos {
                    x: -16,
                    y: -4,
                    z: 31,
                },
                maximum_stack_count: 10,
                inventory: vec![
                    Some(StoredStack {
                        item: 100,
                        count: 6,
                        wear: None,
                    }),
                    None,
                ],
            }],
        },
        identities: vec![IdentityEntry {
            key: [4; 16],
            slot: 7,
            revision: 12,
        }],
        motions: Vec::new(),
        resources: None,
    }
}
fn identity_offset(bytes: &[u8]) -> Result<usize, String> {
    let world = u32::from_be_bytes(
        bytes
            .get(21..25)
            .ok_or("world length")?
            .try_into()
            .map_err(show)?,
    ) as usize;
    let actor_offset = 25 + world;
    let actors = u32::from_be_bytes(
        bytes
            .get(actor_offset..actor_offset + 4)
            .ok_or("actor length")?
            .try_into()
            .map_err(show)?,
    ) as usize;
    Ok(actor_offset + 4 + actors + 4)
}

#[test]
fn canonical_record_roundtrip_has_exact_independent_component_layout() -> Result<(), String> {
    let input = record();
    let before = input.clone();
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    assert_eq!(bytes.len(), 33 + 34 + 51 + 28);
    assert_eq!(
        &bytes[..25],
        &[
            b'I', b'L', b'P', b'R', 1, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 34
        ]
    );
    assert_eq!(&bytes[25..29], b"ILCS");
    assert_eq!(&bytes[59..63], &[0, 0, 0, 51]);
    assert_eq!(&bytes[63..67], b"ILAR");
    let offset = identity_offset(&bytes)?;
    assert_eq!(&bytes[offset - 4..offset], &[0, 0, 0, 1]);
    assert_eq!(
        &bytes[offset + 16..],
        &[0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 12]
    );
    validate_encoded_playable_record(&bytes, LIMITS).map_err(show)?;
    assert_eq!(decode_playable_record(&bytes, LIMITS).map_err(show)?, input);
    assert_eq!(input, before);
    Ok(())
}

#[test]
fn every_truncation_and_outer_header_length_corruption_rejects() -> Result<(), String> {
    let bytes = encode_playable_record(&record(), LIMITS).map_err(show)?;
    for end in 0..bytes.len() {
        assert!(
            decode_playable_record(&bytes[..end], LIMITS).is_err(),
            "prefix {end}"
        );
    }
    let mut invalid = bytes.clone();
    invalid[0] = b'X';
    assert_eq!(
        decode_playable_record(&invalid, LIMITS),
        Err(PlayableError::InvalidMagic)
    );
    invalid = bytes.clone();
    invalid[4] = 6;
    assert_eq!(
        decode_playable_record(&invalid, LIMITS),
        Err(PlayableError::UnsupportedVersion(6))
    );
    invalid = bytes.clone();
    invalid.extend_from_slice(&[0]);
    assert_eq!(
        decode_playable_record(&invalid, LIMITS),
        Err(PlayableError::TrailingData)
    );
    for offset in [21, 59, 114] {
        invalid = bytes.clone();
        invalid[offset..offset + 4].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(decode_playable_record(&invalid, LIMITS).is_err());
    }
    Ok(())
}

#[test]
fn association_shape_and_exact_slot_revision_are_enforced_both_ways() -> Result<(), String> {
    let input = record();
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    let offset = identity_offset(&bytes)?;
    for (field_offset, replacement) in [
        (16, 8u32.to_be_bytes().to_vec()),
        (20, 13u64.to_be_bytes().to_vec()),
    ] {
        let mut invalid = bytes.clone();
        invalid[offset + field_offset..offset + field_offset + replacement.len()]
            .copy_from_slice(&replacement);
        assert_eq!(
            decode_playable_record(&invalid, LIMITS),
            Err(PlayableError::StaleAssociation)
        );
    }
    let mut missing = input.clone();
    missing.identities.clear();
    assert_eq!(
        validate_playable_record(&missing, LIMITS),
        Err(PlayableError::IncompleteAssociations)
    );
    let mut extra = input.clone();
    extra.identities.push(IdentityEntry {
        key: [5; 16],
        ..extra.identities[0]
    });
    assert_eq!(
        validate_playable_record(&extra, LIMITS),
        Err(PlayableError::IncompleteAssociations)
    );
    let mut missing_bytes = bytes.clone();
    missing_bytes[offset - 4..offset].copy_from_slice(&0u32.to_be_bytes());
    missing_bytes.truncate(offset);
    assert_eq!(
        decode_playable_record(&missing_bytes, LIMITS),
        Err(PlayableError::IncompleteAssociations)
    );
    Ok(())
}

#[test]
fn two_actor_bijection_requires_canonical_unique_keys_and_unique_slots() -> Result<(), String> {
    let mut input = record();
    input.actors.entries.push(StoredActor {
        slot: 8,
        revision: 13,
        position: BlockPos {
            x: -1,
            y: i32::MAX,
            z: 16,
        },
        maximum_stack_count: 1,
        inventory: vec![],
    });
    input.identities.push(IdentityEntry {
        key: [5; 16],
        slot: 8,
        revision: 13,
    });
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    assert_eq!(decode_playable_record(&bytes, LIMITS).map_err(show)?, input);
    let offset = identity_offset(&bytes)?;
    for (key, expected) in [
        ([4; 16], PlayableError::DuplicateIdentity),
        ([2; 16], PlayableError::NonCanonicalIdentityOrder),
    ] {
        let mut invalid = input.clone();
        invalid.identities[1].key = key;
        assert_eq!(validate_playable_record(&invalid, LIMITS), Err(expected));
        let mut raw = bytes.clone();
        raw[offset + 28..offset + 44].copy_from_slice(&key);
        assert_eq!(decode_playable_record(&raw, LIMITS), Err(expected));
    }
    let mut invalid = input.clone();
    invalid.identities[1].slot = 7;
    assert_eq!(
        validate_playable_record(&invalid, LIMITS),
        Err(PlayableError::DuplicateActor)
    );
    let mut raw = bytes.clone();
    raw[offset + 44..offset + 48].copy_from_slice(&7u32.to_be_bytes());
    assert_eq!(
        decode_playable_record(&raw, LIMITS),
        Err(PlayableError::DuplicateActor)
    );
    input.identities.swap(0, 1);
    assert_eq!(
        encode_playable_record(&input, LIMITS),
        Err(PlayableError::NonCanonicalIdentityOrder)
    );
    Ok(())
}

#[test]
fn exact_byte_and_component_limits_and_looser_policies_reject() -> Result<(), String> {
    let input = record();
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    let exact = PlayableLimits {
        maximum_bytes: bytes.len(),
        maximum_identities: 1,
        world: SnapshotLimits {
            maximum_bytes: 34,
            maximum_entries: 1,
        },
        actors: ActorRecordLimits {
            maximum_bytes: 51,
            maximum_actors: 1,
            maximum_slots_per_actor: 2,
            maximum_total_slots: 2,
        },
    };
    assert_eq!(
        validate_playable_record(&input, exact).map_err(show)?,
        bytes.len()
    );
    assert_eq!(decode_playable_record(&bytes, exact).map_err(show)?, input);
    assert_eq!(
        encode_playable_record(
            &input,
            PlayableLimits {
                maximum_bytes: bytes.len() - 1,
                ..exact
            }
        ),
        Err(PlayableError::ByteLimit)
    );
    assert_eq!(
        decode_playable_record(
            &bytes,
            PlayableLimits {
                maximum_bytes: bytes.len() - 1,
                ..exact
            }
        ),
        Err(PlayableError::ByteLimit)
    );
    assert_eq!(
        validate_playable_record(
            &input,
            PlayableLimits {
                maximum_identities: 0,
                ..exact
            }
        ),
        Err(PlayableError::IdentityLimit)
    );
    for limits in [
        PlayableLimits {
            maximum_bytes: 1_048_577,
            ..LIMITS
        },
        PlayableLimits {
            maximum_identities: 257,
            ..LIMITS
        },
        PlayableLimits {
            world: SnapshotLimits {
                maximum_entries: 4097,
                ..LIMITS.world
            },
            ..LIMITS
        },
        PlayableLimits {
            world: SnapshotLimits {
                maximum_bytes: 1_048_577,
                ..LIMITS.world
            },
            ..LIMITS
        },
        PlayableLimits {
            actors: ActorRecordLimits {
                maximum_actors: 257,
                ..LIMITS.actors
            },
            ..LIMITS
        },
        PlayableLimits {
            actors: ActorRecordLimits {
                maximum_bytes: 1_048_577,
                ..LIMITS.actors
            },
            ..LIMITS
        },
        PlayableLimits {
            actors: ActorRecordLimits {
                maximum_slots_per_actor: 4097,
                ..LIMITS.actors
            },
            ..LIMITS
        },
        PlayableLimits {
            actors: ActorRecordLimits {
                maximum_total_slots: 4097,
                ..LIMITS.actors
            },
            ..LIMITS
        },
    ] {
        assert_eq!(
            validate_playable_record(&input, limits),
            Err(PlayableError::InvalidLimits)
        );
        assert_eq!(
            decode_playable_record(&bytes, limits),
            Err(PlayableError::InvalidLimits)
        );
    }
    for limits in [
        PlayableLimits {
            world: SnapshotLimits {
                maximum_entries: 0,
                ..exact.world
            },
            ..exact
        },
        PlayableLimits {
            actors: ActorRecordLimits {
                maximum_actors: 0,
                ..exact.actors
            },
            ..exact
        },
        PlayableLimits {
            actors: ActorRecordLimits {
                maximum_slots_per_actor: 1,
                ..exact.actors
            },
            ..exact
        },
        PlayableLimits {
            actors: ActorRecordLimits {
                maximum_total_slots: 1,
                ..exact.actors
            },
            ..exact
        },
    ] {
        assert!(encode_playable_record(&input, limits).is_err());
        assert!(decode_playable_record(&bytes, limits).is_err());
    }
    Ok(())
}

#[test]
fn world_extent_and_actor_chunk_membership_are_checked_in_owned_and_raw_inputs()
-> Result<(), String> {
    let input = record();
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    for position in [
        BlockPos {
            x: 0,
            ..input.actors.entries[0].position
        },
        BlockPos {
            z: 32,
            ..input.actors.entries[0].position
        },
    ] {
        let mut invalid = input.clone();
        invalid.actors.entries[0].position = position;
        assert_eq!(
            validate_playable_record(&invalid, LIMITS),
            Err(PlayableError::ActorOutsideWorld)
        );
    }
    let mut raw = bytes.clone();
    raw[84..88].copy_from_slice(&0i32.to_be_bytes());
    assert_eq!(
        decode_playable_record(&raw, LIMITS),
        Err(PlayableError::ActorOutsideWorld)
    );
    for coordinate in [-134_217_729, 134_217_728] {
        let mut invalid = input.clone();
        invalid.world.position.x = coordinate;
        assert_eq!(
            validate_playable_record(&invalid, LIMITS),
            Err(PlayableError::CoordinateOverflow)
        );
        let mut raw = bytes.clone();
        raw[33..37].copy_from_slice(&coordinate.to_be_bytes());
        assert_eq!(
            decode_playable_record(&raw, LIMITS),
            Err(PlayableError::CoordinateOverflow)
        );
    }
    for (chunk, x) in [(-134_217_728, i32::MIN), (134_217_727, i32::MAX)] {
        let mut boundary = input.clone();
        boundary.world.position.x = chunk;
        boundary.actors.entries[0].position.x = x;
        let raw = encode_playable_record(&boundary, LIMITS).map_err(show)?;
        assert_eq!(
            decode_playable_record(&raw, LIMITS).map_err(show)?,
            boundary
        );
    }
    Ok(())
}

#[test]
fn malformed_nested_world_and_inventory_cannot_enter_combined_custody() -> Result<(), String> {
    let input = record();
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    for offset in [25usize, 63] {
        let mut raw = bytes.clone();
        raw[offset] = b'X';
        assert!(matches!(
            decode_playable_record(&raw, LIMITS),
            Err(PlayableError::World(_)) | Err(PlayableError::Actors(_))
        ));
    }
    let mut raw = bytes.clone();
    raw[49] = 16;
    assert!(matches!(
        decode_playable_record(&raw, LIMITS),
        Err(PlayableError::World(_))
    ));
    let mut raw = bytes.clone();
    raw[55..59].copy_from_slice(&0u32.to_be_bytes());
    assert!(matches!(
        decode_playable_record(&raw, LIMITS),
        Err(PlayableError::World(_))
    ));
    let mut raw = bytes.clone();
    raw[104] = 2;
    assert!(matches!(
        decode_playable_record(&raw, LIMITS),
        Err(PlayableError::Actors(_))
    ));
    let mut raw = bytes.clone();
    raw[109..113].copy_from_slice(&0u32.to_be_bytes());
    assert!(matches!(
        decode_playable_record(&raw, LIMITS),
        Err(PlayableError::Actors(_))
    ));
    let mut invalid = input.clone();
    invalid.world.entries.push(invalid.world.entries[0]);
    assert!(matches!(
        validate_playable_record(&invalid, LIMITS),
        Err(PlayableError::World(_))
    ));
    let mut invalid = input.clone();
    invalid.actors.entries[0].inventory[0] = Some(StoredStack {
        item: 100,
        count: 0,
        wear: None,
    });
    assert!(matches!(
        encode_playable_record(&invalid, LIMITS),
        Err(PlayableError::Actors(_))
    ));
    Ok(())
}

#[test]
fn empty_world_has_fixed_header_and_no_inferred_identity_or_reserved_uuid() -> Result<(), String> {
    let mut input = record();
    input.world_id = [0; 16];
    input.world.entries.clear();
    input.actors.entries.clear();
    input.identities.clear();
    let exact = PlayableLimits {
        maximum_bytes: 66,
        maximum_identities: 0,
        world: SnapshotLimits {
            maximum_bytes: 24,
            maximum_entries: 0,
        },
        actors: ActorRecordLimits {
            maximum_bytes: 9,
            maximum_actors: 0,
            maximum_slots_per_actor: 0,
            maximum_total_slots: 0,
        },
    };
    let bytes = encode_playable_record(&input, exact).map_err(show)?;
    assert_eq!(bytes.len(), 66);
    assert_eq!(&bytes[..5], b"ILPR\x01");
    assert_eq!(&bytes[5..21], &[0; 16]);
    assert_eq!(&bytes[62..66], &[0; 4]);
    assert_eq!(decode_playable_record(&bytes, exact).map_err(show)?, input);
    assert_eq!(
        encode_playable_record(
            &input,
            PlayableLimits {
                maximum_bytes: 65,
                ..exact
            }
        ),
        Err(PlayableError::ByteLimit)
    );
    Ok(())
}

#[test]
fn maximum_identity_bijection_and_inventory_total_are_finite() -> Result<(), String> {
    let mut input = record();
    input.actors.entries.clear();
    input.identities.clear();
    for slot in 0..256u32 {
        input.actors.entries.push(StoredActor {
            slot,
            revision: u64::from(slot),
            position: BlockPos { x: -1, y: 0, z: 16 },
            maximum_stack_count: 1,
            inventory: vec![None; 16],
        });
        let mut key = [0; 16];
        key[12..].copy_from_slice(&slot.to_be_bytes());
        input.identities.push(IdentityEntry {
            key,
            slot,
            revision: u64::from(slot),
        });
    }
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    assert_eq!(decode_playable_record(&bytes, LIMITS).map_err(show)?, input);
    let below = PlayableLimits {
        actors: ActorRecordLimits {
            maximum_total_slots: 4095,
            ..LIMITS.actors
        },
        ..LIMITS
    };
    assert!(matches!(
        validate_playable_record(&input, below),
        Err(PlayableError::Actors(_))
    ));
    assert!(matches!(
        decode_playable_record(&bytes, below),
        Err(PlayableError::Actors(_))
    ));
    assert_eq!(
        validate_playable_record(
            &input,
            PlayableLimits {
                maximum_identities: 255,
                ..LIMITS
            }
        ),
        Err(PlayableError::IdentityLimit)
    );
    Ok(())
}

#[test]
fn actor_slots_are_bounded_for_fresh_owner_restore_without_legacy_change() -> Result<(), String> {
    let mut input = record();
    input.actors.entries[0].slot = 255;
    input.identities[0].slot = 255;
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    assert_eq!(decode_playable_record(&bytes, LIMITS).map_err(show)?, input);
    for slot in [256, u32::MAX] {
        let mut invalid = input.clone();
        invalid.actors.entries[0].slot = slot;
        invalid.identities[0].slot = slot;
        assert_eq!(
            validate_playable_record(&invalid, LIMITS),
            Err(PlayableError::InvalidActorSlot)
        );
        let mut raw = bytes.clone();
        raw[72..76].copy_from_slice(&slot.to_be_bytes());
        let offset = identity_offset(&raw)?;
        raw[offset + 16..offset + 20].copy_from_slice(&slot.to_be_bytes());
        assert_eq!(
            decode_playable_record(&raw, LIMITS),
            Err(PlayableError::InvalidActorSlot)
        );
    }
    Ok(())
}

fn motion(input: &PlayableRecord) -> MotionEntry {
    let actor = &input.actors.entries[0];
    MotionEntry {
        slot: actor.slot,
        revision: actor.revision,
        position_bits: [
            f64::from(actor.position.x) + 0.5,
            f64::from(actor.position.y) + 0.25,
            f64::from(actor.position.z) + 0.5,
        ]
        .map(f64::to_bits),
        vertical_velocity_bits: (-0.75f64).to_bits(),
        flags: 0x1e,
        jump_delay: 10,
    }
}

#[test]
fn typed_tool_actor_payload_keeps_identity_and_motion_associations() -> Result<(), String> {
    use ironleaf_storage::actors::StoredToolWear;
    let mut input = record();
    input.actors.entries[0].inventory[0] = Some(StoredStack {
        item: 24,
        count: 1,
        wear: Some(StoredToolWear {
            damage: 7,
            maximum: 10,
        }),
    });
    input.actors.entries[0].inventory[1] = Some(StoredStack {
        item: 23,
        count: 2,
        wear: None,
    });
    input.motions.push(motion(&input));
    let original = input.clone();
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    validate_encoded_playable_record(&bytes, LIMITS).map_err(show)?;
    assert_eq!(
        decode_playable_record(&bytes, LIMITS).map_err(show)?,
        original
    );
    for end in 0..bytes.len() {
        assert!(
            validate_encoded_playable_record(&bytes[..end], LIMITS).is_err(),
            "end{end}"
        );
    }
    let mut invalid = input.clone();
    invalid.identities[0].revision += 1;
    assert_eq!(
        encode_playable_record(&invalid, LIMITS),
        Err(PlayableError::StaleAssociation)
    );
    assert_eq!(input, original);
    Ok(())
}
fn raw_motion(entry: MotionEntry) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&entry.slot.to_be_bytes());
    bytes.extend_from_slice(&entry.revision.to_be_bytes());
    for bits in entry.position_bits {
        bytes.extend_from_slice(&bits.to_be_bytes());
    }
    bytes.extend_from_slice(&entry.vertical_velocity_bits.to_be_bytes());
    bytes.push(entry.flags);
    bytes
}
fn version_two(input: &PlayableRecord, motions: &[MotionEntry]) -> Result<Vec<u8>, String> {
    let mut legacy = input.clone();
    legacy.motions.clear();
    legacy.resources = None;
    let mut bytes = encode_playable_record(&legacy, LIMITS).map_err(show)?;
    bytes[4] = 2;
    bytes.extend_from_slice(&(motions.len() as u32).to_be_bytes());
    for entry in motions {
        bytes.extend_from_slice(&raw_motion(*entry));
    }
    Ok(bytes)
}
fn version_four(input: &PlayableRecord, motions: &[MotionEntry]) -> Result<Vec<u8>, String> {
    let mut legacy = input.clone();
    legacy.motions.clear();
    legacy.resources = None;
    let mut bytes = encode_playable_record(&legacy, LIMITS).map_err(show)?;
    bytes[4] = 4;
    bytes.extend_from_slice(&(motions.len() as u32).to_be_bytes());
    for entry in motions {
        bytes.extend_from_slice(&raw_motion(*entry));
        bytes.push(entry.jump_delay);
    }
    Ok(bytes)
}
fn rejects_motion(
    input: &PlayableRecord,
    entries: Vec<MotionEntry>,
    expected: PlayableError,
) -> Result<(), String> {
    let bytes = version_two(input, &entries)?;
    let mut invalid = input.clone();
    invalid.motions = entries;
    assert_eq!(validate_playable_record(&invalid, LIMITS), Err(expected));
    assert_eq!(
        validate_encoded_playable_record(&bytes, LIMITS),
        Err(expected)
    );
    assert_eq!(decode_playable_record(&bytes, LIMITS), Err(expected));
    let current = version_four(input, &invalid.motions)?;
    assert_eq!(
        validate_encoded_playable_record(&current, LIMITS),
        Err(expected)
    );
    assert_eq!(decode_playable_record(&current, LIMITS), Err(expected));
    Ok(())
}

#[test]
fn motion_v4_roundtrip_has_exact_trailer_and_legacy_v1_v2_remain_readable() -> Result<(), String> {
    let mut input = record();
    let legacy = encode_playable_record(&input, LIMITS).map_err(show)?;
    let legacy_decoded = decode_playable_record(&legacy, LIMITS).map_err(show)?;
    assert!(legacy_decoded.motions.is_empty());
    input.motions.push(motion(&input));
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    assert_eq!(bytes, version_four(&input, &input.motions)?);
    assert_eq!(bytes[4], 4);
    assert_eq!(bytes.len(), legacy.len() + 4 + 46);
    assert_eq!(&bytes[5..legacy.len()], &legacy[5..]);
    assert_eq!(&bytes[legacy.len()..legacy.len() + 4], &[0, 0, 0, 1]);
    assert_eq!(
        &bytes[legacy.len() + 4..bytes.len() - 1],
        raw_motion(input.motions[0])
    );
    assert_eq!(bytes[bytes.len() - 1], input.motions[0].jump_delay);
    let old = version_two(&input, &input.motions)?;
    assert_eq!(old.len(), legacy.len() + 4 + 45);
    assert_eq!(decode_playable_record(&old, LIMITS).map_err(show)?, input);
    assert_eq!(
        encode_playable_record(&decode_playable_record(&old, LIMITS).map_err(show)?, LIMITS)
            .map_err(show)?,
        bytes
    );
    assert_eq!(decode_playable_record(&bytes, LIMITS).map_err(show)?, input);
    assert_eq!(
        validate_playable_record(&input, LIMITS).map_err(show)?,
        bytes.len()
    );
    input.motions.clear();
    assert_eq!(
        encode_playable_record(&input, LIMITS).map_err(show)?,
        legacy
    );
    assert_eq!(
        encode_playable_record(&legacy_decoded, LIMITS).map_err(show)?,
        legacy
    );
    Ok(())
}

#[test]
fn cooldown_zero_through_ten_roundtrip_and_invalid_or_missing_byte_refuses() -> Result<(), String> {
    let mut input = record();
    input.motions.push(motion(&input));
    let original = input.clone();
    for jump_delay in 0..=10 {
        input.motions[0].jump_delay = jump_delay;
        let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
        assert_eq!(bytes[4], 4);
        assert_eq!(bytes.last(), Some(&jump_delay));
        assert_eq!(decode_playable_record(&bytes, LIMITS).map_err(show)?, input);
        let mut missing = bytes.clone();
        missing.pop();
        assert!(validate_encoded_playable_record(&missing, LIMITS).is_err());
        assert!(decode_playable_record(&missing, LIMITS).is_err());
    }
    for jump_delay in [11, u8::MAX] {
        input.motions[0].jump_delay = jump_delay;
        assert_eq!(
            validate_playable_record(&input, LIMITS),
            Err(PlayableError::InvalidMotionJumpDelay)
        );
        assert_eq!(
            encode_playable_record(&input, LIMITS),
            Err(PlayableError::InvalidMotionJumpDelay)
        );
        let bytes = version_four(&input, &input.motions)?;
        assert_eq!(
            validate_encoded_playable_record(&bytes, LIMITS),
            Err(PlayableError::InvalidMotionJumpDelay)
        );
        assert_eq!(
            decode_playable_record(&bytes, LIMITS),
            Err(PlayableError::InvalidMotionJumpDelay)
        );
    }
    assert_eq!(original.motions[0].jump_delay, 10);
    Ok(())
}

#[test]
fn old_v2_preserves_all_input_bits_and_migrates_unknown_timer_without_refill() -> Result<(), String>
{
    let mut input = record();
    let mut entry = motion(&input);
    entry.position_bits[1] = f64::from(input.actors.entries[0].position.y).to_bits();
    entry.vertical_velocity_bits = 0.0_f64.to_bits();
    entry.jump_delay = 3;
    for flags in 0..=0x1f {
        entry.flags = flags;
        input.motions = vec![entry];
        let before = input.clone();
        let bytes = version_two(&input, &input.motions)?;
        let mut expected = input.clone();
        expected.motions[0].jump_delay = if flags & 0x12 == 0x12 { 10 } else { 0 };
        let exact = PlayableLimits {
            maximum_bytes: bytes.len(),
            ..LIMITS
        };
        validate_encoded_playable_record(&bytes, exact).map_err(show)?;
        assert_eq!(
            decode_playable_record(&bytes, exact).map_err(show)?,
            expected
        );
        let current = encode_playable_record(&expected, LIMITS).map_err(show)?;
        assert_eq!(current.len(), bytes.len() + 1);
        assert_eq!(current[4], 4);
        assert_eq!(&current[5..current.len() - 1], &bytes[5..]);
        assert_eq!(
            decode_playable_record(&current, LIMITS).map_err(show)?,
            expected
        );
        assert_eq!(input, before);
        let mut short = exact;
        short.maximum_bytes -= 1;
        assert_eq!(
            decode_playable_record(&bytes, short),
            Err(PlayableError::ByteLimit)
        );
        for end in 0..bytes.len() {
            assert!(validate_encoded_playable_record(&bytes[..end], LIMITS).is_err());
            assert!(decode_playable_record(&bytes[..end], LIMITS).is_err());
        }
    }
    Ok(())
}

#[test]
fn motion_truncations_counts_versions_trailing_and_exact_byte_budget_refuse() -> Result<(), String>
{
    let mut input = record();
    input.motions.push(motion(&input));
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    for end in 0..bytes.len() {
        assert!(
            validate_encoded_playable_record(&bytes[..end], LIMITS).is_err(),
            "prefix {end}"
        );
        assert!(
            decode_playable_record(&bytes[..end], LIMITS).is_err(),
            "decode prefix {end}"
        );
    }
    let exact = PlayableLimits {
        maximum_bytes: bytes.len(),
        ..LIMITS
    };
    assert_eq!(
        validate_playable_record(&input, exact).map_err(show)?,
        bytes.len()
    );
    assert_eq!(decode_playable_record(&bytes, exact).map_err(show)?, input);
    let short = PlayableLimits {
        maximum_bytes: bytes.len() - 1,
        ..LIMITS
    };
    assert_eq!(
        validate_playable_record(&input, short),
        Err(PlayableError::ByteLimit)
    );
    assert_eq!(
        decode_playable_record(&bytes, short),
        Err(PlayableError::ByteLimit)
    );
    let count_offset = bytes.len() - 50;
    for count in [2, 257, u32::MAX] {
        let mut invalid = bytes.clone();
        invalid[count_offset..count_offset + 4].copy_from_slice(&count.to_be_bytes());
        assert_eq!(
            decode_playable_record(&invalid, LIMITS),
            Err(PlayableError::MotionLimit)
        );
    }
    let empty = version_two(&input, &[])?;
    assert_eq!(
        decode_playable_record(&empty, LIMITS),
        Err(PlayableError::NonCanonicalMotionTrailer)
    );
    assert_eq!(
        decode_playable_record(&version_four(&input, &[])?, LIMITS),
        Err(PlayableError::NonCanonicalMotionTrailer)
    );
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(
        decode_playable_record(&trailing, LIMITS),
        Err(PlayableError::TrailingData)
    );
    for version in [0, 6, 255] {
        let mut invalid = bytes.clone();
        invalid[4] = version;
        assert_eq!(
            decode_playable_record(&invalid, LIMITS),
            Err(PlayableError::UnsupportedVersion(version))
        );
    }
    let mut legacy_trailer = bytes.clone();
    legacy_trailer[4] = 1;
    assert_eq!(
        decode_playable_record(&legacy_trailer, LIMITS),
        Err(PlayableError::TrailingData)
    );
    Ok(())
}

#[test]
fn motion_associations_and_canonical_slot_order_are_required_before_decode() -> Result<(), String> {
    let mut input = record();
    let first = motion(&input);
    let mut actor = input.actors.entries[0].clone();
    actor.slot = 9;
    actor.revision = 99;
    input.actors.entries.push(actor);
    input.identities.push(IdentityEntry {
        key: [5; 16],
        slot: 9,
        revision: 99,
    });
    let second = MotionEntry {
        slot: 9,
        revision: 99,
        ..first
    };
    input.motions = vec![first, second];
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    assert_eq!(decode_playable_record(&bytes, LIMITS).map_err(show)?, input);
    // A subset is legal; motion ordering is by actor slot, not identity-key order.
    input.motions = vec![second];
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    assert_eq!(decode_playable_record(&bytes, LIMITS).map_err(show)?, input);
    rejects_motion(&input, vec![first, first], PlayableError::DuplicateMotion)?;
    rejects_motion(
        &input,
        vec![second, first],
        PlayableError::NonCanonicalMotionOrder,
    )?;
    rejects_motion(
        &input,
        vec![MotionEntry { slot: 8, ..first }],
        PlayableError::StaleMotionAssociation,
    )?;
    rejects_motion(
        &input,
        vec![MotionEntry {
            revision: 13,
            ..first
        }],
        PlayableError::StaleMotionAssociation,
    )?;
    rejects_motion(
        &input,
        vec![first, second, second],
        PlayableError::MotionLimit,
    )?;
    // World-only records cannot carry motion independently of actor/identity custody.
    let mut world_only = input.clone();
    world_only.actors.entries.clear();
    world_only.identities.clear();
    world_only.motions.clear();
    rejects_motion(&world_only, vec![first], PlayableError::MotionLimit)?;
    // Motion does not substitute for the preexisting identity association fence.
    let mut stale_identity = input.clone();
    stale_identity.identities[1].revision += 1;
    let mut raw = version_two(&input, &[second])?;
    let offset = identity_offset(&raw)? + 28 + 20;
    raw[offset..offset + 8].copy_from_slice(&stale_identity.identities[1].revision.to_be_bytes());
    assert_eq!(
        decode_playable_record(&raw, LIMITS),
        Err(PlayableError::StaleAssociation)
    );
    stale_identity.motions = vec![second];
    assert_eq!(
        validate_playable_record(&stale_identity, LIMITS),
        Err(PlayableError::StaleAssociation)
    );
    Ok(())
}

#[test]
fn motion_nonfinite_anchors_flags_velocity_and_grounding_reject_in_owned_and_wire_forms()
-> Result<(), String> {
    let input = record();
    let valid = motion(&input);
    for bits in [
        f64::NAN.to_bits(),
        f64::INFINITY.to_bits(),
        f64::NEG_INFINITY.to_bits(),
        f64::MAX.to_bits(),
    ] {
        for axis in 0..3 {
            let mut entry = valid;
            entry.position_bits[axis] = bits;
            rejects_motion(&input, vec![entry], PlayableError::InvalidMotionPosition)?;
        }
    }
    for axis in 0..3 {
        let mut entry = valid;
        entry.position_bits[axis] = (f64::from_bits(entry.position_bits[axis]) + 1.0).to_bits();
        rejects_motion(&input, vec![entry], PlayableError::InvalidMotionPosition)?;
    }
    for velocity in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -4.0000001,
        4.0000001,
    ] {
        rejects_motion(
            &input,
            vec![MotionEntry {
                vertical_velocity_bits: velocity.to_bits(),
                ..valid
            }],
            PlayableError::InvalidMotionVelocity,
        )?;
    }
    for flags in [0x20, 0x40, 0x80, 0xff] {
        rejects_motion(
            &input,
            vec![MotionEntry { flags, ..valid }],
            PlayableError::InvalidMotionFlags,
        )?;
    }
    rejects_motion(
        &input,
        vec![MotionEntry {
            flags: 1,
            vertical_velocity_bits: 0.0f64.to_bits(),
            ..valid
        }],
        PlayableError::InvalidGroundedMotion,
    )?;
    let mut grounded = valid;
    grounded.flags = 1;
    grounded.position_bits[1] = (-4.0f64).to_bits();
    rejects_motion(&input, vec![grounded], PlayableError::InvalidGroundedMotion)?;
    for velocity in [-4.0f64, 4.0, 0.0, -0.0] {
        let mut good = input.clone();
        good.motions = vec![MotionEntry {
            vertical_velocity_bits: velocity.to_bits(),
            ..valid
        }];
        let bytes = encode_playable_record(&good, LIMITS).map_err(show)?;
        assert_eq!(decode_playable_record(&bytes, LIMITS).map_err(show)?, good);
    }
    for velocity in [0.0f64, -0.0] {
        let mut good = input.clone();
        grounded.vertical_velocity_bits = velocity.to_bits();
        good.motions = vec![grounded];
        let bytes = encode_playable_record(&good, LIMITS).map_err(show)?;
        assert_eq!(decode_playable_record(&bytes, LIMITS).map_err(show)?, good);
    }
    Ok(())
}

#[test]
fn maximum_motion_entries_and_extreme_valid_anchors_are_bounded() -> Result<(), String> {
    let mut input = record();
    input.actors.entries.clear();
    input.identities.clear();
    for slot in 0..256u32 {
        let mut key = [0; 16];
        key[12..].copy_from_slice(&slot.to_be_bytes());
        input.actors.entries.push(StoredActor {
            slot,
            revision: u64::MAX,
            position: BlockPos {
                x: -1,
                y: i32::MIN,
                z: 16,
            },
            maximum_stack_count: 1,
            inventory: vec![],
        });
        input.identities.push(IdentityEntry {
            key,
            slot,
            revision: u64::MAX,
        });
        input.motions.push(MotionEntry {
            slot,
            revision: u64::MAX,
            position_bits: [
                (-0.5f64).to_bits(),
                f64::from(i32::MIN).to_bits(),
                16.5f64.to_bits(),
            ],
            vertical_velocity_bits: 0.0f64.to_bits(),
            flags: 0x1f,
            jump_delay: 10,
        });
    }
    let bytes = encode_playable_record(&input, LIMITS).map_err(show)?;
    let old = version_two(&input, &input.motions)?;
    assert_eq!(bytes.len(), old.len() + input.motions.len());
    assert_eq!(decode_playable_record(&old, LIMITS).map_err(show)?, input);
    assert_eq!(decode_playable_record(&bytes, LIMITS).map_err(show)?, input);
    assert_eq!(
        validate_playable_record(&input, LIMITS).map_err(show)?,
        bytes.len()
    );
    // Finite but unrepresentable actor anchor values must not saturate into range.
    let mut single = record();
    single.actors.entries[0].position.y = i32::MAX;
    let mut entry = motion(&single);
    entry.position_bits[1] = (f64::from(i32::MAX) + 1.0).to_bits();
    rejects_motion(&single, vec![entry], PlayableError::InvalidMotionPosition)?;
    Ok(())
}
