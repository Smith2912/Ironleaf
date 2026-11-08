//! Original finite policy assertions, not Minecraft registry or timing facts.
use crate::{mining_progress::MiningTiming, survival_resources::SurvivalResourceProfile};
use ironleaf_model::BlockState;
use ironleaf_sim::inventory::Stack;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlledMiningState {
    Log,
    NaturalStone,
    Cobblestone,
    Planks,
    Table,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlledHeldClass {
    Empty,
    Material,
    WoodenPickaxe,
    StonePickaxe,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlledBreakability {
    Refuse,
    Break,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlledMiningPolicyError {
    Timing,
    Limit,
    NonToolWear,
    ToolWear,
    RefusedEffect,
    Profile,
    Target,
    Held,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlledMiningCell {
    breakability: ControlledBreakability,
    collectible: bool,
    stop_ticks: u32,
    full_ticks: u32,
    wear_cost: u32,
}
impl ControlledMiningCell {
    pub fn new(
        breakability: ControlledBreakability,
        collectible: bool,
        stop_ticks: u32,
        full_ticks: u32,
        wear_cost: u32,
    ) -> Result<Self, ControlledMiningPolicyError> {
        if stop_ticks == 0 || full_ticks < stop_ticks {
            return Err(ControlledMiningPolicyError::Timing);
        }
        if breakability == ControlledBreakability::Refuse && (collectible || wear_cost != 0) {
            return Err(ControlledMiningPolicyError::RefusedEffect);
        }
        Ok(Self {
            breakability,
            collectible,
            stop_ticks,
            full_ticks,
            wear_cost,
        })
    }
    pub fn breakability(self) -> ControlledBreakability {
        self.breakability
    }
    pub fn collectible(self) -> bool {
        self.collectible
    }
    pub fn stop_ticks(self) -> u32 {
        self.stop_ticks
    }
    pub fn full_ticks(self) -> u32 {
        self.full_ticks
    }
    pub fn wear_cost(self) -> u32 {
        self.wear_cost
    }
    pub(super) fn timing(self) -> Result<MiningTiming, ControlledMiningPolicyError> {
        MiningTiming::new(self.stop_ticks, self.stop_ticks)
            .and_then(|timing| timing.with_delayed_completion(self.full_ticks, self.full_ticks))
            .map_err(|_| ControlledMiningPolicyError::Timing)
    }
}
/// All five nonair states and all four held classes are supplied explicitly.
/// The private immutable matrix is part of complete live-config structural Eq.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlledMiningPolicy {
    profile: SurvivalResourceProfile,
    cells: [[ControlledMiningCell; 4]; 5],
    maximum_ticks: u32,
    pickup_delay: u64,
}
impl ControlledMiningPolicy {
    /// Construct the same base tracker used by the existing controlled owner.
    /// The policy is explicit; this does not supply a clock or admit gameplay.
    pub(crate) fn initial_progress(
        self,
    ) -> Result<crate::mining_progress::MiningProgress, ControlledMiningPolicyError> {
        let timing = self
            .cell(
                ControlledMiningState::NaturalStone,
                ControlledHeldClass::StonePickaxe,
            )
            .timing()?;
        let profile = self.profile;
        let base = crate::mining_resources::MiningResourceProfile::new(
            profile.states()[2],
            profile.items().cobblestone,
            profile.stack_limit(),
            profile.items().stone_pickaxe,
            profile.rules().stone_durability(),
        )
        .map_err(|_| ControlledMiningPolicyError::Profile)?;
        Ok(crate::mining_progress::MiningProgress::new(base, timing))
    }
    pub fn new(
        profile: SurvivalResourceProfile,
        cells: [[ControlledMiningCell; 4]; 5],
        maximum_ticks: u32,
        pickup_delay: u64,
    ) -> Result<Self, ControlledMiningPolicyError> {
        if maximum_ticks == 0 {
            return Err(ControlledMiningPolicyError::Limit);
        }
        for row in cells {
            for (class, cell) in row.into_iter().enumerate() {
                if cell.stop_ticks > maximum_ticks || cell.full_ticks > maximum_ticks {
                    return Err(ControlledMiningPolicyError::Limit);
                }
                let maximum = match class {
                    0 | 1 => {
                        if cell.wear_cost != 0 {
                            return Err(ControlledMiningPolicyError::NonToolWear);
                        }
                        0
                    }
                    2 => profile.rules().wooden_durability(),
                    _ => profile.rules().stone_durability(),
                };
                if cell.wear_cost > maximum {
                    return Err(ControlledMiningPolicyError::ToolWear);
                }
            }
        }
        Ok(Self {
            profile,
            cells,
            maximum_ticks,
            pickup_delay,
        })
    }
    pub fn profile(self) -> SurvivalResourceProfile {
        self.profile
    }
    pub fn maximum_ticks(self) -> u32 {
        self.maximum_ticks
    }
    pub fn pickup_delay(self) -> u64 {
        self.pickup_delay
    }
    pub fn cell(
        self,
        state: ControlledMiningState,
        held: ControlledHeldClass,
    ) -> ControlledMiningCell {
        self.cells[state as usize][held as usize]
    }
    pub(crate) fn resolve(
        self,
        state: BlockState,
        held: Option<Stack>,
    ) -> Result<ControlledMiningCell, ControlledMiningPolicyError> {
        let states = self.profile.states();
        let index = states[1..]
            .iter()
            .position(|value| *value == state)
            .ok_or(ControlledMiningPolicyError::Target)?;
        let items = self.profile.items();
        let class = match held {
            None => ControlledHeldClass::Empty,
            Some(stack) => {
                self.profile
                    .stack_units(stack)
                    .map_err(|_| ControlledMiningPolicyError::Held)?;
                if stack.item() == items.wooden_pickaxe {
                    ControlledHeldClass::WoodenPickaxe
                } else if stack.item() == items.stone_pickaxe {
                    ControlledHeldClass::StonePickaxe
                } else {
                    ControlledHeldClass::Material
                }
            }
        };
        Ok(self.cells[index][class as usize])
    }
}
