//! Carry the original component patch through recipes which transform a stack.
//! Decode only the fields needed by the matcher. Nested stacks, filtered book
//! pages and direct registry holders must survive a craft byte-for-byte.
use super::*;
use ironleaf_java::gameplay_inventory as inv;
use ironleaf_sim::vanilla_recipes::{FireworkExplosionData, FireworkShape};

fn varint(input: &mut &[u8]) -> Option<i32> {
    let (value, len) = decode_varint_slice(input)?;
    *input = input.get(len..)?;
    Some(value)
}

fn generation_offset(data: &[u8]) -> Option<usize> {
    fn skip_text(input: &mut &[u8]) -> Option<()> {
        let size = usize::try_from(varint(input)?).ok()?;
        *input = input.get(size..)?;
        Some(())
    }
    let mut input = data;
    skip_text(&mut input)?;
    let (&filtered, rest) = input.split_first()?;
    input = rest;
    if filtered != 0 {
        skip_text(&mut input)?;
    }
    skip_text(&mut input)?;
    Some(data.len() - input.len())
}

fn read_explosion(mut data: &[u8]) -> Option<FireworkExplosionData> {
    let shape = match varint(&mut data)? {
        0 => FireworkShape::SmallBall,
        1 => FireworkShape::LargeBall,
        2 => FireworkShape::Star,
        3 => FireworkShape::Creeper,
        4 => FireworkShape::Burst,
        _ => return None,
    };
    let mut colors = || -> Option<Vec<u32>> {
        let size = usize::try_from(varint(&mut data)?).ok()?.checked_mul(4)?;
        let (bytes, rest) = data.split_at_checked(size)?;
        data = rest;
        bytes
            .chunks_exact(4)
            .map(|c| Some(u32::from_be_bytes(c.try_into().ok()?)))
            .collect()
    };
    Some(FireworkExplosionData {
        shape,
        colors: colors()?,
        fade_colors: colors()?,
        has_trail: *data.first()? != 0,
        has_twinkle: *data.get(1)? != 0,
    })
}

fn write_explosion(data: &mut Vec<u8>, exp: &FireworkExplosionData) {
    data.push(exp.shape as u8);
    for colors in [&exp.colors, &exp.fade_colors] {
        push_varint_bytes(data, colors.len() as i32);
        for c in colors {
            data.extend_from_slice(&c.to_be_bytes());
        }
    }
    data.extend([u8::from(exp.has_trail), u8::from(exp.has_twinkle)]);
}

pub(super) fn write_stew(effects: &[(EffectId, u16)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    push_varint_bytes(&mut bytes, effects.len() as i32);
    for &(id, ticks) in effects {
        push_varint_bytes(&mut bytes, i32::from(id.0));
        push_varint_bytes(&mut bytes, i32::from(ticks));
    }
    bytes
}

impl RuntimeItemStack {
    pub fn stew_effects(&self) -> Vec<ActiveEffect> {
        let mut effects = Vec::new();
        for c in self.to_java_stack().added_components {
            if let ItemDataComponent::Raw {
                component_id: inv::DATA_COMPONENT_SUSPICIOUS_STEW_EFFECTS,
                data,
            } = c
            {
                let mut input = data.as_slice();
                for _ in 0..varint(&mut input).unwrap_or(0).min(40) {
                    let (Some(raw), Some(duration)) = (varint(&mut input), varint(&mut input))
                    else {
                        break;
                    };
                    if let Ok(id) = u8::try_from(raw)
                        && EffectId(id).is_valid()
                        && duration > 0
                    {
                        effects.push(ActiveEffect::new(EffectId(id), duration, 0));
                    }
                }
            }
        }
        effects
    }

    pub fn to_crafting_slot_item(&self) -> CraftingSlotItem {
        let mut slot = CraftingSlotItem::simple(self.item);
        slot.count = self.count;
        slot.damage = self.damage;
        slot.potion = self.potion_id();
        slot.dyed_color = self.dyed_color();
        slot.enchantments = self
            .enchantments()
            .into_iter()
            .map(|(id, lvl)| (id.0, lvl))
            .collect();
        if items::item_name(self.item) == Some("written_book") {
            slot.book_generation = u8::MAX;
        }
        for component in self.to_java_stack().added_components {
            match component {
                ItemDataComponent::BannerPatterns(layers) => {
                    slot.banner_patterns_len = layers.len().min(255) as u8
                }
                ItemDataComponent::Raw { component_id, data } => {
                    let scalar = || decode_varint_slice(&data).map(|(v, _)| v);
                    match component_id {
                        inv::DATA_COMPONENT_FIREWORKS => {
                            let mut input = data.as_slice();
                            slot.firework_flight =
                                varint(&mut input).unwrap_or(1).clamp(0, 255) as u8;
                            slot.firework_explosions =
                                varint(&mut input).unwrap_or(0).clamp(0, 255) as u8;
                        }
                        inv::DATA_COMPONENT_MAP_ID => slot.map_id = scalar(),
                        inv::DATA_COMPONENT_BASE_COLOR => {
                            slot.banner_base_color = scalar().and_then(|v| u8::try_from(v).ok())
                        }
                        inv::DATA_COMPONENT_MAX_DAMAGE => {
                            slot.max_damage = scalar().and_then(|v| u16::try_from(v).ok())
                        }
                        inv::DATA_COMPONENT_WRITTEN_BOOK_CONTENT => {
                            if let Some(i) = generation_offset(&data)
                                && let Some(&generation) = data.get(i)
                            {
                                slot.book_generation = generation;
                            }
                        }
                        inv::DATA_COMPONENT_FIREWORK_EXPLOSION => {
                            slot.firework_explosion = read_explosion(&data)
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        slot
    }

    pub fn from_crafting_output(out: &CraftingOutput) -> Self {
        Self::craft_result(out, &[])
    }

    pub(super) fn craft_result(out: &CraftingOutput, inputs: &[Option<Self>]) -> Self {
        let d = &out.dynamic_data;
        let source = d
            .source_slot
            .and_then(|i| inputs.get(i))
            .and_then(Option::as_ref);
        let mut result = source
            .cloned()
            .unwrap_or_else(|| Self::new(out.item, out.count));
        result.item = out.item;
        result.count = out.count;
        result.damage = out.damage;
        if source.is_none() && !d.enchantments.is_empty() {
            result.with_enchantments(
                &d.enchantments
                    .iter()
                    .map(|&(id, lvl)| (EnchantmentId(id), lvl))
                    .collect::<Vec<_>>(),
                false,
            );
        }
        if out.dyed_color.is_some() {
            result.with_dyed_color(out.dyed_color);
        }
        if out.potion.is_some() {
            result.with_potion_id(out.potion);
        }
        let mut java = result.to_java_stack();
        if let Some(generation) = d.book_generation {
            for c in &mut java.added_components {
                if let ItemDataComponent::Raw {
                    component_id: inv::DATA_COMPONENT_WRITTEN_BOOK_CONTENT,
                    data,
                } = c
                    && let Some(offset) = generation_offset(data)
                    && let Some(v) = data.get_mut(offset)
                {
                    *v = generation;
                }
            }
        }
        let mut put = |c: ItemDataComponent| {
            java.added_components
                .retain(|old| old.component_id() != c.component_id());
            java.removed_components.retain(|&id| id != c.component_id());
            java.added_components.push(c);
        };
        for input in inputs.iter().flatten() {
            let copy = match (out.recipe_type, items::item_name(input.item)) {
                (RecipeType::CraftingImbue, Some("lingering_potion")) => {
                    inv::DATA_COMPONENT_POTION_CONTENTS
                }
                (RecipeType::SpecialShieldDecoration, Some(n)) if n.ends_with("_banner") => {
                    inv::DATA_COMPONENT_BANNER_PATTERNS
                }
                _ => continue,
            };
            if let Some(c) = input
                .to_java_stack()
                .added_components
                .into_iter()
                .find(|c| c.component_id() == copy)
            {
                put(c);
            }
        }
        let mut raw = |component_id, data| put(ItemDataComponent::Raw { component_id, data });
        if let Some(color) = out.shield_banner_color {
            raw(inv::DATA_COMPONENT_BASE_COLOR, vec![color]);
        }
        if let Some(map) = d.map_id {
            let mut bytes = Vec::new();
            push_varint_bytes(&mut bytes, map);
            raw(inv::DATA_COMPONENT_MAP_ID, bytes);
        }
        if let Some(action) = d.map_post_processing {
            raw(inv::DATA_COMPONENT_MAP_POST_PROCESSING, vec![action as u8]);
        }
        if !d.stew_effects.is_empty() {
            raw(
                inv::DATA_COMPONENT_SUSPICIOUS_STEW_EFFECTS,
                write_stew(&d.stew_effects),
            );
        }
        if let Some(p) = d.pot_decorations {
            let mut bytes = Vec::new();
            for item in [p.back, p.left, p.right, p.front] {
                if items::item_name(item) == Some("brick") {
                    bytes.push(0);
                    continue;
                }
                bytes.push(1);
                push_varint_bytes(&mut bytes, item.0 as i32);
                bytes.extend([1, 0, 0]);
            }
            raw(inv::DATA_COMPONENT_POT_DECORATIONS, bytes);
        }
        if let Some(exp) = &d.firework_explosion {
            let mut bytes = Vec::new();
            write_explosion(&mut bytes, exp);
            raw(inv::DATA_COMPONENT_FIREWORK_EXPLOSION, bytes);
        }
        if let Some(f) = &d.fireworks {
            let mut bytes = vec![f.flight_duration];
            push_varint_bytes(&mut bytes, f.explosions.len() as i32);
            for exp in &f.explosions {
                write_explosion(&mut bytes, exp);
            }
            raw(inv::DATA_COMPONENT_FIREWORKS, bytes);
        }
        result.apply_java_components(&java);
        result
    }
}
