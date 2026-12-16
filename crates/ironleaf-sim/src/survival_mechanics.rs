//! Bounded furnace smelting, player vitals (food/saturation/regen/starvation/drowning),
//! and stock melee damage calculations over opaque internal item identities.

use crate::inventory::{ItemId, Stack};

/// Standard MC smelting duration in server ticks (`AbstractFurnaceBlockEntity.BURN_TIME_STANDARD`).
pub const DEFAULT_COOK_TOTAL: u16 = 200;

/// Maximum player health in half-hearts.
pub const MAX_HEALTH: f32 = 20.0;

/// Maximum player food level in half-shanks.
pub const MAX_FOOD: u8 = 20;

/// Initial player saturation matching MC `FoodConstants.START_SATURATION`.
pub const START_SATURATION: f32 = 5.0;

/// Maximum exhaustion clamped per `FoodData.addExhaustion`.
pub const MAX_EXHAUSTION: f32 = 40.0;

/// Maximum oxygen supply ticks underwater (`LivingEntity.getMaxAirSupply`).
pub const MAX_AIR_TICKS: u16 = 300;

/// Damage interval in ticks once air reaches zero (`LivingEntity` `-20` threshold).
pub const DROWN_DAMAGE_INTERVAL_TICKS: u16 = 20;

/// Damage dealt each drowning pulse (`2.0F`).
pub const DROWN_DAMAGE: f32 = 2.0;

/// Air recovery rate per tick when out of water (`+4` per tick in `LivingEntity.increaseAirSupply`).
pub const AIR_REFILL_PER_TICK: u16 = 4;

const MAX_FURNACE_STACK: u32 = 64;

/// Caller-supplied internal item IDs for deterministic furnace smelting and fuels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FurnaceCatalog {
    pub coal: ItemId,
    pub charcoal: ItemId,
    pub oak_log: ItemId,
    pub birch_log: ItemId,
    pub spruce_log: ItemId,
    pub planks: ItemId,
    pub stick: ItemId,
    pub raw_iron: ItemId,
    pub iron_ingot: ItemId,
    pub raw_copper: ItemId,
    pub copper_ingot: ItemId,
    pub cobblestone: ItemId,
    pub stone: ItemId,
    pub raw_porkchop: ItemId,
    pub cooked_porkchop: ItemId,
    pub raw_beef: ItemId,
    pub cooked_beef: ItemId,
    pub raw_mutton: ItemId,
    pub cooked_mutton: ItemId,
}

impl FurnaceCatalog {
    /// Returns the smelted output item for `input`, if `input` is smeltable.
    pub const fn smelt_result(self, input: ItemId) -> Option<ItemId> {
        match input.0 {
            v if v == self.raw_iron.0 => Some(self.iron_ingot),
            v if v == self.raw_copper.0 => Some(self.copper_ingot),
            v if v == self.oak_log.0 || v == self.birch_log.0 || v == self.spruce_log.0 => {
                Some(self.charcoal)
            }
            v if v == self.cobblestone.0 => Some(self.stone),
            v if v == self.raw_porkchop.0 => Some(self.cooked_porkchop),
            v if v == self.raw_beef.0 => Some(self.cooked_beef),
            v if v == self.raw_mutton.0 => Some(self.cooked_mutton),
            _ => None,
        }
    }

    /// Returns burn duration in ticks for `fuel`, or `0` if `fuel` cannot burn.
    pub const fn fuel_burn_ticks(self, fuel: ItemId) -> u16 {
        match fuel.0 {
            v if v == self.coal.0 || v == self.charcoal.0 => 1600,
            v if v == self.oak_log.0
                || v == self.birch_log.0
                || v == self.spruce_log.0
                || v == self.planks.0 =>
            {
                300
            }
            v if v == self.stick.0 => 100,
            _ => 0,
        }
    }
}

/// Authoritative 3-slot furnace state (`input`, `fuel`, `output`) and burn/cook timers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FurnaceState {
    pub input: Option<Stack>,
    pub fuel: Option<Stack>,
    pub output: Option<Stack>,
    pub burn_time: u16,
    pub burn_duration: u16,
    pub cook_time: u16,
    pub cook_total: u16,
}

impl Default for FurnaceState {
    fn default() -> Self {
        Self::new()
    }
}

/// Per-tick observable delta returned by [`FurnaceState::tick`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FurnaceTickOutcome {
    pub lit_changed: Option<bool>,
    pub slots_changed: bool,
    pub smelted: Option<ItemId>,
}

impl FurnaceState {
    /// Creates an empty, unlit furnace with standard 200-tick cook duration.
    pub const fn new() -> Self {
        Self {
            input: None,
            fuel: None,
            output: None,
            burn_time: 0,
            burn_duration: 0,
            cook_time: 0,
            cook_total: DEFAULT_COOK_TOTAL,
        }
    }

    /// Returns `true` while fuel burn time remains positive.
    pub const fn is_lit(&self) -> bool {
        self.burn_time > 0
    }

    fn can_smelt(&self, catalog: FurnaceCatalog) -> Option<ItemId> {
        let input = self.input?;
        if input.wear().is_some() {
            return None;
        }
        let result = catalog.smelt_result(input.item())?;
        match self.output {
            None => Some(result),
            Some(existing)
                if existing.item() == result
                    && existing.wear().is_none()
                    && existing.count() < existing.effective_max_count(MAX_FURNACE_STACK) =>
            {
                Some(result)
            }
            Some(_) => None,
        }
    }

    fn consume_one(slot: &mut Option<Stack>) -> bool {
        let Some(stack) = *slot else {
            return false;
        };
        if stack.count() <= 1 {
            *slot = None;
        } else {
            *slot = stack.with_count(stack.count() - 1).ok();
        }
        true
    }

    fn add_output(slot: &mut Option<Stack>, item: ItemId) -> bool {
        match *slot {
            None => {
                let Ok(created) = Stack::new(item, 1) else {
                    return false;
                };
                *slot = Some(created);
                true
            }
            Some(existing) => {
                if existing.item() != item || existing.wear().is_some() {
                    return false;
                }
                let next_count = existing.count().saturating_add(1);
                if next_count > existing.effective_max_count(MAX_FURNACE_STACK) {
                    return false;
                }
                let Ok(updated) = existing.with_count(next_count) else {
                    return false;
                };
                *slot = Some(updated);
                true
            }
        }
    }

    /// Advances the furnace by one server tick matching MC `AbstractFurnaceBlockEntity.serverTick`.
    pub fn tick(&mut self, catalog: FurnaceCatalog) -> FurnaceTickOutcome {
        let was_lit = self.is_lit();
        let mut outcome = FurnaceTickOutcome::default();

        if self.burn_time > 0 {
            self.burn_time -= 1;
        }

        let target_total = self.cook_total.max(1);
        self.cook_total = target_total;

        let smeltable_output = self.can_smelt(catalog);
        let fuel_ticks = self
            .fuel
            .filter(|stack| stack.wear().is_none())
            .map_or(0, |stack| catalog.fuel_burn_ticks(stack.item()));

        if self.is_lit() || (fuel_ticks > 0 && smeltable_output.is_some()) {
            if !self.is_lit()
                && smeltable_output.is_some()
                && fuel_ticks > 0
                && Self::consume_one(&mut self.fuel)
            {
                self.burn_time = fuel_ticks;
                self.burn_duration = fuel_ticks;
                outcome.slots_changed = true;
            }

            if self.is_lit()
                && let Some(result_item) = smeltable_output
            {
                self.cook_time = self.cook_time.saturating_add(1);
                if self.cook_time >= target_total {
                    self.cook_time = 0;
                    if Self::consume_one(&mut self.input)
                        && Self::add_output(&mut self.output, result_item)
                    {
                        outcome.slots_changed = true;
                        outcome.smelted = Some(result_item);
                    }
                }
            } else {
                self.cook_time = 0;
            }
        } else if self.cook_time > 0 {
            if smeltable_output.is_some() {
                self.cook_time = self.cook_time.saturating_sub(2);
            } else {
                self.cook_time = 0;
            }
        }

        let is_lit = self.is_lit();
        if was_lit != is_lit {
            outcome.lit_changed = Some(is_lit);
        }
        outcome
    }
}

/// Authoritative survival player vitals matching MC `FoodData` + underwater air supply.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurvivalVitals {
    pub health: f32,
    pub food: u8,
    pub saturation: f32,
    pub exhaustion: f32,
    pub air_ticks: u16,
    pub regen_timer: u16,
    pub starve_timer: u16,
    pub drown_timer: u16,
}

impl Default for SurvivalVitals {
    fn default() -> Self {
        Self::new()
    }
}

/// The breathing decision for one tick. Respiration can pause loss
/// without refilling the air supply or resetting the drowning timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AirChange {
    Refill,
    Hold,
    Drain,
}

/// Per-tick vitals outcome produced by [`SurvivalVitals::tick`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VitalsTickOutcome {
    pub healed: f32,
    pub damage_taken: f32,
    pub starved: bool,
    pub drowned: bool,
    pub died: bool,
    pub vitals_changed: bool,
}

impl SurvivalVitals {
    /// Creates full survival vitals (`20.0` HP, `20` food, `5.0` saturation, `300` air).
    pub const fn new() -> Self {
        Self {
            health: MAX_HEALTH,
            food: MAX_FOOD,
            saturation: START_SATURATION,
            exhaustion: 0.0,
            air_ticks: MAX_AIR_TICKS,
            regen_timer: 0,
            starve_timer: 0,
            drown_timer: 0,
        }
    }

    /// Resets vitals upon player respawn.
    pub fn respawn(&mut self) {
        *self = Self::new();
    }

    /// Accumulates exhaustion clamped to `40.0` (`FoodData.addExhaustion`).
    pub fn add_exhaustion(&mut self, amount: f32) {
        if amount.is_finite() && amount > 0.0 {
            self.exhaustion = (self.exhaustion + amount).min(MAX_EXHAUSTION);
        }
    }

    /// Eats a food item restoring `nutrition` food and `saturation` (clamped to current food).
    /// Returns `false` if already full (`food >= 20`).
    pub fn eat_food(&mut self, nutrition: u8, saturation: f32) -> bool {
        if self.food >= MAX_FOOD {
            return false;
        }
        let next_food = self.food.saturating_add(nutrition).min(MAX_FOOD);
        let added_sat = if saturation.is_finite() && saturation > 0.0 {
            saturation
        } else {
            0.0
        };
        self.food = next_food;
        self.saturation = (self.saturation + added_sat).min(f32::from(next_food));
        true
    }

    /// Eats an MC `Foods.APPLE` (`+4` food, `+2.4` saturation).
    pub fn eat_apple(&mut self) -> bool {
        self.eat_food(4, 2.4)
    }

    /// Advances food exhaustion, natural regeneration, starvation (Normal), and drowning by 1 tick.
    pub fn tick(&mut self, in_water: bool) -> VitalsTickOutcome {
        self.tick_with_regeneration(in_water, true)
    }

    /// Decide whether to heal before charging food exhaustion. Hunger,
    /// starvation and air still advance when natural regeneration is off.
    pub fn tick_with_regeneration(
        &mut self,
        in_water: bool,
        natural_regeneration: bool,
    ) -> VitalsTickOutcome {
        let air = if in_water {
            AirChange::Drain
        } else {
            AirChange::Refill
        };
        self.tick_with_absorption(air, natural_regeneration, true, &mut 0.)
    }

    /// Resolve vitals against the same hearts as combat. Apply each
    /// cost before clamping health, including simultaneous starvation
    /// and drowning, so a lethal hit can be absorbed in full.
    pub fn tick_with_absorption(
        &mut self,
        air: AirChange,
        natural_regeneration: bool,
        drowning_damage: bool,
        absorption: &mut f32,
    ) -> VitalsTickOutcome {
        let prev_absorption = *absorption;
        let mut outcome = VitalsTickOutcome::default();
        if self.health <= 0.0 {
            return outcome;
        }

        let prev_health = self.health;
        let prev_food = self.food;
        let prev_sat = self.saturation;
        let prev_air = self.air_ticks;

        if self.exhaustion > 4.0 {
            self.exhaustion -= 4.0;
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
            } else {
                self.food = self.food.saturating_sub(1);
            }
        }

        let can_heal = natural_regeneration && self.health < MAX_HEALTH;
        if can_heal && self.food >= 20 && self.saturation > 0.0 {
            self.starve_timer = 0;
            self.regen_timer = self.regen_timer.saturating_add(1);
            if self.regen_timer >= 10 {
                let saturation_spent = self.saturation.min(6.0);
                let heal = (saturation_spent / 6.0).min(MAX_HEALTH - self.health);
                self.health = (self.health + heal).min(MAX_HEALTH);
                outcome.healed += heal;
                self.add_exhaustion(saturation_spent);
                self.regen_timer = 0;
            }
        } else if can_heal && self.food >= 18 {
            self.starve_timer = 0;
            self.regen_timer = self.regen_timer.saturating_add(1);
            if self.regen_timer >= 80 {
                let heal = 1.0_f32.min(MAX_HEALTH - self.health);
                self.health = (self.health + heal).min(MAX_HEALTH);
                outcome.healed += heal;
                self.add_exhaustion(6.0);
                self.regen_timer = 0;
            }
        } else if self.food == 0 {
            self.regen_timer = 0;
            self.starve_timer = self.starve_timer.saturating_add(1);
            if self.starve_timer >= 80 {
                // Normal difficulty: starves down to 1.0 HP (0.5 hearts).
                if self.health > 1.0 {
                    let absorbed = absorption.min(1.0);
                    *absorption -= absorbed;
                    let dmg = (self.health - 1.0).min(1.0 - absorbed);
                    self.health -= dmg;
                    outcome.damage_taken += dmg;
                    outcome.starved = true;
                }
                self.starve_timer = 0;
            }
        } else {
            self.regen_timer = 0;
            self.starve_timer = 0;
        }

        if air == AirChange::Drain {
            if self.air_ticks > 0 {
                self.air_ticks -= 1;
                self.drown_timer = 0;
            } else {
                self.drown_timer = self.drown_timer.saturating_add(1);
                if self.drown_timer >= DROWN_DAMAGE_INTERVAL_TICKS {
                    self.drown_timer = 0;
                    if drowning_damage {
                        let absorbed = absorption.min(DROWN_DAMAGE);
                        *absorption -= absorbed;
                        let dmg = (DROWN_DAMAGE - absorbed).min(self.health);
                        self.health -= dmg;
                        outcome.damage_taken += dmg;
                        outcome.drowned = true;
                    }
                }
            }
        } else if air == AirChange::Refill {
            self.air_ticks = self
                .air_ticks
                .saturating_add(AIR_REFILL_PER_TICK)
                .min(MAX_AIR_TICKS);
            self.drown_timer = 0;
        }

        outcome.died = prev_health > 0.0 && self.health <= 0.0;
        outcome.vitals_changed = self.health != prev_health
            || *absorption != prev_absorption
            || self.food != prev_food
            || (self.saturation - prev_sat).abs() > f32::EPSILON
            || self.air_ticks != prev_air;
        outcome
    }
}

/// Caller-supplied weapon/tool IDs for MC 26.3 melee attack damage lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeleeWeaponCatalog {
    pub wooden_sword: ItemId,
    pub stone_sword: ItemId,
    pub iron_sword: ItemId,
    pub wooden_shovel: ItemId,
    pub stone_shovel: ItemId,
    pub iron_shovel: ItemId,
    pub wooden_pickaxe: ItemId,
    pub stone_pickaxe: ItemId,
    pub iron_pickaxe: ItemId,
    pub wooden_axe: ItemId,
    pub stone_axe: ItemId,
    pub iron_axe: ItemId,
}

/// Returns total melee attack damage matching MC 26.3 `1.0 + weapon_baseline + tier_bonus`.
pub const fn melee_attack_damage(held: Option<ItemId>, catalog: MeleeWeaponCatalog) -> f32 {
    match held {
        None => 1.0,
        Some(id) if id.0 == catalog.wooden_sword.0 => 4.0,
        Some(id) if id.0 == catalog.stone_sword.0 => 5.0,
        Some(id) if id.0 == catalog.iron_sword.0 => 6.0,
        Some(id) if id.0 == catalog.wooden_shovel.0 => 2.5,
        Some(id) if id.0 == catalog.stone_shovel.0 => 3.5,
        Some(id) if id.0 == catalog.iron_shovel.0 => 4.5,
        Some(id) if id.0 == catalog.wooden_pickaxe.0 => 2.0,
        Some(id) if id.0 == catalog.stone_pickaxe.0 => 3.0,
        Some(id) if id.0 == catalog.iron_pickaxe.0 => 4.0,
        Some(id) if id.0 == catalog.wooden_axe.0 => 7.0,
        Some(id) if id.0 == catalog.stone_axe.0 || id.0 == catalog.iron_axe.0 => 9.0,
        Some(_) => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn furnace_catalog() -> FurnaceCatalog {
        FurnaceCatalog {
            coal: ItemId(1),
            charcoal: ItemId(2),
            oak_log: ItemId(3),
            birch_log: ItemId(4),
            spruce_log: ItemId(5),
            planks: ItemId(6),
            stick: ItemId(7),
            raw_iron: ItemId(8),
            iron_ingot: ItemId(9),
            raw_copper: ItemId(10),
            copper_ingot: ItemId(11),
            cobblestone: ItemId(12),
            stone: ItemId(13),
            raw_porkchop: ItemId(14),
            cooked_porkchop: ItemId(15),
            raw_beef: ItemId(16),
            cooked_beef: ItemId(17),
            raw_mutton: ItemId(18),
            cooked_mutton: ItemId(19),
        }
    }

    const fn weapon_catalog() -> MeleeWeaponCatalog {
        MeleeWeaponCatalog {
            wooden_sword: ItemId(101),
            stone_sword: ItemId(102),
            iron_sword: ItemId(103),
            wooden_shovel: ItemId(104),
            stone_shovel: ItemId(105),
            iron_shovel: ItemId(106),
            wooden_pickaxe: ItemId(107),
            stone_pickaxe: ItemId(108),
            iron_pickaxe: ItemId(109),
            wooden_axe: ItemId(110),
            stone_axe: ItemId(111),
            iron_axe: ItemId(112),
        }
    }

    fn stack(id: ItemId, count: u32) -> Result<Stack, String> {
        Stack::new(id, count).map_err(|e| format!("{e:?}"))
    }

    #[test]
    fn furnace_smelts_all_recipes_and_tracks_fuel_durations() -> Result<(), String> {
        let cat = furnace_catalog();
        assert_eq!(cat.fuel_burn_ticks(cat.coal), 1600);
        assert_eq!(cat.fuel_burn_ticks(cat.charcoal), 1600);
        assert_eq!(cat.fuel_burn_ticks(cat.oak_log), 300);
        assert_eq!(cat.fuel_burn_ticks(cat.planks), 300);
        assert_eq!(cat.fuel_burn_ticks(cat.stick), 100);

        for (input, expected) in [
            (cat.raw_iron, cat.iron_ingot),
            (cat.raw_copper, cat.copper_ingot),
            (cat.oak_log, cat.charcoal),
            (cat.birch_log, cat.charcoal),
            (cat.spruce_log, cat.charcoal),
            (cat.cobblestone, cat.stone),
            (cat.raw_porkchop, cat.cooked_porkchop),
            (cat.raw_beef, cat.cooked_beef),
            (cat.raw_mutton, cat.cooked_mutton),
        ] {
            let mut furnace = FurnaceState::new();
            furnace.input = Some(stack(input, 2)?);
            furnace.fuel = Some(stack(cat.coal, 1)?);

            let first = furnace.tick(cat);
            assert_eq!(first.lit_changed, Some(true));
            assert!(first.slots_changed);
            assert_eq!(first.smelted, None);
            assert_eq!(furnace.burn_duration, 1600);
            assert_eq!(furnace.burn_time, 1600);
            assert_eq!(furnace.cook_time, 1);
            assert_eq!(furnace.fuel, None);

            for _ in 1..199 {
                let mid = furnace.tick(cat);
                assert_eq!(mid.lit_changed, None);
                assert_eq!(mid.smelted, None);
            }
            let done = furnace.tick(cat);
            assert_eq!(done.smelted, Some(expected));
            assert!(done.slots_changed);
            assert_eq!(furnace.cook_time, 0);
            assert_eq!(furnace.input.map(Stack::count), Some(1));
            assert_eq!(furnace.output.map(Stack::item), Some(expected));
            assert_eq!(furnace.output.map(Stack::count), Some(1));
        }

        // Stick fuel (100t) expires mid-cook, extinguishing furnace and decaying cook_time by 2/t.
        let mut short_fuel = FurnaceState::new();
        short_fuel.input = Some(stack(cat.raw_iron, 1)?);
        short_fuel.fuel = Some(stack(cat.stick, 1)?);
        for _ in 0..100 {
            short_fuel.tick(cat);
        }
        assert!(short_fuel.is_lit());
        assert_eq!(short_fuel.burn_time, 1);
        assert_eq!(short_fuel.cook_time, 100);
        let unlit = short_fuel.tick(cat);
        assert_eq!(unlit.lit_changed, Some(false));
        assert!(!short_fuel.is_lit());
        assert_eq!(short_fuel.cook_time, 98);
        Ok(())
    }

    #[test]
    fn disabled_regeneration_does_not_charge_food_or_emit_a_spurious_heal() {
        for (food, saturation, ticks) in [(20, 5.0, 10), (18, 0.0, 80)] {
            let mut v = SurvivalVitals::new();
            v.food = food;
            v.saturation = saturation;
            v.regen_timer = ticks - 1;
            v.health = 14.0;
            for _ in 0..160 {
                let out = v.tick_with_regeneration(false, false);
                assert!(!out.vitals_changed);
                assert_eq!(out.healed, 0.0);
            }
            assert_eq!((v.health, v.food, v.saturation), (14.0, food, saturation));
            assert_eq!((v.exhaustion, v.regen_timer), (0.0, 0));
            for _ in 1..ticks {
                assert_eq!(v.tick(true).healed, 0.0);
            }
            assert!(v.tick(true).healed > 0.0);
        }
        let mut v = SurvivalVitals::new();
        v.add_exhaustion(5.0);
        v.tick_with_regeneration(true, false);
        assert_eq!((v.saturation, v.air_ticks), (4.0, MAX_AIR_TICKS - 1));
        v.food = 0;
        v.starve_timer = 79;
        assert!(v.tick_with_regeneration(false, false).starved);
    }

    #[test]
    fn breathing_rules_and_starvation_spend_only_the_damage_that_lands() {
        let mut v = SurvivalVitals::new();
        v.air_ticks = 0;
        v.drown_timer = DROWN_DAMAGE_INTERVAL_TICKS - 1;
        v.health = 1.;
        let mut hearts = 2.;
        let hit = v.tick_with_absorption(AirChange::Hold, false, true, &mut hearts);
        assert!(!hit.drowned && !hit.vitals_changed);
        assert_eq!(
            (v.air_ticks, v.drown_timer),
            (0, DROWN_DAMAGE_INTERVAL_TICKS - 1)
        );
        let hit = v.tick_with_absorption(AirChange::Drain, false, false, &mut hearts);
        assert!(!hit.drowned && !hit.died);
        assert_eq!((v.drown_timer, v.health, hearts), (0, 1., 2.));
        v.drown_timer = DROWN_DAMAGE_INTERVAL_TICKS - 1;
        let hit = v.tick_with_absorption(AirChange::Drain, false, true, &mut hearts);
        assert!(hit.drowned && !hit.died && hit.vitals_changed);
        assert_eq!((v.health, hearts, hit.damage_taken), (1., 0., 0.));
        for enabled in [false, true] {
            v.health = 10.;
            v.food = 0;
            v.starve_timer = 79;
            v.drown_timer = DROWN_DAMAGE_INTERVAL_TICKS - 1;
            hearts = 0.5;
            let hit = v.tick_with_absorption(AirChange::Drain, false, enabled, &mut hearts);
            assert!(hit.starved && !hit.died);
            assert_eq!(hit.drowned, enabled);
            assert_eq!(hearts, 0.);
            assert_eq!(v.health, if enabled { 7.5 } else { 9.5 });
        }
    }

    #[test]
    fn vitals_eat_regen_starve_and_drown_match_mc_rates() {
        let mut vitals = SurvivalVitals::new();
        assert!(!vitals.eat_apple());

        vitals.food = 10;
        vitals.saturation = 1.0;
        assert!(vitals.eat_apple());
        assert_eq!(vitals.food, 14);
        assert!((vitals.saturation - 3.4).abs() < 1e-5);

        // Eating cooked beef (+8 food, +12.8 saturation) caps food at 20 and saturation at 20.0.
        assert!(vitals.eat_food(8, 12.8));
        assert_eq!(vitals.food, 20);
        assert!((vitals.saturation - 16.2).abs() < 1e-4);
        assert!(!vitals.eat_food(3, 1.8));

        // Partial hunger caps saturation at resulting food level.
        vitals.food = 2;
        vitals.saturation = 0.0;
        assert!(vitals.eat_food(4, 5.0));
        assert_eq!(vitals.food, 6);
        assert!((vitals.saturation - 5.0).abs() < 1e-5);

        // Saturated fast regen: food == 20, saturation > 0 -> heals every 10 ticks.
        vitals.food = 20;
        vitals.saturation = 6.0;
        vitals.health = 16.0;
        for _ in 0..9 {
            let out = vitals.tick(false);
            assert_eq!(out.healed, 0.0);
        }
        let tenth = vitals.tick(false);
        assert!((tenth.healed - 1.0).abs() < 1e-5);
        assert!((vitals.health - 17.0).abs() < 1e-5);

        // Standard regen: food == 18, saturation == 0 -> heals 1.0 every 80 ticks.
        vitals.food = 18;
        vitals.saturation = 0.0;
        vitals.exhaustion = 0.0;
        vitals.regen_timer = 0;
        for _ in 0..79 {
            assert_eq!(vitals.tick(false).healed, 0.0);
        }
        let tick80 = vitals.tick(false);
        assert!((tick80.healed - 1.0).abs() < 1e-5);
        assert!((vitals.health - 18.0).abs() < 1e-5);

        // Normal starvation: food == 0 -> 1.0 dmg every 80 ticks, stopping at 1.0 HP.
        vitals.food = 0;
        vitals.saturation = 0.0;
        vitals.exhaustion = 0.0;
        vitals.health = 2.0;
        vitals.starve_timer = 0;
        for _ in 0..79 {
            assert!(!vitals.tick(false).starved);
        }
        let starve1 = vitals.tick(false);
        assert!(starve1.starved);
        assert!((starve1.damage_taken - 1.0).abs() < 1e-5);
        assert!((vitals.health - 1.0).abs() < 1e-5);
        for _ in 0..80 {
            let floor = vitals.tick(false);
            assert!(!floor.starved);
        }
        assert!((vitals.health - 1.0).abs() < 1e-5);

        // Drowning: 300 ticks drain air to 0, then 2.0 damage every 20 ticks; surfacing refills +4/t.
        vitals = SurvivalVitals::new();
        vitals.food = 17;
        vitals.saturation = 0.0;
        vitals.health = 4.0;
        for t in 0..300 {
            let out = vitals.tick(true);
            assert!(!out.drowned, "unexpected drown at air tick {t}");
        }
        assert_eq!(vitals.air_ticks, 0);
        for _ in 0..19 {
            assert!(!vitals.tick(true).drowned);
        }
        let drown1 = vitals.tick(true);
        assert!(drown1.drowned);
        assert!((drown1.damage_taken - 2.0).abs() < 1e-5);
        assert!((vitals.health - 2.0).abs() < 1e-5);
        // Surfacing refills +4/tick before drowning pulse fires again.
        let surface = vitals.tick(false);
        assert!(!surface.drowned);
        assert_eq!(vitals.air_ticks, 4);

        for _ in 0..320 {
            vitals.tick(true);
            if vitals.health <= 0.0 {
                break;
            }
        }
        assert_eq!(vitals.health, 0.0);
    }

    #[test]
    fn melee_attack_damage_matches_stock_tiers() {
        let weapons = weapon_catalog();
        assert_eq!(melee_attack_damage(None, weapons), 1.0);
        assert_eq!(
            melee_attack_damage(Some(weapons.wooden_sword), weapons),
            4.0
        );
        assert_eq!(melee_attack_damage(Some(weapons.stone_sword), weapons), 5.0);
        assert_eq!(melee_attack_damage(Some(weapons.iron_sword), weapons), 6.0);
        assert_eq!(melee_attack_damage(Some(weapons.iron_axe), weapons), 9.0);
        assert_eq!(melee_attack_damage(Some(ItemId(999)), weapons), 1.0);
    }
}
