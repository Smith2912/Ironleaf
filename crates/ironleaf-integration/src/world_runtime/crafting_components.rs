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
        let mut result = Self::from_crafting_output(out);
        let data = &out.dynamic_data;
        let mut java = result.to_java_stack();
        for input in slots.iter().flatten() {
            let source = input.to_java_stack();
            for value in source.added_components {
                if source.removed_components.contains(&value.component_id()) {
                    continue;
                }
                let copied = match value {
                    C::WrittenBookContent(mut book) if data.book_generation.is_some() => {
                        book.generation = i32::from(out.book_generation);
                        C::WrittenBookContent(book)
                    }
                    C::Container(_) if !data.container_contents.is_empty() => value,
                    C::MapDecorations(_) if data.map_id.is_some() => value,
                    C::BannerPatterns(_) if !data.banner_patterns.is_empty() => value,
                    _ => continue,
                };
                java.added_components
                    .retain(|c| c.component_id() != copied.component_id());
                java.added_components.push(copied);
            }
        }
        result.apply_java_components(&java);
        result
    }
}
