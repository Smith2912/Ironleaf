use ironleaf_sim::mining_tools::*;

const TIERS: [(ToolTier, f32, u32); 7] = [
    (ToolTier::Wood, 2.0, 59),
    (ToolTier::Stone, 4.0, 131),
    (ToolTier::Copper, 5.0, 190),
    (ToolTier::Iron, 6.0, 250),
    (ToolTier::Diamond, 8.0, 1561),
    (ToolTier::Gold, 12.0, 32),
    (ToolTier::Netherite, 9.0, 2031),
];

fn stock(family: ToolFamily, tier: ToolTier) -> HeldTool {
    HeldTool::Stock {
        family,
        tier,
        components: ComponentProfile::UnmodifiedStock,
    }
}

fn target(family: ToolFamily, tier: ToolTier) -> MiningTarget {
    MiningTarget {
        behavior: BlockMiningBehavior::Ordinary,
        requires_correct_tool: KnownFlag::Yes,
        tags: Some(TargetToolTags {
            family,
            tier,
            mineable: KnownFlag::Yes,
            incorrect_for_tier: KnownFlag::No,
        }),
    }
}

#[test]
fn all_supported_stock_profiles_keep_material_and_component_facts() -> Result<(), ToolProfileError>
{
    for family in [
        ToolFamily::Pickaxe,
        ToolFamily::Axe,
        ToolFamily::Shovel,
        ToolFamily::Hoe,
    ] {
        for (tier, speed, maximum_durability) in TIERS {
            let result = resolve_mining_tool(stock(family, tier), target(family, tier))?;
            assert_eq!(result.base_speed, speed);
            assert!(result.correct_for_drops);
            assert!(result.harvest_eligible);
            assert_eq!(
                result.stock,
                Some(StockToolMetadata {
                    maximum_durability,
                    component_damage_per_block: 1,
                    component_allows_creative_destruction: true,
                })
            );
        }
    }
    Ok(())
}

#[test]
fn denial_does_not_erase_speed_and_no_requirement_does_not_create_a_tool_match()
-> Result<(), ToolProfileError> {
    for (tier, speed, _) in TIERS {
        for mineable in [KnownFlag::No, KnownFlag::Yes] {
            for denied in [KnownFlag::No, KnownFlag::Yes] {
                for required in [KnownFlag::No, KnownFlag::Yes] {
                    let context = MiningTarget {
                        requires_correct_tool: required,
                        tags: Some(TargetToolTags {
                            family: ToolFamily::Pickaxe,
                            tier,
                            mineable,
                            incorrect_for_tier: denied,
                        }),
                        ..target(ToolFamily::Pickaxe, tier)
                    };
                    let result = resolve_mining_tool(stock(ToolFamily::Pickaxe, tier), context)?;
                    assert_eq!(
                        result.base_speed,
                        if mineable == KnownFlag::Yes {
                            speed
                        } else {
                            1.0
                        }
                    );
                    let correct = mineable == KnownFlag::Yes && denied == KnownFlag::No;
                    assert_eq!(result.correct_for_drops, correct);
                    assert_eq!(
                        result.harvest_eligible,
                        required == KnownFlag::No || correct
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn sixteen_stone_cobble_profile_inputs_match_the_existing_rate_vectors()
-> Result<(), ToolProfileError> {
    // These selected source baselines share tag facts. Hardness and timing stay
    // in mining_rates; this test supplies their tool inputs, not a second timer.
    for _selected_block in ["minecraft:stone", "minecraft:cobblestone"] {
        let hand = resolve_mining_tool(
            HeldTool::Hand,
            MiningTarget {
                tags: None,
                ..target(ToolFamily::Pickaxe, ToolTier::Stone)
            },
        )?;
        assert_eq!(
            (
                hand.base_speed,
                hand.correct_for_drops,
                hand.harvest_eligible
            ),
            (1.0, false, false)
        );
        assert_eq!(hand.stock, None);
        for (tier, speed, _) in TIERS {
            let result = resolve_mining_tool(
                stock(ToolFamily::Pickaxe, tier),
                target(ToolFamily::Pickaxe, tier),
            )?;
            assert_eq!(
                (
                    result.base_speed,
                    result.correct_for_drops,
                    result.harvest_eligible
                ),
                (speed, true, true)
            );
        }
    }
    Ok(())
}

#[test]
fn hand_needs_no_tags_but_still_requires_known_ordinary_target() -> Result<(), ToolProfileError> {
    let context = MiningTarget {
        requires_correct_tool: KnownFlag::No,
        tags: None,
        ..target(ToolFamily::Pickaxe, ToolTier::Stone)
    };
    let result = resolve_mining_tool(HeldTool::Hand, context)?;
    assert_eq!(
        (
            result.base_speed,
            result.correct_for_drops,
            result.harvest_eligible
        ),
        (1.0, false, true)
    );
    for (behavior, error) in [
        (
            BlockMiningBehavior::Exceptional,
            ToolProfileError::ExceptionalBlock,
        ),
        (
            BlockMiningBehavior::Unresolved,
            ToolProfileError::UnresolvedBlockBehavior,
        ),
    ] {
        assert_eq!(
            resolve_mining_tool(
                HeldTool::Hand,
                MiningTarget {
                    behavior,
                    ..context
                }
            ),
            Err(error)
        );
    }
    assert_eq!(
        resolve_mining_tool(
            HeldTool::Hand,
            MiningTarget {
                requires_correct_tool: KnownFlag::Unresolved,
                ..context
            }
        ),
        Err(ToolProfileError::UnresolvedToolRequirement)
    );
    Ok(())
}

#[test]
fn unsupported_families_and_stack_patches_are_refused() {
    for family in [ToolFamily::Sword, ToolFamily::Shears, ToolFamily::Other] {
        assert_eq!(
            resolve_mining_tool(
                stock(family, ToolTier::Stone),
                target(family, ToolTier::Stone)
            ),
            Err(ToolProfileError::UnsupportedFamily(family))
        );
    }
    for (components, error) in [
        (
            ComponentProfile::Modified,
            ToolProfileError::ModifiedComponents,
        ),
        (
            ComponentProfile::Unresolved,
            ToolProfileError::UnresolvedComponents,
        ),
    ] {
        assert_eq!(
            resolve_mining_tool(
                HeldTool::Stock {
                    family: ToolFamily::Pickaxe,
                    tier: ToolTier::Stone,
                    components
                },
                target(ToolFamily::Pickaxe, ToolTier::Stone)
            ),
            Err(error)
        );
    }
}

#[test]
fn missing_unknown_or_wrong_profile_tags_never_mean_empty_membership() {
    let held = stock(ToolFamily::Pickaxe, ToolTier::Stone);
    let context = target(ToolFamily::Pickaxe, ToolTier::Stone);
    assert_eq!(
        resolve_mining_tool(
            held,
            MiningTarget {
                tags: None,
                ..context
            }
        ),
        Err(ToolProfileError::MissingTargetTags)
    );
    for other in [
        target(ToolFamily::Axe, ToolTier::Stone),
        target(ToolFamily::Pickaxe, ToolTier::Gold),
    ] {
        assert_eq!(
            resolve_mining_tool(held, other),
            Err(ToolProfileError::TagProfileMismatch)
        );
    }
    for (mineable, incorrect_for_tier, error) in [
        (
            KnownFlag::Unresolved,
            KnownFlag::No,
            ToolProfileError::UnresolvedMineableMembership,
        ),
        (
            KnownFlag::Yes,
            KnownFlag::Unresolved,
            ToolProfileError::UnresolvedIncorrectMembership,
        ),
        (
            KnownFlag::No,
            KnownFlag::Unresolved,
            ToolProfileError::UnresolvedIncorrectMembership,
        ),
    ] {
        let tags = TargetToolTags {
            family: ToolFamily::Pickaxe,
            tier: ToolTier::Stone,
            mineable,
            incorrect_for_tier,
        };
        assert_eq!(
            resolve_mining_tool(
                held,
                MiningTarget {
                    tags: Some(tags),
                    ..context
                }
            ),
            Err(error)
        );
    }
}
