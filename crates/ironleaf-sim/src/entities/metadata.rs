//! Entity-specific protocol 777 metadata. Each type starts after its parent's
//! last field. The simulation's choice of brain/vehicle state is independent
//! of the wire hierarchy (for example, a horse is also a mob).
use super::*;
use EntityDataValue::*;
use EntityTypeId as E;
use data_idx::*;

const STAND_POSES: [[f32; 3]; 6] = [
    [0.0; 3],
    [0.0; 3],
    [-10.0, 0.0, -10.0],
    [-15.0, 0.0, 10.0],
    [-1.0, 0.0, -1.0],
    [1.0, 0.0, 1.0],
];

pub(super) fn stand_poses() -> [[f32; 3]; 6] {
    STAND_POSES
}

fn stack(name: &str) -> EntityDataValue {
    let item = items::item_from_name(name);
    ItemStack {
        item,
        count: u8::from(item.is_some()),
    }
}

fn variant(type_id: i32) -> EntityDataValue {
    Variant { type_id, id: 0 }
}

fn is_ageable(ty: E) -> bool {
    matches!(
        ty,
        E::ARMADILLO
            | E::AXOLOTL
            | E::BEE
            | E::CAMEL
            | E::CAMEL_HUSK
            | E::CAT
            | E::CHICKEN
            | E::COW
            | E::DOLPHIN
            | E::DONKEY
            | E::FOX
            | E::FROG
            | E::GLOW_SQUID
            | E::GOAT
            | E::HAPPY_GHAST
            | E::HOGLIN
            | E::HORSE
            | E::LLAMA
            | E::MAGMA_CUBE
            | E::MOOSHROOM
            | E::MULE
            | E::NAUTILUS
            | E::OCELOT
            | E::PANDA
            | E::PARROT
            | E::PIG
            | E::POLAR_BEAR
            | E::RABBIT
            | E::SHEEP
            | E::SKELETON_HORSE
            | E::SLIME
            | E::SNIFFER
            | E::SQUID
            | E::STRIDER
            | E::SULFUR_CUBE
            | E::TRADER_LLAMA
            | E::TURTLE
            | E::VILLAGER
            | E::WANDERING_TRADER
            | E::WOLF
            | E::ZOMBIE_HORSE
            | E::ZOMBIE_NAUTILUS
    )
}

impl EntityData {
    pub(crate) fn set_baby_for(&mut self, ty: E, baby: bool) {
        match ty {
            E::PIGLIN => self.set(PIGLIN_BABY, Boolean(baby)),
            E::ZOGLIN
            | E::ZOMBIE
            | E::ZOMBIE_VILLAGER
            | E::DROWNED
            | E::HUSK
            | E::ZOMBIFIED_PIGLIN => self.set(ZOMBIE_BABY, Boolean(baby)),
            _ if is_ageable(ty) => self.set_baby(baby),
            _ => {}
        }
    }
}

impl EntityData {
    fn fields<const N: usize>(&mut self, start: u8, values: [EntityDataValue; N]) {
        for (index, value) in (start..u8::MAX).zip(values) {
            self.set(index, value);
        }
    }

    fn display(&mut self, ty: E) {
        let identity = Quaternion([0., 0., 0., 1.]);
        self.fields(
            DISPLAY_INTERPOLATION_START,
            [
                Int(0),
                Int(0),
                Int(0),
                Vector3([0.; 3]),
                Vector3([1.; 3]),
                identity.clone(),
                identity,
                Byte(0),
                Int(-1),
                Float(1.),
                Float(0.),
                Float(1.),
                Float(0.),
                Float(0.),
                Int(-1),
            ],
        );
        match ty {
            E::BLOCK_DISPLAY => self.set(DISPLAY_BLOCK, BlockState(VanillaBlockState::AIR)),
            E::ITEM_DISPLAY => self.fields(
                DISPLAY_ITEM,
                [
                    ItemStack {
                        item: None,
                        count: 0,
                    },
                    Byte(0),
                ],
            ),
            E::TEXT_DISPLAY => self.fields(
                DISPLAY_TEXT,
                [
                    Component(std::string::String::new()),
                    Int(200),
                    Int(0x4000_0000),
                    Byte(-1),
                    Byte(0),
                ],
            ),
            _ => {}
        }
    }

    pub(super) fn define_specific(&mut self, ty: E, kind: &EntityKindState) {
        if ty.meta().is_some_and(|m| m.mob) {
            self.set(MOB_FLAGS, Byte(0));
        }
        if matches!(ty, E::PLAYER | E::MANNEQUIN) {
            self.fields(PLAYER_MAIN_HAND, [Variant { type_id: 42, id: 1 }, Byte(0)]);
        }
        if is_ageable(ty) {
            self.fields(AGEABLE_BABY, [Boolean(false), Boolean(false)]);
        }
        if matches!(
            ty,
            E::CAT | E::WOLF | E::PARROT | E::NAUTILUS | E::ZOMBIE_NAUTILUS
        ) {
            self.fields(TAMEABLE_FLAGS, [Byte(0), OptionalLivingEntityRef(None)]);
        }
        if matches!(
            ty,
            E::EVOKER | E::ILLUSIONER | E::PILLAGER | E::RAVAGER | E::VINDICATOR | E::WITCH
        ) {
            self.set(RAIDER_CELEBRATING, Boolean(false));
        }
        if matches!(
            ty,
            E::COD | E::SALMON | E::PUFFERFISH | E::TADPOLE | E::TROPICAL_FISH
        ) {
            self.set(FISH_FROM_BUCKET, Boolean(false));
        }
        if matches!(
            ty,
            E::ZOMBIE | E::ZOMBIE_VILLAGER | E::DROWNED | E::HUSK | E::ZOMBIFIED_PIGLIN
        ) {
            self.fields(ZOMBIE_BABY, [Boolean(false), Int(0), Boolean(false)]);
        }
        if matches!(ty, E::ARROW | E::SPECTRAL_ARROW | E::TRIDENT) {
            self.fields(ARROW_FLAGS, [Byte(0), Byte(0), Boolean(false)]);
        }
        if matches!(
            kind,
            EntityKindState::Boat(_) | EntityKindState::Minecart(_)
        ) {
            self.fields(BOAT_HURT, [Int(0), Int(1), Float(0.)]);
        }
        if let EntityKindState::Minecart(cart) = kind {
            self.fields(
                MINECART_BLOCK,
                [
                    OptionalBlockState(cart.custom_block),
                    Int(cart.custom_offset),
                ],
            );
        }
        if matches!(kind, EntityKindState::Mount(_)) && ty != E::STRIDER {
            self.set(HORSE_FLAGS, Byte(0));
        }
        match ty {
            E::PLAYER => self.fields(
                PLAYER_ABSORPTION,
                [
                    Float(0.),
                    Int(0),
                    OptionalUnsignedInt(None),
                    OptionalUnsignedInt(None),
                ],
            ),
            E::MANNEQUIN => self.fields(
                MANNEQUIN_PROFILE,
                [
                    ResolvableProfile(EntityResolvableProfile {
                        content: EntityProfileContent::Partial {
                            name: None,
                            id: None,
                            properties: Vec::new(),
                        },
                        skin_patch: EntitySkinPatch::default(),
                    }),
                    Boolean(false),
                    OptionalComponent(None),
                ],
            ),
            E::ARMOR_STAND => {
                self.set(ARMOR_STAND_CLIENT_FLAGS, Byte(0));
                self.fields(ARMOR_STAND_HEAD_POSE, STAND_POSES.map(Rotations));
            }
            E::BLOCK_DISPLAY | E::ITEM_DISPLAY | E::TEXT_DISPLAY => self.display(ty),
            E::INTERACTION => {
                self.fields(INTERACTION_WIDTH, [Float(1.), Float(1.), Boolean(false)])
            }
            E::PAINTING => self.fields(
                HANGING_DIRECTION,
                [
                    Direction(2),
                    PaintingVariant(PaintingVariantValue::Reference(0)),
                ],
            ),
            E::ITEM_FRAME | E::GLOW_ITEM_FRAME => self.fields(
                ITEM_FRAME_DIRECTION,
                [
                    Direction(0),
                    ItemStack {
                        item: None,
                        count: 0,
                    },
                    Int(0),
                ],
            ),
            E::CUSHION => self.set(CUSHION_COLOR, DyeColor(0)),
            E::END_CRYSTAL => {
                self.fields(CRYSTAL_BEAM_TARGET, [OptionalBlockPos(None), Boolean(true)])
            }
            E::FALLING_BLOCK => self.set(
                FALLING_BLOCK_START_POS,
                BlockPos(ironleaf_model::BlockPos { x: 0, y: 0, z: 0 }),
            ),
            E::TNT => self.fields(
                TNT_FUSE,
                [
                    Int(80),
                    BlockState(
                        blocks::default_state_by_name("tnt").unwrap_or(VanillaBlockState::AIR),
                    ),
                ],
            ),
            E::EXPERIENCE_ORB => self.set(XP_VALUE, Int(1)),
            E::ITEM | E::OMINOUS_ITEM_SPAWNER => self.set(
                ITEM_STACK,
                ItemStack {
                    item: None,
                    count: 0,
                },
            ),
            E::AREA_EFFECT_CLOUD => self.fields(
                CLOUD_RADIUS,
                [
                    Float(3.),
                    Boolean(false),
                    Particle(EntityParticleData::Custom {
                        particle_id: 28,
                        payload: vec![0; 4],
                    }),
                ],
            ),
            E::FISHING_BOBBER => self.fields(FISHING_TARGET, [Int(0), Boolean(false)]),
            E::ARROW => self.set(ARROW_EFFECT_COLOR, Int(-1)),
            E::TRIDENT => self.fields(TRIDENT_LOYALTY, [Byte(0), Boolean(false)]),
            E::FIREWORK_ROCKET => self.fields(
                FIREWORK_ITEM,
                [
                    stack("firework_rocket"),
                    OptionalUnsignedInt(None),
                    Boolean(false),
                ],
            ),
            E::WITHER_SKULL => self.set(WITHER_SKULL_DANGEROUS, Boolean(false)),
            E::FIREBALL | E::SMALL_FIREBALL => self.set(ITEM_STACK, stack("fire_charge")),
            E::EGG
            | E::SNOWBALL
            | E::EYE_OF_ENDER
            | E::ENDER_PEARL
            | E::SPLASH_POTION
            | E::LINGERING_POTION
            | E::EXPERIENCE_BOTTLE => {
                let name = if ty == E::EYE_OF_ENDER {
                    "ender_eye"
                } else {
                    ty.name().unwrap_or_default()
                };
                self.set(ITEM_STACK, stack(name));
            }
            E::FURNACE_MINECART => self.set(MINECART_HAS_FUEL, Boolean(false)),
            E::COMMAND_BLOCK_MINECART => self.fields(
                MINECART_COMMAND,
                [
                    String(std::string::String::new()),
                    Component(std::string::String::new()),
                ],
            ),
            E::ALLAY => self.fields(ALLAY_DANCING, [Boolean(false), Boolean(true)]),
            E::ARMADILLO => self.set(ARMADILLO_STATE, variant(36)),
            E::AXOLOTL => self.fields(AXOLOTL_VARIANT, [Int(0), Boolean(false), Boolean(false)]),
            E::BAT => self.set(BAT_FLAGS, Byte(1)),
            E::BEE => self.fields(BEE_FLAGS, [Byte(0), Long(-1)]),
            E::BLAZE => self.set(BLAZE_FLAGS, Byte(0)),
            E::BOGGED => self.set(BOGGED_SHEARED, Boolean(false)),
            E::CAMEL | E::CAMEL_HUSK => self.fields(CAMEL_DASH, [Boolean(false), Long(0)]),
            E::CAT => self.fields(
                CAT_VARIANT,
                [
                    variant(21),
                    Boolean(false),
                    Boolean(false),
                    Int(14),
                    variant(22),
                ],
            ),
            E::CAVE_SPIDER | E::SPIDER => self.set(SPIDER_FLAGS, Byte(0)),
            E::CHICKEN => self.fields(CHICKEN_VARIANT, [variant(30), variant(31)]),
            E::COPPER_GOLEM => self.fields(COPPER_WEATHERING, [variant(38), variant(37)]),
            E::COW => self.fields(COW_VARIANT, [variant(23), variant(24)]),
            E::CREAKING => self.fields(
                CREAKING_CAN_MOVE,
                [
                    Boolean(true),
                    Boolean(false),
                    Boolean(false),
                    OptionalBlockPos(None),
                ],
            ),
            E::CREEPER => self.set_creeper_state(-1, false, false),
            E::DOLPHIN => self.fields(DOLPHIN_GOT_FISH, [Boolean(false), Int(2400)]),
            E::DONKEY | E::MULE => self.set(CHESTED_HORSE_HAS_CHEST, Boolean(false)),
            E::ENDERMAN => self.fields(
                ENDERMAN_CARRIED_BLOCK,
                [OptionalBlockState(None), Boolean(false), Boolean(false)],
            ),
            E::ENDER_DRAGON => self.set(DRAGON_PHASE, Int(10)),
            E::EVOKER | E::ILLUSIONER => self.set(SPELLCASTER_SPELL, Byte(0)),
            E::FOX => self.fields(
                FOX_TYPE,
                [
                    Int(0),
                    Byte(0),
                    OptionalLivingEntityRef(None),
                    OptionalLivingEntityRef(None),
                ],
            ),
            E::FROG => self.fields(FROG_VARIANT, [variant(27), OptionalUnsignedInt(None)]),
            E::GHAST => self.set(GHAST_CHARGING, Boolean(false)),
            E::GLOW_SQUID => self.set(GLOW_SQUID_DARK_TICKS, Int(0)),
            E::GOAT => self.fields(
                GOAT_SCREAMING,
                [Boolean(false), Boolean(true), Boolean(true)],
            ),
            E::GUARDIAN | E::ELDER_GUARDIAN => {
                self.fields(GUARDIAN_MOVING, [Boolean(false), Int(0)])
            }
            E::HAPPY_GHAST => {
                self.fields(HAPPY_GHAST_LEASH_HOLDER, [Boolean(false), Boolean(false)])
            }
            E::HOGLIN => self.set(HOGLIN_IMMUNE, Boolean(false)),
            E::HORSE => self.set(HORSE_VARIANT, Int(0)),
            E::IRON_GOLEM => self.set(IRON_GOLEM_FLAGS, Byte(0)),
            E::LLAMA | E::TRADER_LLAMA => {
                self.fields(CHESTED_HORSE_HAS_CHEST, [Boolean(false), Int(0), Int(0)])
            }
            E::MAGMA_CUBE | E::SLIME => self.set(SLIME_SIZE, Int(1)),
            E::SULFUR_CUBE => self.fields(SLIME_SIZE, [Int(1), Int(0), Boolean(false)]),
            E::MOOSHROOM => self.set(MOOSHROOM_VARIANT, Int(0)),
            E::NAUTILUS | E::ZOMBIE_NAUTILUS => {
                self.set(NAUTILUS_DASH, Boolean(false));
                if ty == E::ZOMBIE_NAUTILUS {
                    self.set(ZOMBIE_NAUTILUS_VARIANT, variant(32));
                }
            }
            E::OCELOT => self.set(OCELOT_TRUSTING, Boolean(false)),
            E::PANDA => self.fields(
                PANDA_UNHAPPY_COUNTER,
                [Int(0), Int(0), Int(0), Byte(0), Byte(0), Byte(0)],
            ),
            E::PARROT => self.set(PARROT_VARIANT, Int(0)),
            E::PHANTOM => self.set(PHANTOM_SIZE, Int(0)),
            E::PIG => self.fields(PIG_BOOST_TIME, [Int(0), variant(28), variant(29)]),
            E::PIGLIN => self.fields(
                PIGLIN_IMMUNE,
                [
                    Boolean(false),
                    Boolean(false),
                    Boolean(false),
                    Boolean(false),
                ],
            ),
            E::PIGLIN_BRUTE => self.set(PIGLIN_IMMUNE, Boolean(false)),
            E::PILLAGER => self.set(PILLAGER_CHARGING, Boolean(false)),
            E::POLAR_BEAR => self.set(POLAR_BEAR_STANDING, Boolean(false)),
            E::PUFFERFISH => self.set(PUFFERFISH_PUFF_STATE, Int(0)),
            E::RABBIT => self.set(RABBIT_TYPE, Int(0)),
            E::SALMON => self.set(SALMON_SIZE, Int(1)),
            E::SHEEP => self.set_sheep_wool(0, false),
            E::SHULKER => self.fields(SHULKER_ATTACH_FACE, [Direction(0), Byte(0), Byte(16)]),
            E::SKELETON => self.set(SKELETON_CONVERTING, Boolean(false)),
            E::SNIFFER => self.fields(SNIFFER_STATE, [variant(35), Int(0)]),
            E::SNOW_GOLEM => self.set(SNOW_GOLEM_FLAGS, Byte(16)),
            E::STRIDER => self.fields(STRIDER_BOOST_TIME, [Int(0), Boolean(false)]),
            E::TADPOLE => self.set(AGE_LOCKED, Boolean(false)),
            E::TROPICAL_FISH => self.set(TROPICAL_FISH_VARIANT, Int(0)),
            E::TURTLE => self.fields(TURTLE_HAS_EGG, [Boolean(false), Boolean(false)]),
            E::VEX => self.set(VEX_FLAGS, Byte(0)),
            E::VILLAGER | E::WANDERING_TRADER => self.set(VILLAGER_UNHAPPY, Int(0)),
            E::WARDEN => self.set(WARDEN_ANGER, Int(0)),
            E::WITCH => self.set(WITCH_USING_ITEM, Boolean(false)),
            E::WITHER => self.fields(WITHER_TARGET_A, [Int(0), Int(0), Int(0), Int(0)]),
            E::WOLF => self.fields(
                WOLF_INTERESTED,
                [Boolean(false), Int(14), Long(-1), variant(25), variant(26)],
            ),
            E::ZOGLIN => self.set(ZOGLIN_BABY, Boolean(false)),
            E::ZOMBIE_VILLAGER => self.fields(
                ZOMBIE_VILLAGER_CONVERTING,
                [
                    Boolean(false),
                    VillagerData {
                        biome_type: 0,
                        profession: 0,
                        level: 1,
                    },
                    Boolean(false),
                ],
            ),
            _ if matches!(kind, EntityKindState::Boat(_)) => {
                self.fields(BOAT_PADDLE_LEFT, [Boolean(false), Boolean(false), Int(0)])
            }
            _ => {}
        }
    }
}

impl EntityInstance {
    /// Project mutable simulation fields before collecting dirty entries.
    /// EntityData::set compares old and new values, so unchanged ticks are silent.
    pub fn sync_kind_metadata(&mut self) {
        let data = &mut self.data;
        match &self.kind {
            EntityKindState::Boat(b) => {
                data.fields(
                    BOAT_HURT,
                    [
                        Int(b.hurt_time),
                        Int(b.hurt_dir),
                        Float(b.damage),
                        Boolean(b.paddle_left),
                        Boolean(b.paddle_right),
                        Int(b.bubble_time),
                    ],
                );
            }
            EntityKindState::Minecart(m) => {
                data.fields(
                    MINECART_BLOCK,
                    [OptionalBlockState(m.custom_block), Int(m.custom_offset)],
                );
                if m.kind == MinecartKind::Furnace {
                    data.set(MINECART_HAS_FUEL, Boolean(m.fuel_ticks > 0));
                }
            }
            EntityKindState::ArmorStand(s) => {
                let flags = u8::from(s.small)
                    | (u8::from(s.show_arms) << 2)
                    | (u8::from(s.no_base_plate) << 3)
                    | (u8::from(s.marker) << 4);
                data.set(ARMOR_STAND_CLIENT_FLAGS, Byte(flags as i8));
                data.fields(ARMOR_STAND_HEAD_POSE, s.poses.map(Rotations));
            }
            EntityKindState::XpOrb(orb) => {
                data.set(XP_VALUE, Int(orb.value.min(i32::MAX as u32) as i32))
            }
            EntityKindState::PrimedTnt(tnt) => {
                data.set(TNT_FUSE, Int(i32::from(tnt.fuse)));
                if tnt.block_state != VanillaBlockState::AIR {
                    data.set(TNT_BLOCK_STATE, BlockState(tnt.block_state));
                }
            }
            EntityKindState::FallingBlock(block) => {
                data.set(FALLING_BLOCK_START_POS, BlockPos(block.start_pos))
            }
            EntityKindState::EndCrystal(c) => data.fields(
                CRYSTAL_BEAM_TARGET,
                [OptionalBlockPos(c.beam_target), Boolean(c.show_bottom)],
            ),
            EntityKindState::AreaEffectCloud(cloud) => data.fields(
                CLOUD_RADIUS,
                [
                    Float(cloud.radius),
                    Boolean(self.age_ticks < cloud.wait_time),
                ],
            ),
            EntityKindState::ItemFrame(frame) => data.fields(
                ITEM_FRAME_DIRECTION,
                [
                    Direction(frame.facing),
                    ItemStack {
                        item: frame.item,
                        count: frame.count,
                    },
                    Int(i32::from(frame.rotation)),
                ],
            ),
            EntityKindState::FishingBobber(f) => data.fields(
                FISHING_TARGET,
                [
                    Int(f.hooked_entity.map_or(0, |id| id.saturating_add(1))),
                    Boolean(f.biting),
                ],
            ),
            EntityKindState::Projectile(p)
                if matches!(
                    p.kind,
                    ProjectileKind::Arrow | ProjectileKind::SpectralArrow | ProjectileKind::Trident
                ) =>
            {
                data.fields(
                    ARROW_FLAGS,
                    [
                        Byte(i8::from(p.crit)),
                        Byte(p.pierce_level as i8),
                        Boolean(p.in_ground),
                    ],
                );
                if p.kind == ProjectileKind::Trident {
                    data.set(TRIDENT_LOYALTY, Byte(p.loyalty as i8));
                }
            }
            EntityKindState::Mount(m) => match self.type_id {
                E::HORSE => data.set(HORSE_VARIANT, Int(m.variant)),
                E::LLAMA | E::TRADER_LLAMA | E::DONKEY | E::MULE => {
                    data.set(CHESTED_HORSE_HAS_CHEST, Boolean(m.has_chest));
                    if matches!(self.type_id, E::LLAMA | E::TRADER_LLAMA) {
                        data.set(LLAMA_VARIANT, Int(m.variant));
                    }
                }
                _ => {}
            },
            EntityKindState::Mob(brain) => match self.type_id {
                E::SLIME | E::MAGMA_CUBE | E::SULFUR_CUBE => {
                    data.set(SLIME_SIZE, Int(i32::from(brain.slime_size.max(1))))
                }
                E::SHEEP => data.set_sheep_wool(brain.wool_color, brain.sheared),
                E::SHULKER => data.fields(
                    SHULKER_ATTACH_FACE,
                    [
                        Direction(brain.shulker_attach_face),
                        Byte(brain.shulker_peek as i8),
                    ],
                ),
                E::IRON_GOLEM => data.set(IRON_GOLEM_FLAGS, Byte(i8::from(brain.player_created))),
                E::PUFFERFISH => data.set(PUFFERFISH_PUFF_STATE, Int(i32::from(brain.puff_state))),
                E::WARDEN => data.set(WARDEN_ANGER, Int(i32::from(brain.warden_anger))),
                E::CREAKING => data.set(CREAKING_IS_ACTIVE, Boolean(brain.creaking_active)),
                _ => {}
            },
            _ => {}
        }
    }
}
