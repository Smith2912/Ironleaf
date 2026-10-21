use ironleaf_integration::mining_rates::*;
use ironleaf_sim::mining_tools::*;

fn stock(tier: ToolTier) -> HeldTool {
    HeldTool::Stock {
        family: ToolFamily::Pickaxe,
        tier,
        components: ComponentProfile::UnmodifiedStock,
    }
}

fn target(tier: ToolTier) -> MiningTarget {
    MiningTarget {
        behavior: BlockMiningBehavior::Ordinary,
        requires_correct_tool: KnownFlag::Yes,
        tags: Some(TargetToolTags {
            family: ToolFamily::Pickaxe,
            tier,
            mineable: KnownFlag::Yes,
            incorrect_for_tier: KnownFlag::No,
        }),
    }
}

fn reached(credited_ticks: u32) -> MiningInterval {
    MiningInterval::Reached {
        credited_ticks,
        start_tick_delta: credited_ticks - 1,
    }
}

#[test]
fn sixteen_selected_timing_vectors_pass_through_the_join() -> Result<(), MiningRateError> {
    let tools = [
        HeldTool::Hand,
        stock(ToolTier::Wood),
        stock(ToolTier::Stone),
        stock(ToolTier::Copper),
        stock(ToolTier::Iron),
        stock(ToolTier::Diamond),
        stock(ToolTier::Gold),
        stock(ToolTier::Netherite),
    ];
    for (hardness, full, stop) in [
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
    ] {
        for (index, held) in tools.into_iter().enumerate() {
            let context = match held {
                HeldTool::Hand => MiningTarget {
                    tags: None,
                    ..target(ToolTier::Stone)
                },
                HeldTool::Stock { tier, .. } => target(tier),
            };
            let rate = ordinary_profile_mining_rate(
                OrdinaryHardness::Timed(hardness),
                held,
                context,
                MiningModifiers::default(),
            )?;
            let intervals = rate.intervals(1000)?;
            assert_eq!(intervals.full, reached(full[index]));
            assert_eq!(intervals.stop_acceptance, reached(stop[index]));
        }
    }
    Ok(())
}

#[test]
fn closed_yard_helper_preserves_ground_air_full_and_stop_boundaries() -> Result<(), MiningRateError>
{
    for (tool, grounded, full, stop) in [
        (CobblestoneTool::Hand, true, 200, 140),
        (CobblestoneTool::StonePickaxe, true, 15, 11),
        (CobblestoneTool::Hand, false, 1000, 700),
        (CobblestoneTool::StonePickaxe, false, 75, 53),
    ] {
        let rate = cobblestone_rate(tool, grounded)?;
        assert_eq!(
            rate.intervals(1000)?,
            MiningIntervals {
                full: reached(full),
                stop_acceptance: reached(stop),
            }
        );
        for (threshold, count) in [(1.0, full), (0.7, stop)] {
            assert!((count as f32) * rate.per_tick_progress() >= threshold);
            assert!(((count - 1) as f32) * rate.per_tick_progress() < threshold);
        }
    }
    Ok(())
}

#[test]
fn speed_denial_harvest_requirement_and_modifiers_reach_the_same_kernel()
-> Result<(), MiningRateError> {
    let denied = MiningTarget {
        tags: Some(TargetToolTags {
            incorrect_for_tier: KnownFlag::Yes,
            ..target(ToolTier::Gold)
                .tags
                .ok_or(MiningRateError::ToolProfile(
                    ToolProfileError::MissingTargetTags,
                ))?
        }),
        ..target(ToolTier::Gold)
    };
    let modifiers = MiningModifiers {
        efficiency: 5.0,
        haste_amplifier: Some(0),
        conduit_amplifier: Some(2),
        fatigue_amplifier: Some(0),
        block_break_speed: 1.25,
        eyes_in_water: true,
        grounded: false,
        ..MiningModifiers::default()
    };
    for (requirement, eligibility) in [
        (KnownFlag::Yes, HarvestEligibility::Ineligible),
        (KnownFlag::No, HarvestEligibility::Eligible),
    ] {
        let joined = ordinary_profile_mining_rate(
            OrdinaryHardness::Timed(2.0),
            stock(ToolTier::Gold),
            MiningTarget {
                requires_correct_tool: requirement,
                ..denied
            },
            modifiers,
        )?;
        let resolved = ordinary_mining_rate(
            OrdinaryHardness::Timed(2.0),
            eligibility,
            ResolvedToolSpeed::new(12.0)?,
            modifiers,
        )?;
        assert_eq!(joined, resolved);
        assert_eq!(joined.intervals(100_000)?, resolved.intervals(100_000)?);
    }
    Ok(())
}

#[test]
fn profile_refusals_propagate_without_becoming_numeric_defaults() {
    let ordinary = target(ToolTier::Stone);
    let known_tags = TargetToolTags {
        family: ToolFamily::Pickaxe,
        tier: ToolTier::Stone,
        mineable: KnownFlag::Yes,
        incorrect_for_tier: KnownFlag::No,
    };
    for (held, context, error) in [
        (
            stock(ToolTier::Gold),
            ordinary,
            ToolProfileError::TagProfileMismatch,
        ),
        (
            HeldTool::Stock {
                family: ToolFamily::Axe,
                tier: ToolTier::Stone,
                components: ComponentProfile::UnmodifiedStock,
            },
            ordinary,
            ToolProfileError::TagProfileMismatch,
        ),
        (
            stock(ToolTier::Stone),
            MiningTarget {
                tags: None,
                ..ordinary
            },
            ToolProfileError::MissingTargetTags,
        ),
        (
            stock(ToolTier::Stone),
            MiningTarget {
                tags: Some(TargetToolTags {
                    mineable: KnownFlag::Unresolved,
                    ..known_tags
                }),
                ..ordinary
            },
            ToolProfileError::UnresolvedMineableMembership,
        ),
        (
            stock(ToolTier::Stone),
            MiningTarget {
                tags: Some(TargetToolTags {
                    incorrect_for_tier: KnownFlag::Unresolved,
                    ..known_tags
                }),
                ..ordinary
            },
            ToolProfileError::UnresolvedIncorrectMembership,
        ),
        (
            stock(ToolTier::Stone),
            MiningTarget {
                requires_correct_tool: KnownFlag::Unresolved,
                ..ordinary
            },
            ToolProfileError::UnresolvedToolRequirement,
        ),
        (
            stock(ToolTier::Stone),
            MiningTarget {
                behavior: BlockMiningBehavior::Exceptional,
                ..ordinary
            },
            ToolProfileError::ExceptionalBlock,
        ),
        (
            stock(ToolTier::Stone),
            MiningTarget {
                behavior: BlockMiningBehavior::Unresolved,
                ..ordinary
            },
            ToolProfileError::UnresolvedBlockBehavior,
        ),
        (
            HeldTool::Stock {
                family: ToolFamily::Pickaxe,
                tier: ToolTier::Stone,
                components: ComponentProfile::Modified,
            },
            ordinary,
            ToolProfileError::ModifiedComponents,
        ),
        (
            HeldTool::Stock {
                family: ToolFamily::Pickaxe,
                tier: ToolTier::Stone,
                components: ComponentProfile::Unresolved,
            },
            ordinary,
            ToolProfileError::UnresolvedComponents,
        ),
        (
            HeldTool::Stock {
                family: ToolFamily::Sword,
                tier: ToolTier::Stone,
                components: ComponentProfile::UnmodifiedStock,
            },
            ordinary,
            ToolProfileError::UnsupportedFamily(ToolFamily::Sword),
        ),
    ] {
        for hardness in [
            OrdinaryHardness::Timed(2.0),
            OrdinaryHardness::Unbreakable,
            OrdinaryHardness::Instant,
        ] {
            assert_eq!(
                ordinary_profile_mining_rate(hardness, held, context, MiningModifiers::default()),
                Err(MiningRateError::ToolProfile(error))
            );
        }
    }
}

#[test]
fn valid_profiles_preserve_numeric_errors_and_instant_unbreakable_semantics()
-> Result<(), MiningRateError> {
    let held = stock(ToolTier::Stone);
    let context = target(ToolTier::Stone);
    assert_eq!(
        ordinary_profile_mining_rate(
            OrdinaryHardness::Timed(f32::NAN),
            held,
            context,
            MiningModifiers::default()
        ),
        Err(MiningRateError::InvalidTimedHardness)
    );
    assert_eq!(
        ordinary_profile_mining_rate(
            OrdinaryHardness::Timed(2.0),
            held,
            context,
            MiningModifiers {
                efficiency: f32::INFINITY,
                ..MiningModifiers::default()
            }
        ),
        Err(MiningRateError::NonFiniteInput)
    );
    assert_eq!(
        ordinary_profile_mining_rate(
            OrdinaryHardness::Unbreakable,
            held,
            context,
            MiningModifiers::default()
        )?,
        MiningRate::Unbreakable
    );
    assert_eq!(
        ordinary_profile_mining_rate(
            OrdinaryHardness::Instant,
            held,
            context,
            MiningModifiers::default()
        )?,
        MiningRate::Instant
    );
    assert_eq!(
        ordinary_profile_mining_rate(
            OrdinaryHardness::Instant,
            held,
            context,
            MiningModifiers {
                block_break_speed: 0.0,
                ..MiningModifiers::default()
            }
        ),
        Err(MiningRateError::IndeterminateInstant)
    );
    Ok(())
}
