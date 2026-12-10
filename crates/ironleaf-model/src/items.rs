//! Clean-room MC 26.3 item registry (1,658 items).

mod data_0;
mod data_1;
mod names;
pub mod types;

use crate::{BlockId, MAX_VANILLA_ITEM_ID, VanillaItemId};
pub use types::{EquipSlot, ItemMeta, ItemRarity, ItemTagFlags, ToolKind, ToolTier};

const SPLIT_MID: usize = 829;

#[inline]
fn strip_mc_prefix(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

#[inline]
pub fn item_meta(id: VanillaItemId) -> Option<&'static ItemMeta> {
    if id.0 > MAX_VANILLA_ITEM_ID {
        return None;
    }
    let idx = id.0 as usize;
    if idx < SPLIT_MID {
        data_0::ITEMS_0.get(idx)
    } else {
        data_1::ITEMS_1.get(idx - SPLIT_MID)
    }
}

pub fn item_from_name(name: &str) -> Option<VanillaItemId> {
    let key = strip_mc_prefix(name);
    let idx = names::ITEMS_BY_NAME
        .binary_search_by(|&(entry, _)| entry.cmp(key))
        .ok()?;
    Some(VanillaItemId(u32::from(names::ITEMS_BY_NAME[idx].1)))
}

#[inline]
pub fn item_name(id: VanillaItemId) -> Option<&'static str> {
    item_meta(id).map(|m| m.name)
}

#[inline]
pub fn max_stack_size(id: VanillaItemId) -> u8 {
    item_meta(id).map_or(64, |m| m.max_stack_size)
}

#[inline]
pub fn max_damage(id: VanillaItemId) -> u16 {
    item_meta(id).map_or(0, |m| m.max_damage)
}

#[inline]
pub fn placed_block(id: VanillaItemId) -> Option<BlockId> {
    item_meta(id).and_then(|m| m.placed_block)
}

#[inline]
pub fn has_tag(id: VanillaItemId, flag: ItemTagFlags) -> bool {
    item_meta(id).is_some_and(|m| m.tags.contains(flag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_registry_counts_and_lookups() -> Result<(), &'static str> {
        let air = item_from_name("minecraft:air").ok_or("missing air")?;
        assert_eq!(air, VanillaItemId(0));

        let stone = item_from_name("stone").ok_or("missing stone")?;
        let stone_meta = item_meta(stone).ok_or("missing stone meta")?;
        assert_eq!(stone_meta.placed_block, Some(BlockId(1)));
        assert_eq!(stone_meta.max_stack_size, 64);

        let sword = item_from_name("diamond_sword").ok_or("missing diamond_sword")?;
        let sword_meta = item_meta(sword).ok_or("missing sword meta")?;
        assert_eq!(sword_meta.max_stack_size, 1);
        assert_eq!(sword_meta.max_damage, 1561);
        assert_eq!(sword_meta.tool_kind, Some(ToolKind::Sword));
        assert_eq!(sword_meta.tool_tier, Some(ToolTier::Diamond));
        assert!(sword_meta.tags.contains(ItemTagFlags::SWORDS));

        let netherite_helm =
            item_from_name("netherite_helmet").ok_or("missing netherite_helmet")?;
        let helm_meta = item_meta(netherite_helm).ok_or("missing helm meta")?;
        assert!(helm_meta.fire_resistant);
        assert_eq!(helm_meta.equip_slot, Some(EquipSlot::Head));
        assert!(helm_meta.tags.contains(ItemTagFlags::HEAD_ARMOR));

        let apple = item_from_name("apple").ok_or("missing apple")?;
        let apple_meta = item_meta(apple).ok_or("missing apple meta")?;
        assert!(apple_meta.is_food);
        assert_eq!(apple_meta.nutrition, 4);
        Ok(())
    }
}
