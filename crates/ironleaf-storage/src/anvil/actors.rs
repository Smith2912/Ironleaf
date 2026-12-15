//! Java actor tags plus namespaced fields for exact V3-only simulation state.
use super::{extension::Field, nbt::Fields, *};
use crate::{actors::StoredToolWear, region_checkpoint::*};
use ironleaf_model::{BlockPos, ChunkPos, VanillaItemId, items};
use ironleaf_nbt::RootMode::UnnamedNetwork;
use ironleaf_sim::{
    combat_effects::EffectId,
    entities::{EntityTypeId, entity_from_name},
};

fn uuid(id: [u8; 16]) -> Tag {
    Tag::Ints(
        id.as_chunks::<4>()
            .0
            .iter()
            .map(|v| i32::from_be_bytes([v[0], v[1], v[2], v[3]]))
            .collect(),
    )
}
fn parse_uuid(c: &Compound) -> Result<[u8; 16]> {
    let Tag::Ints(v) = c.field("UUID")? else {
        return Err(Error::Actor);
    };
    if v.len() != 4 {
        return Err(Error::Actor);
    }
    let mut bytes = [0; 16];
    for (chunk, i) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(v) {
        chunk.copy_from_slice(&i.to_be_bytes())
    }
    Ok(bytes)
}
fn position(p: BlockPos) -> Tag {
    Tag::Ints(vec![p.x, p.y, p.z])
}
fn parse_position(t: &Tag) -> Result<BlockPos> {
    if let Tag::Ints(v) = t
        && let [x, y, z] = v[..]
    {
        return Ok(BlockPos { x, y, z });
    }
    Err(Error::Actor)
}
fn common(
    id: [u8; 16],
    pos: [f64; 3],
    motion: [f64; 3],
    rotation: [f32; 2],
    health: f32,
) -> Compound {
    Compound::from([
        ("UUID".into(), uuid(id)),
        ("Pos".into(), pos.tag()),
        ("Motion".into(), motion.tag()),
        ("Rotation".into(), rotation.tag()),
        ("Health".into(), health.tag()),
    ])
}
fn blob(c: &Compound, key: &str) -> Result<Vec<u8>> {
    match c.get(key) {
        None => Ok(vec![]),
        Some(Tag::Bytes(b)) if b.len() <= MAX_REGION_V3_BLOB_BYTES => Ok(b.clone()),
        _ => Err(Error::Actor),
    }
}

fn stack(s: &StoredStackV3) -> Result<Compound> {
    let name = items::item_name(VanillaItemId(s.item)).ok_or(Error::Actor)?;
    if !(1..=MAX_VANILLA_STACK_COUNT_V3).contains(&s.count)
        || s.components_payload.len() > MAX_REGION_V3_BLOB_BYTES
    {
        return Err(Error::Actor);
    }
    let mut c = Compound::from([
        ("id".into(), Tag::String(format!("minecraft:{name}"))),
        ("count".into(), s.count.tag()),
    ]);
    let mut components = Compound::new();
    if !s.components_payload.is_empty() {
        // Runtime component patches may be opaque network stack bytes. Never
        // reinterpret those bytes as disk tags or discard their original order.
        if let Ok(nbt) = nbt::decode(&s.components_payload, UnnamedNetwork) {
            components = nbt
        }
        c.insert(
            "ironleaf:components".into(),
            Tag::Bytes(s.components_payload.clone()),
        );
    }
    if let Some(w) = s.wear {
        components.insert("minecraft:damage".into(), w.damage.tag());
        components.insert("minecraft:max_damage".into(), w.maximum.tag());
    }
    if !components.is_empty() {
        c.insert("components".into(), Tag::Compound(components));
    }
    Ok(c)
}
fn parse_stack(c: &Compound) -> Result<StoredStackV3> {
    let id = items::item_from_name(c.field("id")?.string()?).ok_or(Error::Actor)?;
    let count = c.number("count", 1)?;
    if !(1..=MAX_VANILLA_STACK_COUNT_V3 as i32).contains(&count) {
        return Err(Error::Actor);
    }
    let mut s = StoredStackV3::plain(id.0, count as u32);
    s.components_payload = blob(c, "ironleaf:components")?;
    if let Some(t) = c.get("components") {
        let mut patch = t.compound()?.clone();
        if let Some(d) = patch.remove("minecraft:damage") {
            let damage = u32::try_from(d.int()?).map_err(|_| Error::Actor)?;
            let maximum =
                u32::try_from(patch.number("minecraft:max_damage", items::max_damage(id).into())?)
                    .map_err(|_| Error::Actor)?;
            patch.remove("minecraft:max_damage");
            s.wear = Some(StoredToolWear { damage, maximum });
        }
        if !patch.is_empty() && s.components_payload.is_empty() {
            s.components_payload = nbt::encode(&patch, UnnamedNetwork)?
        }
    }
    if s.components_payload.len() > MAX_REGION_V3_BLOB_BYTES {
        return Err(Error::Limit);
    }
    Ok(s)
}
pub(super) fn inventory(slots: &[Option<StoredStackV3>]) -> Result<Tag> {
    let mut list = Vec::new();
    for (idx, s) in slots.iter().enumerate() {
        if let Some(s) = s {
            let mut item = stack(s)?;
            item.insert("Slot".into(), Tag::Byte(idx as i8));
            list.push(Tag::Compound(item));
        }
    }
    Ok(Tag::List(10, list))
}
fn parse_slots<const N: usize>(tag: Option<&Tag>) -> Result<[Option<StoredStackV3>; N]> {
    let mut slots = std::array::from_fn(|_| None);
    if let Some(tag) = tag {
        for item in tag.list()? {
            let c = item.compound()?;
            let idx = match c.field("Slot")?.int()? {
                100..=103 if N == 41 => c.field("Slot")?.int()? - 64,
                -106 if N == 41 => 40,
                i if (0..N.min(36) as i32).contains(&i) => i,
                _ => return Err(Error::Actor),
            };
            if slots[idx as usize].replace(parse_stack(c)?).is_some() {
                return Err(Error::Actor);
            }
        }
    }
    Ok(slots)
}
const EQUIPMENT: [&str; 5] = ["feet", "legs", "chest", "head", "offhand"];

pub fn player_nbt(p: &StoredPlayerV3) -> Result<Compound> {
    validate_player_v3(p).map_err(|_| Error::Actor)?;
    resource(&p.dimension_key)?;
    let mut c = common(p.player_uuid, p.position, p.velocity, p.rotation, p.health);
    version(&mut c)?;
    c.extend([
        ("Dimension".into(), p.dimension_key.tag()),
        ("foodLevel".into(), p.food.tag()),
        ("foodSaturationLevel".into(), p.saturation.tag()),
        ("foodExhaustionLevel".into(), p.exhaustion.tag()),
        ("Air".into(), p.air_ticks.tag()),
        ("XpLevel".into(), p.xp_level.tag()),
        ("XpP".into(), p.xp_progress.tag()),
        ("XpTotal".into(), p.xp_total.tag()),
        ("SelectedItemSlot".into(), Tag::Int(p.selected_slot.into())),
        ("Inventory".into(), inventory(&p.slots[..36])?),
        ("EnderItems".into(), inventory(&p.ender_chest)?),
        ("ironleaf:ledger".into(), p.ledger.tag()),
        (
            "ironleaf:inventory_max_count".into(),
            p.inventory_max_count.tag(),
        ),
    ]);
    let mut equipment = Compound::new();
    for (key, s) in EQUIPMENT.into_iter().zip(&p.slots[36..]) {
        if let Some(s) = s {
            equipment.insert(key.into(), Tag::Compound(stack(s)?));
        }
    }
    c.insert("equipment".into(), Tag::Compound(equipment));
    // Preserve the host's mode and exact unspent absorption without
    // importing unrelated vanilla mode or abilities as permissions.
    if let Some(gameplay) = p.gameplay {
        c.insert("ironleaf:gameplay".into(), gameplay.tag());
    }
    if let Some(m) = p.motion {
        c.insert("OnGround".into(), m.grounded.tag());
        c.insert("ironleaf:motion".into(), m.tag());
    }
    if let Some(s) = &p.cursor {
        c.insert("ironleaf:cursor".into(), Tag::Compound(stack(s)?));
    }
    if let Some((dim, pos, forced)) = &p.respawn {
        resource(dim)?;
        c.insert(
            "respawn".into(),
            Tag::Compound(Compound::from([
                ("dimension".into(), dim.tag()),
                ("pos".into(), position(*pos)),
                ("forced".into(), forced.tag()),
            ])),
        );
    }
    let mut effects = Vec::new();
    for e in &p.effects {
        let name = EffectId(e.effect_id).meta().ok_or(Error::Actor)?.name;
        effects.push(Tag::Compound(Compound::from([
            ("id".into(), Tag::String(format!("minecraft:{name}"))),
            ("amplifier".into(), Tag::Int(e.amplifier.into())),
            ("duration".into(), e.duration_ticks.tag()),
            ("ambient".into(), e.ambient.tag()),
            ("show_particles".into(), e.show_particles.tag()),
            ("show_icon".into(), e.show_icon.tag()),
        ])));
    }
    c.insert("active_effects".into(), Tag::List(10, effects));
    Ok(c)
}

pub fn parse_player(c: &Compound) -> Result<StoredPlayerV3> {
    let mut slots = parse_slots::<41>(c.get("Inventory"))?;
    if let Some(t) = c.get("equipment") {
        let eq = t.compound()?;
        for (k, s) in EQUIPMENT.into_iter().zip(&mut slots[36..]) {
            if let Some(v) = eq.get(k) {
                let item = v.compound()?;
                if !item.is_empty() && s.replace(parse_stack(item)?).is_some() {
                    return Err(Error::Actor);
                }
            }
        }
    }
    let respawn = if let Some(v) = c.get("respawn") {
        let r = v.compound()?;
        let dim = r.field("dimension")?.string()?;
        resource(dim)?;
        Some((
            dim.into(),
            parse_position(r.field("pos")?)?,
            r.number("forced", 0)? != 0,
        ))
    } else {
        None
    };
    let mut effects = Vec::new();
    if let Some(v) = c.get("active_effects") {
        if v.list()?.len() > MAX_REGION_V3_EFFECTS {
            return Err(Error::Limit);
        }
        for t in v.list()? {
            let e = t.compound()?;
            effects.push(StoredEffectV3 {
                effect_id: EffectId::from_name(e.field("id")?.string()?)
                    .ok_or(Error::Actor)?
                    .0,
                amplifier: u8::try_from(e.number("amplifier", 0)?).map_err(|_| Error::Actor)?,
                duration_ticks: e.number("duration", 0)?,
                ambient: e.number("ambient", 0)? != 0,
                show_particles: e.number("show_particles", 1)? != 0,
                show_icon: e.number("show_icon", 1)? != 0,
            });
        }
    }
    let dim = c.field("Dimension")?.string()?;
    resource(dim)?;
    let p = StoredPlayerV3 {
        gameplay: c.get("ironleaf:gameplay").map(Field::parse).transpose()?,
        player_uuid: parse_uuid(c)?,
        dimension_key: dim.into(),
        position: Field::parse(c.field("Pos")?)?,
        velocity: Field::parse(c.field("Motion")?)?,
        rotation: Field::parse(c.field("Rotation")?)?,
        motion: c.get("ironleaf:motion").map(Field::parse).transpose()?,
        health: c.real("Health", 20.)?,
        food: c.number("foodLevel", 20)?,
        saturation: c.real("foodSaturationLevel", 5.)?,
        exhaustion: c.real("foodExhaustionLevel", 0.)?,
        air_ticks: i16::try_from(c.number("Air", 300)?).map_err(|_| Error::Actor)?,
        xp_level: c.number("XpLevel", 0)? as u32,
        xp_progress: c.real("XpP", 0.)?,
        xp_total: c.number("XpTotal", 0)? as u32,
        selected_slot: u8::try_from(c.number("SelectedItemSlot", 0)?).map_err(|_| Error::Actor)?,
        respawn,
        effects,
        inventory_max_count: c.number("ironleaf:inventory_max_count", 64)? as u32,
        slots,
        ender_chest: parse_slots(c.get("EnderItems"))?,
        cursor: c
            .get("ironleaf:cursor")
            .map(|t| parse_stack(t.compound()?))
            .transpose()?,
        ledger: c
            .get("ironleaf:ledger")
            .map(Field::parse)
            .transpose()?
            .unwrap_or_default(),
    };
    validate_player_v3(&p).map_err(|_| Error::Actor)?;
    Ok(p)
}

impl AnvilStore {
    fn player_path(&self, id: [u8; 16], create: bool) -> Result<PathBuf> {
        Ok(self
            .dir(&["players", "data"], create)?
            .join(format!("{}.dat", uuid_name(id))))
    }
    /// Raw access preserves data outside the runtime player model.
    pub fn read_player_data(&self, id: [u8; 16]) -> Result<Option<Compound>> {
        let Some(root) = read_dat(&self.player_path(id, false)?)? else {
            return Ok(None);
        };
        if parse_uuid(&root)? != id {
            return Err(Error::Actor);
        }
        Ok(Some(root))
    }

    pub fn write_player_data(&mut self, mut root: Compound) -> Result<()> {
        version(&mut root)?;
        let id = parse_uuid(&root)?;
        let bytes = dat(&root)?;
        replace(&self.player_path(id, true)?, &bytes)
    }

    pub fn write_player(&mut self, p: &StoredPlayerV3) -> Result<()> {
        let fields = player_nbt(p)?;
        let mut root = self.read_player_data(p.player_uuid)?.unwrap_or_default();
        version(&mut root)?;
        // Clear optional state no longer present. Keep unrelated vanilla fields
        // such as abilities, attributes, recipe book and game mode.
        for k in [
            "respawn",
            "ironleaf:cursor",
            "ironleaf:motion",
            "ironleaf:gameplay",
        ] {
            root.remove(k);
        }
        root.extend(fields);
        self.write_player_data(root)
    }

    pub fn read_player(&self, id: [u8; 16]) -> Result<Option<StoredPlayerV3>> {
        self.read_player_data(id)?
            .as_ref()
            .map(parse_player)
            .transpose()
    }
}

fn check_entity(e: &StoredEntityRecord) -> Result<()> {
    if !e.position.iter().chain(&e.velocity).all(|n| n.is_finite())
        || !e.rotation.iter().all(|n| n.is_finite())
        || !e.health.is_finite()
        || e.health < 0.
        || e.payload.len() > MAX_REGION_V3_BLOB_BYTES
    {
        return Err(Error::Actor);
    }
    if let Some(i) = &e.instance {
        validate_entity_instance_v3(i).map_err(|_| Error::Actor)?
    }
    if let Some(k) = &e.kind {
        validate_entity_kind_v3(k).map_err(|_| Error::Actor)?
    }
    Ok(())
}
fn small_stack(item: u32, count: u8) -> Result<Tag> {
    Ok(Tag::Compound(stack(&StoredStackV3::plain(
        item,
        count.into(),
    ))?))
}
fn chest(items: &[Option<StoredItemSlotV3>]) -> Result<Tag> {
    inventory(
        &items
            .iter()
            .map(|slot| slot.map(|s| StoredStackV3::plain(s.item, s.count.into())))
            .collect::<Vec<_>>(),
    )
}

fn add_kind(c: &mut Compound, k: &StoredEntityKindV3) -> Result<()> {
    use StoredEntityKindV3::*;
    match k {
        Player { fall_flying, .. } => {
            c.insert("FallFlying".into(), fall_flying.tag());
        }
        Mob(b) => {
            c.extend([
                ("Age".into(), b.age_ticks.tag()),
                ("IsBaby".into(), b.is_baby.tag()),
                ("PersistenceRequired".into(), b.persistent.tag()),
                ("Sitting".into(), b.sitting.tag()),
                ("CollarColor".into(), b.collar_color.tag()),
                ("Color".into(), b.wool_color.tag()),
                ("Sheared".into(), b.sheared.tag()),
                ("EggLayTime".into(), Tag::Int(b.egg_lay_timer.into())),
                ("powered".into(), b.creeper_powered.tag()),
                ("ignited".into(), b.creeper_ignited.tag()),
                ("HasNectar".into(), b.bee_has_nectar.tag()),
                ("HasStung".into(), b.bee_stung.tag()),
                ("PlayerCreated".into(), b.player_created.tag()),
            ]);
            if let Some(owner) = b.tamed_owner {
                c.insert("Owner".into(), uuid(owner));
            }
            if let Some(v) = &b.villager {
                let mut trades = Vec::new();
                let profession = [
                    "none",
                    "armorer",
                    "butcher",
                    "cartographer",
                    "cleric",
                    "farmer",
                    "fisherman",
                    "fletcher",
                    "leatherworker",
                    "librarian",
                    "mason",
                    "nitwit",
                    "shepherd",
                    "toolsmith",
                    "weaponsmith",
                ]
                .get(usize::from(v.profession))
                .ok_or(Error::Actor)?;
                let biome = [
                    "desert", "jungle", "plains", "savanna", "snow", "swamp", "taiga",
                ]
                .get(usize::from(v.biome_type))
                .ok_or(Error::Actor)?;
                c.insert(
                    "VillagerData".into(),
                    Tag::Compound(Compound::from([
                        ("type".into(), Tag::String(format!("minecraft:{biome}"))),
                        (
                            "profession".into(),
                            Tag::String(format!("minecraft:{profession}")),
                        ),
                        ("level".into(), Tag::Int(v.level.into())),
                    ])),
                );
                for o in &v.offers {
                    let mut trade = Compound::from([
                        (
                            "buy".into(),
                            small_stack(o.base_cost_a_item, o.base_cost_a_count)?,
                        ),
                        ("sell".into(), small_stack(o.result_item, o.result_count)?),
                        ("uses".into(), o.uses.tag()),
                        ("maxUses".into(), o.max_uses.tag()),
                        ("xp".into(), o.xp.tag()),
                        ("specialPrice".into(), o.special_price_diff.tag()),
                        ("priceMultiplier".into(), o.price_multiplier.tag()),
                        ("demand".into(), o.demand.tag()),
                    ]);
                    if let Some(item) = o.cost_b_item {
                        trade.insert("buyB".into(), small_stack(item, o.cost_b_count)?);
                    }
                    trades.push(Tag::Compound(trade));
                }
                c.insert(
                    "Offers".into(),
                    Tag::Compound(Compound::from([("Recipes".into(), Tag::List(10, trades))])),
                );
                c.insert("Xp".into(), v.xp.tag());
                c.insert("RestocksToday".into(), Tag::Int(v.restocks_today.into()));
            }
        }
        Mount(m) => {
            c.extend([
                ("Tame".into(), m.tamed.tag()),
                ("ChestedHorse".into(), m.has_chest.tag()),
                ("Temper".into(), Tag::Int(m.temper.into())),
                ("Variant".into(), m.variant.tag()),
                ("Items".into(), chest(&m.chest_slots)?),
            ]);
            if let Some(owner) = m.owner_uuid {
                c.insert("Owner".into(), uuid(owner));
            }
        }
        Boat(b) => {
            if let Some(s) = &b.chest_slots {
                c.insert("Items".into(), chest(s.as_ref())?);
            }
        }
        Minecart(m) => {
            if let Some(s) = &m.chest_slots {
                c.insert("Items".into(), chest(s.as_ref())?);
            }
            if let Some(s) = m.custom_block {
                c.insert(
                    "DisplayState".into(),
                    chunk::block_state(ironleaf_model::VanillaBlockState(s))?,
                );
            }
            c.extend([
                ("DisplayOffset".into(), m.custom_offset.tag()),
                ("TNTFuse".into(), m.tnt_fuse.tag()),
                ("Fuel".into(), m.fuel_ticks.tag()),
            ]);
        }
        Projectile(p) => c.extend([
            ("damage".into(), p.base_damage.tag()),
            ("PierceLevel".into(), p.pierce_level.tag()),
            ("inGround".into(), p.in_ground.tag()),
            ("pickup".into(), p.pickup_allowed.tag()),
            ("crit".into(), p.crit.tag()),
            ("shake".into(), p.shake_ticks.tag()),
        ]),
        Item {
            item,
            count,
            pickup_delay,
        } => c.extend([
            ("Item".into(), small_stack(*item, *count)?),
            ("PickupDelay".into(), pickup_delay.tag()),
        ]),
        XpOrb { value } => {
            c.insert("Value".into(), value.tag());
        }
        FallingBlock {
            block_state,
            hurt_entities,
            fall_damage_per_distance,
            max_fall_damage,
            ..
        } => c.extend([
            (
                "BlockState".into(),
                chunk::block_state(ironleaf_model::VanillaBlockState(*block_state))?,
            ),
            ("HurtEntities".into(), hurt_entities.tag()),
            ("FallHurtAmount".into(), fall_damage_per_distance.tag()),
            ("FallHurtMax".into(), max_fall_damage.tag()),
        ]),
        PrimedTnt {
            fuse, block_state, ..
        } => c.extend([
            ("fuse".into(), Tag::Int((*fuse).into())),
            (
                "block_state".into(),
                chunk::block_state(ironleaf_model::VanillaBlockState(*block_state))?,
            ),
        ]),
        EndCrystal {
            beam_target,
            show_bottom,
        } => {
            c.insert("ShowBottom".into(), show_bottom.tag());
            if let Some(p) = beam_target {
                c.insert("BeamTarget".into(), position(*p));
            }
        }
        ArmorStand {
            small,
            show_arms,
            no_base_plate,
            marker,
            poses,
        } => {
            let pose = ["Head", "Body", "LeftArm", "RightArm", "LeftLeg", "RightLeg"]
                .into_iter()
                .zip(poses)
                .map(|(k, v)| (k.into(), v.tag()))
                .collect();
            c.extend([
                ("Small".into(), small.tag()),
                ("ShowArms".into(), show_arms.tag()),
                ("NoBasePlate".into(), no_base_plate.tag()),
                ("Marker".into(), marker.tag()),
                ("Pose".into(), Tag::Compound(pose)),
            ]);
        }
        ItemFrame {
            facing,
            item,
            count,
            rotation,
            ..
        } => {
            c.extend([
                ("Facing".into(), facing.tag()),
                ("ItemRotation".into(), rotation.tag()),
            ]);
            if let Some(i) = item {
                c.insert("Item".into(), small_stack(*i, *count)?);
            }
        }
        AreaEffectCloud {
            radius,
            duration,
            wait_time,
            ..
        } => c.extend([
            ("Radius".into(), radius.tag()),
            ("Duration".into(), duration.tag()),
            ("WaitTime".into(), wait_time.tag()),
        ]),
        LightningBolt { .. } | FishingBobber { .. } | GenericMisc => (),
    }
    Ok(())
}

pub fn entity_nbt(e: &StoredEntityRecord) -> Result<Compound> {
    check_entity(e)?;
    let mut c = common(e.uuid, e.position, e.velocity, e.rotation, e.health);
    let name = EntityTypeId(e.type_id).name().ok_or(Error::Actor)?;
    c.insert("id".into(), Tag::String(format!("minecraft:{name}")));
    if !e.payload.is_empty() {
        c.insert("ironleaf:payload".into(), Tag::Bytes(e.payload.clone()));
    }
    if let Some(i) = &e.instance {
        c.extend([
            ("OnGround".into(), i.on_ground.tag()),
            (
                "Air".into(),
                Tag::Short(i.air_ticks.clamp(i16::MIN.into(), i16::MAX.into()) as i16),
            ),
            ("Fire".into(), i.fire_ticks.tag()),
            ("TicksFrozen".into(), i.frozen_ticks.tag()),
            ("fall_distance".into(), Tag::Double(i.fall_distance.into())),
            ("NoGravity".into(), i.no_gravity.tag()),
            ("Silent".into(), i.silent.tag()),
            ("ironleaf:instance".into(), i.tag()),
        ]);
        if let Some(s) = &i.custom_name {
            c.insert("CustomName".into(), s.tag());
        }
    }
    if let Some(k) = &e.kind {
        add_kind(&mut c, k)?;
        c.insert("ironleaf:kind".into(), k.tag());
    } else {
        c.insert("ironleaf:kind".into(), Tag::Compound(Compound::new()));
    }
    Ok(c)
}

fn native_kind(name: &str, c: &Compound) -> Result<Option<StoredEntityKindV3>> {
    use StoredEntityKindV3::*;
    Ok(Some(match name {
        "item" => {
            let s = parse_stack(c.field("Item")?.compound()?)?;
            Item {
                item: s.item,
                count: s.count as u8,
                pickup_delay: c.number("PickupDelay", 0)? as u16,
            }
        }
        "experience_orb" => XpOrb {
            value: c.number("Value", 1)? as u32,
        },
        "end_crystal" => EndCrystal {
            beam_target: c.get("BeamTarget").map(parse_position).transpose()?,
            show_bottom: c.number("ShowBottom", 1)? != 0,
        },
        "tnt" => PrimedTnt {
            fuse: u16::try_from(c.number("fuse", 80)?).map_err(|_| Error::Actor)?,
            owner_id: None,
            block_state: chunk::parse_state(c.field("block_state")?)?.0,
        },
        "item_frame" | "glow_item_frame" => {
            let s = c
                .get("Item")
                .map(|v| parse_stack(v.compound()?))
                .transpose()?;
            ItemFrame {
                facing: c.number("Facing", 0)? as u8,
                item: s.as_ref().map(|v| v.item),
                count: s.map_or(0, |v| v.count as u8),
                rotation: c.number("ItemRotation", 0)? as u8,
                glowing: name == "glow_item_frame",
            }
        }
        _ => return Ok(None),
    }))
}

fn read_instance(c: &Compound, ty: EntityTypeId) -> Result<Option<StoredEntityInstanceV3>> {
    if let Some(v) = c.get("ironleaf:instance") {
        return Ok(Some(Field::parse(v)?));
    }
    if ![
        "OnGround",
        "Air",
        "Fire",
        "TicksFrozen",
        "fall_distance",
        "CustomName",
        "NoGravity",
        "Silent",
    ]
    .iter()
    .any(|&k| c.contains_key(k))
    {
        return Ok(None);
    }
    let fall_distance = match c.get("fall_distance") {
        Some(Tag::Double(d)) => *d as f32,
        _ => c.real("fall_distance", 0.)?,
    };
    let custom_name = match c.get("CustomName") {
        Some(Tag::String(v)) => Some(v.clone()),
        Some(Tag::Compound(v)) => v
            .get("text")
            .map(|s| s.string().map(String::from))
            .transpose()?,
        _ => None,
    };
    let max_health = ty
        .meta()
        .and_then(|m| m.max_health)
        .unwrap_or(c.real("Health", 20.)?);
    Ok(Some(StoredEntityInstanceV3 {
        entity_id: 0,
        head_yaw: 0.,
        max_health,
        on_ground: c.number("OnGround", 0)? != 0,
        horizontal_collision: false,
        vertical_collision: false,
        in_water: false,
        in_lava: false,
        air_ticks: c.number("Air", 300)?,
        fire_ticks: i16::try_from(c.number("Fire", -1)?).map_err(|_| Error::Actor)?,
        frozen_ticks: c.number("TicksFrozen", 0)?,
        invulnerable_ticks: 0,
        fall_distance,
        age_ticks: 0,
        no_gravity: c.number("NoGravity", 0)? != 0,
        silent: c.number("Silent", 0)? != 0,
        riding_entity_id: None,
        passenger_ids: vec![],
        pose: 0,
        custom_name,
    }))
}

pub fn parse_entity(c: &Compound) -> Result<StoredEntityRecord> {
    let name = c.field("id")?.string()?;
    let ty = entity_from_name(name).ok_or(Error::Actor)?;
    let kind = match c.get("ironleaf:kind") {
        Some(Tag::Compound(k)) if k.is_empty() => None,
        Some(k) => Some(Field::parse(k)?),
        None => native_kind(ty.name().ok_or(Error::Actor)?, c)?,
    };
    let e = StoredEntityRecord {
        type_id: ty.0,
        uuid: parse_uuid(c)?,
        position: Field::parse(c.field("Pos")?)?,
        velocity: c
            .get("Motion")
            .map(Field::parse)
            .transpose()?
            .unwrap_or_default(),
        rotation: c
            .get("Rotation")
            .map(Field::parse)
            .transpose()?
            .unwrap_or_default(),
        health: c.real("Health", 20.)?,
        payload: blob(c, "ironleaf:payload")?,
        instance: read_instance(c, ty)?,
        kind,
    };
    check_entity(&e)?;
    Ok(e)
}

impl AnvilStore {
    pub fn write_entities(
        &mut self,
        dim: &str,
        pos: ChunkPos,
        entities: &[StoredEntityRecord],
    ) -> Result<()> {
        if entities.len() > MAX_REGION_V3_ENTITIES {
            return Err(Error::Limit);
        }
        let mut tags = Vec::new();
        let mut size = 0;
        let mut ids = std::collections::BTreeSet::new();
        for entity in entities {
            if !ids.insert(entity.uuid) {
                return Err(Error::Actor);
            }
            let c = entity_nbt(entity)?;
            size += nbt::encode(&c, UnnamedNetwork)?.len();
            if size > MAX_BYTES {
                return Err(Error::Limit);
            }
            tags.push(Tag::Compound(c));
        }
        let root = Compound::from([
            ("Position".into(), Tag::Ints(vec![pos.x, pos.z])),
            ("Entities".into(), Tag::List(10, tags)),
        ]);
        self.write_region(dim, RegionKind::Entities, pos, root)
    }
    pub fn read_entities(
        &self,
        dim: &str,
        pos: ChunkPos,
    ) -> Result<Option<Vec<StoredEntityRecord>>> {
        let Some(c) = self.read_region(dim, RegionKind::Entities, pos)? else {
            return Ok(None);
        };
        let list = c.field("Entities")?.list()?;
        if list.len() > MAX_REGION_V3_ENTITIES {
            return Err(Error::Limit);
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut entities = Vec::with_capacity(list.len());
        for t in list {
            let e = parse_entity(t.compound()?)?;
            if !ids.insert(e.uuid) {
                return Err(Error::Actor);
            }
            entities.push(e);
        }
        Ok(Some(entities))
    }
}
