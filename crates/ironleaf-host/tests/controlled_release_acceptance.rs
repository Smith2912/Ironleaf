//! Independent finite release acceptance over public bootstrap/payload/custody paths.
//! Inputs and chunk/update decoding below do not use production packet codecs.
//! Synthetic trusted sessions are not authenticated-client or native-disk proof.
use ironleaf_host::{
    candidate_bootstrap::{BootstrapLimits, BootstrapOutput, BootstrapSpec, CandidateBootstrap},
    candidate_chunk::CandidateChunkLimits,
    gameplay_slice::{GameplayMapping, GameplaySliceLimits, ToolProjection},
    session_custody::{LIMITS, SessionCustody},
    slice::SliceHost,
};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{FractionalSessionParts, ResourceModeConfig},
    mining_harvest::HarvestPolicy,
    mining_progress::MiningTiming,
    mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
    resource_custody::ResourceSessionSnapshot,
    section_projection::ProjectionCredits,
};
use ironleaf_java::gameplay_inventory::{
    InventoryLimits, InventoryPayload, decode_inventory_payload,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_items::GroundItems,
    inventory::{Inventory, InventorySession, ItemId, Stack, ToolWear},
    player_motion::MotionProfile,
};
use ironleaf_storage::playable::{decode_playable_record, encode_playable_record};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn config() -> Result<ResourceModeConfig, String> {
    ResourceModeConfig::new(
        MiningResourceProfile::new(BlockState(9), ItemId(23), 64, ItemId(24), 131).map_err(show)?,
        MiningTiming::new(139, 10)
            .and_then(|timing| timing.with_delayed_completion(199, 14))
            .map_err(show)?,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 10,
            maximum_staged_slots: 41,
            maximum_staged_entries: 512,
        },
        8,
        128,
        2.0,
    )
    .map_err(show)
}
fn bootstrap(parts: FractionalSessionParts) -> Result<CandidateBootstrap, String> {
    let tick = parts.resources.as_ref().ok_or("resources")?.ground.tick;
    let host = SliceHost::restore_resource_mode(
        parts,
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            maximum_y: 319,
        },
        config()?,
        Some((
            MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)?,
            tick,
        )),
    )
    .map_err(show)?;
    CandidateBootstrap::new_resource_motion(
        host,
        GameplayMapping {
            default_state: BlockState(2),
            fill_state: BlockState(9),
            default_id: 0,
            fill_id: 14,
            item: ItemId(23),
            item_id: 62,
        },
        ToolProjection {
            item: ItemId(24),
            item_id: 1037,
            durability: 131,
        },
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 63,
        },
        BootstrapLimits {
            maximum_bytes: 262144,
            chunk: CandidateChunkLimits {
                maximum_output_bytes: 131072,
                maximum_cells: 98304,
                maximum_comparisons: 196608,
            },
            gameplay: GameplaySliceLimits {
                gameplay: ironleaf_java::gameplay::GameplayLimits {
                    maximum_payload_bytes: 64,
                },
                inventory: InventoryLimits {
                    maximum_payload_bytes: 512,
                },
            },
        },
        &mut ProjectionCredits {
            cells: 98304,
            comparisons: 196608,
        },
    )
    .map_err(show)
}
fn fixture(chunk: ChunkPos, local_x: u8, y: i32) -> Result<(CandidateBootstrap, BlockPos), String> {
    fixture_with_lower_material(chunk, local_x, y, false)
}
fn fixture_with_lower_material(
    chunk: ChunkPos,
    local_x: u8,
    y: i32,
    lower_material: bool,
) -> Result<(CandidateBootstrap, BlockPos), String> {
    let actor_x = if local_x < 2 {
        local_x + 2
    } else {
        local_x - 2
    };
    let support = BlockPos {
        x: chunk.x * 16 + i32::from(local_x),
        y,
        z: chunk.z * 16 + 8,
    };
    let mut entries = vec![
        (
            LocalBlockPos {
                x: actor_x,
                y: y - 1,
                z: 8,
            },
            BlockState(9),
        ),
        (
            LocalBlockPos {
                x: local_x,
                y,
                z: 8,
            },
            BlockState(9),
        ),
    ];
    if lower_material {
        entries.push((
            LocalBlockPos {
                x: local_x,
                y: y - 1,
                z: 8,
            },
            BlockState(9),
        ));
    }
    entries.sort_by_key(|entry| entry.0);
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: chunk,
            default_state: BlockState(2),
            entries,
        },
        512,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    for slot in [0, 40] {
        inventory
            .set_slot(slot, Some(Stack::new(ItemId(23), 3).map_err(show)?))
            .map_err(show)?;
    }
    inventory
        .set_slot(
            1,
            Some(Stack::tool(
                ItemId(24),
                ToolWear::new(7, 131).map_err(show)?,
            )),
        )
        .map_err(show)?;
    let ground = GroundItems::new(8, 128).map_err(show)?;
    let ledger = MiningResources::fresh(
        config()?.profile(),
        ResourceView {
            editor: &editor,
            inventory: &inventory,
            cursor: None,
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let parts = FractionalSessionParts {
        editor,
        actor: ActorState {
            position: BlockPos {
                x: chunk.x * 16 + i32::from(actor_x),
                y,
                z: chunk.z * 16 + 8,
            },
            inventory,
        },
        cursor: InventorySession::new(),
        motion: None,
        resources: Some(ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?),
    };
    Ok((bootstrap(parts)?, support))
}
fn drain(owner: &mut CandidateBootstrap) -> Result<Vec<BootstrapOutput>, String> {
    let mut packets = Vec::new();
    for _ in 0..4 {
        packets.extend(core::iter::from_fn(|| owner.pop_output()));
        // This services an existing owned interval; it never calls ordinary
        // tick() and therefore cannot manufacture new server time from reads.
        if !owner.continue_tick().map_err(show)? {
            return Ok(packets);
        }
    }
    Err("bounded owned continuation did not finish".into())
}
fn varint(out: &mut Vec<u8>, value: u32) {
    let mut remaining = value;
    loop {
        let byte = (remaining & 127) as u8;
        remaining >>= 7;
        out.push(byte | if remaining == 0 { 0 } else { 128 });
        if remaining == 0 {
            break;
        }
    }
}
fn packed(position: BlockPos) -> u64 {
    ((position.x as u64 & 0x3ffffff) << 38)
        | ((position.z as u64 & 0x3ffffff) << 12)
        | (position.y as u64 & 0xfff)
}
fn placement(hand: u8, support: BlockPos, face: u8, sequence: u32) -> Vec<u8> {
    let mut bytes = vec![hand];
    bytes.extend_from_slice(&packed(support).to_be_bytes());
    bytes.push(face);
    for _ in 0..3 {
        bytes.extend_from_slice(&0.5_f32.to_be_bytes());
    }
    bytes.extend_from_slice(&[0, 0]);
    varint(&mut bytes, sequence);
    bytes
}
fn dig(
    owner: &mut CandidateBootstrap,
    action: u8,
    target: BlockPos,
    sequence: u32,
) -> Result<(), String> {
    let mut bytes = vec![action];
    bytes.extend_from_slice(&packed(target).to_be_bytes());
    bytes.push(1);
    varint(&mut bytes, sequence);
    owner.trusted_payload(0x29, &bytes).map_err(show)?;
    drain(owner)?;
    Ok(())
}
fn load(owner: &mut CandidateBootstrap) -> Result<(), String> {
    owner
        .trusted_payload(0x0b, &1.0_f32.to_be_bytes())
        .map_err(show)?;
    owner.trusted_payload(0x2c, &[]).map_err(show)?;
    let mut bytes = Vec::new();
    varint(
        &mut bytes,
        owner.gameplay().pending_teleport().ok_or("teleport")?.id() as u32,
    );
    for p in owner.gameplay().host().position() {
        bytes.extend_from_slice(&p.to_be_bytes());
    }
    bytes.extend_from_slice(&[0; 8]);
    owner.trusted_payload(0x00, &bytes).map_err(show)?;
    drain(owner)?;
    assert!(owner.ready_for_actions());
    Ok(())
}
struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let result = self.0.get(..n).ok_or("truncated independent wire input")?;
        self.0 = &self.0[n..];
        Ok(result)
    }
    fn integer(&mut self) -> Result<usize, String> {
        let mut value = 0usize;
        for shift in (0..35).step_by(7) {
            let byte = self.take(1)?[0];
            value |= usize::from(byte & 127) << shift;
            if byte & 128 == 0 {
                return Ok(value);
            }
        }
        Err("oversized independent VarInt".into())
    }
    fn palette(&mut self, cells: usize) -> Result<Vec<usize>, String> {
        let bits = self.take(1)?[0];
        if bits == 0 {
            return Ok(vec![self.integer()?; cells]);
        }
        if !(1..=8).contains(&bits) {
            return Err("unexpected direct palette".into());
        }
        let count = self.integer()?;
        if count == 0 || count > 256 {
            return Err("palette bound".into());
        }
        let palette = (0..count)
            .map(|_| self.integer())
            .collect::<Result<Vec<_>, _>>()?;
        let lanes = 64 / usize::from(bits);
        let mut result = Vec::new();
        while result.len() < cells {
            let word = u64::from_be_bytes(self.take(8)?.try_into().map_err(show)?);
            for lane in 0..lanes {
                if result.len() == cells {
                    break;
                }
                let index = ((word >> (lane * usize::from(bits))) & ((1 << bits) - 1)) as usize;
                result.push(*palette.get(index).ok_or("palette index")?);
            }
        }
        Ok(result)
    }
}
fn chunk_cells(packets: &[BootstrapOutput], chunk: ChunkPos) -> Result<Vec<usize>, String> {
    let packet = packets
        .iter()
        .find(|p| {
            p.id() == 0x2e
                && p.as_bytes().get(..4) == Some(chunk.x.to_be_bytes().as_slice())
                && p.as_bytes().get(4..8) == Some(chunk.z.to_be_bytes().as_slice())
        })
        .ok_or("center chunk")?;
    // The restricted profile emits three fixed 37-word heightmaps (895 bytes).
    let mut input = Reader(packet.as_bytes().get(903..).ok_or("chunk header")?);
    let section_bytes = input.integer()?;
    let mut sections = Reader(input.take(section_bytes)?);
    let mut result = Vec::new();
    for _ in 0..24 {
        let occupied = u16::from_be_bytes(sections.take(2)?.try_into().map_err(show)?) as usize;
        assert_eq!(sections.take(2)?, [0, 0]);
        let blocks = sections.palette(4096)?;
        assert_eq!(occupied, blocks.iter().filter(|id| **id != 0).count());
        assert!(blocks.iter().all(|id| matches!(id, 0 | 14)));
        result.extend(blocks);
        assert_eq!(sections.palette(64)?, vec![0; 64]);
    }
    assert!(sections.0.is_empty());
    Ok(result)
}
fn index(position: BlockPos) -> usize {
    ((position.y + 64) as usize * 256)
        + position.z.rem_euclid(16) as usize * 16
        + position.x.rem_euclid(16) as usize
}
fn snapshot(owner: &CandidateBootstrap) -> Result<ChunkSnapshot, String> {
    owner
        .gameplay()
        .host()
        .editor()
        .capture_projection_source(512)
        .map_err(show)
}
fn count(owner: &CandidateBootstrap, slot: usize) -> Result<u32, String> {
    Ok(owner
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()[slot]
        .map_or(0, Stack::count))
}
fn record(owner: CandidateBootstrap) -> Result<SessionCustody, String> {
    let saved =
        SessionCustody::from_motion_parts(owner.into_session_parts().map_err(show)?, [7; 16]);
    let record = saved.record([3; 16]).map_err(show)?;
    let encoded = encode_playable_record(&record, LIMITS).map_err(show)?;
    assert_eq!(encoded.get(4), Some(&5));
    let decoded = decode_playable_record(&encoded, LIMITS).map_err(show)?;
    assert_eq!(decoded, record);
    assert_eq!(
        encode_playable_record(&decoded, LIMITS).map_err(show)?,
        encoded
    );
    SessionCustody::from_record(&decoded, 1).map_err(show)
}

#[test]
fn native_bootstrap_placement_and_record_resume_agree_for_both_hands_all_faces_and_signed_chunks()
-> Result<(), String> {
    // Expected offsets are literal protocol facts, never the production face helper.
    let offsets = [
        (0, -1, 0),
        (0, 1, 0),
        (0, 0, -1),
        (0, 0, 1),
        (-1, 0, 0),
        (1, 0, 0),
    ];
    for (chunk, y) in [
        (ChunkPos { x: 0, z: 0 }, 1),
        (ChunkPos { x: -1, z: -1 }, -2),
    ] {
        for hand in [0, 1] {
            for (face, (dx, dy, dz)) in offsets.into_iter().enumerate() {
                let (mut owner, support) = fixture(chunk, 10, y)?;
                let initial = drain(&mut owner)?;
                let before_wire = chunk_cells(&initial, chunk)?;
                assert_eq!(before_wire[index(support)], 14);
                let inventory = initial.iter().find(|p| p.id() == 0x12).ok_or("inventory")?;
                let InventoryPayload::Content(content) = decode_inventory_payload(
                    0x12,
                    inventory.as_bytes(),
                    InventoryLimits {
                        maximum_payload_bytes: 512,
                    },
                )
                .map_err(show)?
                else {
                    return Err("content".into());
                };
                assert_eq!(
                    content.slots[37].map(|s| (s.item_id, s.count, s.damage)),
                    Some((1037, 1, Some(7)))
                );
                load(&mut owner)?;
                if hand == 1 {
                    owner
                        .trusted_payload(0x36, &1_i16.to_be_bytes())
                        .map_err(show)?;
                    drain(&mut owner)?;
                }
                let before = snapshot(&owner)?;
                let world_revision = owner.gameplay().host().editor().revision();
                let target = BlockPos {
                    x: support.x + dx,
                    y: support.y + dy,
                    z: support.z + dz,
                };
                assert_eq!(before_wire[index(target)], 0);
                owner
                    .trusted_payload(0x42, &placement(hand, support, face as u8, 1))
                    .map_err(show)?;
                let packets = drain(&mut owner)?;
                let updates = packets
                    .iter()
                    .filter(|p| p.id() == 0x08)
                    .map(|p| {
                        let mut input = Reader(p.as_bytes());
                        let position = u64::from_be_bytes(input.take(8)?.try_into().map_err(show)?);
                        let state = input.integer()?;
                        assert!(input.0.is_empty());
                        Ok((position, state))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                assert_eq!(updates, [(packed(support), 14), (packed(target), 14)]);
                assert_eq!(count(&owner, if hand == 0 { 0 } else { 40 })?, 2);
                assert_eq!(count(&owner, if hand == 0 { 40 } else { 0 })?, 3);
                assert_eq!(
                    owner.gameplay().host().editor().revision(),
                    world_revision + 1
                );
                let after = snapshot(&owner)?;
                let mut expected = before;
                expected.entries.push((
                    LocalBlockPos {
                        x: target.x.rem_euclid(16) as u8,
                        y: target.y,
                        z: target.z.rem_euclid(16) as u8,
                    },
                    BlockState(9),
                ));
                expected.entries.sort_by_key(|entry| entry.0);
                assert_eq!(after, expected);
                let saved = record(owner)?;
                assert_eq!(
                    saved
                        .resource_snapshot()
                        .ok_or("ledger")?
                        .ledger
                        .material_budget,
                    8
                );
                assert_eq!(
                    saved.actor().inventory.slots()[1]
                        .and_then(Stack::wear)
                        .map(|w| w.damage()),
                    Some(7)
                );
                let mut resumed = bootstrap(saved.into_parts())?;
                let resumed_wire = chunk_cells(&drain(&mut resumed)?, chunk)?;
                let mut expected_wire = before_wire;
                expected_wire[index(target)] = 14;
                assert_eq!(resumed_wire, expected_wire);
                assert_eq!(count(&resumed, if hand == 0 { 0 } else { 40 })?, 2);
            }
        }
    }
    Ok(())
}

#[test]
fn adjacent_unowned_chunk_refuses_without_debit_or_extra_cell() -> Result<(), String> {
    for (chunk, local_x, face) in [
        (ChunkPos { x: 0, z: 0 }, 15, 5),
        (ChunkPos { x: -1, z: -1 }, 0, 4),
    ] {
        for hand in [0, 1] {
            let (mut owner, support) = fixture(chunk, local_x, 1)?;
            drain(&mut owner)?;
            load(&mut owner)?;
            let before = snapshot(&owner)?;
            owner
                .trusted_payload(0x42, &placement(hand, support, face, 1))
                .map_err(show)?;
            drain(&mut owner)?;
            assert_eq!(snapshot(&owner)?, before);
            assert_eq!((count(&owner, 0)?, count(&owner, 40)?), (3, 3));
            assert_eq!(owner.gameplay().host().editor().revision(), 0);
        }
    }
    Ok(())
}

#[test]
fn malformed_pending_output_and_replayed_packets_cannot_repeat_placement() -> Result<(), String> {
    let (mut owner, support) = fixture(ChunkPos { x: 0, z: 0 }, 10, 1)?;
    let packet = placement(0, support, 1, 1);
    let original = snapshot(&owner)?;
    assert!(owner.trusted_payload(0x42, &packet).is_err());
    assert_eq!(snapshot(&owner)?, original);
    drain(&mut owner)?;
    load(&mut owner)?;
    let inputs = owner.gameplay().accepted_inputs();
    for malformed in [&packet[..packet.len() - 1], &[0xff][..]] {
        assert!(owner.trusted_payload(0x42, malformed).is_err());
        assert_eq!(snapshot(&owner)?, original);
        assert_eq!(owner.gameplay().accepted_inputs(), inputs);
    }
    owner.trusted_payload(0x42, &packet).map_err(show)?;
    let placed = snapshot(&owner)?;
    let committed_inputs = owner.gameplay().accepted_inputs();
    assert!(
        owner
            .trusted_payload(0x42, &placement(0, support, 0, 2))
            .is_err()
    );
    assert_eq!(snapshot(&owner)?, placed);
    drain(&mut owner)?;
    assert!(owner.trusted_payload(0x42, &packet).is_err());
    assert_eq!(snapshot(&owner)?, placed);
    assert_eq!(owner.gameplay().accepted_inputs(), committed_inputs);
    assert_eq!(count(&owner, 0)?, 2);
    Ok(())
}

#[test]
fn delayed_harvest_preserves_the_trusted_flat_movement_tick() -> Result<(), String> {
    let (mut owner, support) = fixture(ChunkPos { x: 0, z: 0 }, 10, 1)?;
    drain(&mut owner)?;
    load(&mut owner)?;
    owner
        .trusted_payload(0x36, &1_i16.to_be_bytes())
        .map_err(show)?;
    drain(&mut owner)?;
    // Original protocol start and early stop, with no client-generated tick credit.
    for (action, sequence) in [(0, 1), (3, 2)] {
        let mut bytes = vec![action];
        bytes.extend_from_slice(&packed(support).to_be_bytes());
        bytes.push(1);
        varint(&mut bytes, sequence);
        owner.trusted_payload(0x29, &bytes).map_err(show)?;
        drain(&mut owner)?;
    }
    for next in 1..=14 {
        owner.tick().map_err(show)?;
        drain(&mut owner)?;
        assert_eq!(owner.gameplay().host().motion_tick(), Some(next));
    }
    let origin = owner.gameplay().host().position();
    // Each call below represents a DISTINCT trusted scheduling interval. Two
    // client reports alone must never manufacture a second interval of credit.
    for (interval, distance) in [(15, 0.2), (16, 0.4)] {
        let position = [origin[0] + distance, origin[1], origin[2]];
        let mut bytes = Vec::new();
        for coordinate in position {
            bytes.extend_from_slice(&coordinate.to_be_bytes());
        }
        bytes.push(1); // grounded, no horizontal-collision assertion
        owner.trusted_payload(0x1e, &bytes).map_err(show)?;
        assert!(owner.gameplay().pending_teleport().is_none());
        owner.tick().map_err(show)?;
        drain(&mut owner)?;
        // A harvest output bundle must not consume an elapsed model interval
        // while leaving the prior movement stamp behind.
        assert_eq!(owner.gameplay().host().motion_tick(), Some(interval));
        assert_eq!(owner.gameplay().host().position(), position);
    }
    assert_eq!(
        owner
            .gameplay()
            .host()
            .editor()
            .block(support)
            .map_err(show)?,
        BlockState(2)
    );
    assert_eq!(owner.gameplay().host().ground_items().len(), 1);
    assert_eq!(
        owner
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[1]
            .and_then(Stack::wear)
            .map(|wear| wear.damage()),
        Some(8)
    );
    Ok(())
}

#[test]
fn earlier_drop_pickup_preserves_the_unchanged_tool_next_mining_attempt() -> Result<(), String> {
    let (mut owner, first) = fixture_with_lower_material(ChunkPos { x: 0, z: 0 }, 10, 1, true)?;
    drain(&mut owner)?;
    load(&mut owner)?;
    owner
        .trusted_payload(0x36, &1_i16.to_be_bytes())
        .map_err(show)?;
    drain(&mut owner)?;
    dig(&mut owner, 0, first, 1)?;
    for _ in 0..10 {
        owner.tick().map_err(show)?;
        drain(&mut owner)?;
    }
    dig(&mut owner, 3, first, 2)?;
    assert_eq!(
        owner
            .gameplay()
            .host()
            .editor()
            .block(first)
            .map_err(show)?,
        BlockState(2)
    );
    assert_eq!(owner.gameplay().host().ground_items().len(), 1);
    let second = BlockPos {
        y: first.y - 1,
        ..first
    };
    dig(&mut owner, 0, second, 3)?;
    // Drop A becomes available at20 and is picked up in the following trusted
    // interval while B's existing attempt is still active. No new START follows.
    for interval in 11..=21 {
        owner.tick().map_err(show)?;
        drain(&mut owner)?;
        assert_eq!(owner.gameplay().host().motion_tick(), Some(interval));
    }
    assert!(owner.gameplay().host().ground_items().is_empty());
    assert_eq!(count(&owner, 0)?, 4);
    dig(&mut owner, 3, second, 4)?;
    assert_eq!(
        owner
            .gameplay()
            .host()
            .editor()
            .block(second)
            .map_err(show)?,
        BlockState(2)
    );
    assert_eq!(owner.gameplay().host().ground_items().len(), 1);
    assert_eq!(
        owner
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[1]
            .and_then(Stack::wear)
            .map(|wear| wear.damage()),
        Some(9)
    );
    let saved = record(owner)?;
    assert_eq!(
        saved
            .resource_snapshot()
            .ok_or("ledger")?
            .ledger
            .material_budget,
        9
    );
    assert_eq!(
        saved.actor().inventory.slots()[0].map(Stack::count),
        Some(4)
    );
    Ok(())
}
