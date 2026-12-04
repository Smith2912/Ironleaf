//! Original finite numerical mining policy, with already-resolved inputs.
//!
//! The private retained 26.3 reference was studied; selected behavioral facts and
//! exposure are recorded in coordination artifact LOCAL_MINING_STATS_FACTS-20261020.json.
//! This module contains no block/item catalog, tag resolver, imported source or
//! registry dataset. Callers must resolve those inputs and retain interaction,
//! lifecycle, drops, durability and output authority separately.

use ironleaf_sim::mining_tools::{
    BlockMiningBehavior, ComponentProfile, HeldTool, KnownFlag, MiningTarget, TargetToolTags,
    ToolFamily, ToolProfileError, ToolTier, resolve_mining_tool,
};

/// Every integer credit within this bound has an exact binary32 representation.
pub const MAX_CREDITED_TICKS: u32 = 1 << 24;

/// This numerical foundation does not establish all-block/all-tool coverage.
pub const CATALOG_COVERAGE: &str = "UNRESOLVED: blockstates, tool components and effective tags";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OrdinaryHardness {
    Unbreakable,
    Instant,
    /// Must be finite and strictly positive. Zero uses `Instant` explicitly.
    Timed(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarvestEligibility {
    Eligible,
    Ineligible,
}

/// A speed after ordered tool rules and their block/tag matching are resolved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedToolSpeed(f32);

impl ResolvedToolSpeed {
    pub fn new(speed: f32) -> Result<Self, MiningRateError> {
        validate_nonnegative(speed)?;
        Ok(Self(speed))
    }

    pub fn value(self) -> f32 {
        self.0
    }
}

/// Effective player values at one evaluation, not historical accumulated work.
/// Effect amplifiers are zero-based; Haste and Conduit use the larger amplifier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MiningModifiers {
    pub efficiency: f32,
    pub haste_amplifier: Option<u8>,
    pub conduit_amplifier: Option<u8>,
    pub fatigue_amplifier: Option<u8>,
    pub block_break_speed: f32,
    pub submerged_factor: f32,
    pub eyes_in_water: bool,
    pub grounded: bool,
}

impl Default for MiningModifiers {
    fn default() -> Self {
        Self {
            efficiency: 0.0,
            haste_amplifier: None,
            conduit_amplifier: None,
            fatigue_amplifier: None,
            block_break_speed: 1.0,
            submerged_factor: 0.2,
            eyes_in_water: false,
            grounded: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiningRateError {
    ToolProfile(ToolProfileError),
    NonFiniteInput,
    NegativeInput,
    InvalidTimedHardness,
    NonFiniteCalculation,
    /// Zero speed against zero hardness has no defined positive progress.
    IndeterminateInstant,
    InvalidProgress,
    InvalidThreshold,
    InvalidCreditBound,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MiningRate {
    Unbreakable,
    /// Explicit zero hardness with a positive modified speed.
    Instant,
    Stalled,
    /// Finite positive binary32 progress, possibly already at least one.
    Progress(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiningInterval {
    Reached {
        credited_ticks: u32,
        /// START supplies the first credit, so this is credited_ticks - 1.
        start_tick_delta: u32,
    },
    Never,
    BeyondBound {
        max_credited_ticks: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiningIntervals {
    pub full: MiningInterval,
    /// Matching STOP acceptance only; this is not the advertised full duration.
    pub stop_acceptance: MiningInterval,
}

fn validate_nonnegative(value: f32) -> Result<(), MiningRateError> {
    if !value.is_finite() {
        Err(MiningRateError::NonFiniteInput)
    } else if value < 0.0 {
        Err(MiningRateError::NegativeInput)
    } else {
        Ok(())
    }
}

/// Join the finite stock-tool resolver to the existing ordinary numerical policy.
///
/// Target/component/tag facts remain caller assertions, not native registry or
/// effective-pack certificates. Profile refusal is returned before numerical
/// evaluation, including instant/unbreakable cases. No silent fallback occurs.
pub fn ordinary_profile_mining_rate(
    hardness: OrdinaryHardness,
    held: HeldTool,
    target: MiningTarget,
    modifiers: MiningModifiers,
) -> Result<MiningRate, MiningRateError> {
    let profile = resolve_mining_tool(held, target).map_err(MiningRateError::ToolProfile)?;
    let harvest = if profile.harvest_eligible {
        HarvestEligibility::Eligible
    } else {
        HarvestEligibility::Ineligible
    };
    ordinary_mining_rate(
        hardness,
        harvest,
        ResolvedToolSpeed::new(profile.base_speed)?,
        modifiers,
    )
}

/// Calculate ordinary progress only. Concrete block/item overrides are outside
/// this contract. Floating-point stages deliberately retain binary32 rounding.
pub fn ordinary_mining_rate(
    hardness: OrdinaryHardness,
    harvest: HarvestEligibility,
    tool_speed: ResolvedToolSpeed,
    modifiers: MiningModifiers,
) -> Result<MiningRate, MiningRateError> {
    for value in [
        modifiers.efficiency,
        modifiers.block_break_speed,
        modifiers.submerged_factor,
    ] {
        validate_nonnegative(value)?;
    }
    let timed_hardness = match hardness {
        OrdinaryHardness::Timed(value) if value.is_finite() && value > 0.0 => Some(value),
        OrdinaryHardness::Timed(_) => return Err(MiningRateError::InvalidTimedHardness),
        OrdinaryHardness::Unbreakable => return Ok(MiningRate::Unbreakable),
        OrdinaryHardness::Instant => None,
    };

    let mut speed = tool_speed.value();
    if speed > 1.0 {
        speed += modifiers.efficiency;
    }
    if let Some(amplifier) = modifiers.haste_amplifier.max(modifiers.conduit_amplifier) {
        speed *= 1.0 + (f32::from(amplifier) + 1.0) * 0.2;
    }
    if let Some(amplifier) = modifiers.fatigue_amplifier {
        let fatigue = 0.3_f64.powf(f64::from(amplifier) + 1.0) as f32;
        speed *= fatigue;
    }
    speed *= modifiers.block_break_speed;
    if modifiers.eyes_in_water {
        speed *= modifiers.submerged_factor;
    }
    if !modifiers.grounded {
        speed /= 5.0;
    }
    if !speed.is_finite() {
        return Err(MiningRateError::NonFiniteCalculation);
    }
    let Some(hardness) = timed_hardness else {
        return if speed > 0.0 {
            Ok(MiningRate::Instant)
        } else {
            Err(MiningRateError::IndeterminateInstant)
        };
    };
    let divisor = match harvest {
        HarvestEligibility::Eligible => 30.0,
        HarvestEligibility::Ineligible => 100.0,
    };
    let progress = speed / hardness / divisor;
    if !progress.is_finite() {
        Err(MiningRateError::NonFiniteCalculation)
    } else if progress == 0.0 {
        Ok(MiningRate::Stalled)
    } else {
        Ok(MiningRate::Progress(progress))
    }
}

impl MiningRate {
    /// Positive infinity is returned only for the explicitly classified instant
    /// case; unbreakable and stalled rates return zero.
    pub fn per_tick_progress(self) -> f32 {
        match self {
            Self::Unbreakable | Self::Stalled => 0.0,
            Self::Instant => f32::INFINITY,
            Self::Progress(value) => value,
        }
    }

    /// Find the first inclusive credit count using actual f32 multiplication.
    /// Monotonic binary search needs at most 24 iterations under the fixed cap;
    /// there is no unbounded tick simulation or reciprocal/ceil approximation.
    pub fn threshold_interval(
        self,
        threshold: f32,
        max_credited_ticks: u32,
    ) -> Result<MiningInterval, MiningRateError> {
        if !threshold.is_finite() || threshold <= 0.0 {
            return Err(MiningRateError::InvalidThreshold);
        }
        if max_credited_ticks == 0 || max_credited_ticks > MAX_CREDITED_TICKS {
            return Err(MiningRateError::InvalidCreditBound);
        }
        let progress = match self {
            Self::Unbreakable | Self::Stalled => return Ok(MiningInterval::Never),
            Self::Instant => {
                return Ok(MiningInterval::Reached {
                    credited_ticks: 1,
                    start_tick_delta: 0,
                });
            }
            Self::Progress(value) if value.is_finite() && value > 0.0 => value,
            Self::Progress(_) => return Err(MiningRateError::InvalidProgress),
        };
        if progress * (max_credited_ticks as f32) < threshold {
            return Ok(MiningInterval::BeyondBound { max_credited_ticks });
        }
        let (mut first, mut last) = (1, max_credited_ticks);
        while first < last {
            let middle = first + (last - first) / 2;
            if progress * (middle as f32) >= threshold {
                last = middle;
            } else {
                first = middle + 1;
            }
        }
        Ok(MiningInterval::Reached {
            credited_ticks: first,
            start_tick_delta: first - 1,
        })
    }

    pub fn intervals(self, max_credited_ticks: u32) -> Result<MiningIntervals, MiningRateError> {
        Ok(MiningIntervals {
            full: self.threshold_interval(1.0, max_credited_ticks)?,
            stop_acceptance: self.threshold_interval(0.7, max_credited_ticks)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CobblestoneTool {
    Hand,
    StonePickaxe,
}

/// Selected stock cobblestone policy only: unchanged hand/stone-pickaxe profile,
/// no effects, default attributes, dry eyes and the supplied authoritative ground
/// state. This does not resolve an item ID or authorize a block interaction.
pub fn cobblestone_rate(
    tool: CobblestoneTool,
    grounded: bool,
) -> Result<MiningRate, MiningRateError> {
    stone_material_rate(2.0, tool, grounded)
}

pub(crate) fn stone_rate(
    tool: CobblestoneTool,
    grounded: bool,
) -> Result<MiningRate, MiningRateError> {
    stone_material_rate(1.5, tool, grounded)
}

fn stone_material_rate(
    hardness: f32,
    tool: CobblestoneTool,
    grounded: bool,
) -> Result<MiningRate, MiningRateError> {
    let held = match tool {
        CobblestoneTool::Hand => HeldTool::Hand,
        CobblestoneTool::StonePickaxe => HeldTool::Stock {
            family: ToolFamily::Pickaxe,
            tier: ToolTier::Stone,
            components: ComponentProfile::UnmodifiedStock,
        },
    };
    // Existing closed stone/cobblestone facts only. These do not establish a
    // loaded tag closure, native item/block ID or a broader supported inventory.
    let target = MiningTarget {
        behavior: BlockMiningBehavior::Ordinary,
        requires_correct_tool: KnownFlag::Yes,
        tags: match tool {
            CobblestoneTool::Hand => None,
            CobblestoneTool::StonePickaxe => Some(TargetToolTags {
                family: ToolFamily::Pickaxe,
                tier: ToolTier::Stone,
                mineable: KnownFlag::Yes,
                incorrect_for_tier: KnownFlag::No,
            }),
        },
    };
    ordinary_profile_mining_rate(
        OrdinaryHardness::Timed(hardness),
        held,
        target,
        MiningModifiers {
            grounded,
            ..MiningModifiers::default()
        },
    )
}

pub(crate) fn hand_mining_rate(
    hardness: OrdinaryHardness,
    grounded: bool,
) -> Result<MiningRate, MiningRateError> {
    ordinary_profile_mining_rate(
        hardness,
        HeldTool::Hand,
        MiningTarget {
            behavior: BlockMiningBehavior::Ordinary,
            requires_correct_tool: KnownFlag::No,
            tags: None,
        },
        MiningModifiers {
            grounded,
            ..MiningModifiers::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reached(credited_ticks: u32) -> MiningInterval {
        MiningInterval::Reached {
            credited_ticks,
            start_tick_delta: credited_ticks - 1,
        }
    }

    fn rate(
        hardness: f32,
        speed: f32,
        harvest: HarvestEligibility,
    ) -> Result<MiningRate, MiningRateError> {
        ordinary_mining_rate(
            OrdinaryHardness::Timed(hardness),
            harvest,
            ResolvedToolSpeed::new(speed)?,
            MiningModifiers::default(),
        )
    }

    #[test]
    fn sixteen_selected_stock_baselines_preserve_full_and_stop_intervals()
    -> Result<(), MiningRateError> {
        // HAND, wood, stone, copper, iron, diamond, gold, netherite.
        let speeds = [1.0, 2.0, 4.0, 5.0, 6.0, 8.0, 12.0, 9.0];
        let cases = [
            (
                2.0,
                [200, 30, 15, 12, 10, 8, 5, 7],
                [140, 21, 11, 9, 7, 6, 4, 5],
            ),
            (
                1.5,
                [150, 23, 12, 9, 8, 6, 4, 5],
                [105, 16, 8, 7, 6, 4, 3, 4],
            ),
        ];
        for (hardness, full, stop) in cases {
            for (index, speed) in speeds.into_iter().enumerate() {
                let harvest = if index == 0 {
                    HarvestEligibility::Ineligible
                } else {
                    HarvestEligibility::Eligible
                };
                let result = rate(hardness, speed, harvest)?.intervals(1000)?;
                assert_eq!(result.full, reached(full[index]));
                assert_eq!(result.stop_acceptance, reached(stop[index]));
            }
        }
        Ok(())
    }

    #[test]
    fn stock_air_and_water_penalties_stack_without_changing_harvest() -> Result<(), MiningRateError>
    {
        assert_eq!(
            cobblestone_rate(CobblestoneTool::StonePickaxe, false)?
                .intervals(1000)?
                .full,
            reached(75)
        );
        assert_eq!(
            cobblestone_rate(CobblestoneTool::Hand, false)?
                .intervals(1000)?
                .full,
            reached(1000)
        );
        let submerged_air = ordinary_mining_rate(
            OrdinaryHardness::Timed(2.0),
            HarvestEligibility::Eligible,
            ResolvedToolSpeed::new(4.0)?,
            MiningModifiers {
                eyes_in_water: true,
                grounded: false,
                ..MiningModifiers::default()
            },
        )?;
        assert_eq!(submerged_air.intervals(1000)?.full, reached(375));
        Ok(())
    }

    #[test]
    fn efficiency_requires_effective_tool_speed_and_effects_use_maximum()
    -> Result<(), MiningRateError> {
        let modifiers = MiningModifiers {
            efficiency: 26.0,
            haste_amplifier: Some(0),
            conduit_amplifier: Some(2),
            ..MiningModifiers::default()
        };
        let calculate = |speed, context| {
            ordinary_mining_rate(
                OrdinaryHardness::Timed(2.0),
                HarvestEligibility::Eligible,
                ResolvedToolSpeed::new(speed)?,
                context,
            )
        };
        assert_eq!(
            calculate(1.0, modifiers)?,
            calculate(
                1.0,
                MiningModifiers {
                    efficiency: 0.0,
                    ..modifiers
                }
            )?
        );
        assert_eq!(
            calculate(2.0, modifiers)?,
            calculate(
                2.0,
                MiningModifiers {
                    haste_amplifier: None,
                    ..modifiers
                }
            )?
        );
        assert!(calculate(2.0, modifiers)?.per_tick_progress() > 0.7);
        Ok(())
    }

    #[test]
    fn modifier_stage_order_and_fatigue_power_are_observable() -> Result<(), MiningRateError> {
        let actual = ordinary_mining_rate(
            OrdinaryHardness::Timed(2.0),
            HarvestEligibility::Eligible,
            ResolvedToolSpeed::new(2.0)?,
            MiningModifiers {
                efficiency: 26.0,
                haste_amplifier: Some(0),
                fatigue_amplifier: Some(0),
                block_break_speed: 2.0,
                submerged_factor: 0.2,
                eyes_in_water: true,
                grounded: false,
                ..MiningModifiers::default()
            },
        )?;
        assert_eq!(
            actual.per_tick_progress().to_bits(),
            0.013_440_002_f32.to_bits()
        );
        let fatigue_four = ordinary_mining_rate(
            OrdinaryHardness::Timed(2.0),
            HarvestEligibility::Eligible,
            ResolvedToolSpeed::new(4.0)?,
            MiningModifiers {
                fatigue_amplifier: Some(3),
                ..MiningModifiers::default()
            },
        )?;
        assert!((fatigue_four.per_tick_progress() - 0.000_54).abs() < 0.000_000_001);
        Ok(())
    }

    #[test]
    fn binary32_threshold_products_avoid_reciprocal_rounding_delay() -> Result<(), MiningRateError>
    {
        let edge = MiningRate::Progress(0.01);
        assert_eq!(edge.intervals(100)?.full, reached(100));
        assert_eq!(edge.intervals(100)?.stop_acceptance, reached(70));
        // This smaller adjacent float genuinely needs a further full credit.
        let below = MiningRate::Progress(f32::from_bits(0.01_f32.to_bits() - 1));
        assert_eq!(below.intervals(101)?.full, reached(101));
        assert_eq!(
            edge.intervals(99)?.full,
            MiningInterval::BeyondBound {
                max_credited_ticks: 99
            }
        );
        assert_eq!(MiningRate::Progress(2.0).intervals(1)?.full, reached(1));
        Ok(())
    }

    #[test]
    fn exceptional_inputs_are_classified_and_search_stays_bounded() -> Result<(), MiningRateError> {
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                ResolvedToolSpeed::new(invalid),
                Err(MiningRateError::NonFiniteInput)
            );
        }
        assert_eq!(
            ResolvedToolSpeed::new(-1.0),
            Err(MiningRateError::NegativeInput)
        );
        let calculate = |hardness, speed, modifiers| {
            ordinary_mining_rate(
                hardness,
                HarvestEligibility::Eligible,
                ResolvedToolSpeed::new(speed)?,
                modifiers,
            )
        };
        assert_eq!(
            calculate(
                OrdinaryHardness::Unbreakable,
                1.0,
                MiningModifiers::default()
            )?
            .intervals(1)?
            .full,
            MiningInterval::Never
        );
        assert_eq!(
            calculate(OrdinaryHardness::Instant, 1.0, MiningModifiers::default())?
                .intervals(1)?
                .full,
            reached(1)
        );
        assert_eq!(
            calculate(OrdinaryHardness::Instant, 0.0, MiningModifiers::default()),
            Err(MiningRateError::IndeterminateInstant)
        );
        assert_eq!(
            calculate(
                OrdinaryHardness::Timed(0.0),
                1.0,
                MiningModifiers::default()
            ),
            Err(MiningRateError::InvalidTimedHardness)
        );
        assert_eq!(
            calculate(
                OrdinaryHardness::Timed(2.0),
                0.0,
                MiningModifiers::default()
            ),
            Ok(MiningRate::Stalled)
        );
        assert_eq!(
            calculate(
                OrdinaryHardness::Timed(2.0),
                f32::MAX,
                MiningModifiers {
                    block_break_speed: 2.0,
                    ..MiningModifiers::default()
                }
            ),
            Err(MiningRateError::NonFiniteCalculation)
        );
        assert_eq!(
            MiningRate::Progress(f32::NAN).intervals(10),
            Err(MiningRateError::InvalidProgress)
        );
        assert_eq!(
            MiningRate::Stalled.threshold_interval(f32::NAN, 10),
            Err(MiningRateError::InvalidThreshold)
        );
        assert_eq!(
            MiningRate::Stalled.intervals(0),
            Err(MiningRateError::InvalidCreditBound)
        );
        assert_eq!(
            MiningRate::Stalled.intervals(MAX_CREDITED_TICKS + 1),
            Err(MiningRateError::InvalidCreditBound)
        );
        assert_eq!(
            MiningRate::Progress(f32::MIN_POSITIVE)
                .intervals(MAX_CREDITED_TICKS)?
                .full,
            MiningInterval::BeyondBound {
                max_credited_ticks: MAX_CREDITED_TICKS
            }
        );
        Ok(())
    }
}
