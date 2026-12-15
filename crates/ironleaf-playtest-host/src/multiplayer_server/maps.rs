//! Scale-zero maps. Sample resident chunks only. Each refresh scans at most
//! one 16 x 16 tile per holder and sends only the explored map to that client.
use super::*;
use gameplay_inventory::ItemDataComponent;
use multiplayer_packets::{MapDecorationWire, MapPatchWire};

use ironleaf_storage::region_checkpoint::{FIRST_SURVEY_ID, SURVEY_PIXELS, StoredSurvey};

fn map_id(stack: &RuntimeItemStack) -> Option<i32> {
    if vanilla_items::item_name(stack.item) != Some("filled_map") {
        return None;
    }
    stack
        .to_java_stack()
        .added_components
        .iter()
        .find_map(|c| match c {
            ItemDataComponent::MapId(id) => Some(*id),
            _ => None,
        })
}

impl MultiplayerWorld {
    pub(super) fn create_map(&mut self, eid: i32, slot: usize) -> Option<()> {
        if !self.coordinator.runtime_mut().can_add_survey() {
            return None;
        }
        let p = self.players.get(&eid)?;
        let uuid = p.uuid;
        let dim = p.dimension;
        let center = p.current_chunk();
        let origin = ChunkPos {
            x: (center.x + 4).div_euclid(8) * 8 - 4,
            z: (center.z + 4).div_euclid(8) * 8 - 4,
        };
        let mut java =
            RuntimeItemStack::new(vanilla_items::item_from_name("filled_map")?, 1).to_java_stack();
        let id = FIRST_SURVEY_ID + self.coordinator.runtime().surveys.len() as i32;
        java.added_components.push(ItemDataComponent::MapId(id));
        let stack = RuntimeItemStack::from_java_stack(&java)?;
        if map_id(&stack) != Some(id)
            || !self
                .coordinator
                .runtime_mut()
                .exchange_one(uuid, slot, stack)
                .ok()?
        {
            return None;
        }
        let rt = self.coordinator.runtime_mut();
        rt.surveys.push(StoredSurvey {
            dim,
            origin,
            colors: vec![0; SURVEY_PIXELS],
        });
        rt.set_survey_budget();
        self.coordinator.mark_dirty();
        self.flush_runtime_events_for_player(uuid);
        self.broadcast_equipment_in_dim(eid);
        self.refresh_map(eid, id, true);
        Some(())
    }
    pub(super) fn update_maps(&mut self) {
        let holders: Vec<_> = self
            .players
            .values()
            .filter(|p| !p.dead && !p.pending_disconnect)
            .filter_map(|p| {
                let rp = self.coordinator.runtime().players.get(&p.uuid)?;
                let id = rp
                    .held_item()
                    .and_then(map_id)
                    .or_else(|| rp.slots[40].as_ref().and_then(map_id))?;
                Some((p.entity_id, id))
            })
            .collect();
        for (eid, id) in holders {
            self.refresh_map(eid, id, false);
        }
    }
    fn refresh_map(&mut self, eid: i32, id: i32, initial: bool) {
        let Some(p) = self.players.get(&eid) else {
            return;
        };
        let Some(index) = id
            .checked_sub(FIRST_SURVEY_ID)
            .and_then(|i| usize::try_from(i).ok())
            .filter(|&i| i < self.coordinator.runtime().surveys.len())
        else {
            if !p.reported_missing_map
                && let Ok(frame) = encode_system_chat_frame(
                    "This map has no saved survey. Its item and ID are preserved.",
                )
                && let Some(player) = self.players.get_mut(&eid)
            {
                player.reported_missing_map = true;
                player.push_frame(frame);
            }
            return;
        };
        let rt = self.coordinator.runtime_mut();
        let map = &mut rt.surveys[index];
        if p.dimension != map.dim {
            return;
        }
        let tile = if initial {
            p.current_chunk()
        } else {
            let i = i32::from(self.map_cursors[index]);
            self.map_cursors[index] = ((i + 1) % 64) as u8;
            ChunkPos {
                x: map.origin.x + i % 8,
                z: map.origin.z + i / 8,
            }
        };
        let ox = (tile.x - map.origin.x) * 16;
        let oz = (tile.z - map.origin.z) * 16;
        let mut changed = false;
        if (0..128).contains(&ox)
            && (0..128).contains(&oz)
            && p.sent_chunks.contains(&tile)
            && let Some(sections) = rt
                .dimensions
                .dimension(map.dim)
                .store()
                .chunk_section_views(tile)
        {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    let index = (oz as usize + z as usize) * 128 + ox as usize + x as usize;
                    let mut color = 0;
                    'column: for section in sections.iter().rev() {
                        if section.non_default(BlockState(0)) == 0 {
                            continue;
                        }
                        for y in (0..16).rev() {
                            let Some(state) = section.get(x, y, z) else {
                                continue;
                            };
                            if state.0 != 0
                                && let Some(meta) =
                                    vanilla_blocks::state_to_block(VanillaBlockState(state.0))
                                        .and_then(vanilla_blocks::block_meta)
                                && meta.map_color != 0
                            {
                                color = meta.map_color.saturating_mul(4).saturating_add(2);
                                break 'column;
                            }
                        }
                    }
                    changed |= map.colors[index] != color;
                    map.colors[index] = color;
                }
            }
        }
        let dx = (p.position[0] - f64::from(map.origin.x * 16 + 64)) * 2.;
        let dz = (p.position[2] - f64::from(map.origin.z * 16 + 64)) * 2.;
        let marker = MapDecorationWire {
            decoration_type_id: 0,
            x: dx as i8,
            y: dz as i8,
            rot: ((p.yaw / 22.5).round() as i32 & 15) as i8,
            name: None,
        };
        let color_patch = Some(MapPatchWire {
            start_x: 0,
            start_y: 0,
            width: 128,
            height: 128,
            map_colors: map.colors.clone(),
        });
        if changed {
            self.coordinator.mark_dirty();
        }
        self.send_packet(
            eid,
            ClientboundMultiplayer::MapItemData {
                map_id: id,
                scale: 0,
                locked: false,
                decorations: Some(vec![marker]),
                color_patch,
            },
        );
    }
}
