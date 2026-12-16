//! Survival mining progress is shared by the crack animation and the final
//! server-side break check. Keep work earned at each speed when the player
//! changes environment, equipment or effects during a dig. A change
//! of hotbar slot or replacement by a different item ends the dig.

use super::*;
use ironleaf_integration::world_runtime::RuntimePlayer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActiveMiningState {
    pub(super) pos: BlockPos,
    state: VanillaBlockState,
    slot: u8,
    tool: Option<VanillaItemId>,
    since: u64,
    earned: u64,
    pub(super) required_ticks: u32,
    last_stage: u8,
}

impl ActiveMiningState {
    // Fixed-point fractions of one block. Round only on a speed change.
    const FULL: u64 = 1_000_000;

    pub(super) fn start(
        player: &RuntimePlayer,
        pos: BlockPos,
        state: VanillaBlockState,
        tick: u64,
        grounded: bool,
        submerged: bool,
    ) -> Self {
        Self {
            pos,
            state,
            slot: player.selected_slot,
            tool: player.held_item_id(),
            since: tick,
            earned: 0,
            required_ticks: duration(player, state, grounded, submerged),
            last_stage: 0,
        }
    }

    pub(super) fn same_tool(&self, player: &RuntimePlayer) -> bool {
        self.slot == player.selected_slot && self.tool == player.held_item_id()
    }

    fn progress(&self, tick: u64) -> u64 {
        let required = u64::from(self.required_ticks);
        let elapsed = tick.saturating_sub(self.since).min(required);
        (self.earned + elapsed * Self::FULL / required).min(Self::FULL)
    }

    pub(super) fn tick(
        &mut self,
        player: &RuntimePlayer,
        tick: u64,
        grounded: bool,
        submerged: bool,
    ) -> Option<u8> {
        let progress = self.progress(tick);
        // Credit elapsed ticks at the old rate. A speed change applies
        // from here on and cannot reprice earlier work. Only active digs
        // need to reevaluate effects, tool components and aqua affinity.
        let required = duration(player, self.state, grounded, submerged);
        if required != self.required_ticks {
            self.earned = progress;
            self.since = tick;
            self.required_ticks = required;
        }
        let stage = (progress * 10 / Self::FULL).min(9) as u8;
        if stage == self.last_stage {
            return None;
        }
        self.last_stage = stage;
        Some(stage)
    }

    pub(super) fn can_finish(&self, pos: BlockPos, state: VanillaBlockState, tick: u64) -> bool {
        // Include the current tick and retain the server's 70% timing tolerance.
        self.pos == pos
            && vanilla_blocks::state_to_block(self.state) == vanilla_blocks::state_to_block(state)
            && self.progress(tick.saturating_add(1)) >= Self::FULL * 7 / 10
    }
}

fn duration(
    player: &RuntimePlayer,
    state: VanillaBlockState,
    grounded: bool,
    submerged: bool,
) -> u32 {
    let held = player.held_item();
    let efficiency = held
        .and_then(|stack| {
            stack
                .enchantments()
                .into_iter()
                .find(|&(id, _)| id == EnchantmentId::EFFICIENCY)
        })
        .map_or(0, |(_, level)| level);
    let water_penalty = submerged
        && !player.slots[39].as_ref().is_some_and(|helm| {
            helm.enchantments()
                .iter()
                .any(|&(id, _)| id == EnchantmentId::AQUA_AFFINITY)
        });
    if let Some((speed, correct)) = held.and_then(|stack| stack.mining_properties(state)) {
        let speed = combat_effects::modified_mining_speed(
            speed,
            efficiency,
            &player.effects,
            water_penalty,
            grounded,
        );
        combat_effects::mining_ticks(vanilla_blocks::hardness(state), speed, correct)
    } else {
        combat_effects::block_break_ticks(
            state,
            player.held_item_id(),
            efficiency,
            &player.effects,
            water_penalty,
            grounded,
        )
    }
    .unwrap_or(u32::MAX)
    .max(1)
}
