//! Clean-room MC 26.3 recipe registry (2,042 recipes across all 22 recipe types),
//! tag-expanded ingredient matching, crafting grid normalization/mirroring,
//! cooking/fuel tables, stonecutting, smithing, and brewing stands.

pub mod data_0;
pub mod data_1;
pub mod tags;

use crate::combat_effects::{EffectId, EnchantmentId, PotionId};
use ironleaf_model::{
    VanillaItemId,
    items::{self, ItemTagFlags},
};
use std::collections::BTreeMap;

pub use data_0::{SHAPED_RECIPES, ShapedRecipeData};
pub use data_1::{
    BREWING_RECIPES, BrewingRecipeData, COOKING_RECIPES, CookingKind, CookingRecipeData,
    DYE_RECIPES, DyeRecipeData, RECIPE_INDEX, RecipeIndexEntry, RecipeType, SHAPELESS_INGREDIENTS,
    SHAPELESS_RECIPES, SMITHING_TRANSFORM_RECIPES, SMITHING_TRIM_RECIPES, SPECIAL_RECIPES,
    STONECUTTING_RECIPES, ShapelessRecipeData, SmithingTransformData, SmithingTrimData,
    SpecialRecipeData, StonecuttingRecipeData, TRANSMUTE_RECIPES, TransmuteRecipeData,
};
pub use tags::{ITEM_TAGS, IngredientRef, item_in_tag, tag_items};

pub const RECIPE_COUNT: usize = 2042;
pub const ITEM_TAG_COUNT: usize = 236;
pub const BREWING_DURATION_TICKS: u16 = 400;
pub const BLAZE_POWDER_FUEL_POINTS: u8 = 20;

pub fn recipe_by_name(name: &str) -> Option<&'static RecipeIndexEntry> {
    let key = name.strip_prefix("minecraft:").unwrap_or(name);
    let idx = RECIPE_INDEX.binary_search_by(|e| e.name.cmp(key)).ok()?;
    RECIPE_INDEX.get(idx)
}

// ---------------------------------------------------------------------------
// Crafting Grid Types & Special Recipe Handling
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FireworkShape {
    SmallBall = 0,
    LargeBall = 1,
    Star = 2,
    Creeper = 3,
    Burst = 4,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FireworkExplosionData {
    pub shape: FireworkShape,
    pub colors: Vec<u32>,
    pub fade_colors: Vec<u32>,
    pub has_trail: bool,
    pub has_twinkle: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FireworksData {
    pub flight_duration: u8,
    pub explosions: Vec<FireworkExplosionData>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PotDecorationsData {
    pub back: VanillaItemId,
    pub left: VanillaItemId,
    pub right: VanillaItemId,
    pub front: VanillaItemId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BannerPatternLayer {
    pub pattern_id: u16,
    pub color: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum MapPostProcessing {
    Lock = 0,
    Scale = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerSlotData {
    pub slot: u8,
    pub item: VanillaItemId,
    pub count: u8,
    pub damage: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DynamicCraftingData {
    pub fireworks: Option<FireworksData>,
    pub firework_explosion: Option<FireworkExplosionData>,
    pub pot_decorations: Option<PotDecorationsData>,
    pub base_color: Option<u8>,
    pub banner_patterns: Vec<BannerPatternLayer>,
    pub enchantments: Vec<(u8, u8)>,
    pub map_id: Option<i32>,
    pub map_post_processing: Option<MapPostProcessing>,
    pub container_contents: Vec<ContainerSlotData>,
    pub stew_effects: Vec<(EffectId, u16)>,
    pub book_generation: Option<u8>,
    pub max_damage: Option<u16>,
}

pub type SpecialRecipeOutput = DynamicCraftingData;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftingSlotItem {
    pub item: VanillaItemId,
    pub count: u8,
    pub damage: u16,
    pub potion: Option<PotionId>,
    pub dyed_color: Option<u32>,
    pub banner_patterns_len: u8,
    pub banner_base_color: Option<u8>,
    pub book_generation: u8,
    pub map_scale: u8,
    pub firework_flight: u8,
    pub firework_explosions: u8,
    pub has_firework_fade: bool,
    pub max_damage: Option<u16>,
    pub enchantments: Vec<(u8, u8)>,
    pub banner_patterns: Vec<BannerPatternLayer>,
    pub firework_explosion: Option<FireworkExplosionData>,
    pub firework_explosion_list: Vec<FireworkExplosionData>,
    pub map_id: Option<i32>,
    pub container_contents: Vec<ContainerSlotData>,
}

impl CraftingSlotItem {
    pub const fn simple(item: VanillaItemId) -> Self {
        Self {
            item,
            count: 1,
            damage: 0,
            potion: None,
            dyed_color: None,
            banner_patterns_len: 0,
            banner_base_color: None,
            book_generation: 0,
            map_scale: 0,
            firework_flight: 0,
            firework_explosions: 0,
            has_firework_fade: false,
            max_damage: None,
            enchantments: Vec::new(),
            banner_patterns: Vec::new(),
            firework_explosion: None,
            firework_explosion_list: Vec::new(),
            map_id: None,
            container_contents: Vec::new(),
        }
    }

    pub const fn damaged(item: VanillaItemId, damage: u16) -> Self {
        let mut s = Self::simple(item);
        s.damage = damage;
        s
    }

    pub const fn with_potion(item: VanillaItemId, potion: PotionId) -> Self {
        let mut s = Self::simple(item);
        s.potion = Some(potion);
        s
    }

    pub fn with_enchantments(item: VanillaItemId, damage: u16, enchants: Vec<(u8, u8)>) -> Self {
        let mut s = Self::damaged(item, damage);
        s.enchantments = enchants;
        s
    }

    pub const fn with_map(item: VanillaItemId, map_id: i32, map_scale: u8) -> Self {
        let mut s = Self::simple(item);
        s.map_id = Some(map_id);
        s.map_scale = map_scale;
        s
    }

    pub fn with_firework_explosion(item: VanillaItemId, explosion: FireworkExplosionData) -> Self {
        let mut s = Self::simple(item);
        s.has_firework_fade = !explosion.fade_colors.is_empty();
        s.firework_explosion = Some(explosion);
        s
    }

    pub fn with_banner_patterns(
        item: VanillaItemId,
        base_color: Option<u8>,
        patterns: Vec<BannerPatternLayer>,
    ) -> Self {
        let mut s = Self::simple(item);
        s.banner_base_color = base_color;
        s.banner_patterns_len = patterns.len().min(usize::from(u8::MAX)) as u8;
        s.banner_patterns = patterns;
        s
    }

    pub fn with_container(item: VanillaItemId, contents: Vec<ContainerSlotData>) -> Self {
        let mut s = Self::simple(item);
        s.container_contents = contents;
        s
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftingGrid {
    pub width: usize,
    pub height: usize,
    pub slots: [Option<CraftingSlotItem>; 9],
}

impl CraftingGrid {
    pub fn new_2x2(slots: [Option<CraftingSlotItem>; 4]) -> Self {
        let [s0, s1, s2, s3] = slots;
        Self {
            width: 2,
            height: 2,
            slots: [s0, s1, s2, s3, None, None, None, None, None],
        }
    }

    pub const fn new_3x3(slots: [Option<CraftingSlotItem>; 9]) -> Self {
        Self {
            width: 3,
            height: 3,
            slots,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftingOutput {
    /// Source slot for component inheritance when crafting a derived stack.
    pub copy_from: Option<usize>,
    pub recipe_name: &'static str,
    pub recipe_type: RecipeType,
    pub item: VanillaItemId,
    pub count: u8,
    pub damage: u16,
    pub potion: Option<PotionId>,
    pub dyed_color: Option<u32>,
    pub stew_effect: Option<(EffectId, u16)>,
    pub book_generation: u8,
    pub map_scale: u8,
    pub firework_flight: u8,
    pub firework_explosions: u8,
    pub shield_banner_color: Option<u8>,
    pub remainders: [Option<VanillaItemId>; 9],
    pub dynamic_data: DynamicCraftingData,
}

impl CraftingOutput {
    fn base(
        recipe_name: &'static str,
        recipe_type: RecipeType,
        item: VanillaItemId,
        count: u8,
    ) -> Self {
        Self {
            copy_from: None,
            recipe_name,
            recipe_type,
            item,
            count,
            damage: 0,
            potion: None,
            dyed_color: None,
            stew_effect: None,
            book_generation: 0,
            map_scale: 0,
            firework_flight: 0,
            firework_explosions: 0,
            shield_banner_color: None,
            remainders: [None; 9],
            dynamic_data: DynamicCraftingData::default(),
        }
    }

    #[inline]
    pub const fn special_data(&self) -> &DynamicCraftingData {
        &self.dynamic_data
    }
}

/// Returns the crafting container remainder item (e.g., `bucket` for `milk_bucket`), if any.
pub fn crafting_remainder(item: VanillaItemId) -> Option<VanillaItemId> {
    let name = items::item_name(item)?;
    match name {
        "water_bucket"
        | "lava_bucket"
        | "milk_bucket"
        | "powder_snow_bucket"
        | "axolotl_bucket"
        | "cod_bucket"
        | "pufferfish_bucket"
        | "salmon_bucket"
        | "tadpole_bucket"
        | "tropical_fish_bucket" => items::item_from_name("bucket"),
        "honey_bottle" | "dragon_breath" => items::item_from_name("glass_bottle"),
        _ => None,
    }
}

fn default_remainders(grid: &CraftingGrid) -> [Option<VanillaItemId>; 9] {
    let mut rem = [None; 9];
    let limit = (grid.width * grid.height).min(9);
    for (idx, slot) in grid.slots[..limit].iter().enumerate() {
        if let Some(s) = slot {
            rem[idx] = crafting_remainder(s.item);
        }
    }
    rem
}

fn dye_rgb(item: VanillaItemId) -> Option<[u8; 3]> {
    let name = items::item_name(item)?;
    Some(match name {
        "white_dye" => [249, 255, 254],
        "orange_dye" => [249, 128, 29],
        "magenta_dye" => [199, 78, 189],
        "light_blue_dye" => [58, 179, 218],
        "yellow_dye" => [254, 216, 61],
        "lime_dye" => [128, 199, 31],
        "pink_dye" => [243, 139, 170],
        "gray_dye" => [71, 79, 82],
        "light_gray_dye" => [157, 157, 151],
        "cyan_dye" => [22, 156, 156],
        "purple_dye" => [137, 50, 184],
        "blue_dye" => [60, 68, 170],
        "brown_dye" => [131, 84, 50],
        "green_dye" => [94, 124, 22],
        "red_dye" => [176, 46, 38],
        "black_dye" => [29, 29, 33],
        _ => return None,
    })
}

/// Returns the MC 26.3 `DyeColor.getFireworkColor()` packed RGB value for a dye item.
pub fn dye_firework_color(item: VanillaItemId) -> Option<u32> {
    let name = items::item_name(item)?;
    Some(match name {
        "white_dye" => 0xF0_F0_F0,
        "orange_dye" => 0xEB_88_44,
        "magenta_dye" => 0xC3_54_CD,
        "light_blue_dye" => 0x66_89_D3,
        "yellow_dye" => 0xDE_CF_2A,
        "lime_dye" => 0x41_CD_34,
        "pink_dye" => 0xD8_81_98,
        "gray_dye" => 0x43_43_43,
        "light_gray_dye" => 0xAB_AB_AB,
        "cyan_dye" => 0x28_76_97,
        "purple_dye" => 0x7B_2F_BE,
        "blue_dye" => 0x25_31_92,
        "brown_dye" => 0x51_30_1A,
        "green_dye" => 0x3B_51_1A,
        "red_dye" => 0xB3_31_2C,
        "black_dye" => 0x1E_1B_1B,
        _ => return None,
    })
}

/// Returns the MC 26.3 `DyeColor` ID (`0..=15`) for a banner item.
pub fn banner_dye_color(item: VanillaItemId) -> Option<u8> {
    let name = items::item_name(item)?;
    Some(match name {
        "white_banner" => 0,
        "orange_banner" => 1,
        "magenta_banner" => 2,
        "light_blue_banner" => 3,
        "yellow_banner" => 4,
        "lime_banner" => 5,
        "pink_banner" => 6,
        "gray_banner" => 7,
        "light_gray_banner" => 8,
        "cyan_banner" => 9,
        "purple_banner" => 10,
        "blue_banner" => 11,
        "brown_banner" => 12,
        "green_banner" => 13,
        "red_banner" => 14,
        "black_banner" => 15,
        _ => return None,
    })
}

fn mix_dye_colors(base: Option<u32>, dyes: &[[u8; 3]]) -> u32 {
    let mut total_r = 0_u32;
    let mut total_g = 0_u32;
    let mut total_b = 0_u32;
    let mut max_sum = 0_u32;
    let mut count = 0_u32;
    if let Some(rgb) = base {
        let r = (rgb >> 16) & 0xFF;
        let g = (rgb >> 8) & 0xFF;
        let b = rgb & 0xFF;
        let max_c = r.max(g).max(b);
        total_r += r;
        total_g += g;
        total_b += b;
        max_sum += max_c;
        count += 1;
    }
    for &[r, g, b] in dyes {
        let r = u32::from(r);
        let g = u32::from(g);
        let b = u32::from(b);
        total_r += r;
        total_g += g;
        total_b += b;
        max_sum += r.max(g).max(b);
        count += 1;
    }
    if count == 0 {
        return 0xA06540;
    }
    let avg_r = total_r / count;
    let avg_g = total_g / count;
    let avg_b = total_b / count;
    let avg_max = (max_sum as f32) / (count as f32);
    let max_of_avg = avg_r.max(avg_g).max(avg_b).max(1) as f32;
    let r_out = ((avg_r as f32) * avg_max / max_of_avg) as u32;
    let g_out = ((avg_g as f32) * avg_max / max_of_avg) as u32;
    let b_out = ((avg_b as f32) * avg_max / max_of_avg) as u32;
    ((r_out.min(255)) << 16) | ((g_out.min(255)) << 8) | b_out.min(255)
}

fn match_shaped(grid: &CraftingGrid) -> Option<CraftingOutput> {
    if !matches!((grid.width, grid.height), (2, 2) | (3, 3)) {
        return None;
    }
    let limit = grid.width * grid.height;
    let mut min_x = grid.width;
    let mut max_x = 0_usize;
    let mut min_y = grid.height;
    let mut max_y = 0_usize;
    let mut any = false;
    for (idx, cell) in grid.slots[..limit].iter().enumerate() {
        if cell.is_some() {
            let x = idx % grid.width;
            let y = idx / grid.width;
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            any = true;
        }
    }
    if !any {
        return None;
    }
    let bw = max_x - min_x + 1;
    let bh = max_y - min_y + 1;

    for recipe in &SHAPED_RECIPES {
        if usize::from(recipe.width) != bw || usize::from(recipe.height) != bh {
            continue;
        }
        for mirrored in [false, true] {
            let mut matched = true;
            'grid_check: for y in 0..bh {
                for x in 0..bw {
                    let pat_x = if mirrored { bw - 1 - x } else { x };
                    let expected = recipe.pattern[y * 3 + pat_x];
                    let actual = grid.slots[(min_y + y) * grid.width + (min_x + x)]
                        .as_ref()
                        .map(|s| s.item);
                    let ok = match actual {
                        None => expected.is_empty(),
                        Some(item) => expected.matches(item),
                    };
                    if !ok {
                        matched = false;
                        break 'grid_check;
                    }
                }
            }
            if matched {
                let mut out = CraftingOutput::base(
                    recipe.name,
                    RecipeType::CraftingShaped,
                    VanillaItemId(u32::from(recipe.result_item)),
                    recipe.result_count,
                );
                out.remainders = default_remainders(grid);
                return Some(out);
            }
        }
    }
    None
}

fn match_shapeless_list(items: &[VanillaItemId], expected: &[IngredientRef]) -> bool {
    if items.len() != expected.len() {
        return false;
    }
    let mut used = [false; 9];
    fn backtrack(
        pos: usize,
        items: &[VanillaItemId],
        expected: &[IngredientRef],
        used: &mut [bool; 9],
    ) -> bool {
        if pos == expected.len() {
            return true;
        }
        for (i, &item) in items.iter().enumerate() {
            if !used[i] && expected[pos].matches(item) {
                used[i] = true;
                if backtrack(pos + 1, items, expected, used) {
                    return true;
                }
                used[i] = false;
            }
        }
        false
    }
    backtrack(0, items, expected, &mut used)
}

fn match_shapeless(grid: &CraftingGrid) -> Option<CraftingOutput> {
    let limit = (grid.width * grid.height).min(9);
    let mut items_buf = [VanillaItemId::AIR; 9];
    let mut count = 0_usize;
    for s in grid.slots[..limit].iter().flatten() {
        items_buf[count] = s.item;
        count += 1;
    }
    if count == 0 {
        return None;
    }
    let present = &items_buf[..count];
    for recipe in &SHAPELESS_RECIPES {
        if usize::from(recipe.ing_len) != count {
            continue;
        }
        let start = usize::from(recipe.ing_start);
        let expected = &SHAPELESS_INGREDIENTS[start..start + count];
        if match_shapeless_list(present, expected) {
            let mut out = CraftingOutput::base(
                recipe.name,
                RecipeType::CraftingShapeless,
                VanillaItemId(u32::from(recipe.result_item)),
                recipe.result_count,
            );
            out.stew_effect = recipe.stew_effect.map(|(eid, dur)| (EffectId(eid), dur));
            if let Some(eff) = out.stew_effect {
                out.dynamic_data.stew_effects.push(eff);
            }
            out.remainders = default_remainders(grid);
            return Some(out);
        }
    }
    None
}

fn match_transmute_dye_special(grid: &CraftingGrid) -> Option<CraftingOutput> {
    let limit = (grid.width * grid.height).min(9);
    let empty_slot = CraftingSlotItem::simple(VanillaItemId::AIR);
    let mut occupied: [(usize, &CraftingSlotItem); 9] = [(0, &empty_slot); 9];
    let mut n = 0_usize;
    for (idx, cell) in grid.slots[..limit].iter().enumerate() {
        if let Some(s) = cell {
            occupied[n] = (idx, s);
            n += 1;
        }
    }
    if n == 0 {
        return None;
    }
    let occ = &occupied[..n];

    // 1. crafting_transmute (1 input + 1..=8 material)
    for recipe in &TRANSMUTE_RECIPES {
        if n < 2 {
            continue;
        }
        for (inp_i, &(_, inp_slot)) in occ.iter().enumerate() {
            if !recipe.input.matches(inp_slot.item) {
                continue;
            }
            let mat_count = n - 1;
            if mat_count < usize::from(recipe.min_material)
                || mat_count > usize::from(recipe.max_material)
            {
                continue;
            }
            let all_mat = occ
                .iter()
                .enumerate()
                .all(|(i, &(_, s))| i == inp_i || recipe.material.matches(s.item));
            if all_mat {
                let res_item = recipe
                    .result_item
                    .map_or(inp_slot.item, |id| VanillaItemId(u32::from(id)));
                let res_count = if recipe.add_material_count {
                    (1 + mat_count) as u8
                } else {
                    1
                };
                if res_count == 1 && res_item == inp_slot.item {
                    continue;
                }
                let mut out = CraftingOutput::base(
                    recipe.name,
                    RecipeType::CraftingTransmute,
                    res_item,
                    res_count,
                );
                out.copy_from = Some(occ[inp_i].0);
                out.damage = inp_slot.damage;
                out.potion = inp_slot.potion;
                out.dyed_color = inp_slot.dyed_color;
                out.map_scale = inp_slot.map_scale;
                out.dynamic_data.max_damage = inp_slot.max_damage;
                out.dynamic_data.enchantments = inp_slot.enchantments.clone();
                out.dynamic_data.map_id = inp_slot.map_id;
                out.dynamic_data.container_contents = inp_slot.container_contents.clone();
                out.dynamic_data.firework_explosion = inp_slot.firework_explosion.clone();
                out.dynamic_data.banner_patterns = inp_slot.banner_patterns.clone();
                out.dynamic_data.base_color = inp_slot.banner_base_color;
                out.remainders = default_remainders(grid);
                return Some(out);
            }
        }
    }

    // 2. crafting_dye (leather armor / wolf armor + 1..=8 dyes)
    if n >= 2 {
        for recipe in &DYE_RECIPES {
            for (tgt_i, &(_, tgt_slot)) in occ.iter().enumerate() {
                if !recipe.target.matches(tgt_slot.item) {
                    continue;
                }
                let mut dyes_buf = [[0_u8; 3]; 8];
                let mut d_len = 0_usize;
                let mut valid = true;
                for (i, &(_, s)) in occ.iter().enumerate() {
                    if i == tgt_i {
                        continue;
                    }
                    if recipe.dye.matches(s.item)
                        && let Some(rgb) = dye_rgb(s.item)
                    {
                        dyes_buf[d_len] = rgb;
                        d_len += 1;
                    } else {
                        valid = false;
                        break;
                    }
                }
                if valid && d_len > 0 {
                    let mut out = CraftingOutput::base(
                        recipe.name,
                        RecipeType::CraftingDye,
                        VanillaItemId(u32::from(recipe.result_item)),
                        1,
                    );
                    out.copy_from = Some(occ[tgt_i].0);
                    out.damage = tgt_slot.damage;
                    out.dyed_color = Some(mix_dye_colors(tgt_slot.dyed_color, &dyes_buf[..d_len]));
                    out.dynamic_data.max_damage = tgt_slot.max_damage;
                    out.dynamic_data.enchantments = tgt_slot.enchantments.clone();
                    return Some(out);
                }
            }
        }
    }

    // 3. crafting_imbue (tipped_arrow: 3x3 with lingering_potion in center + 8 arrows)
    if grid.width == 3
        && grid.height == 3
        && n == 9
        && let (Some(lingering), Some(arrow), Some(tipped)) = (
            items::item_from_name("lingering_potion"),
            items::item_from_name("arrow"),
            items::item_from_name("tipped_arrow"),
        )
        && grid.slots[4].as_ref().is_some_and(|s| s.item == lingering)
        && grid
            .slots
            .iter()
            .enumerate()
            .all(|(i, s)| i == 4 || s.as_ref().is_some_and(|x| x.item == arrow))
    {
        let mut out = CraftingOutput::base("tipped_arrow", RecipeType::CraftingImbue, tipped, 8);
        out.copy_from = Some(4);
        out.potion = grid.slots[4].as_ref().and_then(|s| s.potion);
        return Some(out);
    }

    // 4. crafting_decorated_pot (3x3 cross at slots 1, 3, 5, 7)
    if grid.width == 3
        && grid.height == 3
        && n == 4
        && let Some(pot) = items::item_from_name("decorated_pot")
        && let (Some(back), Some(left), Some(right), Some(front)) = (
            grid.slots[1].as_ref(),
            grid.slots[3].as_ref(),
            grid.slots[5].as_ref(),
            grid.slots[7].as_ref(),
        )
    {
        let cross_ok = [back.item, left.item, right.item, front.item]
            .into_iter()
            .all(|item| item_in_tag(item, "decorated_pot_ingredients"));
        if cross_ok {
            let mut out =
                CraftingOutput::base("decorated_pot", RecipeType::CraftingDecoratedPot, pot, 1);
            out.dynamic_data.pot_decorations = Some(PotDecorationsData {
                back: back.item,
                left: left.item,
                right: right.item,
                front: front.item,
            });
            return Some(out);
        }
    }

    // 5. Special recipes
    // 5a. Repair item (2 matching damageable items)
    if n == 2 && occ[0].1.item == occ[1].1.item && occ[0].1.count == 1 && occ[1].1.count == 1 {
        let max0 = occ[0]
            .1
            .max_damage
            .unwrap_or_else(|| items::max_damage(occ[0].1.item));
        let max1 = occ[1]
            .1
            .max_damage
            .unwrap_or_else(|| items::max_damage(occ[1].1.item));
        let max_dmg = max0.max(max1);
        if max_dmg > 0 {
            let rem0 = max0.saturating_sub(occ[0].1.damage);
            let rem1 = max1.saturating_sub(occ[1].1.damage);
            // Five percent without overflowing custom u16 durability values.
            let bonus = max_dmg / 20;
            let new_rem = rem0.saturating_add(rem1).saturating_add(bonus).min(max_dmg);
            let mut out = CraftingOutput::base(
                "repair_item",
                RecipeType::SpecialRepairItem,
                occ[0].1.item,
                1,
            );
            out.damage = max_dmg.saturating_sub(new_rem);
            if occ[0].1.max_damage.is_some() || occ[1].1.max_damage.is_some() {
                out.dynamic_data.max_damage = Some(max_dmg);
            }
            let mut curses: BTreeMap<u8, u8> = BTreeMap::new();
            for &(eid, lvl) in occ[0]
                .1
                .enchantments
                .iter()
                .chain(occ[1].1.enchantments.iter())
            {
                if EnchantmentId(eid).meta().is_some_and(|m| m.is_curse) {
                    curses
                        .entry(eid)
                        .and_modify(|cur| *cur = (*cur).max(lvl))
                        .or_insert(lvl);
                }
            }
            out.dynamic_data.enchantments = curses.into_iter().collect();
            return Some(out);
        }
    }

    // 5b. Shield decoration (undecorated shield + banner)
    if n == 2
        && let Some(shield) = items::item_from_name("shield")
    {
        let (s_idx, b_idx) = if occ[0].1.item == shield {
            (0, 1)
        } else if occ[1].1.item == shield {
            (1, 0)
        } else {
            (99, 99)
        };
        if s_idx < 2
            && occ[s_idx].1.banner_base_color.is_none()
            && occ[s_idx].1.banner_patterns.is_empty()
            && occ[s_idx].1.banner_patterns_len == 0
            && items::has_tag(occ[b_idx].1.item, ItemTagFlags::BANNERS)
        {
            let base_color = occ[b_idx]
                .1
                .banner_base_color
                .or_else(|| banner_dye_color(occ[b_idx].1.item))
                .unwrap_or(0);
            let mut out = CraftingOutput::base(
                "shield_decoration",
                RecipeType::SpecialShieldDecoration,
                shield,
                1,
            );
            out.copy_from = Some(occ[s_idx].0);
            out.damage = occ[s_idx].1.damage;
            out.shield_banner_color = Some(base_color);
            out.dynamic_data.base_color = Some(base_color);
            out.dynamic_data.banner_patterns = occ[b_idx].1.banner_patterns.clone();
            out.dynamic_data.enchantments = occ[s_idx].1.enchantments.clone();
            out.dynamic_data.max_damage = occ[s_idx].1.max_damage;
            return Some(out);
        }
    }

    // 5c. Banner duplicate (1 patterned banner 1..=6 + 1 blank banner of same item/color)
    if n == 2
        && occ[0].1.item == occ[1].1.item
        && items::has_tag(occ[0].1.item, ItemTagFlags::BANNERS)
        && match (occ[0].1.banner_base_color, occ[1].1.banner_base_color) {
            (Some(c0), Some(c1)) => c0 == c1,
            _ => true,
        }
    {
        let p0 = occ[0]
            .1
            .banner_patterns_len
            .max(occ[0].1.banner_patterns.len().min(usize::from(u8::MAX)) as u8);
        let p1 = occ[1]
            .1
            .banner_patterns_len
            .max(occ[1].1.banner_patterns.len().min(usize::from(u8::MAX)) as u8);
        if p0 <= 6 && p1 <= 6 && ((p0 > 0 && p1 == 0) || (p1 > 0 && p0 == 0)) {
            let (pat_grid_idx, pat_slot) = if p0 > 0 { occ[0] } else { occ[1] };
            let mut out = CraftingOutput::base(
                "banner_duplicate",
                RecipeType::SpecialBannerDuplicate,
                occ[0].1.item,
                1,
            );
            out.copy_from = Some(pat_grid_idx);
            out.remainders[pat_grid_idx] = Some(pat_slot.item);
            out.dynamic_data.banner_patterns = pat_slot.banner_patterns.clone();
            out.dynamic_data.base_color = pat_slot
                .banner_base_color
                .or_else(|| banner_dye_color(pat_slot.item));
            return Some(out);
        }
    }

    // 5d. Book cloning (1 written_book + 1..=8 writable_book)
    if n >= 2
        && let (Some(written), Some(writable)) = (
            items::item_from_name("written_book"),
            items::item_from_name("writable_book"),
        )
    {
        let mut src_idx = None;
        let mut writable_count = 0_u8;
        let mut ok = true;
        for &(slot_idx, s) in occ {
            if s.item == written && src_idx.is_none() && s.book_generation < 2 {
                src_idx = Some((slot_idx, s.book_generation));
            } else if s.item == writable {
                writable_count += 1;
            } else {
                ok = false;
                break;
            }
        }
        if ok
            && let Some((s_slot, book_gen)) = src_idx
            && writable_count > 0
        {
            let mut out = CraftingOutput::base(
                "book_cloning",
                RecipeType::SpecialBookCloning,
                written,
                writable_count,
            );
            let next_gen = book_gen + 1;
            out.copy_from = Some(s_slot);
            out.book_generation = next_gen;
            out.dynamic_data.book_generation = Some(next_gen);
            out.remainders[s_slot] = Some(written);
            return Some(out);
        }
    }

    // 5e. Map extending (3x3 with filled_map in center + 8 paper)
    if grid.width == 3
        && grid.height == 3
        && n == 9
        && let (Some(fmap), Some(paper)) = (
            items::item_from_name("filled_map"),
            items::item_from_name("paper"),
        )
        && let Some(center) = &grid.slots[4]
        && center.item == fmap
        && center.map_scale < 4
        && grid
            .slots
            .iter()
            .enumerate()
            .all(|(i, s)| i == 4 || s.as_ref().is_some_and(|x| x.item == paper))
    {
        let mut out =
            CraftingOutput::base("map_extending", RecipeType::SpecialMapExtending, fmap, 1);
        out.copy_from = Some(4);
        out.map_scale = center.map_scale + 1;
        out.dynamic_data.map_id = center.map_id;
        out.dynamic_data.map_post_processing = Some(MapPostProcessing::Scale);
        return Some(out);
    }

    // 5f. Firework rocket (1 paper + 1..=3 gunpowder + 0..=7 firework_star)
    if let (Some(paper), Some(gunpowder), Some(star), Some(rocket)) = (
        items::item_from_name("paper"),
        items::item_from_name("gunpowder"),
        items::item_from_name("firework_star"),
        items::item_from_name("firework_rocket"),
    ) {
        let mut papers = 0_u8;
        let mut powders = 0_u8;
        let mut stars = 0_u8;
        let mut explosions = Vec::new();
        let mut ok = true;
        for &(_, s) in occ {
            if s.item == paper {
                papers += 1;
            } else if s.item == gunpowder {
                powders += 1;
            } else if s.item == star {
                stars += 1;
                if let Some(ref exp) = s.firework_explosion {
                    explosions.push(exp.clone());
                }
            } else {
                ok = false;
                break;
            }
        }
        if ok && papers == 1 && (1..=3).contains(&powders) {
            let mut out = CraftingOutput::base(
                "firework_rocket",
                RecipeType::SpecialFireworkRocket,
                rocket,
                3,
            );
            out.firework_flight = powders;
            out.firework_explosions = stars;
            out.dynamic_data.fireworks = Some(FireworksData {
                flight_duration: powders,
                explosions,
            });
            return Some(out);
        }
    }

    // 5g. Firework star & firework star fade
    if let (Some(gunpowder), Some(star)) = (
        items::item_from_name("gunpowder"),
        items::item_from_name("firework_star"),
    ) {
        // Fade: 1 firework_star + 1..=8 dyes
        let star_count = occ.iter().filter(|&&(_, s)| s.item == star).count();
        if star_count == 1
            && n >= 2
            && occ
                .iter()
                .all(|&(_, s)| s.item == star || items::has_tag(s.item, ItemTagFlags::DYES))
        {
            let mut star_slot = None;
            let mut fade_colors = Vec::new();
            for &(_, s) in occ {
                if s.item == star {
                    star_slot = Some(s);
                } else if let Some(rgb) = dye_firework_color(s.item) {
                    fade_colors.push(rgb);
                }
            }
            if !fade_colors.is_empty() {
                let base_exp = star_slot
                    .and_then(|s| s.firework_explosion.clone())
                    .unwrap_or(FireworkExplosionData {
                        shape: FireworkShape::SmallBall,
                        colors: Vec::new(),
                        fade_colors: Vec::new(),
                        has_trail: false,
                        has_twinkle: false,
                    });
                let mut out = CraftingOutput::base(
                    "firework_star_fade",
                    RecipeType::SpecialFireworkStarFade,
                    star,
                    1,
                );
                out.copy_from = occ
                    .iter()
                    .find(|(_, s)| s.item == star)
                    .map(|(idx, _)| *idx);
                out.dynamic_data.firework_explosion = Some(FireworkExplosionData {
                    shape: base_exp.shape,
                    colors: base_exp.colors,
                    fade_colors,
                    has_trail: base_exp.has_trail,
                    has_twinkle: base_exp.has_twinkle,
                });
                return Some(out);
            }
        }

        // Base star: 1 gunpowder + 1..=8 dyes + optional shape/trail/twinkle
        let gp_count = occ.iter().filter(|&&(_, s)| s.item == gunpowder).count();
        if gp_count == 1 && n >= 2 {
            let mut colors = Vec::new();
            let mut shape = FireworkShape::SmallBall;
            let mut shapes = 0_u8;
            let mut has_trail = false;
            let mut trails = 0_u8;
            let mut has_twinkle = false;
            let mut twinkles = 0_u8;
            let mut ok = true;
            for &(_, s) in occ {
                if s.item == gunpowder {
                    continue;
                }
                if items::has_tag(s.item, ItemTagFlags::DYES) {
                    if let Some(rgb) = dye_firework_color(s.item) {
                        colors.push(rgb);
                    } else {
                        ok = false;
                        break;
                    }
                } else {
                    let name = items::item_name(s.item).unwrap_or("");
                    if name == "diamond" {
                        has_trail = true;
                        trails += 1;
                    } else if name == "glowstone_dust" {
                        has_twinkle = true;
                        twinkles += 1;
                    } else if name == "fire_charge" {
                        shape = FireworkShape::LargeBall;
                        shapes += 1;
                    } else if name == "gold_nugget" {
                        shape = FireworkShape::Star;
                        shapes += 1;
                    } else if name == "feather" {
                        shape = FireworkShape::Burst;
                        shapes += 1;
                    } else if item_in_tag(s.item, "skulls") {
                        shape = FireworkShape::Creeper;
                        shapes += 1;
                    } else {
                        ok = false;
                        break;
                    }
                }
            }
            if ok && !colors.is_empty() && shapes <= 1 && trails <= 1 && twinkles <= 1 {
                let mut out =
                    CraftingOutput::base("firework_star", RecipeType::SpecialFireworkStar, star, 1);
                out.dynamic_data.firework_explosion = Some(FireworkExplosionData {
                    shape,
                    colors,
                    fade_colors: Vec::new(),
                    has_trail,
                    has_twinkle,
                });
                return Some(out);
            }
        }
    }

    None
}

/// Finds the first matching crafting grid recipe across shaped, shapeless, transmute, dye, imbue, decorated pot, and special recipes.
pub fn find_crafting_recipe(grid: &CraftingGrid) -> Option<CraftingOutput> {
    if !matches!((grid.width, grid.height), (2, 2) | (3, 3)) {
        return None;
    }
    if let Some(out) = match_shaped(grid) {
        return Some(out);
    }
    if let Some(out) = match_shapeless(grid) {
        return Some(out);
    }
    match_transmute_dye_special(grid)
}

// ---------------------------------------------------------------------------
// Cooking (Furnace / Blast Furnace / Smoker / Campfire) & Fuels
// ---------------------------------------------------------------------------

impl CookingRecipeData {
    /// Effective cooking duration in ticks (`cooking_time / 2` for Blasting/Smoking, `cooking_time` otherwise).
    #[inline]
    pub const fn effective_cooking_time(self) -> u16 {
        match self.kind {
            CookingKind::Blasting | CookingKind::Smoking => self.cooking_time / 2,
            CookingKind::Smelting | CookingKind::Campfire => self.cooking_time,
        }
    }
}

pub fn find_cooking_recipe(
    kind: CookingKind,
    input: VanillaItemId,
) -> Option<&'static CookingRecipeData> {
    COOKING_RECIPES
        .iter()
        .find(|r| r.kind == kind && r.ingredient.matches(input))
}

#[inline]
pub fn find_smelting(input: VanillaItemId) -> Option<&'static CookingRecipeData> {
    find_cooking_recipe(CookingKind::Smelting, input)
}

#[inline]
pub fn find_blasting(input: VanillaItemId) -> Option<&'static CookingRecipeData> {
    find_cooking_recipe(CookingKind::Blasting, input)
}

#[inline]
pub fn find_smoking(input: VanillaItemId) -> Option<&'static CookingRecipeData> {
    find_cooking_recipe(CookingKind::Smoking, input)
}

#[inline]
pub fn find_campfire_cooking(input: VanillaItemId) -> Option<&'static CookingRecipeData> {
    find_cooking_recipe(CookingKind::Campfire, input)
}

/// Returns furnace fuel burn time in ticks (`0` if not a valid fuel).
pub fn vanilla_fuel_burn_ticks(fuel: VanillaItemId) -> u16 {
    let Some(name) = items::item_name(fuel) else {
        return 0;
    };
    match name {
        "lava_bucket" => 20_000,
        "coal_block" => 16_000,
        "dried_kelp_block" => 4_001,
        "blaze_rod" => 2_400,
        "coal" | "charcoal" => 1_600,
        "bamboo_mosaic" | "bamboo_mosaic_slab" | "bamboo_mosaic_stairs" => 300,
        "stick" | "bamboo_button" | "bowl" => 100,
        "bamboo" | "scaffolding" => 50,
        "carpet" => 67,
        "wooden_sword" | "wooden_pickaxe" | "wooden_axe" | "wooden_shovel" | "wooden_hoe"
        | "wooden_spear" => 200,
        "bow" | "crossbow" | "fishing_rod" | "ladder" | "crafting_table" | "cartography_table"
        | "fletching_table" | "smithing_table" | "loom" | "composter" | "barrel" | "chest"
        | "trapped_chest" | "daylight_detector" | "jukebox" | "note_block" | "lectern"
        | "bookshelf" | "chiseled_bookshelf" | "mangrove_roots" => 300,
        _ => {
            if items::has_tag(fuel, ItemTagFlags::LOGS_THAT_BURN)
                || items::has_tag(fuel, ItemTagFlags::PLANKS)
                || items::has_tag(fuel, ItemTagFlags::FENCES)
                || items::has_tag(fuel, ItemTagFlags::SIGNS)
                || items::has_tag(fuel, ItemTagFlags::BOATS)
                || items::has_tag(fuel, ItemTagFlags::CHEST_BOATS)
            {
                if items::has_tag(fuel, ItemTagFlags::SIGNS)
                    || items::has_tag(fuel, ItemTagFlags::DOORS)
                {
                    200
                } else if items::has_tag(fuel, ItemTagFlags::BOATS)
                    || items::has_tag(fuel, ItemTagFlags::CHEST_BOATS)
                {
                    1_200
                } else {
                    300
                }
            } else if items::has_tag(fuel, ItemTagFlags::WOOL)
                || items::has_tag(fuel, ItemTagFlags::SAPLINGS)
            {
                100
            } else if item_in_tag(fuel, "wooden_slabs") {
                150
            } else if item_in_tag(fuel, "wooden_stairs")
                || item_in_tag(fuel, "wooden_fences")
                || item_in_tag(fuel, "fence_gates")
                || item_in_tag(fuel, "wooden_pressure_plates")
                || item_in_tag(fuel, "wooden_trapdoors")
                || items::has_tag(fuel, ItemTagFlags::BANNERS)
            {
                300
            } else if items::has_tag(fuel, ItemTagFlags::BUTTONS) && name.contains("wooden") {
                100
            } else {
                0
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Stonecutting
// ---------------------------------------------------------------------------

pub fn stonecutter_options(input: VanillaItemId) -> Vec<(usize, &'static StonecuttingRecipeData)> {
    STONECUTTING_RECIPES
        .iter()
        .enumerate()
        .filter(|(_, r)| r.ingredient.matches(input))
        .collect()
}

pub fn stonecutter_craft(input: VanillaItemId, recipe_index: usize) -> Option<(VanillaItemId, u8)> {
    let r = STONECUTTING_RECIPES.get(recipe_index)?;
    if r.ingredient.matches(input) {
        Some((VanillaItemId(u32::from(r.result_item)), r.result_count))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Smithing (Upgrade Transform & Armor Trim)
// ---------------------------------------------------------------------------

pub fn smithing_slot_accepts(slot: usize, item: VanillaItemId) -> bool {
    SMITHING_TRANSFORM_RECIPES.iter().any(|r| {
        [r.template, r.base, r.addition]
            .get(slot)
            .is_some_and(|i| i.matches(item))
    }) || SMITHING_TRIM_RECIPES.iter().any(|r| {
        [r.template, r.base, r.addition]
            .get(slot)
            .is_some_and(|i| i.matches(item))
    })
}

pub fn find_smithing_transform(
    template: VanillaItemId,
    base: VanillaItemId,
    addition: VanillaItemId,
) -> Option<&'static SmithingTransformData> {
    SMITHING_TRANSFORM_RECIPES.iter().find(|r| {
        r.template.matches(template) && r.base.matches(base) && r.addition.matches(addition)
    })
}

pub fn find_smithing_trim(
    template: VanillaItemId,
    base: VanillaItemId,
    addition: VanillaItemId,
) -> Option<&'static SmithingTrimData> {
    SMITHING_TRIM_RECIPES.iter().find(|r| {
        r.template.matches(template) && r.base.matches(base) && r.addition.matches(addition)
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmithingOutput {
    pub result_item: VanillaItemId,
    pub trim_pattern: Option<&'static str>,
    pub trim_material: Option<&'static str>,
}

pub fn smithing_craft(
    template: VanillaItemId,
    base: VanillaItemId,
    addition: VanillaItemId,
) -> Option<SmithingOutput> {
    if let Some(tr) = find_smithing_transform(template, base, addition) {
        return Some(SmithingOutput {
            result_item: VanillaItemId(u32::from(tr.result_item)),
            trim_pattern: None,
            trim_material: None,
        });
    }
    if let Some(trim) = find_smithing_trim(template, base, addition) {
        let mat_name = match items::item_name(addition)? {
            "amethyst_shard" => "amethyst",
            "lapis_lazuli" => "lapis",
            "resin_brick" => "resin",
            n => n.strip_suffix("_ingot").unwrap_or(n),
        };
        return Some(SmithingOutput {
            result_item: base,
            trim_pattern: Some(trim.pattern),
            trim_material: Some(mat_name),
        });
    }
    None
}

// ---------------------------------------------------------------------------
// Brewing Stand (3 Bottle Slots, Fuel, 400-tick Timer, 279 Brewing Recipes)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrewingBottle {
    pub item: VanillaItemId,
    pub potion: PotionId,
}

pub fn find_brewing_recipe(
    input_item: VanillaItemId,
    input_potion: PotionId,
    reagent: VanillaItemId,
) -> Option<&'static BrewingRecipeData> {
    BREWING_RECIPES.iter().find(|r| {
        u32::from(r.input_item) == input_item.0
            && r.input_potion == input_potion.0
            && u32::from(r.reagent) == reagent.0
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BrewingStandState {
    pub bottles: [Option<BrewingBottle>; 3],
    pub reagent: Option<VanillaItemId>,
    pub fuel_points: u8,
    pub brew_time: u16,
    pub last_reagent: Option<VanillaItemId>,
}

impl BrewingStandState {
    pub const fn new() -> Self {
        Self {
            bottles: [None; 3],
            reagent: None,
            fuel_points: 0,
            brew_time: 0,
            last_reagent: None,
        }
    }

    pub fn add_blaze_powder(&mut self) -> bool {
        if self.fuel_points > 0 {
            return false;
        }
        self.fuel_points = BLAZE_POWDER_FUEL_POINTS;
        true
    }

    pub fn is_brewable(&self) -> bool {
        let Some(reagent) = self.reagent else {
            return false;
        };
        self.bottles
            .iter()
            .flatten()
            .any(|b| find_brewing_recipe(b.item, b.potion, reagent).is_some())
    }

    /// Advances the brewing stand by 1 server tick. Returns `true` if brewing completed this tick.
    pub fn tick(&mut self) -> bool {
        let brewable = self.is_brewable();
        if self.brew_time == 0 {
            if brewable && self.fuel_points > 0 {
                self.fuel_points -= 1;
                self.brew_time = BREWING_DURATION_TICKS;
                self.last_reagent = self.reagent;
            } else {
                return false;
            }
        } else if !brewable || self.reagent != self.last_reagent {
            self.brew_time = 0;
            self.last_reagent = None;
            return false;
        }

        self.brew_time -= 1;
        if self.brew_time == 0 {
            if let Some(reagent) = self.reagent {
                for slot in &mut self.bottles {
                    if let Some(b) = slot
                        && let Some(r) = find_brewing_recipe(b.item, b.potion, reagent)
                    {
                        *b = BrewingBottle {
                            item: VanillaItemId(u32::from(r.output_item)),
                            potion: PotionId(r.output_potion),
                        };
                    }
                }
                self.reagent = None;
            }
            self.last_reagent = None;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipe_counts_and_crafting_grid_mirroring_work() -> Result<(), String> {
        assert_eq!(RECIPE_INDEX.len(), 2042);
        assert_eq!(ITEM_TAGS.len(), 236);

        let oak_log = items::item_from_name("oak_log").ok_or("oak_log")?;
        let oak_planks = items::item_from_name("oak_planks").ok_or("oak_planks")?;
        let stick = items::item_from_name("stick").ok_or("stick")?;
        let iron_ingot = items::item_from_name("iron_ingot").ok_or("iron_ingot")?;
        let iron_axe = items::item_from_name("iron_axe").ok_or("iron_axe")?;

        // 1x1 oak_log -> 4 oak_planks in 2x2 grid
        let g1 = CraftingGrid::new_2x2([Some(CraftingSlotItem::simple(oak_log)), None, None, None]);
        let r1 = find_crafting_recipe(&g1).ok_or("oak_planks recipe")?;
        assert_eq!(r1.item, oak_planks);
        assert_eq!(r1.count, 4);

        // Mirrored iron axe in 3x3 grid (head on right side instead of left)
        let g_axe = CraftingGrid::new_3x3([
            None,
            Some(CraftingSlotItem::simple(iron_ingot)),
            Some(CraftingSlotItem::simple(iron_ingot)),
            None,
            Some(CraftingSlotItem::simple(stick)),
            Some(CraftingSlotItem::simple(iron_ingot)),
            None,
            Some(CraftingSlotItem::simple(stick)),
            None,
        ]);
        let r_axe = find_crafting_recipe(&g_axe).ok_or("mirrored iron_axe")?;
        assert_eq!(r_axe.item, iron_axe);
        assert_eq!(r_axe.count, 1);
        Ok(())
    }

    #[test]
    fn smelting_stonecutting_smithing_brewing_and_specials_work() -> Result<(), String> {
        let raw_iron = items::item_from_name("raw_iron").ok_or("raw_iron")?;
        let iron_ingot = items::item_from_name("iron_ingot").ok_or("iron_ingot")?;
        let blast = find_blasting(raw_iron).ok_or("blasting raw_iron")?;
        assert_eq!(blast.result_item as u32, iron_ingot.0);
        assert_eq!(blast.cooking_time, 200);
        assert_eq!(blast.effective_cooking_time(), 100);

        let stone = items::item_from_name("stone").ok_or("stone")?;
        let stone_opts = stonecutter_options(stone);
        assert!(!stone_opts.is_empty());

        let upg = items::item_from_name("netherite_upgrade_smithing_template").ok_or("tmpl")?;
        let d_pick = items::item_from_name("diamond_pickaxe").ok_or("diamond_pickaxe")?;
        let n_ingot = items::item_from_name("netherite_ingot").ok_or("netherite_ingot")?;
        let n_pick = items::item_from_name("netherite_pickaxe").ok_or("netherite_pickaxe")?;
        let sm = smithing_craft(upg, d_pick, n_ingot).ok_or("smithing upgrade")?;
        assert_eq!(sm.result_item, n_pick);

        // Brewing: water -> awkward (nether_wart) -> strength (blaze_powder)
        let potion = items::item_from_name("potion").ok_or("potion")?;
        let nether_wart = items::item_from_name("nether_wart").ok_or("nether_wart")?;
        let blaze_powder = items::item_from_name("blaze_powder").ok_or("blaze_powder")?;
        let mut stand = BrewingStandState::new();
        stand.add_blaze_powder();
        stand.bottles[0] = Some(BrewingBottle {
            item: potion,
            potion: PotionId::WATER,
        });
        stand.reagent = Some(nether_wart);
        for _ in 0..BREWING_DURATION_TICKS {
            stand.tick();
        }
        assert_eq!(stand.bottles[0].map(|b| b.potion), Some(PotionId::AWKWARD));

        stand.reagent = Some(blaze_powder);
        for _ in 0..BREWING_DURATION_TICKS {
            stand.tick();
        }
        assert_eq!(stand.bottles[0].map(|b| b.potion), Some(PotionId::STRENGTH));

        // Tipped arrow imbue
        let lingering = items::item_from_name("lingering_potion").ok_or("lingering_potion")?;
        let arrow = items::item_from_name("arrow").ok_or("arrow")?;
        let tipped = items::item_from_name("tipped_arrow").ok_or("tipped_arrow")?;
        let g_tip = CraftingGrid::new_3x3([
            Some(CraftingSlotItem::simple(arrow)),
            Some(CraftingSlotItem::simple(arrow)),
            Some(CraftingSlotItem::simple(arrow)),
            Some(CraftingSlotItem::simple(arrow)),
            Some(CraftingSlotItem::with_potion(lingering, PotionId::HEALING)),
            Some(CraftingSlotItem::simple(arrow)),
            Some(CraftingSlotItem::simple(arrow)),
            Some(CraftingSlotItem::simple(arrow)),
            Some(CraftingSlotItem::simple(arrow)),
        ]);
        let r_tip = find_crafting_recipe(&g_tip).ok_or("tipped arrow")?;
        assert_eq!(r_tip.item, tipped);
        assert_eq!(r_tip.count, 8);
        assert_eq!(r_tip.potion, Some(PotionId::HEALING));
        Ok(())
    }

    #[test]
    fn firework_star_fade_and_rocket_components() -> Result<(), String> {
        let gunpowder = items::item_from_name("gunpowder").ok_or("gunpowder")?;
        let paper = items::item_from_name("paper").ok_or("paper")?;
        let diamond = items::item_from_name("diamond").ok_or("diamond")?;
        let glowstone = items::item_from_name("glowstone_dust").ok_or("glowstone_dust")?;
        let fire_charge = items::item_from_name("fire_charge").ok_or("fire_charge")?;
        let gold_nugget = items::item_from_name("gold_nugget").ok_or("gold_nugget")?;
        let feather = items::item_from_name("feather").ok_or("feather")?;
        let skull = items::item_from_name("skeleton_skull").ok_or("skeleton_skull")?;
        let red_dye = items::item_from_name("red_dye").ok_or("red_dye")?;
        let blue_dye = items::item_from_name("blue_dye").ok_or("blue_dye")?;
        let white_dye = items::item_from_name("white_dye").ok_or("white_dye")?;
        let star = items::item_from_name("firework_star").ok_or("firework_star")?;
        let rocket = items::item_from_name("firework_rocket").ok_or("firework_rocket")?;

        // Star with LargeBall (fire_charge), trail, twinkle, red + blue dyes
        let g_star = CraftingGrid::new_3x3([
            Some(CraftingSlotItem::simple(gunpowder)),
            Some(CraftingSlotItem::simple(red_dye)),
            Some(CraftingSlotItem::simple(blue_dye)),
            Some(CraftingSlotItem::simple(fire_charge)),
            Some(CraftingSlotItem::simple(diamond)),
            Some(CraftingSlotItem::simple(glowstone)),
            None,
            None,
            None,
        ]);
        let star_out = find_crafting_recipe(&g_star).ok_or("firework_star")?;
        assert_eq!(star_out.item, star);
        assert_eq!(star_out.count, 1);
        let exp = star_out
            .dynamic_data
            .firework_explosion
            .as_ref()
            .ok_or("missing firework_explosion")?;
        assert_eq!(exp.shape, FireworkShape::LargeBall);
        assert_eq!(exp.colors, vec![0xB3_31_2C, 0x25_31_92]);
        assert!(exp.has_trail);
        assert!(exp.has_twinkle);
        assert!(exp.fade_colors.is_empty());

        // Other shape modifiers: gold_nugget -> Star, feather -> Burst, skull -> Creeper
        for (item, expected_shape) in [
            (gold_nugget, FireworkShape::Star),
            (feather, FireworkShape::Burst),
            (skull, FireworkShape::Creeper),
        ] {
            let g = CraftingGrid::new_2x2([
                Some(CraftingSlotItem::simple(gunpowder)),
                Some(CraftingSlotItem::simple(white_dye)),
                Some(CraftingSlotItem::simple(item)),
                None,
            ]);
            let o = find_crafting_recipe(&g).ok_or("shape star")?;
            assert_eq!(
                o.dynamic_data.firework_explosion.as_ref().map(|e| e.shape),
                Some(expected_shape)
            );
        }

        // Fade recipe preserves original explosion and sets fade_colors
        let g_fade = CraftingGrid::new_2x2([
            Some(CraftingSlotItem::with_firework_explosion(star, exp.clone())),
            Some(CraftingSlotItem::simple(white_dye)),
            None,
            None,
        ]);
        let fade_out = find_crafting_recipe(&g_fade).ok_or("firework_star_fade")?;
        let fade_exp = fade_out
            .dynamic_data
            .firework_explosion
            .as_ref()
            .ok_or("missing fade explosion")?;
        assert_eq!(fade_exp.shape, FireworkShape::LargeBall);
        assert_eq!(fade_exp.colors, vec![0xB3_31_2C, 0x25_31_92]);
        assert_eq!(fade_exp.fade_colors, vec![0xF0_F0_F0]);
        assert!(fade_exp.has_trail);
        assert!(fade_exp.has_twinkle);

        // Firework rocket with flight=3 + 2 stars -> yields 3 rockets with explosions copied
        let g_rocket = CraftingGrid::new_3x3([
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(gunpowder)),
            Some(CraftingSlotItem::simple(gunpowder)),
            Some(CraftingSlotItem::simple(gunpowder)),
            Some(CraftingSlotItem::with_firework_explosion(star, exp.clone())),
            Some(CraftingSlotItem::with_firework_explosion(
                star,
                fade_exp.clone(),
            )),
            None,
            None,
            None,
        ]);
        let r_out = find_crafting_recipe(&g_rocket).ok_or("firework_rocket")?;
        assert_eq!(r_out.item, rocket);
        assert_eq!(r_out.count, 3);
        assert_eq!(r_out.firework_flight, 3);
        assert_eq!(r_out.firework_explosions, 2);
        let fw = r_out
            .dynamic_data
            .fireworks
            .as_ref()
            .ok_or("missing fireworks")?;
        assert_eq!(fw.flight_duration, 3);
        assert_eq!(fw.explosions.len(), 2);

        // Reject 4 gunpowder
        let g_bad = CraftingGrid::new_3x3([
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(gunpowder)),
            Some(CraftingSlotItem::simple(gunpowder)),
            Some(CraftingSlotItem::simple(gunpowder)),
            Some(CraftingSlotItem::simple(gunpowder)),
            None,
            None,
            None,
            None,
        ]);
        assert!(find_crafting_recipe(&g_bad).is_none());
        Ok(())
    }

    #[test]
    fn decorated_pot_shield_banner_and_repair_recipes() -> Result<(), String> {
        let brick = items::item_from_name("brick").ok_or("brick")?;
        let sherd_a = items::item_from_name("angler_pottery_sherd").ok_or("angler")?;
        let sherd_b = items::item_from_name("blade_pottery_sherd").ok_or("blade")?;
        let sherd_c = items::item_from_name("skull_pottery_sherd").ok_or("skull")?;
        let pot = items::item_from_name("decorated_pot").ok_or("decorated_pot")?;

        let g_pot = CraftingGrid::new_3x3([
            None,
            Some(CraftingSlotItem::simple(sherd_a)),
            None,
            Some(CraftingSlotItem::simple(sherd_b)),
            None,
            Some(CraftingSlotItem::simple(brick)),
            None,
            Some(CraftingSlotItem::simple(sherd_c)),
            None,
        ]);
        let pot_out = find_crafting_recipe(&g_pot).ok_or("decorated_pot")?;
        assert_eq!(pot_out.item, pot);
        assert_eq!(
            pot_out.dynamic_data.pot_decorations,
            Some(PotDecorationsData {
                back: sherd_a,
                left: sherd_b,
                right: brick,
                front: sherd_c,
            })
        );

        // Shield decoration preserves damage + enchantments and copies banner color + patterns
        let shield = items::item_from_name("shield").ok_or("shield")?;
        let red_banner = items::item_from_name("red_banner").ok_or("red_banner")?;
        let blue_banner = items::item_from_name("blue_banner").ok_or("blue_banner")?;
        let patterns = vec![
            BannerPatternLayer {
                pattern_id: 2,
                color: 0,
            },
            BannerPatternLayer {
                pattern_id: 5,
                color: 11,
            },
        ];
        let shield_slot =
            CraftingSlotItem::with_enchantments(shield, 40, vec![(EnchantmentId::UNBREAKING.0, 3)]);
        let banner_slot =
            CraftingSlotItem::with_banner_patterns(red_banner, Some(14), patterns.clone());
        let g_shield = CraftingGrid::new_2x2([
            Some(shield_slot.clone()),
            Some(banner_slot.clone()),
            None,
            None,
        ]);
        let sh_out = find_crafting_recipe(&g_shield).ok_or("shield_decoration")?;
        assert_eq!(sh_out.item, shield);
        assert_eq!(sh_out.damage, 40);
        assert_eq!(sh_out.shield_banner_color, Some(14));
        assert_eq!(sh_out.dynamic_data.base_color, Some(14));
        assert_eq!(sh_out.dynamic_data.banner_patterns, patterns);
        assert_eq!(
            sh_out.dynamic_data.enchantments,
            vec![(EnchantmentId::UNBREAKING.0, 3)]
        );

        // Already-decorated shield cannot be re-decorated
        let mut decorated_shield = shield_slot;
        decorated_shield.banner_base_color = Some(14);
        let g_shield_dup = CraftingGrid::new_2x2([
            Some(decorated_shield),
            Some(CraftingSlotItem::simple(blue_banner)),
            None,
            None,
        ]);
        assert!(find_crafting_recipe(&g_shield_dup).is_none());

        // Banner duplicate: matching color blank + patterned (1..=6) leaves remainder; >6 rejects
        let g_bdup = CraftingGrid::new_2x2([
            Some(banner_slot),
            Some(CraftingSlotItem::simple(red_banner)),
            None,
            None,
        ]);
        let bdup_out = find_crafting_recipe(&g_bdup).ok_or("banner_duplicate")?;
        assert_eq!(bdup_out.item, red_banner);
        assert_eq!(bdup_out.remainders[0], Some(red_banner));
        assert_eq!(bdup_out.dynamic_data.banner_patterns, patterns);

        // Reject >6 patterns
        let seven_patterns = vec![
            BannerPatternLayer {
                pattern_id: 1,
                color: 0,
            };
            7
        ];
        let g_bdup_7 = CraftingGrid::new_2x2([
            Some(CraftingSlotItem::with_banner_patterns(
                red_banner,
                Some(14),
                seven_patterns,
            )),
            Some(CraftingSlotItem::simple(red_banner)),
            None,
            None,
        ]);
        assert!(find_crafting_recipe(&g_bdup_7).is_none());

        // Reject mismatched banner colors
        let g_bdup_mismatch = CraftingGrid::new_2x2([
            Some(CraftingSlotItem::with_banner_patterns(
                red_banner,
                Some(14),
                patterns,
            )),
            Some(CraftingSlotItem::simple(blue_banner)),
            None,
            None,
        ]);
        assert!(find_crafting_recipe(&g_bdup_mismatch).is_none());

        // Repair item: 2 iron pickaxes (max_damage 250) + 5% bonus, preserves curses at max level, strips normal enchants
        let iron_pick = items::item_from_name("iron_pickaxe").ok_or("iron_pickaxe")?;
        let p0 = CraftingSlotItem::with_enchantments(
            iron_pick,
            200, // rem = 50
            vec![
                (EnchantmentId::EFFICIENCY.0, 4),
                (EnchantmentId::VANISHING_CURSE.0, 1),
            ],
        );
        let p1 = CraftingSlotItem::with_enchantments(
            iron_pick,
            190, // rem = 60
            vec![
                (EnchantmentId::BINDING_CURSE.0, 1),
                (EnchantmentId::VANISHING_CURSE.0, 2),
            ],
        );
        let g_rep = CraftingGrid::new_2x2([Some(p0), Some(p1), None, None]);
        let rep_out = find_crafting_recipe(&g_rep).ok_or("repair_item")?;
        assert_eq!(rep_out.item, iron_pick);
        // 50 + 60 + floor(250 * 5 / 100) = 50 + 60 + 12 = 122 remaining => damage = 250 - 122 = 128
        assert_eq!(rep_out.damage, 128);
        assert_eq!(
            rep_out.dynamic_data.enchantments,
            vec![
                (EnchantmentId::BINDING_CURSE.0, 1),
                (EnchantmentId::VANISHING_CURSE.0, 2),
            ]
        );
        Ok(())
    }

    #[test]
    fn book_map_stew_and_shulker_recipes() -> Result<(), String> {
        let written = items::item_from_name("written_book").ok_or("written_book")?;
        let writable = items::item_from_name("writable_book").ok_or("writable_book")?;
        let mut src_book = CraftingSlotItem::simple(written);
        src_book.book_generation = 1;
        let g_book = CraftingGrid::new_2x2([
            Some(src_book),
            Some(CraftingSlotItem::simple(writable)),
            Some(CraftingSlotItem::simple(writable)),
            None,
        ]);
        let book_out = find_crafting_recipe(&g_book).ok_or("book_cloning")?;
        assert_eq!(book_out.item, written);
        assert_eq!(book_out.count, 2);
        assert_eq!(book_out.book_generation, 2);
        assert_eq!(book_out.dynamic_data.book_generation, Some(2));
        assert_eq!(book_out.remainders[0], Some(written));

        // Reject generation >= 2
        let mut gen2_book = CraftingSlotItem::simple(written);
        gen2_book.book_generation = 2;
        let g_book_rej = CraftingGrid::new_2x2([
            Some(gen2_book),
            Some(CraftingSlotItem::simple(writable)),
            None,
            None,
        ]);
        assert!(find_crafting_recipe(&g_book_rej).is_none());

        // Map extending + scale >= 4 rejection
        let fmap = items::item_from_name("filled_map").ok_or("filled_map")?;
        let paper = items::item_from_name("paper").ok_or("paper")?;
        let empty_map = items::item_from_name("map").ok_or("map")?;
        let g_map_ext = CraftingGrid::new_3x3([
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::with_map(fmap, 42, 2)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
        ]);
        let m_ext = find_crafting_recipe(&g_map_ext).ok_or("map_extending")?;
        assert_eq!(m_ext.item, fmap);
        assert_eq!(m_ext.map_scale, 3);
        assert_eq!(m_ext.dynamic_data.map_id, Some(42));
        assert_eq!(
            m_ext.dynamic_data.map_post_processing,
            Some(MapPostProcessing::Scale)
        );

        let g_map_ext_max = CraftingGrid::new_3x3([
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::with_map(fmap, 42, 4)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
            Some(CraftingSlotItem::simple(paper)),
        ]);
        assert!(find_crafting_recipe(&g_map_ext_max).is_none());

        // Map cloning: 1 filled_map + 3 empty maps -> 4 filled_maps preserving map_id
        let g_map_clone = CraftingGrid::new_2x2([
            Some(CraftingSlotItem::with_map(fmap, 99, 1)),
            Some(CraftingSlotItem::simple(empty_map)),
            Some(CraftingSlotItem::simple(empty_map)),
            Some(CraftingSlotItem::simple(empty_map)),
        ]);
        let m_clone = find_crafting_recipe(&g_map_clone).ok_or("map_cloning")?;
        assert_eq!(m_clone.item, fmap);
        assert_eq!(m_clone.count, 4);
        assert_eq!(m_clone.map_scale, 1);
        assert_eq!(m_clone.dynamic_data.map_id, Some(99));

        // Suspicious stew with poppy -> Night Vision (15) for 100 ticks
        let bowl = items::item_from_name("bowl").ok_or("bowl")?;
        let red_m = items::item_from_name("red_mushroom").ok_or("red_mushroom")?;
        let brown_m = items::item_from_name("brown_mushroom").ok_or("brown_mushroom")?;
        let poppy = items::item_from_name("poppy").ok_or("poppy")?;
        let stew = items::item_from_name("suspicious_stew").ok_or("suspicious_stew")?;
        let g_stew = CraftingGrid::new_2x2([
            Some(CraftingSlotItem::simple(bowl)),
            Some(CraftingSlotItem::simple(red_m)),
            Some(CraftingSlotItem::simple(brown_m)),
            Some(CraftingSlotItem::simple(poppy)),
        ]);
        let stew_out = find_crafting_recipe(&g_stew).ok_or("suspicious_stew")?;
        assert_eq!(stew_out.item, stew);
        assert_eq!(stew_out.stew_effect, Some((EffectId::NIGHT_VISION, 100)));
        assert_eq!(
            stew_out.dynamic_data.stew_effects,
            vec![(EffectId::NIGHT_VISION, 100)]
        );

        // Shulker box coloring preserves container contents & rejects same-color no-op
        let shulker_plain = items::item_from_name("shulker_box").ok_or("shulker_box")?;
        let shulker_cyan = items::item_from_name("cyan_shulker_box").ok_or("cyan_shulker_box")?;
        let cyan_dye = items::item_from_name("cyan_dye").ok_or("cyan_dye")?;
        let diamond = items::item_from_name("diamond").ok_or("diamond")?;
        let contents = vec![ContainerSlotData {
            slot: 3,
            item: diamond,
            count: 16,
            damage: 0,
        }];
        let g_shulker = CraftingGrid::new_2x2([
            Some(CraftingSlotItem::with_container(
                shulker_plain,
                contents.clone(),
            )),
            Some(CraftingSlotItem::simple(cyan_dye)),
            None,
            None,
        ]);
        let shulker_out = find_crafting_recipe(&g_shulker).ok_or("cyan_shulker_box")?;
        assert_eq!(shulker_out.item, shulker_cyan);
        assert_eq!(shulker_out.dynamic_data.container_contents, contents);

        // Re-dyeing cyan_shulker_box with cyan_dye is rejected as no-op
        let g_shulker_noop = CraftingGrid::new_2x2([
            Some(CraftingSlotItem::simple(shulker_cyan)),
            Some(CraftingSlotItem::simple(cyan_dye)),
            None,
            None,
        ]);
        assert!(find_crafting_recipe(&g_shulker_noop).is_none());
        Ok(())
    }
}
