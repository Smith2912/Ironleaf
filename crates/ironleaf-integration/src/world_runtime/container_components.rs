//! Container components at the block placement and menu access boundaries.
use super::*;
use ironleaf_nbt::{
    NbtLimits, RootMode,
    text::{Mutf8Limits, ValidationMode, validate_mutf8},
    views::{ValueView as V, view_exact},
};
use ironleaf_sim::loot_tables::LootRng;

fn text(bytes: &[u8]) -> Option<String> {
    let limits = Mutf8Limits {
        maximum_bytes: 32_767,
        maximum_utf16_units: 32_767,
    };
    validate_mutf8(bytes, limits, ValidationMode::Canonical)
        .ok()?
        .scalars()
        .collect::<Result<_, _>>()
        .ok()
}

fn matches_item(id: &[u8], stack: &RuntimeItemStack) -> bool {
    let Ok(name) = std::str::from_utf8(id) else {
        return false;
    };
    if let Some(tag) = name.strip_prefix('#') {
        return ironleaf_java::configuration_exchange::vanilla_tag_contains(
            "minecraft:item",
            tag,
            stack.item.0 as i32,
        );
    }
    items::item_name(stack.item) == Some(name.strip_prefix("minecraft:").unwrap_or(name))
}

fn matches_name(name: V<'_>, key: &RuntimeItemStack) -> bool {
    let bytes = match name {
        V::String(bytes) => bytes,
        V::Compound(c) => {
            let Ok(Some(V::String(bytes))) = c.find_unique(b"text") else {
                return false;
            };
            if c.entries().count() != 1 {
                return false;
            }
            bytes
        }
        _ => return false,
    };
    text(bytes).is_some_and(|s| key.custom_name_text().as_ref() == Some(&s))
}

fn matches_lock(lock: V<'_>, key: Option<&RuntimeItemStack>) -> bool {
    if let V::String(name) = lock {
        return name.is_empty() || key.is_some_and(|k| matches_name(lock, k));
    }
    let V::Compound(fields) = lock else {
        return false;
    };
    fields.entries().all(|entry| {
        let (Ok(field), Some(key)) = (entry, key) else {
            return false;
        };
        match (field.name, field.value) {
            (b"items", V::String(id)) => matches_item(id, key),
            (b"items", V::List(ids)) => ids
                .iter()
                .any(|id| matches!(id,Ok(V::String(name)) if matches_item(name,key))),
            (b"count", V::Int(count)) => i32::from(key.count) == count,
            (b"count", V::Compound(range)) => range.entries().all(|v| {
                v.is_ok_and(|v| match (v.name, v.value) {
                    (b"min", V::Int(n)) => i32::from(key.count) >= n,
                    (b"max", V::Int(n)) => i32::from(key.count) <= n,
                    _ => false,
                })
            }),
            (b"components", V::Compound(components)) => components.entries().all(|v| {
                v.is_ok_and(|v| match v.name {
                    b"minecraft:custom_name" | b"custom_name" => matches_name(v.value, key),
                    b"minecraft:damage" | b"damage" => v.value == V::Int(i32::from(key.damage)),
                    _ => false,
                })
            }),
            _ => false,
        }
    })
}

impl RuntimeItemStack {
    pub fn container_lock_data(&self) -> Option<Vec<u8>> {
        let stack = self.to_java_stack();
        let ItemDataComponent::Lock(tag) = stack.component(c::DATA_COMPONENT_LOCK)? else {
            return None;
        };
        let (&kind, payload) = tag.as_bytes().split_first()?;
        let mut out = vec![10, kind, 0, 4, b'l', b'o', b'c', b'k'];
        out.extend_from_slice(payload);
        out.push(0);
        Some(out)
    }

    pub fn unlocks_container(nbt: &[u8], key: Option<&Self>) -> bool {
        let limits = NbtLimits {
            maximum_bytes: c::VANILLA_EXTENDED_PAYLOAD_BYTES,
            maximum_depth: 34,
            maximum_tags: 4098,
            maximum_collection_length: 1024,
            maximum_string_bytes: 32767,
        };
        let Ok(root) = view_exact(nbt, RootMode::UnnamedNetwork, limits) else {
            return false;
        };
        let V::Compound(fields) = root.value else {
            return false;
        };
        for name in [b"lock", b"Lock"] {
            match fields.find_unique(name) {
                Ok(None) => {}
                Ok(Some(lock)) if matches_lock(lock, key) => {}
                _ => return false,
            }
        }
        true
    }

    /// Generate once, storing ordinary inventory slots so reopening the
    /// container or restoring a checkpoint never rerolls the contents.
    pub fn placed_container_contents(&self, seed: u64) -> Option<[Option<Self>; 27]> {
        let mut slots = std::array::from_fn(|_| None);
        if let Some(contents) = self.container_items() {
            for (dest, entry) in slots.iter_mut().zip(contents) {
                *dest = entry;
            }
            return Some(slots);
        }
        let stack = self.to_java_stack();
        let ItemDataComponent::ContainerLoot(tag) =
            stack.component(c::DATA_COMPONENT_CONTAINER_LOOT)?
        else {
            return None;
        };
        let V::Compound(fields) = tag.value().ok()? else {
            return None;
        };
        let V::String(table) = fields.find_unique(b"loot_table").ok()?? else {
            return None;
        };
        let table = std::str::from_utf8(table).ok()?;
        let seed = match fields.find_unique(b"seed").ok()? {
            Some(V::Long(n)) if n != 0 => n as u64,
            _ => seed,
        };
        let mut rng = SplitMixLootRng::new(seed);
        let drops = evaluate_loot_table_by_name(table, &LootContext::default(), &mut rng)?;
        let mut free: Vec<_> = (0..slots.len()).collect();
        for drop in drops {
            let mut item = runtime_stack_from_loot_drop(&drop);
            while item.count > 0 && !free.is_empty() {
                let index = free.swap_remove(rng.next_int(free.len() as u32) as usize);
                let mut part = item.clone();
                part.count = item.count.min(item.max_stack_size());
                item.count -= part.count;
                slots[index] = Some(part);
            }
        }
        Some(slots)
    }
}

impl WorldRuntime {
    pub(super) fn can_open_lock(&self, dim: DimensionId, pos: BlockPos, uuid: [u8; 16]) -> bool {
        let Some(record) = self.dim_runtime(dim).block_entities.get(&pos) else {
            return true;
        };
        let Some(player) = self.players.get(&uuid) else {
            return false;
        };
        player.spectator
            || record.nbt_payload.is_empty()
            || RuntimeItemStack::unlocks_container(&record.nbt_payload, player.held_item())
    }
}
