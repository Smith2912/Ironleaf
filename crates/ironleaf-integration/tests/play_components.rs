//! Component behavior at the server-owned inventory boundary.
use ironleaf_integration::world_runtime::{RuntimeItemStack, RuntimePlayer};
use ironleaf_java::gameplay_inventory::{ItemDataComponent as C, *};
use ironleaf_model::{BlockPos, DimensionId, blocks, items};
use ironleaf_sim::entities::{EntityDataValue as V, EntityInstance, EntityTypeId as E, data_idx};

fn stack(name: &str, added_components: Vec<C>) -> Result<RuntimeItemStack, String> {
    let item = items::item_from_name(name).ok_or(name)?;
    RuntimeItemStack::from_java_stack(&VanillaItemStack {
        count: 1,
        item_id: item.0 as i32,
        added_components,
        removed_components: vec![],
    })
    .ok_or_else(|| name.to_owned())
}

fn player() -> RuntimePlayer {
    RuntimePlayer::new([1; 16], "Test".into(), 1, BlockPos { x: 0, y: 64, z: 0 })
}

fn finite(n: f32) -> Result<FiniteF32, String> {
    FiniteF32::new(n).map_err(|e| format!("{e:?}"))
}

#[test]
fn tool_and_adventure_predicates_use_the_login_tags() -> Result<(), String> {
    let stone = blocks::default_state_by_name("stone").ok_or("stone")?;
    let dirt = blocks::default_state_by_name("dirt").ok_or("dirt")?;
    let pickaxe = ComponentHolderSet::Tag("minecraft:mineable/pickaxe".into());
    let held = stack(
        "stick",
        vec![
            C::Tool(ToolData {
                rules: vec![ToolRule {
                    blocks: pickaxe.clone(),
                    speed: Some(finite(7.)?),
                    correct_for_drops: Some(true),
                }],
                default_mining_speed: finite(1.)?,
                damage_per_block: 1,
                can_destroy_in_creative: false,
            }),
            C::CanBreak(vec![BlockPredicateData {
                blocks: Some(pickaxe),
                properties: None,
                nbt: None,
                exact: vec![],
                partial: vec![],
            }]),
        ],
    )?;
    assert_eq!(held.mining_properties(stone), Some((7., true)));
    let mut p = player();
    p.slots[0] = Some(held);
    p.adventure = true;
    assert!(p.permits_break(stone));
    assert!(!p.permits_break(dirt));
    p.adventure = false;
    p.creative = true;
    assert!(!p.permits_break(stone));
    Ok(())
}

#[test]
fn modifier_order_and_durability_come_from_equipped_stack() -> Result<(), String> {
    let mut p = player();
    let mut mods = vec![];
    for (operation, n) in [(2, 1.), (0, 3.), (1, 0.5)] {
        mods.push(AttributeModifierData {
            attribute: 3,
            id: format!("test:m{operation}"),
            amount: FiniteF64::new(n).map_err(|e| format!("{e:?}"))?,
            operation,
            slot_group: 1,
            display: ModifierDisplay::Hidden(()),
        });
    }
    p.slots[0] = Some(stack(
        "stick",
        vec![
            C::MaxDamage(4),
            C::MaxStackSize(1),
            C::AttributeModifiers(mods),
            C::Weapon(WeaponData {
                damage_per_attack: 2,
                disable_blocking_seconds: finite(2.)?,
            }),
        ],
    )?);
    assert_eq!(p.melee_stats().damage, 12.);
    assert_eq!(p.melee_stats().disable_ticks, 40);
    assert!(p.damage_held_weapon());
    assert_eq!(p.held_item().map(|s| s.damage), Some(2));
    assert!(p.damage_held_weapon());
    assert!(p.held_item().is_none());
    let unbreakable = stack("iron_pickaxe", vec![C::unbreakable()])?;
    assert_eq!(unbreakable.max_damage(), 0);
    Ok(())
}

#[test]
fn bundle_preserves_multiple_patched_items_and_food() -> Result<(), String> {
    let mut bundle = stack("bundle", vec![])?;
    let contents = vec![
        stack("filled_map", vec![C::MapId(787)])?,
        stack(
            "stick",
            vec![
                C::food(4, 2.5, true).map_err(|e| format!("{e:?}"))?,
                C::MaxStackSize(5),
            ],
        )?,
        stack(
            "paper",
            vec![C::CustomName(TextComponentNbt::Plain("a\0😀".into()))],
        )?,
    ];
    bundle.with_bundle_items(&contents);
    let decoded = bundle.bundle_items().ok_or("bundle")?;
    assert_eq!(decoded, contents);
    assert_eq!(decoded[0].map_id(), Some(787));
    assert_eq!(decoded[1].food_properties(), Some((4, 2.5, true)));
    assert_eq!(decoded[1].max_stack_size(), 5);
    Ok(())
}

#[test]
fn variant_application_preserves_unrelated_serializers() -> Result<(), String> {
    let egg = stack(
        "pig_spawn_egg",
        vec![C::PigVariant(2), C::PigSoundVariant(1), C::WolfCollar(4)],
    )?;
    let mut pig = EntityInstance::new(1, [0; 16], E::PIG, DimensionId::Overworld, [0.; 3]);
    pig.data.clear_dirty();
    egg.apply_entity_components(&mut pig);
    assert_eq!(
        pig.data.get(data_idx::PIG_VARIANT),
        Some(&V::Variant { type_id: 28, id: 2 })
    );
    assert_eq!(
        pig.data.get(data_idx::PIG_SOUND_VARIANT),
        Some(&V::Variant { type_id: 29, id: 1 })
    );
    assert_eq!(pig.data.entries().len(), 21);
    assert_eq!(
        pig.data.encode_wire_bytes(true),
        vec![19, 28, 2, 20, 29, 1, 255]
    );
    Ok(())
}

#[test]
fn attack_range_charge_and_custom_blocking_are_applied() -> Result<(), String> {
    let mut p = player();
    p.slots[0] = Some(stack(
        "stick",
        vec![
            C::MinimumAttackCharge(finite(0.8)?),
            C::AttackRange(AttackRangeData {
                min_reach: finite(1.)?,
                max_reach: finite(4.)?,
                min_creative_reach: finite(0.)?,
                max_creative_reach: finite(8.)?,
                hitbox_margin: finite(0.)?,
                mob_factor: finite(1.)?,
            }),
        ],
    )?);
    p.last_attack_tick = Some(10);
    assert!(!p.can_attack_at(9., 11));
    assert!(p.can_attack_at(9., 15));
    assert!(!p.can_attack_at(25., 15));
    p.creative = true;
    assert!(p.can_attack_at(25., 15));

    let guard = stack(
        "stick",
        vec![C::BlocksAttacks(Box::new(BlocksAttacksData {
            delay_seconds: finite(0.25)?,
            disable_cooldown_scale: finite(0.5)?,
            reductions: vec![DamageReduction {
                horizontal_angle: finite(45.)?,
                damage_types: None,
                base: finite(0.)?,
                factor: finite(0.5)?,
            }],
            item_damage: ItemDamageFunction {
                threshold: finite(2.)?,
                base: finite(1.)?,
                factor: finite(1.)?,
            },
            bypassed_by: Some(ComponentHolderSet::Ids(vec![5])),
            block_sound: None,
            disable_sound: None,
        }))],
    )?;
    assert!(guard.blocks_attacks());
    let block = |ticks, damage_type, angle| {
        let g = ironleaf_integration::world_runtime::melee_guard(
            Some(&guard),
            ticks,
            Some(damage_type),
            100,
        );
        (g.custom)(8., angle).ok_or("missing blocking component")
    };
    assert_eq!(block(4, 2, 0.)?.blocked, 0.);
    assert_eq!(block(5, 5, 0.)?.blocked, 0.);
    assert_eq!(block(5, 2, 90.)?.blocked, 0.);
    let hit = block(5, 2, 45.)?;
    assert_eq!(
        (hit.blocked, hit.durability, hit.disabled_ticks),
        (4., 5, 50)
    );
    Ok(())
}

#[test]
fn identical_patches_stack_across_different_counts_and_respect_removals() -> Result<(), String> {
    let fuel = FuelData {
        amount: ResolvableInt::Constant(FixedInt(7)),
        speed_multiplier: ResolvableFloat::Constant(finite(1.)?),
    };
    let first = stack(
        "paper",
        vec![C::BrewingFuel(fuel.clone()), C::CookingFuel(fuel)],
    )?;
    let mut java = first.to_java_stack();
    java.count = 2;
    let second = RuntimeItemStack::from_java_stack(&java).ok_or("stack")?;
    assert!(first.can_stack_with(&second));
    assert_eq!(second.cooking_fuel_ticks(), 7);
    assert_eq!(second.brewing_fuel_points(), Some(7));
    java.added_components.clear();
    java.removed_components.push(DATA_COMPONENT_BREWING_FUEL);
    java.item_id = stack("blaze_powder", vec![])?.item.0 as i32;
    let removed = RuntimeItemStack::from_java_stack(&java).ok_or("removed")?;
    assert_eq!(removed.brewing_fuel_points(), None);
    Ok(())
}

#[test]
fn survival_repair_retains_custom_max_damage_after_round_trip() -> Result<(), String> {
    use ironleaf_sim::vanilla_recipes::{CraftingGrid, find_crafting_recipe};

    for (max, damage, expected) in [(10_000, 9_000, 7_500), (60_000, 54_000, 45_000)] {
        let input = stack("diamond_sword", vec![C::MaxDamage(max), C::Damage(damage)])?;
        let slot = input.to_crafting_slot_item();
        let grid = CraftingGrid::new_2x2([Some(slot.clone()), None, None, Some(slot)]);
        let recipe = find_crafting_recipe(&grid).ok_or("repair recipe")?;
        let repaired = RuntimeItemStack::from_crafting_output(&recipe);
        let wire = repaired.to_java_stack();
        assert_eq!(
            wire.component(DATA_COMPONENT_MAX_DAMAGE),
            Some(&C::MaxDamage(max))
        );
        let restored = RuntimeItemStack::from_java_stack(&wire).ok_or("repaired sword")?;
        assert_eq!(i32::from(restored.max_damage()), max);
        assert_eq!(restored.damage, expected);
    }
    Ok(())
}

#[test]
fn crafting_retains_firework_star_data_and_map_ids() -> Result<(), String> {
    use ironleaf_sim::vanilla_recipes::{CraftingGrid, find_crafting_recipe};
    let star = FireworkExplosionData {
        shape: 2,
        colors: vec![FixedInt(0xdead)],
        fade_colors: vec![FixedInt(0x00ff00)],
        trail: true,
        twinkle: true,
    };
    let recipe = |inputs: Vec<RuntimeItemStack>| {
        let mut slots = std::array::from_fn(|_| None);
        for (i, input) in inputs.into_iter().enumerate() {
            slots[i] = Some(input.to_crafting_slot_item());
        }
        find_crafting_recipe(&CraftingGrid::new_3x3(slots))
            .map(|out| RuntimeItemStack::from_crafting_output(&out))
            .ok_or("recipe")
    };
    let rocket = recipe(vec![
        stack("paper", vec![])?,
        stack("gunpowder", vec![])?,
        stack("firework_star", vec![C::FireworkExplosion(star.clone())])?,
    ])?;
    assert_eq!(
        rocket.to_java_stack().component(DATA_COMPONENT_FIREWORKS),
        Some(&C::Fireworks(FireworksData {
            flight_duration: 1,
            explosions: vec![star]
        }))
    );
    let maps = recipe(vec![
        stack("filled_map", vec![C::MapId(733)])?,
        stack("map", vec![])?,
    ])?;
    assert_eq!(maps.map_id(), Some(733));
    Ok(())
}

#[test]
fn patched_repair_material_and_gliding_respect_durability() -> Result<(), String> {
    let paper = stack("paper", vec![])?;
    let tool = stack(
        "stick",
        vec![
            C::MaxStackSize(1),
            C::MaxDamage(20),
            C::Damage(19),
            C::Repairable(ComponentHolderSet::Ids(vec![paper.item.0 as i32])),
            C::Glider(()),
            C::Dye(3),
        ],
    )?;
    assert_eq!(tool.dye_color(), Some(3));
    assert!(!tool.can_glide());
    let result = tool
        .anvil_result(Some(&paper), None, false)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(result.result.damage, 14);
    assert_eq!(result.material_units_consumed, 1);
    assert!(
        tool.anvil_result(Some(&stack("iron_ingot", vec![])?), None, false)
            .is_err()
    );
    let mut repaired = tool;
    repaired.damage = result.result.damage;
    assert!(repaired.can_glide());
    Ok(())
}

#[test]
fn block_nbt_and_entity_data_are_checked_before_use() -> Result<(), String> {
    use ironleaf_model::{BlockEntityRecord, BlockEntityTypeId};
    let raw = vec![10, 1, 0, 6, b'S', b'i', b'l', b'e', b'n', b't', 1, 0];
    let tag = ComponentTag::<true>::from_bytes(raw.clone()).map_err(|e| format!("{e:?}"))?;
    let item = stack(
        "stick",
        vec![
            C::CanPlaceOn(vec![BlockPredicateData {
                blocks: None,
                properties: None,
                nbt: Some(tag.clone()),
                exact: vec![],
                partial: vec![],
            }]),
            C::EntityData(TypedEntityData {
                type_id: i32::from(E::PIG.0),
                tag,
            }),
        ],
    )?;
    let state = blocks::default_state_by_name("chest").ok_or("chest")?;
    let mut record = BlockEntityRecord {
        pos: BlockPos { x: 0, y: 64, z: 0 },
        be_type: BlockEntityTypeId(1),
        nbt_payload: raw,
    };
    record.nbt_payload.splice(1..1, [1, 0, 1, b'x', 42]);
    assert!(!item.permits_block(state, true));
    assert!(item.permits_block_with_data(state, true, Some(&record)));
    record.nbt_payload.pop();
    assert!(!item.permits_block_with_data(state, true, Some(&record)));
    for ty in [E::PIG, E::COW] {
        let mut entity = EntityInstance::new(1, [0; 16], ty, DimensionId::Overworld, [0.; 3]);
        item.apply_entity_components(&mut entity);
        assert_eq!(entity.silent, ty == E::PIG);
        assert_eq!(
            entity.data.get(data_idx::SILENT),
            Some(&V::Boolean(ty == E::PIG))
        );
    }
    Ok(())
}

#[test]
fn container_key_and_seeded_loot_are_checked_at_placement() -> Result<(), String> {
    fn field(name: &str, value: &str) -> Vec<u8> {
        let mut bytes = vec![10, 8, 0, name.len() as u8];
        bytes.extend(name.as_bytes());
        bytes.extend((value.len() as u16).to_be_bytes());
        bytes.extend(value.as_bytes());
        bytes
    }
    let mut lock = field("items", "minecraft:stick");
    lock.push(0);
    let mut loot = field("loot_table", "minecraft:chests/simple_dungeon");
    loot.extend([4, 0, 4, b's', b'e', b'e', b'd']);
    loot.extend(42_i64.to_be_bytes());
    loot.push(0);
    let chest = stack(
        "chest",
        vec![
            C::Lock(ComponentTag::from_bytes(lock).map_err(|e| format!("{e:?}"))?),
            C::ContainerLoot(ComponentTag::from_bytes(loot).map_err(|e| format!("{e:?}"))?),
        ],
    )?;
    let record = chest.container_lock_data().ok_or("lock")?;
    assert!(!RuntimeItemStack::unlocks_container(&record, None));
    assert!(!RuntimeItemStack::unlocks_container(
        &record,
        Some(&stack("paper", vec![])?)
    ));
    assert!(RuntimeItemStack::unlocks_container(
        &record,
        Some(&stack("stick", vec![])?)
    ));
    let contents = chest.placed_container_contents(111).ok_or("loot")?;
    assert!(contents.iter().any(Option::is_some));
    assert_eq!(Some(contents), chest.placed_container_contents(222));
    Ok(())
}

#[test]
fn consume_effects_apply_in_order_and_only_store_timed_effects() {
    use ironleaf_sim::combat_effects::EffectId;

    let effect = |id: EffectId, amplifier, duration| MobEffectInstanceWire {
        effect_id: i32::from(id.0),
        details: MobEffectDetails {
            amplifier,
            duration,
            ambient: false,
            show_particles: true,
            show_icon: true,
            hidden_effect: None,
        },
    };
    let apply = |effects, probability: u8| {
        ConsumeEffect::Apply(ApplyEffects {
            effects,
            probability: probability.into(),
        })
    };
    let mut p = player();
    p.health = 16.;
    let mixed = apply(
        vec![
            effect(EffectId::INSTANT_HEALTH, 1, 1),
            effect(EffectId::INSTANT_DAMAGE, 0, 1),
            effect(EffectId::SPEED, 1, 200),
        ],
        1,
    );
    assert!(p.consume_effects(&[mixed], 0));
    assert_eq!(p.health, 14.);
    assert_eq!(p.effects.as_slice().len(), 1);
    assert_eq!(
        p.effects.get(EffectId::SPEED).map(|e| e.duration),
        Some(200)
    );

    let skipped = apply(vec![effect(EffectId::INSTANT_HEALTH, 0, 1)], 0);
    assert!(!p.consume_effects(&[skipped], 0));
    assert_eq!(p.health, 14.);
    let instant = apply(vec![effect(EffectId::INSTANT_DAMAGE, 2, 1)], 1);
    assert!(!p.consume_effects(&[instant], 0));
    assert_eq!(p.health, 0.);
    assert_eq!(p.effects.as_slice().len(), 1);
}
