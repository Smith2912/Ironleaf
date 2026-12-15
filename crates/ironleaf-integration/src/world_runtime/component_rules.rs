//! Apply stack overrides at the world boundary, using the configuration tag
//! membership and falling back to registry defaults only for absent fields.
use super::*;
use ItemDataComponent as C;
use ironleaf_java::{configuration_exchange::vanilla_tag_contains, gameplay_inventory as c};

fn block_tag(tag: &str, id: i32) -> bool {
    vanilla_tag_contains("minecraft:block", tag, id)
}

impl RuntimeItemStack {
    pub fn max_damage(&self) -> u16 {
        let stack = self.to_java_stack();
        if stack.component(c::DATA_COMPONENT_UNBREAKABLE).is_some()
            || stack
                .removed_components
                .contains(&c::DATA_COMPONENT_MAX_DAMAGE)
        {
            return 0;
        }
        match stack.component(c::DATA_COMPONENT_MAX_DAMAGE) {
            Some(C::MaxDamage(n)) => u16::try_from(*n).unwrap_or(u16::MAX),
            _ => items::max_damage(self.item),
        }
    }

    pub fn equip_slot(&self) -> Option<EquipSlot> {
        let stack = self.to_java_stack();
        if stack
            .removed_components
            .contains(&c::DATA_COMPONENT_EQUIPPABLE)
        {
            return None;
        }
        if let Some(C::Equippable(eq)) = stack.component(c::DATA_COMPONENT_EQUIPPABLE) {
            if eq.allowed_entities.as_ref().is_some_and(|set| {
                !set.contains(i32::from(EntityTypeId::PLAYER.0), |tag, id| {
                    vanilla_tag_contains("minecraft:entity_type", tag, id)
                })
            }) {
                return None;
            }
            return match eq.slot {
                1 => Some(EquipSlot::Offhand),
                2 => Some(EquipSlot::Feet),
                3 => Some(EquipSlot::Legs),
                4 => Some(EquipSlot::Chest),
                5 => Some(EquipSlot::Head),
                6 => Some(EquipSlot::Body),
                7 => Some(EquipSlot::Saddle),
                _ => None,
            };
        }
        items::item_meta(self.item)?.equip_slot
    }

    pub fn food_properties(&self) -> Option<(u8, f32, bool)> {
        let stack = self.to_java_stack();
        if stack.removed_components.contains(&c::DATA_COMPONENT_FOOD) {
            return None;
        }
        if let Some(C::Food(food)) = stack.component(c::DATA_COMPONENT_FOOD) {
            return Some((
                food.nutrition.min(20) as u8,
                food.saturation.get().max(0.),
                food.can_always_eat,
            ));
        }
        let meta = items::item_meta(self.item)?;
        meta.is_food
            .then_some((meta.nutrition, meta.saturation, meta.always_eat))
    }

    pub fn use_cooldown(&self) -> Option<(String, u32)> {
        let stack = self.to_java_stack();
        let C::UseCooldown(cd) = stack.component(c::DATA_COMPONENT_USE_COOLDOWN)? else {
            return None;
        };
        Some((
            cd.group
                .clone()
                .unwrap_or_else(|| items::item_name(self.item).unwrap_or_default().to_owned()),
            (20. * cd.seconds.get()) as u32,
        ))
    }

    pub fn map_id(&self) -> Option<i32> {
        match self.to_java_stack().component(c::DATA_COMPONENT_MAP_ID) {
            Some(C::MapId(id)) => Some(*id),
            _ => None,
        }
    }

    pub fn permits_block(&self, state: VanillaBlockState, placing: bool) -> bool {
        self.permits_block_with_data(state, placing, None)
    }

    pub fn permits_block_with_data(
        &self,
        state: VanillaBlockState,
        placing: bool,
        record: Option<&BlockEntityRecord>,
    ) -> bool {
        let Some(block) = state_to_block(state) else {
            return false;
        };
        let stack = self.to_java_stack();
        let id = if placing {
            c::DATA_COMPONENT_CAN_PLACE_ON
        } else {
            c::DATA_COMPONENT_CAN_BREAK
        };
        let Some(C::CanPlaceOn(predicates) | C::CanBreak(predicates)) = stack.component(id) else {
            return false;
        };
        predicates.iter().any(|p| {
            p.nbt
                .as_ref()
                .is_none_or(|tag| record.is_some_and(|r| tag.matches_compound(&r.nbt_payload)))
                && p.exact.iter().all(|component| match component {
                    C::BlockEntityData(expected) => record.is_some_and(|r| {
                        i32::from(r.be_type.0) == expected.type_id
                            && expected.tag.as_bytes() == r.nbt_payload
                    }),
                    C::BlockState(properties) => properties
                        .iter()
                        .all(|prop| get_property(state, &prop.name) == Some(prop.value.as_str())),
                    _ => false,
                })
                && p.partial.is_empty()
                && p.blocks
                    .as_ref()
                    .is_none_or(|set| set.contains(i32::from(block.0), block_tag))
                && p.properties.as_ref().is_none_or(|properties| {
                    properties.iter().all(|prop| {
                        get_property(state, &prop.name).is_some_and(|v| prop.test.matches(v))
                    })
                })
        })
    }

    pub fn mining_properties(&self, state: VanillaBlockState) -> Option<(f32, bool)> {
        let block = state_to_block(state)?;
        let stack = self.to_java_stack();
        let (speed, correct) = match stack.component(c::DATA_COMPONENT_TOOL) {
            Some(C::Tool(tool)) => tool.evaluate(i32::from(block.0), block_tag),
            _ if stack.removed_components.contains(&c::DATA_COMPONENT_TOOL) => (1., false),
            _ => return None,
        };
        Some((
            speed,
            correct || blocks::state_flags(state) & blocks::FLAG_TOOL_REQUIRED == 0,
        ))
    }

    pub fn brewing_fuel_points(&self) -> Option<u8> {
        let java = self.to_java_stack();
        if java
            .removed_components
            .contains(&c::DATA_COMPONENT_BREWING_FUEL)
        {
            return None;
        }
        match java.component(c::DATA_COMPONENT_BREWING_FUEL) {
            Some(C::BrewingFuel(f)) => f
                .resolve(|_| None, |_| None)
                .map(|(amount, _)| u8::try_from(amount).unwrap_or(u8::MAX)),
            _ => (items::item_name(self.item) == Some("blaze_powder"))
                .then_some(BLAZE_POWDER_FUEL_POINTS),
        }
    }

    pub fn cooking_fuel_ticks(&self) -> u16 {
        let stack = self.to_java_stack();
        if stack
            .removed_components
            .contains(&c::DATA_COMPONENT_COOKING_FUEL)
        {
            return 0;
        }
        match stack.component(c::DATA_COMPONENT_COOKING_FUEL) {
            Some(C::CookingFuel(fuel)) => fuel
                .resolve(|_| None, |_| None)
                .map_or(0, |(ticks, _)| u16::try_from(ticks).unwrap_or(u16::MAX)),
            _ => vanilla_fuel_burn_ticks(self.item),
        }
    }
}

impl RuntimePlayer {
    pub fn permits_break(&self, state: VanillaBlockState) -> bool {
        if self.spectator {
            return false;
        }
        if self.adventure {
            return self
                .held_item()
                .is_some_and(|held| held.permits_block(state, false));
        }
        if self.creative
            && let Some(held) = self.held_item()
            && let Some(C::Tool(tool)) = held.to_java_stack().component(c::DATA_COMPONENT_TOOL)
        {
            return tool.can_destroy_in_creative;
        }
        true
    }

    /// Apply the immediate part of a drink or food effect. Route the
    /// damage through the same remaining hearts as combat and commands.
    pub fn apply_consumed_vitals(&mut self, heal: f32, damage: f32) {
        if heal > 0. {
            self.health = (self.health + heal).min(self.max_health);
        }
        if damage > 0. {
            self.spend_health(damage);
        }
    }

    /// Apply an item effect immediately or store it for ticking. The return
    /// value indicates whether the persistent effect list needs syncing.
    pub fn apply_consumed_effect(&mut self, effect: ActiveEffect) -> bool {
        if effect.id.meta().is_some_and(|m| m.is_instant) {
            let (heal, damage) =
                combat_effects::apply_instant_effect(effect.id, effect.amplifier, 1., false);
            self.apply_consumed_vitals(heal, damage);
            return false;
        }
        let before = self.effects.get(effect.id).copied();
        self.apply_timed_effect(effect);
        before.as_ref() != self.effects.get(effect.id)
    }

    /// Returns whether persistent effects changed. Instant effects update health in order.
    pub fn consume_effects(&mut self, effects: &[c::ConsumeEffect], seed: i64) -> bool {
        let mut rng = JavaLcg::new(seed);
        let mut changed = false;
        for effect in effects {
            match effect {
                c::ConsumeEffect::Apply(apply) if rng.next_float() < apply.probability.get() => {
                    for e in &apply.effects {
                        if e.effect_id as usize >= EFFECTS.len() {
                            continue;
                        }
                        let d = &e.details;
                        changed |= self.apply_consumed_effect(ActiveEffect {
                            id: EffectId(e.effect_id as u8),
                            duration: d.duration,
                            amplifier: d.amplifier as u8,
                            ambient: d.ambient,
                            show_particles: d.show_particles,
                            show_icon: d.show_icon,
                        });
                    }
                }
                c::ConsumeEffect::Remove(set) => {
                    for id in 0..EFFECTS.len() {
                        if set.contains(id as i32, |tag, id| {
                            vanilla_tag_contains("minecraft:mob_effect", tag, id)
                        }) {
                            let effect_id = EffectId(id as u8);
                            changed |= self.effects.remove(effect_id).is_some();
                            if effect_id == EffectId::ABSORPTION {
                                self.absorption = 0.;
                            }
                        }
                    }
                }
                c::ConsumeEffect::Clear(()) => {
                    changed |= !self.effects.cure_milk().is_empty();
                    self.absorption = 0.;
                }
                _ => {}
            }
        }
        changed
    }

    pub(super) fn apply_equipment_modifiers(&self, snapshots: &mut [AttributeSnapshotWire]) {
        self.apply_modifiers_with_hand(snapshots, self.held_item());
    }

    fn apply_modifiers_with_hand(
        &self,
        snapshots: &mut [AttributeSnapshotWire],
        held: Option<&RuntimeItemStack>,
    ) {
        let equipment =
            std::iter::once(held).chain([40, 36, 37, 38, 39].map(|i| self.slots[i].as_ref()));
        for (slot, item) in equipment.enumerate() {
            let Some(stack) = item else {
                continue;
            };
            let java = stack.to_java_stack();
            let Some(C::AttributeModifiers(modifiers)) =
                java.component(c::DATA_COMPONENT_ATTRIBUTE_MODIFIERS)
            else {
                continue;
            };
            for modifier in modifiers.iter().filter(|m| m.applies_to(slot as i32)) {
                if let Some(snap) = snapshots
                    .iter_mut()
                    .find(|s| s.attribute_id == modifier.attribute)
                {
                    snap.modifiers.retain(|m| m.id != modifier.id);
                    snap.modifiers.push(AttributeModifierWire {
                        id: modifier.id.clone(),
                        amount: modifier.amount.get(),
                        operation: modifier.operation as u8,
                    });
                }
            }
        }
    }
}

fn modified(base: f64, mods: &[AttributeModifierWire]) -> f32 {
    let added = mods
        .iter()
        .filter(|m| m.operation == 0)
        .fold(base, |v, m| v + m.amount);
    let scaled = mods
        .iter()
        .filter(|m| m.operation == 1)
        .fold(added, |v, m| v + added * m.amount);
    let result = mods
        .iter()
        .filter(|m| m.operation == 2)
        .fold(scaled, |v, m| v * (1. + m.amount));
    if result.is_finite() {
        result.clamp(0., 2048.) as f32
    } else {
        base as f32
    }
}

impl RuntimeItemStack {
    pub(super) fn replaces_attributes(&self) -> bool {
        let java = self.to_java_stack();
        java.component(c::DATA_COMPONENT_ATTRIBUTE_MODIFIERS)
            .is_some()
            || java
                .removed_components
                .contains(&c::DATA_COMPONENT_ATTRIBUTE_MODIFIERS)
    }
}

impl RuntimePlayer {
    pub fn equipment_defense(&self) -> (f32, f32, f32) {
        let mut attrs = [1, 2, 20].map(|attribute_id| AttributeSnapshotWire {
            attribute_id,
            base: 0.,
            modifiers: Vec::new(),
        });
        for stack in self.slots[36..40].iter().flatten() {
            if !stack.replaces_attributes()
                && let Some(meta) = items::item_meta(stack.item)
            {
                attrs[0].base += f64::from(meta.armor);
                attrs[1].base += f64::from(meta.armor_toughness);
                attrs[2].base += f64::from(meta.knockback_resistance);
            }
        }
        self.apply_equipment_modifiers(&mut attrs);
        let [armor, toughness, resistance] = attrs.map(|a| modified(a.base, &a.modifiers));
        (armor, toughness, resistance)
    }

    pub fn melee_stats(&self) -> combat_effects::MeleeItemStats {
        self.melee_stats_for(self.held_item())
    }
    pub(super) fn melee_stats_for(
        &self,
        held: Option<&RuntimeItemStack>,
    ) -> combat_effects::MeleeItemStats {
        let mut stats = combat_effects::MeleeItemStats::for_item(held.map(|s| s.item));
        if let Some(stack) = held {
            let java = stack.to_java_stack();
            if stack.replaces_attributes() {
                stats.damage = 1.;
                stats.speed = 4.;
            }
            if let Some(C::Weapon(weapon)) = java.component(c::DATA_COMPONENT_WEAPON) {
                stats.disable_ticks = (weapon.disable_blocking_seconds.get() * 20.) as u32;
            } else if java.removed_components.contains(&c::DATA_COMPONENT_WEAPON) {
                stats.disable_ticks = 0;
            }
        }
        let mut attrs = [3, 5].map(|attribute_id| AttributeSnapshotWire {
            attribute_id,
            base: 0.,
            modifiers: Vec::new(),
        });
        self.apply_modifiers_with_hand(&mut attrs, held);
        stats.damage = modified(f64::from(stats.damage), &attrs[0].modifiers);
        stats.speed = modified(f64::from(stats.speed), &attrs[1].modifiers);
        stats
    }
}

fn spend_durability(
    slot: &mut Option<RuntimeItemStack>,
    cost: u16,
    armor: bool,
    rng: &mut JavaLcg,
) -> bool {
    let Some(stack) = slot.as_mut() else {
        return false;
    };
    let max = stack.max_damage();
    if max == 0 || cost == 0 {
        return false;
    }
    let level = stack
        .enchantments()
        .into_iter()
        .find_map(|(id, level)| (id == EnchantmentId::UNBREAKING).then_some(level))
        .unwrap_or(0);
    let before = stack.damage;
    if level == 0 {
        stack.damage = before.saturating_add(cost);
    } else {
        // The component width bounds the total rolls. Stop on breakage.
        for _ in 0..cost {
            if should_consume_durability(armor, level, rng.next_float()) {
                stack.damage = stack.damage.saturating_add(1);
                if stack.damage >= max {
                    break;
                }
            }
        }
    }
    let changed = before != stack.damage;
    if stack.damage >= max {
        *slot = None;
        return true;
    }
    changed
}

impl RuntimePlayer {
    /// Apply wear after mitigation has used the intact pieces. An accepted
    /// hit can spend absorption without lowering red hearts.
    pub(super) fn wear_armor_for_hit(&mut self, impact: f32, seed: u64) -> bool {
        if self.creative || self.spectator || !impact.is_finite() || impact <= 0. {
            return false;
        }
        let cost = ((impact / 4.) as u16).max(1);
        let mut rng = JavaLcg::new(mob_behaviors::splitmix64(seed ^ self.entity_id as u64) as i64);
        let mut changed = false;
        for (slot, place) in self.slots[36..40].iter_mut().zip([
            EquipSlot::Feet,
            EquipSlot::Legs,
            EquipSlot::Chest,
            EquipSlot::Head,
        ]) {
            let Some(stack) = slot.as_ref() else {
                continue;
            };
            if stack.equip_slot() != Some(place) {
                continue;
            }
            let wear = match stack
                .to_java_stack()
                .component(c::DATA_COMPONENT_EQUIPPABLE)
            {
                Some(C::Equippable(item)) => item.damage_on_hurt,
                _ => items::item_meta(stack.item).is_some_and(|m| m.armor > 0.),
            };
            if wear {
                changed |= spend_durability(slot, cost, true, &mut rng);
            }
        }
        changed
    }

    pub fn damage_held_weapon(&mut self) -> bool {
        use ironleaf_model::items::ToolKind;
        if self.creative || self.spectator {
            return false;
        }
        let index = usize::from(self.selected_slot.min(8));
        let Some(stack) = self.slots[index].as_ref() else {
            return false;
        };
        // Stacks encode differences from the item prototype. A missing
        // override and an explicit removal have different meanings.
        let java = stack.to_java_stack();
        let cost = match java.component(c::DATA_COMPONENT_WEAPON) {
            Some(C::Weapon(weapon)) => {
                weapon.damage_per_attack.clamp(0, i32::from(u16::MAX)) as u16
            }
            _ if java.removed_components.contains(&c::DATA_COMPONENT_WEAPON) => 0,
            _ => match items::item_meta(stack.item).and_then(|m| m.tool_kind) {
                Some(ToolKind::Sword | ToolKind::Mace | ToolKind::Trident | ToolKind::Spear) => 1,
                Some(ToolKind::Pickaxe | ToolKind::Axe | ToolKind::Shovel | ToolKind::Hoe) => 2,
                _ => 0,
            },
        };
        let seed =
            mob_behaviors::splitmix64(self.last_attack_tick.unwrap_or(0) ^ self.entity_id as u64);
        spend_durability(
            &mut self.slots[index],
            cost,
            false,
            &mut JavaLcg::new(seed as i64),
        )
    }
}

impl RuntimeItemStack {
    /// Transfer the variant fields carried by an item to an entity of the
    /// matching family. Never install an index on an unrelated entity.
    pub fn apply_entity_components(&self, entity: &mut EntityInstance) {
        use EntityDataValue as V;
        use EntityTypeId as E;
        use data_idx::*;
        let stack = self.to_java_stack();
        let ty = entity.type_id;
        let data = &mut entity.data;
        let mut fish = match data.get(TROPICAL_FISH_VARIANT) {
            Some(V::Int(n)) => *n,
            _ => 0,
        };
        for value in stack
            .added_components
            .iter()
            .filter(|v| !stack.removed_components.contains(&v.component_id()))
        {
            let (index, id) = match (ty, value) {
                (E::WOLF, C::WolfVariant(id)) => (WOLF_VARIANT, *id),
                (E::WOLF, C::WolfSoundVariant(id)) => (WOLF_SOUND_VARIANT, *id),
                (E::WOLF, C::WolfCollar(id)) | (E::CAT, C::CatCollar(id)) => {
                    if let EntityKindState::Mob(brain) = &mut entity.kind {
                        brain.collar_color = *id as u8;
                    }
                    (
                        if ty == E::WOLF {
                            WOLF_COLLAR_COLOR
                        } else {
                            CAT_COLLAR_COLOR
                        },
                        *id,
                    )
                }
                (E::CAT, C::CatVariant(id)) => (CAT_VARIANT, *id),
                (E::CAT, C::CatSoundVariant(id)) => (CAT_SOUND_VARIANT, *id),
                (E::FOX, C::FoxVariant(id)) => (FOX_TYPE, *id),
                (E::SALMON, C::SalmonSize(id)) => (SALMON_SIZE, *id),
                (E::PARROT, C::ParrotVariant(id)) => (PARROT_VARIANT, *id),
                (E::TROPICAL_FISH, C::TropicalFishPattern(id)) => {
                    fish = (fish & !65535) | (id & 65535);
                    (TROPICAL_FISH_VARIANT, fish)
                }
                (E::TROPICAL_FISH, C::TropicalFishBaseColor(id)) => {
                    fish = (fish & !(255 << 16)) | (id << 16);
                    (TROPICAL_FISH_VARIANT, fish)
                }
                (E::TROPICAL_FISH, C::TropicalFishPatternColor(id)) => {
                    fish = (fish & !(255 << 24)) | (id << 24);
                    (TROPICAL_FISH_VARIANT, fish)
                }
                (E::MOOSHROOM, C::MooshroomVariant(id)) => (MOOSHROOM_VARIANT, *id),
                (E::RABBIT, C::RabbitVariant(id)) => (RABBIT_TYPE, *id),
                (E::PIG, C::PigVariant(id)) => (PIG_VARIANT, *id),
                (E::PIG, C::PigSoundVariant(id)) => (PIG_SOUND_VARIANT, *id),
                (E::COW, C::CowVariant(id)) => (COW_VARIANT, *id),
                (E::COW, C::CowSoundVariant(id)) => (COW_SOUND_VARIANT, *id),
                (E::CHICKEN, C::ChickenVariant(id)) => (CHICKEN_VARIANT, *id),
                (E::CHICKEN, C::ChickenSoundVariant(id)) => (CHICKEN_SOUND_VARIANT, *id),
                (E::ZOMBIE_NAUTILUS, C::ZombieNautilusVariant(id)) => {
                    (ZOMBIE_NAUTILUS_VARIANT, *id)
                }
                (E::FROG, C::FrogVariant(id)) => (FROG_VARIANT, *id),
                (E::AXOLOTL, C::AxolotlVariant(id)) => (AXOLOTL_VARIANT, *id),
                (E::HORSE, C::HorseVariant(id))
                | (E::LLAMA | E::TRADER_LLAMA, C::LlamaVariant(id)) => {
                    if let EntityKindState::Mount(m) = &mut entity.kind {
                        m.variant = *id;
                    }
                    (
                        if ty == E::HORSE {
                            HORSE_VARIANT
                        } else {
                            LLAMA_VARIANT
                        },
                        *id,
                    )
                }
                (E::SHEEP, C::SheepColor(color)) => {
                    if let EntityKindState::Mob(b) = &mut entity.kind {
                        b.wool_color = *color as u8;
                        data.set_sheep_wool(b.wool_color, b.sheared);
                    }
                    continue;
                }
                (E::SHULKER, C::ShulkerColor(color)) => {
                    data.set(SHULKER_COLOR, V::Byte(*color as i8));
                    continue;
                }
                (E::CUSHION, C::CushionColor(color)) => {
                    data.set(CUSHION_COLOR, V::DyeColor(*color as u8));
                    continue;
                }
                (E::VILLAGER | E::ZOMBIE_VILLAGER, C::VillagerVariant(id)) => {
                    if let Ok(raw) = u8::try_from(*id)
                        && let Some(biome) = VillagerBiomeType::from_raw(raw)
                    {
                        if let EntityKindState::Mob(b) = &mut entity.kind
                            && let Some(v) = &mut b.villager
                        {
                            v.biome_type = biome;
                        }
                        let index = if ty == E::VILLAGER {
                            VILLAGER_DATA
                        } else {
                            ZOMBIE_VILLAGER_DATA
                        };
                        if let Some(V::VillagerData {
                            profession, level, ..
                        }) = data.get(index)
                        {
                            data.set(
                                index,
                                V::VillagerData {
                                    biome_type: raw,
                                    profession: *profession,
                                    level: *level,
                                },
                            );
                        }
                    }
                    continue;
                }
                (E::PAINTING, C::PaintingVariant(variant)) => {
                    use ironleaf_sim::entities::PaintingVariantValue;
                    let painting = match variant.as_ref() {
                        RegistryOrDirect::Reference(id) => PaintingVariantValue::Reference(*id),
                        RegistryOrDirect::Direct(p) => PaintingVariantValue::Direct {
                            width: p.width,
                            height: p.height,
                            asset_id: p.asset.clone(),
                            title: p.title.as_ref().and_then(plain_text),
                            author: p.author.as_ref().and_then(plain_text),
                        },
                    };
                    data.set(PAINTING_VARIANT, V::PaintingVariant(painting));
                    continue;
                }
                (_, C::EntityData(payload)) if payload.type_id == i32::from(ty.0) => {
                    apply_entity_tag(
                        &payload.tag,
                        &mut entity.kind,
                        data,
                        &mut entity.silent,
                        &mut entity.no_gravity,
                        ty,
                    );
                    continue;
                }
                (_, C::BucketEntityData(tag))
                    if matches!(
                        ty,
                        E::SALMON
                            | E::COD
                            | E::TROPICAL_FISH
                            | E::PUFFERFISH
                            | E::AXOLOTL
                            | E::TADPOLE
                            | E::SULFUR_CUBE
                    ) =>
                {
                    apply_entity_tag(
                        tag,
                        &mut entity.kind,
                        data,
                        &mut entity.silent,
                        &mut entity.no_gravity,
                        ty,
                    );
                    continue;
                }
                (_, C::CustomName(name)) => {
                    if let Some(text) = plain_text(name) {
                        entity.custom_name = Some(text.clone());
                        data.set(CUSTOM_NAME, V::OptionalComponent(Some(text)));
                    }
                    continue;
                }
                _ => continue,
            };
            match data.get(index) {
                Some(V::Variant { type_id, .. }) => data.set(
                    index,
                    V::Variant {
                        type_id: *type_id,
                        id,
                    },
                ),
                Some(V::Int(_)) => data.set(index, V::Int(id)),
                _ => {}
            }
        }
    }
}

fn plain_text(text: &TextComponentNbt) -> Option<String> {
    match text {
        TextComponentNbt::Plain(s) | TextComponentNbt::Compound { text: s, .. } => Some(s.clone()),
        TextComponentNbt::Rich(node) => node.text.clone().or_else(|| node.fallback.clone()),
        TextComponentNbt::RawTag(_) => None,
    }
}

impl RuntimeItemStack {
    pub fn blocks_attacks(&self) -> bool {
        let java = self.to_java_stack();
        !java
            .removed_components
            .contains(&c::DATA_COMPONENT_BLOCKS_ATTACKS)
            && (java.component(c::DATA_COMPONENT_BLOCKS_ATTACKS).is_some()
                || items::item_name(self.item) == Some("shield"))
    }

    pub fn attack_damage_type(&self) -> Option<i32> {
        match self
            .to_java_stack()
            .component(c::DATA_COMPONENT_DAMAGE_TYPE)
        {
            Some(C::DamageType(id)) => Some(*id),
            _ => None,
        }
    }
}

impl RuntimePlayer {
    pub fn blocking_item(&self) -> Option<&RuntimeItemStack> {
        [40, usize::from(self.selected_slot.min(8))]
            .into_iter()
            .filter_map(|i| self.slots[i].as_ref())
            .find(|s| s.blocks_attacks())
    }

    pub fn can_attack_at(&self, distance_sq: f64, tick: u64) -> bool {
        if self.spectator || !distance_sq.is_finite() || distance_sq < 0. {
            return false;
        }
        let Some(held) = self.held_item() else {
            return distance_sq <= 36.;
        };
        let java = held.to_java_stack();
        if let Some(C::MinimumAttackCharge(min)) =
            java.component(c::DATA_COMPONENT_MINIMUM_ATTACK_CHARGE)
            && let Some(last) = self.last_attack_tick
        {
            let elapsed = tick.saturating_sub(last) as f32 + 0.5;
            let speed =
                (self.melee_stats().speed * self.effects.attack_speed_multiplier()).max(0.1);
            if (elapsed * speed / 20.).min(1.) < min.get() {
                return false;
            }
        }
        if let Some(C::AttackRange(range)) = java.component(c::DATA_COMPONENT_ATTACK_RANGE) {
            let (min, max) = if self.creative {
                (range.min_creative_reach, range.max_creative_reach)
            } else {
                (range.min_reach, range.max_reach)
            };
            let margin = range.hitbox_margin.get().max(0.);
            let distance = distance_sq.sqrt();
            return distance >= f64::from(min.get() - margin)
                && distance <= f64::from(max.get() + margin);
        }
        distance_sq <= 36.
    }
}

pub fn melee_guard(
    item: Option<&RuntimeItemStack>,
    ticks: u32,
    damage_type: Option<i32>,
    disable_ticks: u32,
) -> combat_effects::MeleeGuard<impl FnOnce(f32, f32) -> Option<combat_effects::BlockResult> + use<>>
{
    let stack = item.map(RuntimeItemStack::to_java_stack);
    let damage_type = damage_type
        .or_else(|| {
            ironleaf_java::configuration_exchange::multiplayer_extra_damage_type_id(
                "minecraft:player_attack",
            )
        })
        .unwrap_or(-1);
    combat_effects::MeleeGuard {
        ticks,
        custom: move |damage, angle| {
            let C::BlocksAttacks(data) = stack
                .as_ref()?
                .component(c::DATA_COMPONENT_BLOCKS_ATTACKS)?
            else {
                return None;
            };
            if ticks < (20. * data.delay_seconds.get()).round() as u32 {
                return Some(combat_effects::BlockResult::default());
            }
            let blocked = data.blocked_damage(damage, angle, damage_type, |tag, id| {
                vanilla_tag_contains("minecraft:damage_type", tag, id)
            });
            let wear = &data.item_damage;
            let durability = if blocked > 0. && blocked >= wear.threshold.get() {
                (wear.base.get() + wear.factor.get() * blocked).floor() as u32
            } else {
                0
            };
            Some(combat_effects::BlockResult {
                blocked,
                durability,
                disabled_ticks: (disable_ticks as f32 * data.disable_cooldown_scale.get()).round()
                    as u32,
            })
        },
    }
}

impl RuntimeItemStack {
    pub fn can_glide(&self) -> bool {
        let java = self.to_java_stack();
        let durability = self.max_damage();
        !java.removed_components.contains(&c::DATA_COMPONENT_GLIDER)
            && (java.component(c::DATA_COMPONENT_GLIDER).is_some()
                || items::item_name(self.item) == Some("elytra"))
            && (durability == 0 || self.damage.saturating_add(1) < durability)
    }

    pub fn dye_color(&self) -> Option<u8> {
        let java = self.to_java_stack();
        match java.component(c::DATA_COMPONENT_DYE) {
            Some(C::Dye(n)) => Some(*n as u8),
            _ if java.removed_components.contains(&c::DATA_COMPONENT_DYE) => None,
            _ => dye_color_from_item(self.item),
        }
    }
}

impl RuntimeItemStack {
    pub fn enchant_options(&self, seed: i32, shelves: u8) -> [EnchantOption; 3] {
        let java = self.to_java_stack();
        let value = match java.component(c::DATA_COMPONENT_ENCHANTABLE) {
            Some(C::Enchantable(n)) => *n,
            _ if java
                .removed_components
                .contains(&c::DATA_COMPONENT_ENCHANTABLE) =>
            {
                0
            }
            _ => return combat_effects::enchant_table_options(seed, shelves, self.item),
        };
        combat_effects::enchant_table_options_with_value(seed, shelves, self.item, value)
    }

    fn anvil_item(&self) -> AnvilItem {
        AnvilItem {
            item: self.item,
            count: self.count,
            damage: self.damage,
            repair_cost: self.repair_cost(),
            custom_name: self.custom_name_text(),
            enchantments: self.enchantments(),
        }
    }

    pub fn anvil_result(
        &self,
        right: Option<&Self>,
        rename: Option<&str>,
        creative: bool,
    ) -> Result<AnvilOutcome, AnvilError> {
        let java = self.to_java_stack();
        let repairable = match java.component(c::DATA_COMPONENT_REPAIRABLE) {
            Some(C::Repairable(set)) => Some(right.is_some_and(|r| {
                set.contains(r.item.0 as i32, |tag, id| {
                    vanilla_tag_contains("minecraft:item", tag, id)
                })
            })),
            _ if java
                .removed_components
                .contains(&c::DATA_COMPONENT_REPAIRABLE) =>
            {
                Some(false)
            }
            _ => None,
        };
        combat_effects::anvil_combine_with_rules(
            &self.anvil_item(),
            right.map(Self::anvil_item).as_ref(),
            rename,
            creative,
            self.max_damage(),
            repairable,
        )
    }
}

impl WorldRuntime {
    /// Publish final vitals after the item and all of its effects have been consumed.
    pub fn finish_consumption_vitals(&mut self, uuid: [u8; 16], previous_health: f32) {
        let Some(health) = self.players.get(&uuid).map(|p| p.health) else {
            return;
        };
        if health <= 0. && self.try_totem_rescue_player(uuid, false) {
            return;
        }
        // Preserve any other entity damage still waiting for reconciliation.
        self.sync_player_entity_metadata_inner(uuid, false, health - previous_health);
        self.pending_events
            .push(RuntimeEvent::PlayerVitalsChanged { player_uuid: uuid });
    }

    pub fn permits_break_at(
        &self,
        uuid: [u8; 16],
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> bool {
        // Use the actual block kind so all fluid levels are protected while
        // waterlogged solids and underwater plants remain mineable.
        if blocks::is_air(state)
            || blocks::hardness(state) < 0.0
            || matches!(
                block_name(state),
                None | Some("water" | "lava" | "bubble_column")
            )
        {
            return false;
        }
        let Some(player) = self.players.get(&uuid) else {
            return false;
        };
        if !player.adventure {
            return player.permits_break(state);
        }
        !player.spectator
            && player.held_item().is_some_and(|held| {
                held.permits_block_with_data(
                    state,
                    false,
                    self.dim_runtime(player.dimension).block_entities.get(&pos),
                )
            })
    }
}

// Only apply state owned by this simulation. Identity, position, passengers
// and server authority are never copied out of a supplied entity compound.
fn apply_entity_tag(
    tag: &c::ComponentTag<true>,
    kind: &mut EntityKindState,
    data: &mut ironleaf_sim::entities::EntityData,
    silent: &mut bool,
    no_gravity: &mut bool,
    ty: EntityTypeId,
) {
    use ironleaf_nbt::views::ValueView;
    use ironleaf_sim::entities::{SHARED_FLAG_GLOWING, SHARED_FLAG_INVISIBLE};
    let Ok(ValueView::Compound(fields)) = tag.value() else {
        return;
    };
    let boolean = |key: &[u8]| match fields.find_unique(key) {
        Ok(Some(ValueView::Byte(b))) => Some(b != 0),
        _ => None,
    };
    if let Some(value) = boolean(b"Silent") {
        *silent = value;
        data.set(data_idx::SILENT, EntityDataValue::Boolean(value));
    }
    if let Some(value) = boolean(b"NoGravity") {
        *no_gravity = value;
        data.set(data_idx::NO_GRAVITY, EntityDataValue::Boolean(value));
    }
    if let Some(value) = boolean(b"Glowing") {
        data.set_shared_flag(SHARED_FLAG_GLOWING, value);
    }
    if let Some(value) = boolean(b"Invisible") {
        data.set_shared_flag(SHARED_FLAG_INVISIBLE, value);
    }
    if let Some(value) = boolean(b"CustomNameVisible") {
        data.set(
            data_idx::CUSTOM_NAME_VISIBLE,
            EntityDataValue::Boolean(value),
        );
    }
    if let Ok(Some(ValueView::Int(size))) = fields.find_unique(b"Size") {
        match ty {
            EntityTypeId::SLIME | EntityTypeId::MAGMA_CUBE | EntityTypeId::SULFUR_CUBE => {
                if let EntityKindState::Mob(brain) = kind {
                    brain.slime_size = size.saturating_add(1).clamp(1, 127) as u8;
                    data.set(
                        data_idx::SLIME_SIZE,
                        EntityDataValue::Int(i32::from(brain.slime_size)),
                    );
                }
            }
            EntityTypeId::PHANTOM => data.set(
                data_idx::PHANTOM_SIZE,
                EntityDataValue::Int(size.clamp(0, 64)),
            ),
            _ => {}
        }
    }
}
