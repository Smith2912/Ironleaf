//! Focused parity tests for protocol 777 additions:
//! - `ClientboundMultiplayer::SetEntityData` (`0x65`) across all 44 `EntityDataSerializers` (`0..=43`)
//! - `ConfigurationExchange::receive` compressed `ClientInformation` and `CustomPayload`
//! - All 122 MC 26.3 `DataComponents` (`0..=121`) across `VanillaItemStack`, `SlotItemStack`,
//!   `EquipmentEntry`, and `VanillaItemEntityPacket::Stack`
//! - `NbtTextComponent` `translate`/`with`/`extra`/`click_event`/`hover_event` and large (>512 B) text

use ironleaf_java::{
    configuration::{
        ClientInformation, ConfigurationLimits, ServerboundConfiguration, encode_serverbound,
    },
    configuration_exchange::{ConfigurationExchange, ExchangeEvent, ExchangeLimits},
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::{self, NestedLimits},
    gameplay_inventory::{
        self, ArmorTrimData, BannerPatternLayerData, DATA_COMPONENT_BANNER_PATTERNS,
        DATA_COMPONENT_CHARGED_PROJECTILES, DATA_COMPONENT_CONTAINER, DATA_COMPONENT_CUSTOM_NAME,
        DATA_COMPONENT_DAMAGE, DATA_COMPONENT_DYED_COLOR, DATA_COMPONENT_ENCHANTMENTS,
        DATA_COMPONENT_LORE, DATA_COMPONENT_POTION_CONTENTS, DATA_COMPONENT_REPAIR_COST,
        DATA_COMPONENT_STORED_ENCHANTMENTS, DATA_COMPONENT_TRIM, InventoryLimits,
        ItemDataComponent, PotionContentsData, RegistryOrDirect, VANILLA_DATA_COMPONENT_COUNT,
        VanillaItemStack, decode_vanilla_optional_stack, encode_vanilla_optional_stack,
    },
    item_entities::{self, VANILLA_MAXIMUM_PAYLOAD_BYTES, VanillaItemEntityPacket},
    multiplayer_packets::{
        ArmadilloState, CLIENTBOUND_SET_ENTITY_DATA_ID, ClientboundMultiplayer, CopperGolemState,
        Direction, ENTITY_DATA_EOF_MARKER, EntityDataEntry, EntityDataValue, EntityPose,
        EquipmentEntry, EquipmentSlot, GlobalPosWire, HumanoidArm, MAXIMUM_CHAT_TEXT_BYTES,
        NbtTextComponent, PaintingVariantDirect, PaintingVariantHolder, ParticleData,
        PlayerModelKind, PlayerSkinPatchWire, ProfileProperty, ResolvableProfileContent,
        ResolvableProfileWire, SlotItemStack, SnifferState, TextClickEvent, TextComponentNode,
        TextHoverEvent, TextTranslationArg, VillagerDataWire, WeatheringCopperState,
        decode_clientbound, encode_clientbound, encode_entity_data_entries, entity_data_serializer,
    },
};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::frame::{FrameLimits, encode_compressed, encode_uncompressed};

fn show(err: impl std::fmt::Debug) -> String {
    format!("{err:?}")
}

fn plain_stack(item_id: i32, count: u8) -> Result<VanillaItemStack, String> {
    Ok(VanillaItemStack {
        count,
        item_id,
        added_components: Vec::new(),
        removed_components: Vec::new(),
    })
}

fn sample_component(comp_id: i32) -> Result<ItemDataComponent, String> {
    let text = gameplay_inventory::TextComponentNbt::Plain("ok".into());
    let nbt_compound = vec![0x0a, 0x00];
    let nbt_text = vec![0x08, 0x00, 0x01, b'a'];
    let one_holder_set = vec![1];
    let component = match comp_id {
        // Structured variants already modelled in `ItemDataComponent`
        DATA_COMPONENT_DAMAGE => ItemDataComponent::Damage(12),
        DATA_COMPONENT_CUSTOM_NAME => ItemDataComponent::CustomName(text.clone()),
        DATA_COMPONENT_LORE => ItemDataComponent::Lore(vec![text]),
        DATA_COMPONENT_ENCHANTMENTS => ItemDataComponent::Enchantments(vec![(3, 2)]),
        DATA_COMPONENT_REPAIR_COST => ItemDataComponent::RepairCost(5),
        DATA_COMPONENT_STORED_ENCHANTMENTS => ItemDataComponent::StoredEnchantments(vec![(7, 1)]),
        DATA_COMPONENT_DYED_COLOR => ItemDataComponent::DyedColor(0x0033_6699),
        DATA_COMPONENT_CHARGED_PROJECTILES => {
            ItemDataComponent::ChargedProjectiles(vec![plain_stack(1, 1)?])
        }
        DATA_COMPONENT_POTION_CONTENTS => ItemDataComponent::PotionContents(PotionContentsData {
            potion_id: Some(2),
            custom_color: Some(0x0011_2233),
            custom_effects: Vec::new(),
            custom_name: Some("swift".into()),
        }),
        DATA_COMPONENT_TRIM => ItemDataComponent::Trim(ArmorTrimData {
            material: RegistryOrDirect::Reference(1),
            pattern: RegistryOrDirect::Reference(2),
        }),
        DATA_COMPONENT_BANNER_PATTERNS => {
            ItemDataComponent::BannerPatterns(vec![BannerPatternLayerData {
                pattern: RegistryOrDirect::Reference(0),
                color: 14,
            }])
        }
        DATA_COMPONENT_CONTAINER => ItemDataComponent::Container(vec![Some(plain_stack(1, 2)?)]),

        // Raw unnamed Network NBT fallback codecs
        0 | 22 | 49 | 59 | 68 | 81 | 82 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: nbt_compound,
        },

        // Single non-negative VarInt codecs
        1
        | 2
        | 8
        | 12
        | 31
        | 42
        | 43
        | 44
        | 46
        | 48
        | 50
        | 65
        | 75
        | 88..=108
        | 110..=117
        | 121 => ItemDataComponent::raw_varint(comp_id, 1).map_err(show)?,

        // Unit (empty) codecs
        4 | 20 | 34 | 120 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: Vec::new(),
        },

        // UseEffects(bool, bool, f32)
        5 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![1, 0, 0, 0, 0, 0],
        },
        // ItemName(Component)
        9 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: nbt_text,
        },
        // Identifier strings
        10 | 35 | 73 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: b"\x0fminecraft:stone".to_vec(),
        },
        // BlockPredicate lists (empty)
        14 | 15 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0],
        },
        // AttributeModifiers (empty)
        16 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0],
        },
        // CustomModelData (4 empty lists)
        17 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 0, 0, 0],
        },
        // TooltipDisplay(hide_tooltip=false, hidden_components_len=0)
        18 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 0],
        },
        // EnchantmentGlintOverride(bool)
        21 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![1],
        },
        // Food(nutrition=4, saturation=0.0, can_always_eat=false)
        23 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![4, 0, 0, 0, 0, 0],
        },
        // Consumable(seconds=0.0, anim=0, sound_holder=ref(0), has_particles=true, effects_len=0)
        24 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 0, 0, 0, 0, 1, 1, 0],
        },
        // Nested ItemStack(count=1, id=1, added=0, removed=0)
        25 | 80 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![1, 1, 0, 0],
        },
        // UseCooldown(f32=1.0, has_group=false)
        26 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0x3f, 0x80, 0x00, 0x00, 0],
        },
        // HolderSet(0 inline IDs -> varint 1)
        27 | 33 | 67 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: one_holder_set,
        },
        // Tool(rules=0, default_speed=0.0, dmg=1, creative=true)
        28 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 0, 0, 0, 0, 1, 1],
        },
        // Weapon(dmg=1, disable_blocking=0.0)
        29 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![1, 0, 0, 0, 0],
        },
        // AttackRange(6 floats)
        30 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0; 24],
        },
        // Equippable
        32 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1],
        },
        // DeathProtection(effects_len=0)
        36 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0],
        },
        // BlocksAttacks
        37 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0; 24],
        },
        // PiercingWeapon
        38 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 0, 0, 0],
        },
        // KineticWeapon
        39 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        },
        // AttackAnimation | InteractAnimation (2 varints)
        40 | 41 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 0],
        },
        // BundleContents (empty)
        52 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0],
        },
        // MinimumAttackCharge | PotionDurationScale (f32)
        7 | 54 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0; 4],
        },
        // SuspiciousStewEffects (empty) | WritableBookContent (empty) | Bees (empty) | BlockState (empty)
        55 | 56 | 78 | 79 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0],
        },
        // WrittenBookContent
        57 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![1, b'T', 0, 1, b'A', 0, 0, 0],
        },
        // TypedEntityData(type=1, compound)
        60 | 62 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![1, 0x0a, 0x00],
        },
        // BucketEntityData(compound)
        61 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: nbt_compound,
        },
        // Holder references (id + 1 = 1)
        63 | 64 | 66 | 83 | 109 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![1],
        },
        // LodestoneTracker(has_pos=false, tracked=true)
        69 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 1],
        },
        // FireworkExplosion(shape=0, colors=0, fades=0, trail=false, twinkle=false)
        70 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 0, 0, 0, 0],
        },
        // Fireworks(flight=1, explosions=0)
        71 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![1, 0],
        },
        // ResolvableProfile (Partial name="Alex")
        72 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 1, 4, b'A', b'l', b'e', b'x', 0, 0, 0, 0, 0, 0],
        },
        // PotDecorations(4 false optionals)
        76 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![0, 0, 0, 0],
        },
        // Compostable(ResolvableInt direct=1)
        84 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![1, 0, 0, 0, 1],
        },
        // CookingFuel | BrewingFuel
        85 | 86 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![1, 0, 0, 0, 1, 1, 0, 0, 0, 0],
        },
        // MobVisibility(HolderSet, f32)
        87 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![1, 0, 0, 0, 0],
        },
        // SignText
        118 | 119 => ItemDataComponent::Raw {
            component_id: comp_id,
            data: vec![
                0x08, 0, 1, b'a', 0x08, 0, 1, b'a', 0x08, 0, 1, b'a', 0x08, 0, 1, b'a', 0, 0, 0,
            ],
        },
        other => return Err(format!("unhandled component ID in test: {other}")),
    };
    Ok(component)
}

#[test]
fn set_entity_data_all_44_serializers_and_helpers_round_trip() -> Result<(), String> {
    let entries = vec![
        EntityDataEntry::new(0, EntityDataValue::Byte(0x2a)),
        EntityDataEntry::new(1, EntityDataValue::Int(300)),
        EntityDataEntry::new(2, EntityDataValue::Long(987_654_321)),
        EntityDataEntry::new(3, EntityDataValue::Float(1.25)),
        EntityDataEntry::new(4, EntityDataValue::String("ironleaf".into())),
        EntityDataEntry::new(
            5,
            EntityDataValue::Component(NbtTextComponent::literal("Alex")),
        ),
        EntityDataEntry::new(
            6,
            EntityDataValue::OptionalComponent(Some(NbtTextComponent::translate(
                "entity.minecraft.sheep",
            ))),
        ),
        EntityDataEntry::new(7, EntityDataValue::ItemStack(Some(plain_stack(1, 3)?))),
        EntityDataEntry::new(8, EntityDataValue::Boolean(true)),
        EntityDataEntry::new(9, EntityDataValue::Rotations([15.0, -30.0, 45.5])),
        EntityDataEntry::new(10, EntityDataValue::BlockPos([12, 64, -8])),
        EntityDataEntry::new(11, EntityDataValue::OptionalBlockPos(Some([0, 70, 0]))),
        EntityDataEntry::new(12, EntityDataValue::Direction(Direction::North)),
        EntityDataEntry::new(
            13,
            EntityDataValue::OptionalLivingEntityReference(Some([7; 16])),
        ),
        EntityDataEntry::new(14, EntityDataValue::BlockState(42)),
        EntityDataEntry::new(15, EntityDataValue::OptionalBlockState(Some(19))),
        EntityDataEntry::new(
            16,
            EntityDataValue::Particle(ParticleData::Dust {
                color: 0x00ff_00aa,
                scale: 1.5,
            }),
        ),
        EntityDataEntry::new(
            17,
            EntityDataValue::Particles(vec![ParticleData::Simple(0)]),
        ),
        EntityDataEntry::new(
            18,
            EntityDataValue::VillagerData(VillagerDataWire {
                villager_type: 2,
                profession: 5,
                level: 3,
            }),
        ),
        EntityDataEntry::new(19, EntityDataValue::OptionalUnsignedInt(Some(7))),
        EntityDataEntry::new(20, EntityDataValue::Pose(EntityPose::Crouching)),
        EntityDataEntry::new(21, EntityDataValue::CatVariant(1)),
        EntityDataEntry::new(22, EntityDataValue::CatSoundVariant(2)),
        EntityDataEntry::new(23, EntityDataValue::CowVariant(3)),
        EntityDataEntry::new(24, EntityDataValue::CowSoundVariant(0)),
        EntityDataEntry::new(25, EntityDataValue::WolfVariant(4)),
        EntityDataEntry::new(26, EntityDataValue::WolfSoundVariant(1)),
        EntityDataEntry::new(27, EntityDataValue::FrogVariant(2)),
        EntityDataEntry::new(28, EntityDataValue::PigVariant(1)),
        EntityDataEntry::new(29, EntityDataValue::PigSoundVariant(0)),
        EntityDataEntry::new(30, EntityDataValue::ChickenVariant(2)),
        EntityDataEntry::new(31, EntityDataValue::ChickenSoundVariant(1)),
        EntityDataEntry::new(32, EntityDataValue::ZombieNautilusVariant(0)),
        EntityDataEntry::new(
            33,
            EntityDataValue::OptionalGlobalPos(Some(GlobalPosWire {
                dimension: "minecraft:overworld".into(),
                pos: [10, 64, -20],
            })),
        ),
        EntityDataEntry::new(
            34,
            EntityDataValue::PaintingVariant(PaintingVariantHolder::Direct(
                PaintingVariantDirect {
                    width: 2,
                    height: 1,
                    asset_id: "minecraft:kebab".into(),
                    title: Some(NbtTextComponent::literal("Kebab")),
                    author: None,
                },
            )),
        ),
        EntityDataEntry::new(35, EntityDataValue::SnifferState(SnifferState::Digging)),
        EntityDataEntry::new(36, EntityDataValue::ArmadilloState(ArmadilloState::Rolling)),
        EntityDataEntry::new(
            37,
            EntityDataValue::CopperGolemState(CopperGolemState::GettingItem),
        ),
        EntityDataEntry::new(
            38,
            EntityDataValue::WeatheringCopperState(WeatheringCopperState::Weathered),
        ),
        EntityDataEntry::new(39, EntityDataValue::Vector3([0.5, -1.25, 3.0])),
        EntityDataEntry::new(40, EntityDataValue::Quaternion([0.0, 0.707, 0.0, 0.707])),
        EntityDataEntry::new(
            41,
            EntityDataValue::ResolvableProfile(ResolvableProfileWire {
                content: ResolvableProfileContent::Partial {
                    name: Some("Steve".into()),
                    id: None,
                    properties: vec![ProfileProperty {
                        name: "textures".into(),
                        value: "abc".into(),
                        signature: None,
                    }],
                },
                skin_patch: PlayerSkinPatchWire {
                    body: Some("minecraft:entity/player/wide/steve".into()),
                    cape: None,
                    elytra: None,
                    model: Some(PlayerModelKind::Slim),
                },
            }),
        ),
        EntityDataEntry::new(42, EntityDataValue::HumanoidArm(HumanoidArm::Left)),
        EntityDataEntry::new(43, EntityDataValue::DyeColor(14)),
    ];

    assert_eq!(entries.len(), entity_data_serializer::COUNT as usize);
    for (idx, entry) in entries.iter().enumerate() {
        assert_eq!(entry.value.serializer_id(), idx as i32);
    }

    let packet = ClientboundMultiplayer::SetEntityData {
        entity_id: 99,
        entries,
    };
    assert_eq!(packet.id(), CLIENTBOUND_SET_ENTITY_DATA_ID);
    let encoded = encode_clientbound(&packet).map_err(show)?;
    let decoded = decode_clientbound(CLIENTBOUND_SET_ENTITY_DATA_ID, &encoded).map_err(show)?;
    assert_eq!(decoded, packet);

    // Typed helpers & OptionalBlockState exact 26.3 layout (0=None, block_id=Some(block_id))
    let helpers = ClientboundMultiplayer::SetEntityData {
        entity_id: 101,
        entries: vec![
            EntityDataEntry::entity_flags(true, true, false, true, false, true, false),
            EntityDataEntry::air_supply(300),
            EntityDataEntry::pose(EntityPose::Swimming),
            EntityDataEntry::sheep_wool(14, true),
            EntityDataEntry::creeper_state(1),
            EntityDataEntry::creeper_charged(true),
            EntityDataEntry::creeper_ignited(false),
            EntityDataEntry::villager_data(2, 5, 3),
            EntityDataEntry::slime_size(4),
            EntityDataEntry::falling_block_start_pos([1, 70, -2]),
            EntityDataEntry::item_stack(None),
            EntityDataEntry::enderman_carry_state(None),
            EntityDataEntry::display_block_state(55),
            EntityDataEntry::armor_stand_client_flags(true, true, false, false),
            EntityDataEntry::armor_stand_head_pose([1.0, 2.0, 3.0]),
            EntityDataEntry::armor_stand_body_pose([0.0, 0.0, 0.0]),
            EntityDataEntry::armor_stand_left_arm_pose([-10.0, 0.0, 0.0]),
            EntityDataEntry::armor_stand_right_arm_pose([-10.0, 0.0, 0.0]),
            EntityDataEntry::armor_stand_left_leg_pose([0.0, 0.0, -5.0]),
            EntityDataEntry::armor_stand_right_leg_pose([0.0, 0.0, 5.0]),
        ],
    };
    let encoded_helpers = encode_clientbound(&helpers).map_err(show)?;
    let decoded_helpers =
        decode_clientbound(CLIENTBOUND_SET_ENTITY_DATA_ID, &encoded_helpers).map_err(show)?;
    assert_eq!(decoded_helpers, helpers);

    // Verify OptionalBlockState encodes `None` -> 0 and `Some(19)` -> VarInt(19) (not id+1)
    let mut raw_opt_bs = Vec::new();
    encode_entity_data_entries(
        &mut raw_opt_bs,
        &[
            EntityDataEntry::new(0, EntityDataValue::OptionalBlockState(None)),
            EntityDataEntry::new(1, EntityDataValue::OptionalBlockState(Some(19))),
        ],
    )
    .map_err(show)?;
    assert_eq!(
        raw_opt_bs,
        vec![0, 15, 0, 1, 15, 19, ENTITY_DATA_EOF_MARKER]
    );
    Ok(())
}

#[test]
fn configuration_exchange_decompresses_client_information_and_custom_payload() -> Result<(), String>
{
    let limits = ExchangeLimits {
        frame: FrameLimits {
            maximum_body_bytes: 2048,
            maximum_length_prefix_bytes: 3,
        },
        simple: ConfigurationLimits {
            maximum_payload_bytes: 2048,
            maximum_rest_bytes: 2048,
            maximum_cookie_bytes: 512,
            maximum_list_entries: 64,
        },
        nested: NestedLimits {
            maximum_payload_bytes: 2048,
            maximum_entries: 64,
            maximum_text_bytes: 512,
            maximum_nbt_bytes: 512,
            maximum_nbt_nodes: 64,
            maximum_work_units: 100_000,
            nbt: NbtLimits {
                maximum_bytes: 512,
                maximum_depth: 8,
                maximum_tags: 64,
                maximum_collection_length: 64,
                maximum_string_bytes: 256,
            },
        },
        maximum_plan_frames: 32,
        maximum_queued_bytes: 4096,
        maximum_inbound_frames: 64,
        maximum_validation_work: 1_048_576,
    };
    let registry_payload = [1u8, b'r', 1, 1, b'a', 1, 10, 0];
    let registry = CandidateConfigurationPayload::Nested(
        configuration_nested::decode_clientbound(7, &registry_payload, limits.nested)
            .map_err(show)?,
    );
    // Low threshold (4) forces zlib compression on ClientInformation and CustomPayload.
    let mut exchange = ConfigurationExchange::new(&[registry], limits)
        .map_err(show)?
        .with_compression_threshold(4)
        .map_err(show)?;

    let client_info = ClientInformation {
        language: "en_us",
        view_distance: 10,
        chat_visibility: 0,
        chat_colors: true,
        model_customization: 0x7f,
        main_hand: 1,
        text_filtering: false,
        allows_listing: true,
        particles: 0,
    };
    let info_packet = ServerboundConfiguration::ClientInformation(client_info);
    let info_body = encode_serverbound(&info_packet, limits.simple).map_err(show)?;
    let info_compressed =
        encode_compressed(info_packet.id(), &info_body, 4, limits.frame).map_err(show)?;

    let brand_payload = b"\x1aironleaf-vanilla-263-client";
    let custom_packet = ServerboundConfiguration::CustomPayload {
        identifier: "minecraft:brand",
        payload: brand_payload,
    };
    let custom_body = encode_serverbound(&custom_packet, limits.simple).map_err(show)?;
    let custom_compressed =
        encode_compressed(custom_packet.id(), &custom_body, 4, limits.frame).map_err(show)?;

    let step1 = exchange
        .receive(&info_compressed)
        .map_err(show)?
        .ok_or_else(|| "expected compressed ClientInformation step".to_string())?;
    assert!(matches!(
        step1.event,
        ExchangeEvent::OwnedClientInformation(_)
    ));
    assert_eq!(step1.event.as_client_information(), Some(client_info));

    let step2 = exchange
        .receive(&custom_compressed)
        .map_err(show)?
        .ok_or_else(|| "expected compressed CustomPayload step".to_string())?;
    assert!(matches!(
        step2.event,
        ExchangeEvent::OwnedCustomPayload { .. }
    ));
    assert_eq!(
        step2.event.as_custom_payload(),
        Some(("minecraft:brand", &brand_payload[..]))
    );

    // Below-threshold uncompressed packets must continue to yield borrowed variants.
    let ping_or_short = ServerboundConfiguration::CustomPayload {
        identifier: "a:b",
        payload: b"x",
    };
    let short_body = encode_serverbound(&ping_or_short, limits.simple).map_err(show)?;
    let short_uncompressed = encode_uncompressed(
        ping_or_short.id(),
        &short_body,
        FrameLimits {
            maximum_body_bytes: 2048,
            maximum_length_prefix_bytes: 3,
        },
    )
    .map_err(show)?;
    // Note with compression enabled, frames below threshold encode with uncompressed_length = 0.
    let short_framed =
        encode_compressed(ping_or_short.id(), &short_body, 64, limits.frame).map_err(show)?;
    let _ = short_uncompressed;
    let step3 = exchange
        .receive(&short_framed)
        .map_err(show)?
        .ok_or_else(|| "expected below-threshold CustomPayload step".to_string())?;
    assert!(matches!(step3.event, ExchangeEvent::CustomPayload { .. }));
    assert_eq!(step3.event.as_custom_payload(), Some(("a:b", &b"x"[..])));
    Ok(())
}

#[test]
fn all_122_vanilla_data_components_round_trip_across_packets() -> Result<(), String> {
    let mut all_components = Vec::with_capacity(VANILLA_DATA_COMPONENT_COUNT as usize);
    for id in 0..VANILLA_DATA_COMPONENT_COUNT {
        let comp = sample_component(id)?;
        let single = VanillaItemStack {
            item_id: 25,
            count: 2,
            added_components: vec![comp.clone()],
            removed_components: vec![0, 3, 121],
        };
        let encoded_single =
            encode_vanilla_optional_stack(Some(&single), InventoryLimits::vanilla_extended())
                .map_err(|e| format!("encode single comp {id}: {e:?}"))?;
        let decoded_single =
            decode_vanilla_optional_stack(&encoded_single, InventoryLimits::vanilla_extended())
                .map_err(|e| format!("decode single comp {id}: {e:?}"))?;
        let decoded = decoded_single.ok_or_else(|| format!("empty stack for {id}"))?;
        assert_eq!(decoded.item_id, single.item_id);
        assert_eq!(decoded.count, single.count);
        assert_eq!(decoded.removed_components, single.removed_components);
        assert_eq!(decoded.added_components.len(), 1);
        let typed = &decoded.added_components[0];
        assert!(!typed.is_raw(), "opaque component {id}");
        assert_eq!(typed.component_id(), id);
        if !comp.is_raw() {
            assert_eq!(typed, &comp);
        }
        assert_eq!(
            encode_vanilla_optional_stack(Some(&decoded), InventoryLimits::vanilla_extended())
                .map_err(show)?,
            encoded_single,
            "wire mismatch for {id}"
        );
        all_components.push(typed.clone());
    }
    assert_eq!(all_components.len(), 122);

    for (batch_idx, chunk) in all_components.chunks(20).enumerate() {
        let stack = VanillaItemStack {
            item_id: 25 + batch_idx as i32,
            count: 2,
            added_components: chunk.to_vec(),
            removed_components: vec![0, 3, 121],
        };

        // 1. Direct VanillaItemStack optional stream codec
        let encoded_stack =
            encode_vanilla_optional_stack(Some(&stack), InventoryLimits::vanilla_extended())
                .map_err(show)?;
        let decoded_stack =
            decode_vanilla_optional_stack(&encoded_stack, InventoryLimits::vanilla_extended())
                .map_err(show)?;
        assert_eq!(decoded_stack.as_ref(), Some(&stack));

        // 2. SlotItemStack inside ContainerSetSlot & ContainerSetContent
        let slot_stack = SlotItemStack::from_vanilla(&stack);
        let slot_pkt = ClientboundMultiplayer::ContainerSetSlot {
            container_id: 0,
            state_id: 1,
            slot: 36,
            item: Some(slot_stack.clone()),
        };
        let slot_bytes = encode_clientbound(&slot_pkt).map_err(show)?;
        let slot_dec = decode_clientbound(slot_pkt.id(), &slot_bytes).map_err(show)?;
        assert_eq!(slot_dec, slot_pkt);
        assert_eq!(slot_stack.to_vanilla().map_err(show)?, stack);

        let content_pkt = ClientboundMultiplayer::ContainerSetContent {
            container_id: 0,
            state_id: 2,
            items: vec![Some(slot_stack.clone()), None],
            carried: Some(slot_stack),
        };
        let content_bytes = encode_clientbound(&content_pkt).map_err(show)?;
        let content_dec = decode_clientbound(content_pkt.id(), &content_bytes).map_err(show)?;
        assert_eq!(content_dec, content_pkt);

        // 3. EquipmentEntry inside SetEquipment
        let equip_entry = EquipmentEntry::from_vanilla(EquipmentSlot::MainHand, Some(&stack));
        let equip_pkt = ClientboundMultiplayer::SetEquipment {
            entity_id: 77,
            slots: vec![equip_entry.clone()],
        };
        let equip_bytes = encode_clientbound(&equip_pkt).map_err(show)?;
        let equip_dec = decode_clientbound(equip_pkt.id(), &equip_bytes).map_err(show)?;
        assert_eq!(equip_dec, equip_pkt);
        assert_eq!(
            equip_entry.to_vanilla().map_err(show)?.as_ref(),
            Some(&stack)
        );

        // 4. VanillaItemEntityPacket::Stack decoded via SetEntityData (`0x65`)
        let item_entity_pkt = VanillaItemEntityPacket::Stack {
            id: 55,
            stack: stack.clone(),
            no_gravity: true,
        };
        assert_eq!(item_entity_pkt.id(), CLIENTBOUND_SET_ENTITY_DATA_ID);
        let item_entity_bytes =
            item_entities::encode_vanilla(&item_entity_pkt, VANILLA_MAXIMUM_PAYLOAD_BYTES)
                .map_err(show)?;
        let item_entity_dec =
            decode_clientbound(CLIENTBOUND_SET_ENTITY_DATA_ID, &item_entity_bytes).map_err(show)?;
        assert_eq!(
            item_entity_dec,
            ClientboundMultiplayer::SetEntityData {
                entity_id: 55,
                entries: vec![
                    EntityDataEntry::no_gravity(true),
                    EntityDataEntry::item_stack(Some(stack)),
                ],
            }
        );
    }

    Ok(())
}

#[test]
fn nbt_text_component_rich_events_and_large_payload_round_trip() -> Result<(), String> {
    let long_literal = "ironleaf-".repeat(450); // ~4050 bytes, well above legacy 512 B cap
    assert!(long_literal.len() > 4000 && long_literal.len() <= MAXIMUM_CHAT_TEXT_BYTES);

    let complex = NbtTextComponent::translate_with(
        "chat.type.text",
        vec![
            TextTranslationArg::String("Steve".into()),
            TextTranslationArg::Bool(true),
            TextTranslationArg::Int(42),
            TextTranslationArg::Long(-99),
            TextTranslationArg::float(1.5).map_err(show)?,
            TextTranslationArg::double(2.25).map_err(show)?,
            TextTranslationArg::Component(NbtTextComponent::rich(TextComponentNode {
                text: Some(long_literal.clone()),
                color: Some("aqua".into()),
                italic: Some(true),
                ..TextComponentNode::default()
            })),
        ],
    )
    .with_extra(vec![
        NbtTextComponent::literal(" [clickable]").with_click_event(TextClickEvent::OpenUrl(
            "https://example.invalid/wiki".into(),
        )),
        NbtTextComponent::rich(TextComponentNode {
            text: Some(" [cmd]".into()),
            click_event: Some(TextClickEvent::RunCommand("/help".into())),
            hover_event: Some(TextHoverEvent::ShowText(Box::new(
                NbtTextComponent::literal("Run help command"),
            ))),
            ..TextComponentNode::default()
        }),
        NbtTextComponent::rich(TextComponentNode {
            text: Some(" [item]".into()),
            click_event: Some(TextClickEvent::SuggestCommand("/msg Steve ".into())),
            hover_event: Some(TextHoverEvent::ShowItem {
                id: "minecraft:diamond_sword".into(),
                count: Some(1),
                components: Some(vec![0x0a, 0x00]),
            }),
            ..TextComponentNode::default()
        }),
        NbtTextComponent::rich(TextComponentNode {
            text: Some(" [entity]".into()),
            click_event: Some(TextClickEvent::CopyToClipboard("copied".into())),
            hover_event: Some(TextHoverEvent::ShowEntity {
                id: "minecraft:sheep".into(),
                uuid: "12345678-1234-1234-1234-1234567890ab".into(),
                name: Some(Box::new(NbtTextComponent::literal("Woolly"))),
            }),
            ..TextComponentNode::default()
        }),
        NbtTextComponent::rich(TextComponentNode {
            text: Some(" [page]".into()),
            click_event: Some(TextClickEvent::ChangePage(3)),
            ..TextComponentNode::default()
        }),
        NbtTextComponent::rich(TextComponentNode {
            text: Some(" [custom]".into()),
            click_event: Some(TextClickEvent::Custom {
                id: "ironleaf:action".into(),
                payload: Some(vec![0x01, 0x7f]),
            }),
            ..TextComponentNode::default()
        }),
    ]);

    let chat_pkt = ClientboundMultiplayer::SystemChat {
        content: complex,
        overlay: false,
    };
    let encoded = encode_clientbound(&chat_pkt).map_err(show)?;
    assert!(encoded.len() > 4000);
    let decoded = decode_clientbound(chat_pkt.id(), &encoded).map_err(show)?;
    assert_eq!(decoded, chat_pkt);

    // Also verify camelCase legacy `clickEvent` / `hoverEvent` compound keys decode cleanly.
    let mut legacy_nbt = Vec::new();
    legacy_nbt.push(0x0a); // Root Compound
    // text: "legacy"
    legacy_nbt.push(0x08);
    legacy_nbt.extend_from_slice(&4u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"text");
    legacy_nbt.extend_from_slice(&6u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"legacy");
    // clickEvent: { action: "run_command", command: "/say hi" }
    legacy_nbt.push(0x0a);
    legacy_nbt.extend_from_slice(&10u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"clickEvent");
    legacy_nbt.push(0x08);
    legacy_nbt.extend_from_slice(&6u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"action");
    legacy_nbt.extend_from_slice(&11u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"run_command");
    legacy_nbt.push(0x08);
    legacy_nbt.extend_from_slice(&7u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"command");
    legacy_nbt.extend_from_slice(&7u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"/say hi");
    legacy_nbt.push(0x00); // end clickEvent
    // hoverEvent: { action: "show_text", value: "tip" }
    legacy_nbt.push(0x0a);
    legacy_nbt.extend_from_slice(&10u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"hoverEvent");
    legacy_nbt.push(0x08);
    legacy_nbt.extend_from_slice(&6u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"action");
    legacy_nbt.extend_from_slice(&9u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"show_text");
    legacy_nbt.push(0x08);
    legacy_nbt.extend_from_slice(&5u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"value");
    legacy_nbt.extend_from_slice(&3u16.to_be_bytes());
    legacy_nbt.extend_from_slice(b"tip");
    legacy_nbt.push(0x00); // end hoverEvent
    legacy_nbt.push(0x00); // end root
    legacy_nbt.push(0x00); // overlay = false

    let legacy_decoded = decode_clientbound(chat_pkt.id(), &legacy_nbt).map_err(show)?;
    assert_eq!(
        legacy_decoded,
        ClientboundMultiplayer::SystemChat {
            content: NbtTextComponent::rich(TextComponentNode {
                text: Some("legacy".into()),
                click_event: Some(TextClickEvent::RunCommand("/say hi".into())),
                hover_event: Some(TextHoverEvent::ShowText(Box::new(
                    NbtTextComponent::literal("tip")
                ))),
                ..TextComponentNode::default()
            }),
            overlay: false,
        }
    );

    Ok(())
}

#[test]
fn clientbound_lists_follow_frame_and_explicit_protocol_limits() -> Result<(), String> {
    use ClientboundMultiplayer as Packet;
    use ironleaf_java::multiplayer_packets::{
        AttributeModifierWire, AttributeSnapshotWire, CLIENTBOUND_REMOVE_ENTITIES_ID,
        MAXIMUM_PAYLOAD_BYTES, MultiplayerPacketError,
    };
    let snapshot = AttributeSnapshotWire {
        attribute_id: 3,
        base: 1.,
        modifiers: (0..160)
            .map(|i| AttributeModifierWire {
                id: format!("test:m{i}"),
                amount: 1.,
                operation: 0,
            })
            .collect(),
    };
    for packet in [
        Packet::RemoveEntities((0..4096).collect()),
        Packet::PlayerInfoRemove(vec![[7; 16]; 200]),
        Packet::SetPassengers {
            vehicle_id: 1,
            passengers: (2..259).collect(),
        },
        Packet::ContainerSetContent {
            container_id: 1,
            state_id: 0,
            items: vec![None; 257],
            carried: None,
        },
        Packet::UpdateTags {
            registries: vec![(
                "minecraft:item".into(),
                vec![("test:large".into(), (0..4096).collect())],
            )],
        },
        Packet::UpdateAttributes {
            entity_id: 1,
            attributes: vec![snapshot.clone()],
        },
    ] {
        let bytes = encode_clientbound(&packet).map_err(show)?;
        assert_eq!(
            decode_clientbound(packet.id(), &bytes).map_err(show)?,
            packet
        );
        assert!(decode_clientbound(packet.id(), &bytes[..bytes.len() - 1]).is_err());
    }
    let capped = Packet::UpdateAttributes {
        entity_id: 1,
        attributes: vec![snapshot; 129],
    };
    assert_eq!(
        encode_clientbound(&capped),
        Err(MultiplayerPacketError::CollectionLimit)
    );
    assert_eq!(
        decode_clientbound(capped.id(), &[1, 129, 1]),
        Err(MultiplayerPacketError::CollectionLimit)
    );
    for data in [
        &[0xff, 0xff, 0xff, 0xff, 7][..],
        &[0xff, 0xff, 0xff, 0xff, 15],
        &[0x81, 1, 1],
    ] {
        assert!(decode_clientbound(CLIENTBOUND_REMOVE_ENTITIES_ID, data).is_err());
    }
    assert!(encode_clientbound(&Packet::RemoveEntities(vec![1; MAXIMUM_PAYLOAD_BYTES])).is_err());
    Ok(())
}

#[test]
fn nested_component_rules_roundtrip_and_reject_invalid_payloads() -> Result<(), String> {
    use gameplay_inventory::*;
    let limits = InventoryLimits::vanilla_extended();
    let mut stack = plain_stack(2, 1)?;
    let tool = ToolData {
        rules: vec![
            ToolRule {
                blocks: ComponentHolderSet::Ids(vec![3]),
                speed: Some(FiniteF32::new(4.).map_err(show)?),
                correct_for_drops: None,
            },
            ToolRule {
                blocks: ComponentHolderSet::Tag("test:ore".into()),
                speed: None,
                correct_for_drops: Some(true),
            },
        ],
        default_mining_speed: FiniteF32::new(1.).map_err(show)?,
        damage_per_block: 3,
        can_destroy_in_creative: true,
    };
    assert_eq!(tool.evaluate(3, |tag, _| tag == "test:ore"), (4., true));
    assert_eq!(tool.evaluate(5, |_, _| false), (1., false));
    stack.added_components = vec![
        ItemDataComponent::Tool(tool),
        ItemDataComponent::CanBreak(vec![BlockPredicateData {
            blocks: None,
            properties: Some(vec![PropertyMatcher {
                name: "age".into(),
                test: PropertyTest::Range(PropertyRange {
                    min: Some("2".into()),
                    max: Some("15".into()),
                }),
            }]),
            nbt: Some(ComponentTag::from_bytes(vec![10, 0]).map_err(show)?),
            exact: vec![ItemDataComponent::MapId(17)],
            partial: vec![],
        }]),
        ItemDataComponent::Consumable(ConsumableData {
            seconds: FiniteF32::new(1.5).map_err(show)?,
            animation: 1,
            sound: RegistryOrDirect::Direct(SoundEventData {
                id: "test:use".into(),
                fixed_range: None,
            }),
            has_particles: true,
            effects: vec![
                ConsumeEffect::Clear(()),
                ConsumeEffect::Remove(ComponentHolderSet::Ids(vec![2])),
            ],
        }),
        ItemDataComponent::Fireworks(FireworksData {
            flight_duration: 2,
            explosions: vec![FireworkExplosionData {
                shape: 1,
                colors: vec![FixedInt(-1)],
                fade_colors: vec![FixedInt(123)],
                trail: true,
                twinkle: false,
            }],
        }),
    ];
    let bytes = encode_vanilla_optional_stack(Some(&stack), limits).map_err(show)?;
    assert_eq!(
        decode_vanilla_optional_stack(&bytes, limits).map_err(show)?,
        Some(stack.clone())
    );
    for n in 0..bytes.len() {
        assert!(decode_vanilla_optional_stack(&bytes[..n], limits).is_err());
    }
    for payload in [
        &[1, 2, 1, 0, 1, 0][..],
        &[1, 2, 1, 0, 23, 1, 127, 128, 0, 0, 0],
        &[1, 2, 1, 0, 36, 1, 5],
        &[1, 2, 1, 0, 61, 8, 0, 0],
    ] {
        assert!(decode_vanilla_optional_stack(payload, limits).is_err());
    }
    for _ in 0..5 {
        let mut outer = plain_stack(1, 1)?;
        outer
            .added_components
            .push(ItemDataComponent::BundleContents(vec![stack]));
        stack = outer;
    }
    assert!(encode_vanilla_optional_stack(Some(&stack), limits).is_err());
    Ok(())
}

#[test]
fn sign_sides_keep_style_and_wax_and_large_bundles_reencode() -> Result<(), String> {
    use gameplay_inventory::{SignTextData, TextComponentNbt as Text};
    use ironleaf_nbt::views::ValueView;
    let mut stack = plain_stack(1, 1)?;
    let side = SignTextData {
        messages: [
            Text::Plain("😀".into()),
            Text::Compound {
                text: "two".into(),
                color: None,
                bold: Some(true),
            },
            Text::Rich(Box::new(TextComponentNode {
                text: Some("three".into()),
                italic: Some(true),
                ..Default::default()
            })),
            // Unknown style inside a list root must survive as a complete NBT value.
            Text::RawTag(b"\x09\x0a\0\0\0\x01\x08\0\x04text\0\x01a\x01\0\x03new\x01\0".to_vec()),
        ],
        filtered: Some(std::array::from_fn(|_| Text::Plain(String::new()))),
        color: 14,
        glowing: true,
    };
    stack.added_components = vec![
        ItemDataComponent::SignTextFront(Box::new(side.clone())),
        ItemDataComponent::SignTextBack(Box::new(side)),
        ItemDataComponent::Waxed(()),
    ];
    let limits = InventoryLimits::vanilla_extended();
    let wire = encode_vanilla_optional_stack(Some(&stack), limits).map_err(show)?;
    let decoded = decode_vanilla_optional_stack(&wire, limits)
        .map_err(show)?
        .ok_or("sign stack")?;
    assert_eq!(decoded, stack);
    let tag = decoded.sign_block_entity().map_err(show)?.ok_or("sign")?;
    let ValueView::Compound(root) = tag.value().map_err(show)? else {
        return Err("compound".into());
    };
    assert!(matches!(
        root.find_unique(b"is_waxed").map_err(show)?,
        Some(ValueView::Byte(1))
    ));
    for key in ["front_text", "back_text"] {
        let Some(ValueView::Compound(side)) = root.find_unique(key.as_bytes()).map_err(show)?
        else {
            return Err(key.into());
        };
        assert!(matches!(
            side.find_unique(b"color").map_err(show)?,
            Some(ValueView::String(b"red"))
        ));
        for (name, kind) in [("messages", 10), ("filtered_messages", 8)] {
            let Some(ValueView::List(list)) = side.find_unique(name.as_bytes()).map_err(show)?
            else {
                return Err(name.into());
            };
            assert_eq!((list.element_tag(), list.len()), (kind, 4));
        }
    }
    stack.added_components = vec![ItemDataComponent::BundleContents(vec![
        plain_stack(1, 1)?;
        1024
    ])];
    let bytes = encode_vanilla_optional_stack(Some(&stack), limits).map_err(show)?;
    assert_eq!(
        decode_vanilla_optional_stack(&bytes, limits).map_err(show)?,
        Some(stack)
    );
    Ok(())
}
