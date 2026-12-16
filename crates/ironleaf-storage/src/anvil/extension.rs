//! Typed NBT for simulation state with no vanilla equivalent. Keep unsigned
//! counter bit patterns and sparse fixed arrays lossless across checkpoints.
use super::{nbt::Fields, *};
use crate::region_checkpoint::*;
use ironleaf_model::BlockPos;

pub(super) trait Field: Sized {
    fn tag(&self) -> Tag;
    fn parse(t: &Tag) -> Result<Self>;
}
macro_rules! numeric {
    ($($ty:ty: $id:ident),*) => {$(
        impl Field for $ty {
            fn tag(&self) -> Tag {
                Tag::$id(*self as _)
            }
            fn parse(t: &Tag) -> Result<Self> {
                match t {
                    Tag::$id(v) => Ok(*v as Self),
                    _ => Err(Error::Actor),
                }
            }
        }
    )*}
}
numeric!(i8: Byte, u8: Byte, u16: Short, i16: Short, u32: Int, i32: Int,
         u64: Long, f32: Float, f64: Double);

impl Field for bool {
    fn tag(&self) -> Tag {
        Tag::Byte(*self as i8)
    }
    fn parse(t: &Tag) -> Result<Self> {
        match t {
            Tag::Byte(0) => Ok(false),
            Tag::Byte(1) => Ok(true),
            _ => Err(Error::Actor),
        }
    }
}
impl Field for String {
    fn tag(&self) -> Tag {
        Tag::String(self.clone())
    }
    fn parse(t: &Tag) -> Result<Self> {
        Ok(t.string()?.into())
    }
}
impl<T: Field> Field for Box<T> {
    fn tag(&self) -> Tag {
        self.as_ref().tag()
    }
    fn parse(t: &Tag) -> Result<Self> {
        Ok(Box::new(T::parse(t)?))
    }
}
impl<T: Field> Field for Option<T> {
    fn tag(&self) -> Tag {
        let mut c = Compound::new();
        if let Some(v) = self {
            c.insert("value".into(), v.tag());
        }
        Tag::Compound(c)
    }
    fn parse(t: &Tag) -> Result<Self> {
        t.compound()?.get("value").map(T::parse).transpose()
    }
}
fn sequence<T: Field>(s: &[T]) -> Tag {
    let tags: Vec<_> = s.iter().map(Field::tag).collect();
    Tag::List(tags.first().map_or(0, Tag::id), tags)
}
impl<T: Field> Field for Vec<T> {
    fn tag(&self) -> Tag {
        sequence(self)
    }
    fn parse(t: &Tag) -> Result<Self> {
        let v = t.list()?;
        if v.len() > MAX_REGION_V3_VILLAGER_GOSSIPS {
            return Err(Error::Limit);
        }
        v.iter().map(T::parse).collect()
    }
}
impl<T: Field, const N: usize> Field for [T; N] {
    fn tag(&self) -> Tag {
        sequence(self)
    }
    fn parse(t: &Tag) -> Result<Self> {
        if t.list()?.len() != N {
            return Err(Error::Actor);
        }
        Vec::<T>::parse(t)?.try_into().map_err(|_| Error::Actor)
    }
}
macro_rules! record {
    ($ty:ident { $($key:ident),+ }) => {
        impl Field for $ty {
            fn tag(&self) -> Tag {
                Tag::Compound(Compound::from([
                    $((stringify!($key).into(), self.$key.tag())),+
                ]))
            }
            fn parse(t: &Tag) -> Result<Self> {
                let c = t.compound()?;
                Ok(Self {
                    $($key: Field::parse(c.field(stringify!($key))?)?),+
                })
            }
        }
    }
}
record!(BlockPos { x, y, z });
record!(StoredPlayerGameplay { mode, absorption });
record!(StoredRegionLedger {
    material_state,
    resource_item,
    resource_stack_limit,
    tool_item,
    tool_durability,
    revision,
    material_budget,
    destroyed_material,
    tool_budget,
    spent_wear,
    broken_tools,
    issued_wear,
    broken_wear
});
record!(StoredRegionMotion {
    position,
    vertical_velocity,
    grounded,
    jump_held,
    jump_delay,
    crouching,
    sprinting,
    jump_requested
});
record!(StoredItemSlotV3 { item, count });
record!(StoredVillagerGossipV3 {
    target_uuid,
    kind,
    value
});
record!(StoredVillagerOfferV3 {
    trade_index,
    base_cost_a_item,
    base_cost_a_count,
    cost_b_item,
    cost_b_count,
    result_item,
    result_count,
    uses,
    max_uses,
    xp,
    special_price_diff,
    price_multiplier,
    demand,
    enchantment_id,
    enchantment_level,
    potion_id,
    exploration_decoration
});
record!(StoredVillagerV3 {
    profession,
    biome_type,
    level,
    xp,
    offers,
    workstation_pos,
    bed_pos,
    restocks_today,
    last_restock_day,
    last_gossip_tick,
    last_golem_detect_tick,
    unhappy_counter,
    gossips,
    is_sleeping,
    is_wandering_trader,
    despawn_delay
});
record!(StoredMobBrainV3 {
    is_baby,
    age_ticks,
    target_entity_id,
    anger_ticks,
    anger_target_uuid,
    attack_cooldown,
    ranged_cooldown,
    panic_ticks,
    wander_timer,
    wander_dir,
    home_pos,
    tamed_owner,
    sitting,
    collar_color,
    wool_color,
    sheared,
    grass_eat_timer,
    egg_lay_timer,
    creeper_swell,
    creeper_max_swell,
    creeper_powered,
    creeper_ignited,
    slime_size,
    jump_delay,
    bee_has_nectar,
    bee_stung,
    bee_hive_pos,
    puff_state,
    guardian_beam_ticks,
    piglin_barter_ticks,
    piglin_admiring_item,
    hoglin_conversion_ticks,
    warden_anger,
    creaking_active,
    shulker_peek,
    shulker_attach_face,
    player_created,
    persistent,
    villager
});
record!(StoredMountV3 {
    tamed,
    owner_uuid,
    saddled,
    has_chest,
    temper,
    max_temper,
    variant,
    jump_strength,
    speed_bonus,
    jump_charge,
    is_rearing,
    dash_cooldown,
    is_sitting,
    armor_item,
    chest_slots,
    wander_timer,
    wander_dir
});
record!(StoredBoatV3 {
    wood,
    has_chest,
    paddle_left,
    paddle_right,
    delta_rotation,
    bubble_time,
    hurt_time,
    hurt_dir,
    damage,
    chest_slots
});
record!(StoredMinecartV3 {
    kind,
    custom_block,
    custom_offset,
    tnt_fuse,
    fuel_ticks,
    chest_slots
});
record!(StoredProjectileV3 {
    kind,
    owner_id,
    target_id,
    base_damage,
    pierce_level,
    loyalty,
    in_ground,
    pickup_allowed,
    crit,
    potion_effect_id,
    effect_duration_ticks,
    effect_amplifier,
    explosion_power,
    shake_ticks
});
record!(StoredEntityInstanceV3 {
    entity_id,
    head_yaw,
    max_health,
    on_ground,
    horizontal_collision,
    vertical_collision,
    in_water,
    in_lava,
    air_ticks,
    fire_ticks,
    frozen_ticks,
    invulnerable_ticks,
    fall_distance,
    age_ticks,
    no_gravity,
    silent,
    riding_entity_id,
    passenger_ids,
    pose,
    custom_name
});

// The first group wraps a separate record. The remaining variants have
// inline fields. Matching exhaustively also catches newly added V3 kinds.
macro_rules! kinds {
    ($($tuple:ident),+; $($kind:ident { $($key:ident),+ }),+) => {
        impl Field for StoredEntityKindV3 {
            fn tag(&self) -> Tag {
                let (name, data) = match self {
                    $(Self::$tuple(inner) => (stringify!($tuple), inner.tag()),)+
                    $(Self::$kind { $($key),+ } => (
                        stringify!($kind),
                        Tag::Compound(Compound::from([
                            $((stringify!($key).into(), $key.tag())),+
                        ])),
                    ),)+
                    Self::GenericMisc => ("GenericMisc", Tag::Compound(Compound::new())),
                };
                Tag::Compound(Compound::from([
                    ("type".into(), Tag::String(name.into())),
                    ("data".into(), data),
                ]))
            }

            fn parse(t: &Tag) -> Result<Self> {
                let c = t.compound()?;
                let data = c.field("data")?;
                Ok(match c.field("type")?.string()? {
                    $(stringify!($tuple) => Self::$tuple(Field::parse(data)?),)+
                    $(stringify!($kind) => Self::$kind {
                        $($key: Field::parse(data.compound()?.field(stringify!($key))?)?),+
                    },)+
                    "GenericMisc" => Self::GenericMisc,
                    _ => return Err(Error::Actor),
                })
            }
        }
    }
}

kinds!(
    Mob, Mount, Boat, Minecart, Projectile;
    Player { crouching, sprinting, fall_flying, held_item, wearing_gold_armor },
    Item { item, count, pickup_delay },
    XpOrb { value },
    FallingBlock { block_state, start_pos, hurt_entities, fall_damage_per_distance, max_fall_damage },
    PrimedTnt { fuse, owner_id, block_state },
    EndCrystal { beam_target, show_bottom },
    ArmorStand { small, show_arms, no_base_plate, marker, poses },
    ItemFrame { facing, item, count, rotation, glowing },
    AreaEffectCloud { radius, duration, wait_time, effect_id, amplifier },
    LightningBolt { life_ticks, flashes, visual_only },
    FishingBobber { owner_id, hooked_entity, biting }
);
