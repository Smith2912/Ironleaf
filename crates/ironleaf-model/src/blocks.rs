//! Clean-room MC 26.3 block registry (1,286 blocks, 35,723 states, 124 properties, 719 shapes, 49 BE types).

pub mod properties;
pub mod registry;
pub mod shapes;
mod state_profiles_0;
mod state_profiles_1;
mod state_profiles_2;
mod state_profiles_3;

use crate::{
    BlockEntityTypeId, BlockId, FluidId, MAX_VANILLA_BLOCK_STATE, VanillaBlockState, VanillaItemId,
};

pub use properties::{PROPERTIES, PropertyId, PropertyKind, PropertySchema};
pub use registry::{BLOCKS, BlockMeta};
pub use shapes::{
    BLOCK_ENTITY_TYPES, BlockPhysics, Instrument, PistonBehavior, SHAPES, ShapeBox, StateProfile,
};

const INT_STRS: [&str; 26] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23", "24", "25",
];

#[inline]
fn strip_mc_prefix(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

#[inline]
pub fn block_meta(id: BlockId) -> Option<&'static BlockMeta> {
    BLOCKS.get(usize::from(id.0))
}

pub fn block_from_name(name: &str) -> Option<BlockId> {
    let key = strip_mc_prefix(name);
    let idx = registry::BLOCKS_BY_NAME
        .binary_search_by(|&(entry, _)| entry.cmp(key))
        .ok()?;
    Some(BlockId(registry::BLOCKS_BY_NAME[idx].1))
}

// The registry is dense. Invert its ranges once at compile time so terrain,
// collision and lighting can resolve a state with one checked load.
static STATE_BLOCKS: [BlockId; MAX_VANILLA_BLOCK_STATE as usize + 1] = {
    let mut table = [BlockId(0); MAX_VANILLA_BLOCK_STATE as usize + 1];
    let mut block = 0;
    while block < BLOCKS.len() {
        let start = BLOCKS[block].state_start as usize;
        let end = start + BLOCKS[block].state_count as usize;
        let mut state = start;
        while state < end {
            table[state] = BlockId(block as u16);
            state += 1;
        }
        block += 1;
    }
    table
};

#[inline]
pub fn state_to_block(state: VanillaBlockState) -> Option<BlockId> {
    STATE_BLOCKS.get(state.0 as usize).copied()
}

#[inline]
pub fn default_state(block: BlockId) -> Option<VanillaBlockState> {
    block_meta(block).map(|b| b.default_state)
}

#[inline]
pub fn default_state_by_name(name: &str) -> Option<VanillaBlockState> {
    block_from_name(name).and_then(default_state)
}

#[inline]
pub fn block_to_item(block: BlockId) -> Option<VanillaItemId> {
    block_meta(block).map(|b| b.item_id)
}

#[inline]
pub fn block_properties(block: BlockId) -> &'static [PropertyId] {
    let Some(meta) = block_meta(block) else {
        return &[];
    };
    let start = usize::from(meta.prop_start);
    let end = start + usize::from(meta.prop_len);
    registry::BLOCK_PROPS.get(start..end).unwrap_or(&[])
}

#[inline]
pub fn property_schema(id: PropertyId) -> Option<&'static PropertySchema> {
    PROPERTIES.get(usize::from(id.0))
}

pub fn property_by_hash(hash_key: i32) -> Option<PropertyId> {
    let idx = properties::PROPERTY_BY_HASH
        .binary_search_by(|&(hk, _)| hk.cmp(&hash_key))
        .ok()?;
    Some(PropertyId(properties::PROPERTY_BY_HASH[idx].1))
}

pub fn property_by_enum_name(enum_name: &str) -> Option<PropertyId> {
    let idx = properties::PROPERTY_BY_ENUM_NAME
        .binary_search_by(|&(name, _)| name.cmp(enum_name))
        .ok()?;
    Some(PropertyId(properties::PROPERTY_BY_ENUM_NAME[idx].1))
}

fn property_stride_and_radix(
    props: &[PropertyId],
    target_idx: usize,
) -> Option<(u32, u32, &'static PropertySchema)> {
    let target_schema = property_schema(*props.get(target_idx)?)?;
    let radix = target_schema.kind.value_count() as u32;
    let mut stride = 1_u32;
    for &pid in &props[target_idx + 1..] {
        let schema = property_schema(pid)?;
        stride *= schema.kind.value_count() as u32;
    }
    Some((stride, radix, target_schema))
}

fn property_value_str(schema: &PropertySchema, val_idx: usize) -> Option<&'static str> {
    match schema.kind {
        PropertyKind::Boolean => match val_idx {
            0 => Some("true"),
            1 => Some("false"),
            _ => None,
        },
        PropertyKind::Int { min, max } => {
            let v = usize::from(min) + val_idx;
            if v <= usize::from(max) {
                INT_STRS.get(v).copied()
            } else {
                None
            }
        }
        PropertyKind::Enum(vals) => vals.get(val_idx).copied(),
    }
}

fn parse_property_value_idx(schema: &PropertySchema, value: &str) -> Option<usize> {
    match schema.kind {
        PropertyKind::Boolean => match value {
            "true" => Some(0),
            "false" => Some(1),
            _ => None,
        },
        PropertyKind::Int { min, max } => {
            let parsed: u8 = value.parse().ok()?;
            if parsed >= min && parsed <= max {
                Some(usize::from(parsed - min))
            } else {
                None
            }
        }
        PropertyKind::Enum(vals) => vals.iter().position(|&v| v == value),
    }
}

pub fn get_property(state: VanillaBlockState, prop_name: &str) -> Option<&'static str> {
    let block_id = state_to_block(state)?;
    let meta = block_meta(block_id)?;
    let props = block_properties(block_id);
    let pos = props
        .iter()
        .position(|&pid| property_schema(pid).is_some_and(|s| s.serialized_name == prop_name))?;
    let (stride, radix, schema) = property_stride_and_radix(props, pos)?;
    let offset = state.0.checked_sub(meta.state_start)?;
    let val_idx = ((offset / stride) % radix) as usize;
    property_value_str(schema, val_idx)
}

pub fn with_property(
    state: VanillaBlockState,
    prop_name: &str,
    value: &str,
) -> Option<VanillaBlockState> {
    let block_id = state_to_block(state)?;
    let meta = block_meta(block_id)?;
    let props = block_properties(block_id);
    let pos = props
        .iter()
        .position(|&pid| property_schema(pid).is_some_and(|s| s.serialized_name == prop_name))?;
    let (stride, radix, schema) = property_stride_and_radix(props, pos)?;
    let new_val_idx = parse_property_value_idx(schema, value)? as u32;
    let offset = state.0.checked_sub(meta.state_start)?;
    let old_val_idx = (offset / stride) % radix;
    let new_offset = offset - old_val_idx * stride + new_val_idx * stride;
    Some(VanillaBlockState(meta.state_start + new_offset))
}

pub fn get_property_by_id(state: VanillaBlockState, prop: PropertyId) -> Option<usize> {
    let block_id = state_to_block(state)?;
    let meta = block_meta(block_id)?;
    let props = block_properties(block_id);
    let pos = props.iter().position(|&pid| pid == prop)?;
    let (stride, radix, _) = property_stride_and_radix(props, pos)?;
    let offset = state.0.checked_sub(meta.state_start)?;
    Some(((offset / stride) % radix) as usize)
}

pub fn with_property_by_id(
    state: VanillaBlockState,
    prop: PropertyId,
    val_idx: usize,
) -> Option<VanillaBlockState> {
    let block_id = state_to_block(state)?;
    let meta = block_meta(block_id)?;
    let props = block_properties(block_id);
    let pos = props.iter().position(|&pid| pid == prop)?;
    let (stride, radix, _) = property_stride_and_radix(props, pos)?;
    if val_idx >= radix as usize {
        return None;
    }
    let offset = state.0.checked_sub(meta.state_start)?;
    let old_val_idx = (offset / stride) % radix;
    let new_offset = offset - old_val_idx * stride + (val_idx as u32) * stride;
    Some(VanillaBlockState(meta.state_start + new_offset))
}

pub fn unpack_properties(state: VanillaBlockState) -> Option<Vec<(&'static str, &'static str)>> {
    let block_id = state_to_block(state)?;
    let meta = block_meta(block_id)?;
    let props = block_properties(block_id);
    let offset = state.0.checked_sub(meta.state_start)?;
    let mut out = Vec::with_capacity(props.len());
    for (idx, &_pid) in props.iter().enumerate() {
        let (stride, radix, schema) = property_stride_and_radix(props, idx)?;
        let val_idx = ((offset / stride) % radix) as usize;
        let val_str = property_value_str(schema, val_idx)?;
        out.push((schema.serialized_name, val_str));
    }
    Some(out)
}

pub fn pack_properties(block: BlockId, pairs: &[(&str, &str)]) -> Option<VanillaBlockState> {
    let mut state = default_state(block)?;
    for &(name, val) in pairs {
        state = with_property(state, name, val)?;
    }
    Some(state)
}

#[inline]
fn state_profile_index(state: VanillaBlockState) -> Option<u16> {
    let raw = state.0 as usize;
    if raw < 9_000 {
        state_profiles_0::PROFILE_IDS.get(raw).copied()
    } else if raw < 18_000 {
        state_profiles_1::PROFILE_IDS.get(raw - 9_000).copied()
    } else if raw < 27_000 {
        state_profiles_2::PROFILE_IDS.get(raw - 18_000).copied()
    } else if raw <= MAX_VANILLA_BLOCK_STATE as usize {
        state_profiles_3::PROFILE_IDS.get(raw - 27_000).copied()
    } else {
        None
    }
}

#[inline]
pub fn state_profile(state: VanillaBlockState) -> Option<&'static StateProfile> {
    let idx = state_profile_index(state)?;
    shapes::STATE_PROFILES.get(usize::from(idx))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockStateInfo {
    pub state: VanillaBlockState,
    pub block_id: BlockId,
    pub state_flags: u16,
    pub side_flags: u8,
    pub instrument: Instrument,
    pub luminance: u8,
    pub piston_behavior: PistonBehavior,
    pub opacity: u8,
    pub physics: &'static BlockPhysics,
    pub collision_shapes: &'static [u16],
    pub outline_shapes: &'static [u16],
}

pub fn state_info(state: VanillaBlockState) -> Option<BlockStateInfo> {
    let block_id = state_to_block(state)?;
    let meta = block_meta(block_id)?;
    let prof = state_profile(state)?;
    let physics = shapes::PHYSICS_PROFILES.get(usize::from(meta.physics_idx))?;
    let sp = shapes::SHAPE_PROFILES.get(usize::from(prof.shape_profile))?;
    let col_start = usize::from(sp.col_start);
    let col_end = col_start + usize::from(sp.col_len);
    let out_start = usize::from(sp.out_start);
    let out_end = out_start + usize::from(sp.out_len);
    Some(BlockStateInfo {
        state,
        block_id,
        state_flags: prof.state_flags,
        side_flags: prof.side_flags,
        instrument: prof.instrument,
        luminance: prof.luminance,
        piston_behavior: prof.piston_behavior,
        opacity: prof.opacity,
        physics,
        collision_shapes: shapes::SHAPE_LIST_DATA
            .get(col_start..col_end)
            .unwrap_or(&[]),
        outline_shapes: shapes::SHAPE_LIST_DATA
            .get(out_start..out_end)
            .unwrap_or(&[]),
    })
}

#[inline]
pub fn opacity(state: VanillaBlockState) -> u8 {
    state_profile(state).map_or(15, |p| p.opacity)
}

#[inline]
pub fn luminance(state: VanillaBlockState) -> u8 {
    state_profile(state).map_or(0, |p| p.luminance)
}

#[inline]
pub fn state_flags(state: VanillaBlockState) -> u16 {
    state_profile(state).map_or(0, |p| p.state_flags)
}

#[inline]
pub fn side_flags(state: VanillaBlockState) -> u8 {
    state_profile(state).map_or(0, |p| p.side_flags)
}

#[inline]
pub fn hardness(state: VanillaBlockState) -> f32 {
    state_to_block(state)
        .and_then(block_meta)
        .and_then(|b| shapes::PHYSICS_PROFILES.get(usize::from(b.physics_idx)))
        .map_or(0.0, |p| p.hardness)
}

#[inline]
pub fn blast_resistance(state: VanillaBlockState) -> f32 {
    state_to_block(state)
        .and_then(block_meta)
        .and_then(|b| shapes::PHYSICS_PROFILES.get(usize::from(b.physics_idx)))
        .map_or(0.0, |p| p.blast_resistance)
}

#[inline]
pub fn slipperiness(state: VanillaBlockState) -> f32 {
    state_to_block(state)
        .and_then(block_meta)
        .and_then(|b| shapes::PHYSICS_PROFILES.get(usize::from(b.physics_idx)))
        .map_or(0.6, |p| p.slipperiness)
}

#[inline]
pub fn piston_behavior(state: VanillaBlockState) -> PistonBehavior {
    state_profile(state).map_or(PistonBehavior::PushPull, |p| p.piston_behavior)
}

#[inline]
pub fn collision_shapes(state: VanillaBlockState) -> &'static [u16] {
    let Some(prof) = state_profile(state) else {
        return &[];
    };
    let Some(sp) = shapes::SHAPE_PROFILES.get(usize::from(prof.shape_profile)) else {
        return &[];
    };
    let start = usize::from(sp.col_start);
    let end = start + usize::from(sp.col_len);
    shapes::SHAPE_LIST_DATA.get(start..end).unwrap_or(&[])
}

#[inline]
pub fn outline_shapes(state: VanillaBlockState) -> &'static [u16] {
    let Some(prof) = state_profile(state) else {
        return &[];
    };
    let Some(sp) = shapes::SHAPE_PROFILES.get(usize::from(prof.shape_profile)) else {
        return &[];
    };
    let start = usize::from(sp.out_start);
    let end = start + usize::from(sp.out_len);
    shapes::SHAPE_LIST_DATA.get(start..end).unwrap_or(&[])
}

#[inline]
pub fn shape_box(idx: u16) -> Option<ShapeBox> {
    SHAPES.get(usize::from(idx)).copied()
}

pub const FLAG_AIR: u16 = 0x0001;
pub const FLAG_BURNABLE: u16 = 0x0002;
pub const FLAG_TOOL_REQUIRED: u16 = 0x0004;
pub const FLAG_PROPAGATES_SKYLIGHT: u16 = 0x0008;
pub const FLAG_REPLACEABLE: u16 = 0x0010;
pub const FLAG_FLUID: u16 = 0x0020;
pub const FLAG_BLOCKS_MOTION: u16 = 0x0040;
pub const FLAG_SOLID: u16 = 0x0080;
pub const FLAG_SOLID_BLOCKING: u16 = 0x0100;
pub const FLAG_RANDOM_TICKS: u16 = 0x0200;
pub const FLAG_SUFFOCATING: u16 = 0x0400;
pub const FLAG_ANALOG_OUTPUT: u16 = 0x1000;

#[inline]
pub fn is_air(state: VanillaBlockState) -> bool {
    (state_flags(state) & FLAG_AIR) != 0
}

#[inline]
pub fn blocks_motion(state: VanillaBlockState) -> bool {
    (state_flags(state) & FLAG_BLOCKS_MOTION) != 0
}

#[inline]
pub fn is_solid(state: VanillaBlockState) -> bool {
    (state_flags(state) & FLAG_SOLID) != 0
}

#[inline]
pub fn is_replaceable(state: VanillaBlockState) -> bool {
    (state_flags(state) & FLAG_REPLACEABLE) != 0
}

#[inline]
pub fn propagates_skylight(state: VanillaBlockState) -> bool {
    (state_flags(state) & FLAG_PROPAGATES_SKYLIGHT) != 0
}

#[inline]
pub fn is_randomly_ticking(state: VanillaBlockState) -> bool {
    (state_flags(state) & FLAG_RANDOM_TICKS) != 0
}

#[inline]
pub fn has_fluid_flag(state: VanillaBlockState) -> bool {
    (state_flags(state) & FLAG_FLUID) != 0
}

#[inline]
pub fn is_waterlogged(state: VanillaBlockState) -> bool {
    get_property(state, "waterlogged") == Some("true")
}

#[inline]
pub fn with_waterlogged(state: VanillaBlockState, waterlogged: bool) -> Option<VanillaBlockState> {
    with_property(
        state,
        "waterlogged",
        if waterlogged { "true" } else { "false" },
    )
}

/// Returns `Some((FluidId, level_1_to_8, falling))` when the state contains a fluid, or `None` if empty.
pub fn fluid_at(state: VanillaBlockState) -> Option<(FluidId, u8, bool)> {
    let raw = state.0;
    if (89..=104).contains(&raw) {
        let lvl = (raw - 89) as u8;
        if lvl == 0 {
            return Some((FluidId::WATER, 8, false));
        } else if lvl < 8 {
            return Some((FluidId::FLOWING_WATER, 8 - lvl, false));
        } else if lvl == 8 {
            return Some((FluidId::FLOWING_WATER, 8, true));
        } else {
            return Some((FluidId::FLOWING_WATER, 16 - lvl, true));
        }
    }
    if (105..=120).contains(&raw) {
        let lvl = (raw - 105) as u8;
        if lvl == 0 {
            return Some((FluidId::LAVA, 8, false));
        } else if lvl < 8 {
            return Some((FluidId::FLOWING_LAVA, 8 - lvl, false));
        } else if lvl == 8 {
            return Some((FluidId::FLOWING_LAVA, 8, true));
        } else {
            return Some((FluidId::FLOWING_LAVA, 16 - lvl, true));
        }
    }
    if has_fluid_flag(state) {
        return Some((FluidId::WATER, 8, false));
    }
    None
}

#[inline]
pub fn fluid_info(state: VanillaBlockState) -> (FluidId, u8, bool) {
    fluid_at(state).unwrap_or((FluidId::EMPTY, 0, false))
}

/// Maps `(FluidId, level_1_to_8, falling)` back to the canonical `water` / `lava` / `air` `VanillaBlockState`.
pub fn fluid_to_block_state(fluid: FluidId, level: u8, falling: bool) -> VanillaBlockState {
    match fluid {
        FluidId::EMPTY => VanillaBlockState::AIR,
        FluidId::WATER => VanillaBlockState(89),
        FluidId::FLOWING_WATER => {
            let clamped = level.clamp(1, 8);
            let raw_lvl = if falling {
                if clamped == 8 { 8 } else { 16 - clamped }
            } else if clamped == 8 {
                0
            } else {
                8 - clamped
            };
            VanillaBlockState(89 + u32::from(raw_lvl))
        }
        FluidId::LAVA => VanillaBlockState(105),
        FluidId::FLOWING_LAVA => {
            let clamped = level.clamp(1, 8);
            let raw_lvl = if falling {
                if clamped == 8 { 8 } else { 16 - clamped }
            } else if clamped == 8 {
                0
            } else {
                8 - clamped
            };
            VanillaBlockState(105 + u32::from(raw_lvl))
        }
        _ => VanillaBlockState::AIR,
    }
}

#[inline]
pub fn block_entity_type_name(id: BlockEntityTypeId) -> Option<&'static str> {
    BLOCK_ENTITY_TYPES.get(usize::from(id.0)).copied()
}

pub fn block_entity_type_from_name(name: &str) -> Option<BlockEntityTypeId> {
    let key = strip_mc_prefix(name);
    let idx = shapes::BLOCK_ENTITY_TYPES_BY_NAME
        .binary_search_by(|&(entry, _)| entry.cmp(key))
        .ok()?;
    Some(BlockEntityTypeId(shapes::BLOCK_ENTITY_TYPES_BY_NAME[idx].1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_resolves_to_its_registry_range() {
        let mut next = 0;
        for (id, block) in BLOCKS.iter().enumerate() {
            assert_eq!(block.state_start, next);
            for _ in 0..block.state_count {
                assert_eq!(
                    state_to_block(VanillaBlockState(next)),
                    Some(BlockId(id as u16))
                );
                next += 1;
            }
        }
        assert_eq!(next, MAX_VANILLA_BLOCK_STATE + 1);
        assert_eq!(state_to_block(VanillaBlockState(next)), None);
        assert_eq!(state_to_block(VanillaBlockState(u32::MAX)), None);
    }

    #[test]
    fn block_and_state_bounds_and_properties_work() -> Result<(), &'static str> {
        assert_eq!(BLOCKS.len(), 1286);
        assert_eq!(PROPERTIES.len(), 124);
        assert_eq!(SHAPES.len(), 719);
        assert_eq!(BLOCK_ENTITY_TYPES.len(), 49);

        let air = block_from_name("minecraft:air").ok_or("missing air")?;
        assert_eq!(air, BlockId(0));
        assert_eq!(default_state(air), Some(VanillaBlockState(0)));
        assert!(is_air(VanillaBlockState(0)));

        let oak_stairs = block_from_name("oak_stairs").ok_or("missing oak_stairs")?;
        let def = default_state(oak_stairs).ok_or("missing default")?;
        assert_eq!(def, VanillaBlockState(5474));
        assert_eq!(state_to_block(def), Some(oak_stairs));
        assert_eq!(get_property(def, "facing"), Some("north"));
        assert_eq!(get_property(def, "half"), Some("bottom"));
        assert_eq!(get_property(def, "shape"), Some("straight"));
        assert_eq!(get_property(def, "waterlogged"), Some("false"));

        let wl = with_property(def, "waterlogged", "true").ok_or("with waterlogged")?;
        assert_eq!(get_property(wl, "waterlogged"), Some("true"));
        assert_eq!(fluid_at(wl), Some((FluidId::WATER, 8, false)));
        assert_eq!(fluid_at(def), None);

        let east_inner = with_property(
            with_property(def, "facing", "east").ok_or("facing")?,
            "shape",
            "inner_left",
        )
        .ok_or("shape")?;
        assert_eq!(get_property(east_inner, "facing"), Some("east"));
        assert_eq!(get_property(east_inner, "shape"), Some("inner_left"));
        assert_eq!(
            pack_properties(
                oak_stairs,
                &[
                    ("facing", "east"),
                    ("half", "bottom"),
                    ("shape", "inner_left"),
                    ("waterlogged", "false"),
                ],
            ),
            Some(east_inner)
        );
        Ok(())
    }

    #[test]
    fn fluid_states_round_trip() {
        assert_eq!(
            fluid_at(VanillaBlockState(89)),
            Some((FluidId::WATER, 8, false))
        );
        assert_eq!(
            fluid_at(VanillaBlockState(96)),
            Some((FluidId::FLOWING_WATER, 1, false))
        );
        assert_eq!(
            fluid_at(VanillaBlockState(97)),
            Some((FluidId::FLOWING_WATER, 8, true))
        );
        assert_eq!(
            fluid_at(VanillaBlockState(105)),
            Some((FluidId::LAVA, 8, false))
        );
        assert_eq!(
            fluid_to_block_state(FluidId::FLOWING_WATER, 5, false),
            VanillaBlockState(92)
        );
        assert_eq!(
            fluid_to_block_state(FluidId::FLOWING_LAVA, 8, true),
            VanillaBlockState(113)
        );
    }
}
