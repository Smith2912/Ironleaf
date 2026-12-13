//! Translate between the recipe engine's compact inputs and full stack patches.
use super::*;
use ItemDataComponent as C;
use ironleaf_sim::vanilla_recipes as recipe;

fn explosion(effect: &c::FireworkExplosionData) -> recipe::FireworkExplosionData {
    use recipe::FireworkShape::*;
    recipe::FireworkExplosionData {
        shape: match effect.shape {
            1 => LargeBall,
            2 => Star,
            3 => Creeper,
            4 => Burst,
            _ => SmallBall,
        },
        colors: effect.colors.iter().map(|v| v.0 as u32).collect(),
        fade_colors: effect.fade_colors.iter().map(|v| v.0 as u32).collect(),
        has_trail: effect.trail,
        has_twinkle: effect.twinkle,
    }
}

fn wire_explosion(effect: &recipe::FireworkExplosionData) -> c::FireworkExplosionData {
    c::FireworkExplosionData {
        shape: effect.shape as i32,
        colors: effect
            .colors
            .iter()
            .map(|&v| c::FixedInt(v as i32))
            .collect(),
        fade_colors: effect
            .fade_colors
            .iter()
            .map(|&v| c::FixedInt(v as i32))
            .collect(),
        trail: effect.has_trail,
        twinkle: effect.has_twinkle,
    }
}

impl RuntimeItemStack {
    pub(super) fn copy_recipe_inputs(&self, slot: &mut CraftingSlotItem) {
        let stack = self.to_java_stack();
        if items::item_name(self.item) == Some("written_book") {
            slot.book_generation = u8::MAX;
        }
        for value in stack
            .added_components
            .iter()
            .filter(|v| !stack.removed_components.contains(&v.component_id()))
        {
            match value {
                C::BaseColor(id) => slot.banner_base_color = Some(*id as u8),
                C::BannerPatterns(patterns) => {
                    slot.banner_patterns_len = patterns.len().min(255) as u8;
                    slot.banner_patterns = patterns
                        .iter()
                        .filter_map(|p| {
                            let RegistryOrDirect::Reference(id) = p.pattern else {
                                return None;
                            };
                            Some(recipe::BannerPatternLayer {
                                pattern_id: u16::try_from(id).ok()?,
                                color: p.color,
                            })
                        })
                        .collect();
                }
                C::MapId(id) => slot.map_id = Some(*id),
                C::MaxDamage(n) => slot.max_damage = Some(u16::try_from(*n).unwrap_or(u16::MAX)),
                C::WrittenBookContent(book) => {
                    slot.book_generation = book.generation.min(255) as u8
                }
                C::FireworkExplosion(effect) => {
                    slot.has_firework_fade = !effect.fade_colors.is_empty();
                    slot.firework_explosion = Some(explosion(effect));
                }
                C::Fireworks(rocket) => {
                    slot.firework_flight = rocket.flight_duration.min(255) as u8;
                    slot.firework_explosions = rocket.explosions.len().min(255) as u8;
                    slot.firework_explosion_list =
                        rocket.explosions.iter().map(explosion).collect();
                }
                C::Container(contents) => {
                    slot.container_contents = contents
                        .iter()
                        .enumerate()
                        .filter_map(|(i, item)| {
                            let child = Self::from_java_stack(item.as_ref()?)?;
                            Some(recipe::ContainerSlotData {
                                slot: i as u8,
                                item: child.item,
                                count: child.count,
                                damage: child.damage,
                            })
                        })
                        .collect();
                }
                _ => {}
            }
        }
        slot.enchantments = self
            .enchantments()
            .into_iter()
            .map(|(id, level)| (id.0, level))
            .collect();
    }

    pub(super) fn copy_recipe_output(&mut self, data: &recipe::DynamicCraftingData) {
        let mut java = self.to_java_stack();
        let patch = &mut java.added_components;
        if let Some(id) = data.map_id {
            patch.push(C::MapId(id));
        }
        if let Some(action) = data.map_post_processing {
            patch.push(C::MapPostProcessing(action as i32));
        }
        if let Some(n) = data.max_damage {
            patch.push(C::MaxDamage(i32::from(n)));
        }
        if let Some(color) = data.base_color {
            patch.push(C::BaseColor(i32::from(color)));
        }
        if let Some(rocket) = &data.fireworks {
            patch.push(C::Fireworks(c::FireworksData {
                flight_duration: i32::from(rocket.flight_duration),
                explosions: rocket.explosions.iter().map(wire_explosion).collect(),
            }));
        }
        if let Some(effect) = &data.firework_explosion {
            patch.push(C::FireworkExplosion(wire_explosion(effect)));
        }
        if let Some(pot) = data.pot_decorations {
            let sides = [pot.back, pot.left, pot.right, pot.front].map(|item| {
                (items::item_name(item) != Some("brick"))
                    .then(|| Self::new(item, 1).to_java_stack())
            });
            patch.push(C::PotDecorations(Box::new(sides)));
        }
        if !data.banner_patterns.is_empty() {
            patch.push(C::BannerPatterns(
                data.banner_patterns
                    .iter()
                    .map(|p| c::BannerPatternLayerData {
                        pattern: RegistryOrDirect::Reference(i32::from(p.pattern_id)),
                        color: p.color,
                    })
                    .collect(),
            ));
        }
        if !data.enchantments.is_empty() {
            patch.push(C::Enchantments(
                data.enchantments
                    .iter()
                    .map(|&(id, level)| (i32::from(id), i32::from(level)))
                    .collect(),
            ));
        }
        if !data.stew_effects.is_empty() {
            patch.push(C::SuspiciousStewEffects(
                data.stew_effects
                    .iter()
                    .map(|&(id, duration)| c::StewEffect {
                        effect_id: i32::from(id.0),
                        duration: i32::from(duration),
                    })
                    .collect(),
            ));
        }
        if !data.container_contents.is_empty() {
            let mut slots = Vec::new();
            for entry in &data.container_contents {
                let index = usize::from(entry.slot);
                if index >= slots.len() {
                    slots.resize(index + 1, None);
                }
                slots[index] =
                    Some(Self::with_damage(entry.item, entry.count, entry.damage).to_java_stack());
            }
            patch.push(C::Container(slots));
        }
        self.apply_java_components(&java);
    }

    /// Preserve complete source data that cannot fit in a recipe summary
    /// (book pages, nested shulker items and map decorations).
    pub(super) fn crafted_with_inputs(out: &CraftingOutput, slots: &[Option<Self>]) -> Self {
        let source = out
            .copy_from
            .and_then(|i| slots.get(i))
            .and_then(Option::as_ref);
        let mut result = Self::crafted_with_source(out, source);
        if out.recipe_type != recipe::RecipeType::SpecialShieldDecoration {
            return result;
        }
        let mut java = result.to_java_stack();
        // A shield takes its pattern from the banner, including direct registry entries.
        for banner in slots
            .iter()
            .flatten()
            .filter(|s| items::item_name(s.item).is_some_and(|name| name.ends_with("_banner")))
        {
            if let Some(patterns) = banner
                .to_java_stack()
                .component(c::DATA_COMPONENT_BANNER_PATTERNS)
            {
                java.added_components
                    .retain(|c| !matches!(c, C::BannerPatterns(_)));
                java.removed_components
                    .retain(|&id| id != c::DATA_COMPONENT_BANNER_PATTERNS);
                java.added_components.push(patterns.clone());
            }
        }
        result.apply_java_components(&java);
        result
    }

    /// Use the same full source patch for manual and automated crafting.
    pub(super) fn crafted_with_source(out: &CraftingOutput, source: Option<&Self>) -> Self {
        let Some(source) = source else {
            return Self::from_crafting_output(out);
        };
        let mut result = source.clone();
        result.item = out.item;
        result.count = out.count;
        result.damage = out.damage;
        if let Some(color) = out.dyed_color {
            result.with_dyed_color(Some(color));
        }
        let mut java = result.to_java_stack();
        if out.recipe_type == recipe::RecipeType::CraftingImbue {
            java.added_components
                .retain(|v| matches!(v, C::PotionContents(_)));
            java.removed_components
                .retain(|&id| id == c::DATA_COMPONENT_POTION_CONTENTS);
        }
        if let Some(generation) = out.dynamic_data.book_generation {
            for component in &mut java.added_components {
                if let C::WrittenBookContent(book) = component {
                    book.generation = i32::from(generation);
                }
            }
        }
        let mut put = |value: C| {
            java.added_components
                .retain(|old| old.component_id() != value.component_id());
            java.removed_components
                .retain(|&id| id != value.component_id());
            java.added_components.push(value);
        };
        if let Some(action) = out.dynamic_data.map_post_processing {
            put(C::MapPostProcessing(action as i32));
        }
        if let Some(color) = out.shield_banner_color {
            put(C::BaseColor(i32::from(color)));
        }
        if let Some(effect) = &out.dynamic_data.firework_explosion {
            put(C::FireworkExplosion(wire_explosion(effect)));
        }
        result.apply_java_components(&java);
        result
    }
}
