//! Original native-constructor/controller/codec regressions, with no actual
//! client, account, listener, live save or reference execution. Codec fixtures
//! use a synthetic confirmed epoch1; they do not claim actual disk durability.
use super::*;
use crate::yard_policy::YardPolicy;
use ironleaf_java::{
    chunk_semantics::{ChunkGeometry, SemanticLimits, decode_heightmaps},
    gameplay::ClientboundGameplay,
    packed_position,
    section_wire::{SectionLimits, decode_section_with_fill_id},
};
use ironleaf_sim::inventory::InventoryAction;
use ironleaf_storage::playable::{decode_playable_record, encode_playable_record};

fn length(bytes: &[u8], offset: &mut usize) -> Result<usize, String> {
    let mut value = 0usize;
    for shift in (0..35).step_by(7) {
        let byte = *bytes.get(*offset).ok_or("length")?;
        *offset += 1;
        value |= usize::from(byte & 127) << shift;
        if byte & 128 == 0 {
            return Ok(value);
        }
    }
    Err("length overflow".into())
}
fn palette_end(bytes: &[u8], offset: &mut usize, cells: usize) -> Result<(), String> {
    let bits = *bytes.get(*offset).ok_or("bits")?;
    *offset += 1;
    if bits == 0 {
        length(bytes, offset)?;
    } else {
        if !(1..=8).contains(&bits) {
            return Err("indirect bits".into());
        }
        let entries = length(bytes, offset)?;
        if entries > 256 {
            return Err("palette cap".into());
        }
        for _ in 0..entries {
            length(bytes, offset)?;
        }
        *offset = offset
            .checked_add(cells.div_ceil(64 / usize::from(bits)) * 8)
            .ok_or("palette end")?;
    }
    if *offset > bytes.len() {
        return Err("palette truncation".into());
    }
    Ok(())
}
struct WireChunk {
    blocks: Vec<i32>,
    heights: [u16; 256],
}
impl WireChunk {
    fn at(&self, p: BlockPos) -> Result<i32, String> {
        if !(0..16).contains(&p.x) || !(0..16).contains(&p.z) || !(-64..320).contains(&p.y) {
            return Err("cell bounds".into());
        }
        self.blocks
            .get((p.y + 64) as usize * 256 + p.z as usize * 16 + p.x as usize)
            .copied()
            .ok_or("cell".into())
    }
}
fn primary_chunk(b: &mut CandidateBootstrap, fill: i32) -> Result<WireChunk, String> {
    let mut primary = None;
    while let Some(packet) = b.pop_output() {
        if packet.id() != 0x2e || packet.as_bytes().get(..8) != Some(&[0; 8]) {
            continue;
        }
        if primary.is_some() {
            return Err("duplicate primary".into());
        }
        let bytes = packet.as_bytes();
        let geometry = ChunkGeometry::new(-64, 384).map_err(show)?;
        let maps = decode_heightmaps(
            bytes.get(8..903).ok_or("maps")?,
            geometry,
            SemanticLimits { maximum_bytes: 895 },
        )
        .map_err(show)?;
        let mut heights = None;
        for map in maps.maps() {
            let values = map.values(geometry).map_err(show)?;
            if let Some(first) = heights {
                assert_eq!(values, first);
            }
            heights = Some(values);
        }
        let mut offset = 903;
        let total = length(bytes, &mut offset)?;
        let end = offset.checked_add(total).ok_or("section end")?;
        let mut blocks = Vec::with_capacity(98304);
        for _ in 0..24 {
            let start = offset;
            offset += 4;
            palette_end(bytes, &mut offset, 4096)?;
            palette_end(bytes, &mut offset, 64)?;
            let section = decode_section_with_fill_id(
                bytes.get(start..offset).ok_or("section")?,
                fill,
                SectionLimits {
                    maximum_bytes: 2058,
                    maximum_cells: 4160,
                    maximum_comparisons: 1_049_088,
                },
            )
            .map_err(show)?;
            assert_eq!(section.fluid_count, 0);
            blocks.extend_from_slice(&section.blocks);
        }
        assert_eq!(offset, end);
        assert_eq!(bytes.get(end), Some(&0));
        primary = Some(WireChunk {
            blocks,
            heights: heights.ok_or("heightmaps")?,
        });
    }
    primary.ok_or("primary chunk missing".into())
}
fn use_on(hand: u8, sequence: i32) -> Result<ServerboundGameplay, String> {
    Ok(ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
        hand,
        sequence,
        packed_position: packed_position::pack(9, 0, 8).map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
    }))
}

#[test]
fn normal_surface_preview_projects_generated_cells_and_a_clear_sprint_lane() -> Result<(), String> {
    let (_, mut bootstrap) = crate::assembly::assemble_normal_surface_preview(
        POLICY,
        crate::yard_policy::YardPolicy::Legacy8,
    )?;
    let host = bootstrap.gameplay().host();
    let [x, y, z] = host.position();
    let spawn = BlockPos {
        x: x.floor() as i32,
        y: y as i32,
        z: z.floor() as i32,
    };
    assert_eq!([x.fract(), y.fract(), z.fract()], [0.5, 0.0, 0.5]);
    assert!(host.motion_snapshot().ok_or("spawn motion")?.grounded);

    let wire = primary_chunk(&mut bootstrap, 14)?;
    assert_eq!(
        wire.blocks.iter().filter(|&&state| state == 14).count(),
        768
    );
    assert_eq!(wire.heights.iter().min(), Some(&119));
    assert_eq!(wire.heights.iter().max(), Some(&130));
    for delta in 0..7 {
        let x = spawn.x + delta;
        let z = spawn.z;
        assert_eq!(
            wire.at(BlockPos {
                x,
                y: spawn.y - 1,
                z
            })?,
            14
        );
        assert_eq!(wire.at(BlockPos { x, y: spawn.y, z })?, 0);
        assert_eq!(
            wire.at(BlockPos {
                x,
                y: spawn.y + 1,
                z
            })?,
            0
        );
    }
    Ok(())
}

#[test]
fn native_yard_initial_support_place_and_v3_rebootstrap_use_cobble_for_both_hands_and_profiles()
-> Result<(), String> {
    let support = BlockPos { x: 9, y: 0, z: 8 };
    let target = BlockPos { x: 9, y: 1, z: 8 };
    for policy in [YardPolicy::Legacy8, YardPolicy::Material64] {
        for hand in [0, 1] {
            let (_, mut template) = crate::assembly::assemble_resource_yard_with_policy(
                POLICY,
                crate::assembly::resource_yard_motion_profile()?,
                policy,
            )?;
            let fresh = primary_chunk(&mut template, 14)?;
            assert_eq!(fresh.at(support)?, 14);
            assert_eq!(fresh.at(target)?, 0);
            assert_eq!(fresh.heights[8 * 16 + 9], 65);
            let config = template
                .gameplay()
                .host()
                .resource_config()
                .ok_or("config")?;
            let mut host = SliceHost::restore_resource_mode(
                template.into_session_parts().map_err(show)?,
                context(),
                config,
                Some((crate::assembly::resource_yard_motion_profile()?, 0)),
            )
            .map_err(show)?;
            if hand == 1 {
                host.prepare_inventory(InventoryAction::SwapOffhand { slot: 0 })
                    .map_err(show)?
                    .commit();
            }
            let saved = SessionCustody::from_motion_parts(
                host.into_motion_session_parts().map_err(show)?,
                ID,
            );
            let saved = decoded(&record(&saved)?)?;
            let (_, template) = crate::assembly::assemble_resource_yard_with_policy(
                POLICY,
                crate::assembly::resource_yard_motion_profile()?,
                policy,
            )?;
            let mut b = crate::assembly::bootstrap_from_template(&saved, &template)?;
            let initial = primary_chunk(&mut b, 14)?;
            assert_eq!(initial.at(support)?, 14);
            assert_eq!(initial.at(target)?, 0);
            assert_eq!(initial.heights[8 * 16 + 9], 65);
            ready_bootstrap(&mut b)?;
            let before_world = b
                .gameplay()
                .host()
                .editor()
                .capture_projection_source(1024)
                .map_err(show)?;
            let before_revision = b.gameplay().host().editor().revision();
            let before_inventory = b.gameplay().host().actor().map_err(show)?.inventory.clone();
            let before_resources = b
                .gameplay()
                .host()
                .resource_snapshot()
                .map_err(show)?
                .ok_or("resources")?;
            let before_cursor = b.gameplay().host().cursor();
            let value = use_on(hand, 1)?;
            let payload = gameplay::encode_serverbound(
                &value,
                GameplayLimits {
                    maximum_payload_bytes: 64,
                },
            )
            .map_err(show)?;
            b.trusted_payload(value.id(), payload.as_bytes())
                .map_err(show)?;
            let mut updates = Vec::new();
            while let Some(packet) = b.pop_output() {
                if packet.id() == 8 {
                    updates.push(
                        gameplay::decode_clientbound(
                            8,
                            packet.as_bytes(),
                            GameplayLimits {
                                maximum_payload_bytes: 64,
                            },
                        )
                        .map_err(show)?,
                    );
                }
            }
            assert_eq!(
                updates,
                [
                    ClientboundGameplay::BlockUpdate {
                        packed_position: packed_position::pack(9, 0, 8).map_err(show)?,
                        state_id: 14
                    },
                    ClientboundGameplay::BlockUpdate {
                        packed_position: packed_position::pack(9, 1, 8).map_err(show)?,
                        state_id: 14
                    },
                ]
            );
            let after_world = b
                .gameplay()
                .host()
                .editor()
                .capture_projection_source(1024)
                .map_err(show)?;
            let mut expected_world = before_world;
            expected_world
                .entries
                .push((LocalBlockPos { x: 9, y: 1, z: 8 }, BlockState(9)));
            expected_world.entries.sort_by_key(|entry| entry.0);
            assert_eq!(after_world, expected_world); // Exactly one new cell, support retained.
            assert_eq!(b.gameplay().host().editor().revision(), before_revision + 1);
            let source = if hand == 0 { 0 } else { 40 };
            for (slot, actual) in b
                .gameplay()
                .host()
                .actor()
                .map_err(show)?
                .inventory
                .slots()
                .iter()
                .enumerate()
            {
                if slot == source {
                    assert_eq!(actual.map(|s| s.count()), Some(7));
                } else {
                    assert_eq!(*actual, before_inventory.slots()[slot]);
                }
            }
            assert_eq!(b.gameplay().host().cursor(), before_cursor);
            let after_resources = b
                .gameplay()
                .host()
                .resource_snapshot()
                .map_err(show)?
                .ok_or("resources")?;
            assert_eq!(after_resources.ground, before_resources.ground);
            assert_eq!(after_resources.ledger.material_budget, 791);
            assert_eq!(
                after_resources.ledger.spent_wear,
                before_resources.ledger.spent_wear
            );
            // A stale repeat cannot edit/debit twice.
            assert!(b.trusted_payload(value.id(), payload.as_bytes()).is_err());
            assert_eq!(
                b.gameplay()
                    .host()
                    .editor()
                    .capture_projection_source(1024)
                    .map_err(show)?,
                after_world
            );
            let saved = custody(b)?;
            let encoded =
                encode_playable_record(&record(&saved)?, ironleaf_host::session_custody::LIMITS)
                    .map_err(show)?;
            let record = decode_playable_record(&encoded, ironleaf_host::session_custody::LIMITS)
                .map_err(show)?;
            let restored = SessionCustody::from_record(&record, 1).map_err(show)?;
            assert_eq!(restored.actor().inventory, saved.actor().inventory);
            assert_eq!(restored.resource_snapshot(), saved.resource_snapshot());
            let mut rebuilt = crate::assembly::bootstrap_from_template(&restored, &template)?;
            let wire = primary_chunk(&mut rebuilt, 14)?;
            assert_eq!(wire.at(support)?, 14);
            assert_eq!(wire.at(target)?, 14);
            assert_eq!(wire.heights[8 * 16 + 9], 66);
        }
    }
    Ok(())
}

#[test]
fn ordinary_native_bootstrap_retains_stone_and_original_heights() -> Result<(), String> {
    let (_, mut b) = crate::assembly::assemble()?;
    let chunk = primary_chunk(&mut b, 1)?;
    assert_eq!(b.gameplay().mapping().fill_id, 1);
    assert_eq!(chunk.at(BlockPos { x: 9, y: 0, z: 8 })?, 1);
    assert_eq!(chunk.at(BlockPos { x: 9, y: 1, z: 8 })?, 0);
    assert_eq!(chunk.heights[8 * 16 + 9], 65);
    Ok(())
}
