use super::*;
use crate::vanilla_recipes::{
    BREWING_RECIPES, CraftingGrid, CraftingSlotItem, find_crafting_recipe, vanilla_fuel_burn_ticks,
};

// A double chest always exposes its right half first, independently of
// which half faces the hopper. Only join a matching reciprocal pair.
pub(super) fn container_parts(
    world: &dyn WorldAccess,
    pos: BlockPos,
) -> (BlockPos, Option<BlockPos>) {
    let single = (pos, None);
    let Ok(state) = world.get_block(pos) else {
        return single;
    };
    let Some(id) = state_to_block(state) else {
        return single;
    };
    if !matches!(block_name(id), "chest" | "trapped_chest")
        && !ironleaf_model::tags::has_block_tag(state, "copper_chests")
    {
        return single;
    }
    let Some(facing) = state_facing(state) else {
        return single;
    };
    let (dir, other) = match get_property(state, "type") {
        Some("left") => (facing.clock_wise(), "right"),
        Some("right") => (facing.counter_clock_wise(), "left"),
        _ => return single,
    };
    let partner = dir.offset(pos);
    if !world.get_block(partner).is_ok_and(|s| {
        state_to_block(s) == Some(id)
            && state_facing(s) == Some(facing)
            && get_property(s, "type") == Some(other)
    }) {
        return single;
    }
    if other == "right" {
        (partner, Some(pos))
    } else {
        (pos, Some(partner))
    }
}

#[derive(Default)]
pub(super) struct Components {
    pub(super) empty_armor: HashMap<(BlockPos, items::EquipSlot), [u8; 16]>,
    pub(super) equipped: Vec<([u8; 16], items::EquipSlot, StackOrigin)>,
    pub(super) inputs: HashMap<(BlockPos, usize), CraftingSlotItem>,
    pub(super) placed: Vec<(BlockPos, StackOrigin)>,
    results: Vec<(crate::vanilla_recipes::CraftingOutput, Option<StackOrigin>)>,
    ejected: Vec<(i32, StackOrigin)>,
}
impl RedstoneEngine {
    pub fn offer_armor_slot(&mut self, pos: BlockPos, slot: items::EquipSlot, player: [u8; 16]) {
        if self.automation.empty_armor.len() < 2048 {
            self.automation
                .empty_armor
                .entry((pos, slot))
                .or_insert(player);
        }
    }

    pub fn take_equipped_stacks(&mut self) -> Vec<([u8; 16], items::EquipSlot, StackOrigin)> {
        self.automation.empty_armor.clear();
        std::mem::take(&mut self.automation.equipped)
    }

    pub fn set_automation_input(
        &mut self,
        pos: BlockPos,
        slot: usize,
        item: Option<CraftingSlotItem>,
    ) {
        if let Some(item) = item {
            self.automation.inputs.insert((pos, slot), item);
        } else {
            self.automation.inputs.remove(&(pos, slot));
        }
    }
    pub fn take_recipe_outputs(
        &mut self,
    ) -> Vec<(crate::vanilla_recipes::CraftingOutput, Option<StackOrigin>)> {
        std::mem::take(&mut self.automation.results)
    }
    pub fn take_ejected_stacks(&mut self) -> Vec<(i32, StackOrigin)> {
        std::mem::take(&mut self.automation.ejected)
    }
    pub fn take_placed_containers(&mut self) -> Vec<(BlockPos, StackOrigin)> {
        std::mem::take(&mut self.automation.placed)
    }
    pub(super) fn record_ejection(&mut self, eid: u64, origin: StackOrigin) {
        if self.automation.ejected.len() < MAX_REDSTONE_TICKS_PER_TICK
            && let Ok(id) = i32::try_from(eid)
        {
            self.automation.ejected.push((id, origin));
        }
    }

    pub fn crafting_remaining(&self, pos: BlockPos) -> u8 {
        self.crafting_until.get(&pos).map_or(0, |until| {
            until.saturating_sub(self.current_tick).min(6) as u8
        })
    }
    pub fn restore_crafting(&mut self, pos: BlockPos, remaining: u8, tick: u64) {
        if (1..=6).contains(&remaining) {
            self.crafting_until
                .insert(pos, tick.saturating_add(u64::from(remaining)));
        }
    }
    pub fn set_tool_damage(&mut self, pos: BlockPos, slot: usize, damage: Option<u16>) {
        if let Some(n) = damage {
            self.tool_damage.insert((pos, slot), n);
        } else {
            self.tool_damage.remove(&(pos, slot));
        }
    }
    pub fn tool_damage(&self, pos: BlockPos, slot: usize) -> Option<u16> {
        self.tool_damage.get(&(pos, slot)).copied()
    }
    pub(super) fn wear_tool(&mut self, pos: BlockPos, slot: usize, item: VanillaItemId) {
        let damage = self.tool_damage(pos, slot).unwrap_or(0).saturating_add(1);
        if damage >= items::max_damage(item) {
            self.tool_damage.remove(&(pos, slot));
            self.shrink_container_slot(pos, slot, 1);
        } else {
            self.tool_damage.insert((pos, slot), damage);
            self.protected.insert((pos, slot));
        }
    }
    pub fn set_crafter_disabled(&mut self, pos: BlockPos, mask: u16) {
        self.disabled.insert(pos, mask & 0x1ff);
    }

    pub fn set_slot_protected(&mut self, pos: BlockPos, slot: usize, protected: bool) {
        if protected {
            self.protected.insert((pos, slot));
        } else {
            self.protected.remove(&(pos, slot));
        }
    }

    pub fn track_ground_stack(&mut self, id: i32, pos: BlockPos, item: VanillaItemId, count: u8) {
        self.track_item_entity(id, pos, item, count, false);
    }
    pub fn track_item_entity(
        &mut self,
        id: i32,
        pos: BlockPos,
        item: VanillaItemId,
        count: u8,
        components: bool,
    ) {
        if count > 0 && self.ground_items.len() < 4096 {
            self.ground_items.push(GroundItem {
                components,
                id: Some(id),
                pos,
                item,
                count,
            });
        }
    }
    pub fn take_stack_origins(&mut self) -> HashMap<(BlockPos, usize), StackOrigin> {
        std::mem::take(&mut self.moved_stacks)
    }

    pub(super) fn move_one(
        &mut self,
        world: &dyn WorldAccess,
        src: (BlockPos, usize),
        target: BlockPos,
        item: VanillaItemId,
        face: Direction,
    ) -> bool {
        if !self.protected.contains(&src) {
            return self.try_insert_into_container(target, item, 1, face, world);
        }
        let origin = self
            .moved_stacks
            .get(&src)
            .copied()
            .unwrap_or(StackOrigin::Slot(src.0, src.1));
        self.insert_distinct(world, target, item, 1, face, origin)
    }

    // The host owns component data. Keep the original slot identity through
    // hopper chains and never merge unequal metadata into an existing stack.
    pub(super) fn insert_distinct(
        &mut self,
        world: &dyn WorldAccess,
        target: BlockPos,
        item: VanillaItemId,
        count: u8,
        face: Direction,
        origin: StackOrigin,
    ) -> bool {
        let Some(id) = world.get_block(target).ok().and_then(state_to_block) else {
            return false;
        };
        if (block_name(id) == "brewing_stand"
            && (count != 1
                || !matches!(
                    items::item_name(item),
                    Some("potion" | "splash_potion" | "lingering_potion" | "glass_bottle")
                )))
            || self.moved_stacks.len() >= MAX_REDSTONE_TICKS_PER_TICK
        {
            return false;
        }
        let (first, second) = container_parts(world, target);
        for target in std::iter::once(first).chain(second) {
            for i in self.insert_slots(target, id, item, face) {
                if let Some(slot) = self
                    .containers
                    .get_mut(&target)
                    .and_then(|inv| inv.slots.get_mut(i))
                    && slot.is_none()
                {
                    *slot = Some((item, count));
                    self.moved_stacks.insert((target, i), origin);
                    self.protected.insert((target, i));
                    return true;
                }
            }
        }
        false
    }

    pub fn take_pickups(&mut self) -> Vec<(i32, u8)> {
        self.ground_items.retain(|g| g.id.is_none());
        std::mem::take(&mut self.pickups)
    }

    pub(super) fn craft(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let Some(slots) = self.containers.get(&pos).map(|c| &c.slots) else {
            return Ok(());
        };
        if slots.len() != 9
            || self.automation.results.len() >= MAX_REDSTONE_TICKS_PER_TICK
            || (0..9).any(|i| {
                self.protected.contains(&(pos, i))
                    && !self.automation.inputs.contains_key(&(pos, i))
            })
        {
            return Ok(());
        }
        let grid = CraftingGrid::new_3x3(std::array::from_fn(|i| {
            slots[i].map(|(id, count)| {
                let mut input = self
                    .automation
                    .inputs
                    .get(&(pos, i))
                    .filter(|v| v.item == id)
                    .cloned()
                    .unwrap_or_else(|| CraftingSlotItem::simple(id));
                input.count = count;
                input
            })
        }));
        let Some(result) = find_crafting_recipe(&grid) else {
            entities.emit_level_event(pos, 1050, 0);
            return Ok(());
        };
        let Some(dir) = get_property(state, "orientation")
            .and_then(|s| s.split('_').next())
            .and_then(Direction::from_name)
        else {
            return Ok(());
        };
        let target = dir.offset(pos);
        let mut outputs = vec![(result.item, result.count)];
        outputs.extend(result.remainders.iter().flatten().map(|&id| (id, 1)));
        let copy = result
            .copy_from
            .filter(|&i| self.protected.contains(&(pos, i)))
            .map(|i| {
                self.moved_stacks
                    .get(&(pos, i))
                    .copied()
                    .unwrap_or(StackOrigin::Slot(pos, i))
            });
        for i in 0..9 {
            self.shrink_container_slot(pos, i, 1);
        }
        let custom = copy.is_some()
            || result.potion.is_some()
            || result.damage != 0
            || result.dyed_color.is_some()
            || result.dynamic_data != Default::default();
        let origin = StackOrigin::Recipe(self.automation.results.len());
        if custom {
            self.automation.results.push((result, copy));
        }
        for (idx, (item, mut n)) in outputs.into_iter().enumerate() {
            if idx == 0 && custom {
                if !self.insert_distinct(world, target, item, n, dir.opposite(), origin) {
                    let eid = entities.spawn_item(
                        [
                            f64::from(target.x) + 0.5,
                            f64::from(target.y) + 0.5,
                            f64::from(target.z) + 0.5,
                        ],
                        item,
                        n,
                    )?;
                    self.record_ejection(eid, origin);
                }
                continue;
            }
            while n > 0 && self.try_insert_into_container(target, item, 1, dir.opposite(), world) {
                n -= 1;
            }
            if n > 0 {
                entities.spawn_item(
                    [
                        f64::from(target.x) + 0.5,
                        f64::from(target.y) + 0.5,
                        f64::from(target.z) + 0.5,
                    ],
                    item,
                    n,
                )?;
            }
        }
        world.set_block(pos, set_bool_prop(state, "crafting", true))?;
        self.crafting_until
            .insert(pos, self.current_tick.saturating_add(6));
        Self::enqueue_neighbors(queue, pos, None);
        Self::enqueue_neighbors(queue, target, None);
        entities.emit_level_event(pos, 1049, 0);
        Ok(())
    }

    pub(super) fn insert_slots(
        &self,
        target: BlockPos,
        id: BlockId,
        item: VanillaItemId,
        face: Direction,
    ) -> Vec<usize> {
        let Some(inv) = self.containers.get(&target) else {
            return Vec::new();
        };
        let ids = block_ids();
        let name = items::item_name(item).unwrap_or("");
        let mut slots = if id == ids.furnace || id == ids.blast_furnace || id == ids.smoker {
            if face == Direction::Up {
                vec![0]
            } else if face.is_horizontal()
                && (vanilla_fuel_burn_ticks(item) > 0 || name == "bucket")
            {
                vec![1]
            } else {
                vec![]
            }
        } else if block_name(id) == "brewing_stand" {
            if face == Direction::Up {
                if BREWING_RECIPES
                    .iter()
                    .any(|r| u32::from(r.reagent) == item.0)
                {
                    vec![3]
                } else {
                    vec![]
                }
            } else if name == "blaze_powder" {
                vec![4]
            } else if matches!(
                name,
                "glass_bottle" | "potion" | "lingering_potion" | "splash_potion"
            ) {
                vec![0, 1, 2]
            } else {
                vec![]
            }
        } else if block_name(id).ends_with("shulker_box") && name.ends_with("shulker_box") {
            vec![]
        } else if id == ids.crafter {
            let disabled = self.disabled.get(&target).copied().unwrap_or(0);
            let mut candidates: Vec<_> = (0..inv.slots.len().min(9))
                .filter(|&i| {
                    disabled & (1 << i) == 0 && inv.slots[i].is_none_or(|(it, _)| it == item)
                })
                .collect();
            candidates.sort_by_key(|&i| inv.slots[i].map_or(0, |(_, n)| n));
            candidates
        } else {
            (0..inv.slots.len()).collect()
        };
        slots.retain(|&i| !self.protected.contains(&(target, i)));
        slots
    }
}

impl RedstoneEngine {
    pub fn pending_ticks(&self) -> impl Iterator<Item = (BlockPos, BlockId, u64, i8, u64)> + '_ {
        self.tick_heap
            .iter()
            .map(|t| (t.pos, t.block, t.target_tick, t.priority as i8, t.seq))
    }
    pub fn pending_events(&self) -> impl Iterator<Item = (BlockPos, BlockId, u8, u8)> + '_ {
        self.pending_block_events
            .iter()
            .map(|e| (e.pos, e.block, e.event_id, e.param))
    }
    pub fn restore_clock(&mut self, tick: u64) {
        self.current_tick = tick;
    }
    pub fn restore_tick(
        &mut self,
        pos: BlockPos,
        block: BlockId,
        target_tick: u64,
        priority: i8,
        seq: u64,
    ) {
        if self.tick_heap.len() >= MAX_REDSTONE_TICKS_PER_TICK
            || !self.scheduled_keys.insert((pos, block))
        {
            return;
        }
        let priority = match priority {
            -3 => RedstoneTickPriority::ExtremelyHigh,
            -2 => RedstoneTickPriority::VeryHigh,
            -1 => RedstoneTickPriority::High,
            _ => RedstoneTickPriority::Normal,
        };
        self.next_seq = self.next_seq.max(seq.saturating_add(1));
        self.tick_heap.push(ScheduledTick {
            pos,
            block,
            target_tick,
            priority,
            seq,
        });
    }
    pub fn restore_event(&mut self, pos: BlockPos, block: BlockId, event_id: u8, param: u8) {
        if is_piston_id(block) && event_id <= 2 && param < 6 {
            self.queue_piston_event(PendingBlockEvent {
                pos,
                block,
                event_id,
                param,
            });
        }
    }
    pub fn restore_motion(&mut self, moving: MovingPistonState) {
        if moving.progress.is_finite()
            && (0.0..=1.0).contains(&moving.progress)
            && state_to_block(moving.moved_state).is_some()
        {
            self.moving_pistons.insert(moving.pos, moving);
        }
    }
}
