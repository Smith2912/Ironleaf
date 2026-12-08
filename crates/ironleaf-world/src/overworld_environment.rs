//! Opt-in Overworld environment enrichment pass for streaming chunks.
//! Adds sea-level water, sand/gravel shorelines, deep deepslate with a y=0..=7
//! transition band, and deterministic underground coal/iron/copper veins while
//! preserving legacy depth generation and optional spawn-radius surface parity.

#![forbid(unsafe_code)]

use ironleaf_model::{BlockState, ChunkPos};

use crate::{
    CHUNK_MAX_Y, CHUNK_MIN_Y, ChunkSnapshot, LocalBlockPos,
    normal_surface_preview::OverworldBiome,
    overworld_biomes::{ChunkBiomeGrid, FullOverworldBiome},
};

pub const OVERWORLD_SEA_LEVEL: i32 = 62;
const SHORE_MIN_Y: i32 = 60;
const SHORE_MAX_Y: i32 = 64;
const DEEPSLATE_BLEND_TOP_Y: i32 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvironmentMaterials {
    pub air: BlockState,
    pub stone: BlockState,
    pub grass: BlockState,
    pub dirt: BlockState,
    pub bedrock: BlockState,
    pub water: BlockState,
    pub sand: BlockState,
    pub gravel: BlockState,
    pub deepslate: BlockState,
    pub coal_ore: BlockState,
    pub iron_ore: BlockState,
    pub copper_ore: BlockState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverworldEnvironmentError {
    EqualStates,
    CoordinateOverflow,
    AllocationCapacity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullOverworldMaterials {
    pub air: BlockState,
    pub stone: BlockState,
    pub grass: BlockState,
    pub dirt: BlockState,
    pub bedrock: BlockState,
    pub water: BlockState,
    pub lava: BlockState,
    pub sand: BlockState,
    pub red_sand: BlockState,
    pub sandstone: BlockState,
    pub gravel: BlockState,
    pub clay: BlockState,
    pub mud: BlockState,
    pub rooted_dirt: BlockState,
    pub coarse_dirt: BlockState,
    pub podzol: BlockState,
    pub granite: BlockState,
    pub diorite: BlockState,
    pub andesite: BlockState,
    pub calcite: BlockState,
    pub obsidian: BlockState,
    pub snow_layer: BlockState,
    pub snow_block: BlockState,
    pub powder_snow: BlockState,
    pub ice: BlockState,
    pub sculk: BlockState,
    pub deepslate: BlockState,
    pub coal_ore: BlockState,
    pub iron_ore: BlockState,
    pub copper_ore: BlockState,
}

/// Apply Wave W1 full 56-biome Overworld surface rules, bedrock gradient,
/// sea-level water/ice, snow layers, and underground lava aquifers (`y <= -54`).
pub fn apply_full_overworld_w1_to_chunk(
    seed: i64,
    biomes: &ChunkBiomeGrid,
    materials: FullOverworldMaterials,
    snapshot: &mut ChunkSnapshot,
) -> Result<(), OverworldEnvironmentError> {
    if snapshot.default_state != materials.air {
        return Err(OverworldEnvironmentError::EqualStates);
    }
    let non_air = [
        materials.stone,
        materials.grass,
        materials.dirt,
        materials.bedrock,
        materials.water,
        materials.lava,
        materials.sand,
        materials.red_sand,
        materials.sandstone,
        materials.gravel,
        materials.clay,
        materials.mud,
        materials.rooted_dirt,
        materials.coarse_dirt,
        materials.podzol,
        materials.granite,
        materials.diorite,
        materials.andesite,
        materials.calcite,
        materials.obsidian,
        materials.snow_layer,
        materials.snow_block,
        materials.powder_snow,
        materials.ice,
        materials.sculk,
        materials.deepslate,
        materials.coal_ore,
        materials.iron_ore,
        materials.copper_ore,
    ];
    if non_air.contains(&materials.air) {
        return Err(OverworldEnvironmentError::EqualStates);
    }
    let base_x = checked_chunk_origin(snapshot.position.x)?;
    let base_z = checked_chunk_origin(snapshot.position.z)?;

    let mut column_top: [Option<i32>; 256] = [None; 256];
    let mut deep_occupied = [0_u8; 320]; // 16 * 16 * 10 bits (`y = -63..=-54`)
    for &(cell, _) in &snapshot.entries {
        let idx = column_index(cell.x, cell.z);
        column_top[idx] = Some(match column_top[idx] {
            Some(prev) => prev.max(cell.y),
            None => cell.y,
        });
        if (-63..=-54).contains(&cell.y) {
            let bit = idx * 10 + usize::try_from(cell.y + 63).unwrap_or(0);
            deep_occupied[bit >> 3] |= 1_u8 << (bit & 7);
        }
    }

    let mut column_biome = [FullOverworldBiome::Plains; 256];
    let mut column_shore = [false; 256];
    let mut extra_count = 0_usize;
    for z in 0..16_usize {
        for x in 0..16_usize {
            let idx = z * 16 + x;
            let biome = biomes.surface_at(x as u8, z as u8);
            column_biome[idx] = biome;
            let Some(top) = column_top[idx] else {
                continue;
            };
            if top < OVERWORLD_SEA_LEVEL {
                extra_count +=
                    usize::try_from(OVERWORLD_SEA_LEVEL - top.max(CHUNK_MIN_Y)).unwrap_or(0);
            } else if biome.is_dry_snowy() && top + 1 < CHUNK_MAX_Y {
                extra_count += 1;
            }
            if (SHORE_MIN_Y..=SHORE_MAX_Y).contains(&top) {
                column_shore[idx] = top < OVERWORLD_SEA_LEVEL
                    || has_nearby_water(&column_top, x, z)
                    || (!biome.is_mountain() && top == OVERWORLD_SEA_LEVEL);
            }
            for y in -63..=-54 {
                if y < top {
                    let bit = idx * 10 + usize::try_from(y + 63).unwrap_or(0);
                    if (deep_occupied[bit >> 3] & (1_u8 << (bit & 7))) == 0 {
                        extra_count += 1;
                    }
                }
            }
        }
    }

    // Read-only exposed-void check for `DeepDark` sculk patches before mutating entries.
    let mut deep_sculk_indices = Vec::new();
    if biomes.has_deep_dark {
        for (i, &(cell, state)) in snapshot.entries.iter().enumerate() {
            if cell.y < -16
                && cell.y > -64
                && state == materials.stone
                && snapshot
                    .entries
                    .binary_search_by_key(
                        &LocalBlockPos {
                            x: cell.x,
                            y: cell.y + 1,
                            z: cell.z,
                        },
                        |(pos, _)| *pos,
                    )
                    .is_err()
            {
                let wx = base_x + i32::from(cell.x);
                let wz = base_z + i32::from(cell.z);
                if hash_3d(seed ^ 0x5c01_cafe, wx, cell.y, wz) % 3 != 0 {
                    deep_sculk_indices.push(i);
                }
            }
        }
    }

    let env_mats = EnvironmentMaterials {
        air: materials.air,
        stone: materials.stone,
        grass: materials.grass,
        dirt: materials.dirt,
        bedrock: materials.bedrock,
        water: materials.water,
        sand: materials.sand,
        gravel: materials.gravel,
        deepslate: materials.deepslate,
        coal_ore: materials.coal_ore,
        iron_ore: materials.iron_ore,
        copper_ore: materials.copper_ore,
    };

    for &mut (cell, ref mut state) in &mut snapshot.entries {
        if cell.y == -64 {
            *state = materials.bedrock;
            continue;
        }
        if (-63..=-60).contains(&cell.y) {
            let wx = base_x + i32::from(cell.x);
            let wz = base_z + i32::from(cell.z);
            let roll = (hash_3d(seed ^ 0x0bed_70c4, wx, cell.y, wz) % 5) as i32;
            if roll < (-59 - cell.y) {
                *state = materials.bedrock;
                continue;
            }
        }
        if *state == materials.bedrock {
            continue;
        }

        let idx = column_index(cell.x, cell.z);
        let Some(top) = column_top[idx] else {
            continue;
        };
        let biome = column_biome[idx];
        let wx = base_x + i32::from(cell.x);
        let wz = base_z + i32::from(cell.z);
        let depth = top - cell.y;

        let submerged = top < OVERWORLD_SEA_LEVEL && depth <= 3;
        let shore = column_shore[idx] && depth <= 2 && cell.y >= SHORE_MIN_Y - 2;
        if submerged || shore {
            let h = hash_3d(
                seed ^ 0x51a7_29c3,
                wx.div_euclid(4),
                top.div_euclid(8),
                wz.div_euclid(4),
            );
            *state = match biome {
                FullOverworldBiome::MangroveSwamp => {
                    if h % 4 == 0 {
                        materials.clay
                    } else {
                        materials.mud
                    }
                }
                FullOverworldBiome::Swamp => {
                    if h % 3 == 0 {
                        materials.clay
                    } else {
                        materials.sand
                    }
                }
                FullOverworldBiome::StonyShore => {
                    if h % 3 == 0 {
                        materials.gravel
                    } else {
                        materials.stone
                    }
                }
                b if b.is_cold_or_deep_ocean() || top <= 55 => {
                    if h % 5 == 0 {
                        materials.clay
                    } else {
                        materials.gravel
                    }
                }
                _ if h % 6 == 0 => materials.clay,
                _ if h % 4 == 0 => materials.gravel,
                _ => materials.sand,
            };
            continue;
        }

        if depth <= 6 {
            if let Some(surface_block) =
                biome_surface_rule(seed, biome, wx, cell.y, wz, depth, *state, materials)
            {
                *state = surface_block;
                continue;
            }
        }

        if *state == materials.stone {
            *state = underground_stone_variant(seed, wx, cell.y, wz, false, env_mats);
        }
    }

    for sculk_idx in deep_sculk_indices {
        if let Some((_, state)) = snapshot.entries.get_mut(sculk_idx)
            && *state != materials.bedrock
        {
            *state = materials.sculk;
        }
    }

    if extra_count > 0 {
        snapshot
            .entries
            .try_reserve_exact(extra_count)
            .map_err(|_| OverworldEnvironmentError::AllocationCapacity)?;
        for z in 0..16_u8 {
            for x in 0..16_u8 {
                let idx = column_index(x, z);
                let Some(top) = column_top[idx] else {
                    continue;
                };
                let biome = column_biome[idx];
                if top < OVERWORLD_SEA_LEVEL {
                    let start_y = top.saturating_add(1).max(CHUNK_MIN_Y + 1);
                    let end_y = OVERWORLD_SEA_LEVEL.min(CHUNK_MAX_Y - 1);
                    for y in start_y..=end_y {
                        let fluid_or_ice = if y == OVERWORLD_SEA_LEVEL && biome.is_frozen() {
                            materials.ice
                        } else {
                            materials.water
                        };
                        snapshot
                            .entries
                            .push((LocalBlockPos { x, y, z }, fluid_or_ice));
                    }
                } else if biome.is_dry_snowy() && top + 1 < CHUNK_MAX_Y {
                    snapshot
                        .entries
                        .push((LocalBlockPos { x, y: top + 1, z }, materials.snow_layer));
                }

                for y in -63..=-54 {
                    if y < top {
                        let bit = idx * 10 + usize::try_from(y + 63).unwrap_or(0);
                        if (deep_occupied[bit >> 3] & (1_u8 << (bit & 7))) == 0 {
                            let block = if y == -54 && top < -53 {
                                materials.obsidian
                            } else {
                                materials.lava
                            };
                            snapshot.entries.push((LocalBlockPos { x, y, z }, block));
                        }
                    }
                }
            }
        }
        snapshot.entries.sort_unstable_by_key(|&(pos, _)| pos);
    }

    debug_assert!(
        snapshot
            .entries
            .windows(2)
            .all(|w| w[0].0 < w[1].0 && w[0].1 != materials.air && w[1].1 != materials.air)
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn biome_surface_rule(
    seed: i64,
    biome: FullOverworldBiome,
    wx: i32,
    wy: i32,
    wz: i32,
    depth: i32,
    existing: BlockState,
    m: FullOverworldMaterials,
) -> Option<BlockState> {
    let h = hash_3d(seed ^ 0x4b10_7d91, wx, wy.div_euclid(4), wz);
    match biome {
        FullOverworldBiome::Desert => {
            if depth <= 2 {
                Some(m.sand)
            } else {
                Some(m.sandstone)
            }
        }
        FullOverworldBiome::Beach | FullOverworldBiome::SnowyBeach => {
            if depth <= 2 {
                Some(m.sand)
            } else if depth <= 4 {
                Some(m.sandstone)
            } else {
                None
            }
        }
        FullOverworldBiome::Badlands | FullOverworldBiome::ErodedBadlands => {
            if depth <= 1 {
                Some(m.red_sand)
            } else {
                Some(match wy.rem_euclid(6) {
                    0 | 3 => m.sandstone,
                    1 | 4 => m.granite,
                    2 => m.red_sand,
                    _ => m.calcite,
                })
            }
        }
        FullOverworldBiome::WoodedBadlands => {
            if wy >= 88 && depth <= 2 {
                Some(if depth == 0 {
                    if h % 3 == 0 { m.coarse_dirt } else { m.grass }
                } else {
                    m.dirt
                })
            } else if depth <= 1 {
                Some(m.red_sand)
            } else {
                Some(match wy.rem_euclid(6) {
                    0 | 3 => m.sandstone,
                    1 | 4 => m.granite,
                    2 => m.red_sand,
                    _ => m.calcite,
                })
            }
        }
        FullOverworldBiome::SnowySlopes | FullOverworldBiome::FrozenPeaks => {
            if depth <= 2 {
                if biome == FullOverworldBiome::FrozenPeaks && wy >= 95 && h % 5 == 0 {
                    Some(m.ice)
                } else if h % 9 == 0 {
                    Some(m.powder_snow)
                } else {
                    Some(m.snow_block)
                }
            } else {
                None
            }
        }
        FullOverworldBiome::Grove => {
            if depth <= 1 {
                if h % 8 == 0 {
                    Some(m.powder_snow)
                } else {
                    Some(m.snow_block)
                }
            } else if depth <= 3 {
                Some(m.dirt)
            } else {
                None
            }
        }
        FullOverworldBiome::IceSpikes => {
            if depth <= 1 {
                if h % 4 == 0 {
                    Some(m.ice)
                } else {
                    Some(m.snow_block)
                }
            } else if depth <= 3 {
                Some(m.dirt)
            } else {
                None
            }
        }
        FullOverworldBiome::JaggedPeaks => {
            if wy >= 112 && depth == 0 && h % 3 != 0 {
                Some(m.snow_block)
            } else {
                Some(m.stone)
            }
        }
        FullOverworldBiome::StonyPeaks => {
            if wy >= 90 && (wy + wx.div_euclid(6) + wz.div_euclid(6)).rem_euclid(7) == 0 {
                Some(m.calcite)
            } else if h % 4 == 0 {
                Some(m.andesite)
            } else if h % 7 == 0 {
                Some(m.granite)
            } else {
                Some(m.stone)
            }
        }
        FullOverworldBiome::StonyShore => {
            if h % 3 == 0 && depth <= 2 {
                Some(m.gravel)
            } else {
                Some(m.stone)
            }
        }
        FullOverworldBiome::WindsweptGravellyHills => {
            if depth <= 2 && (wy >= 72 || h % 2 == 0) {
                Some(if h % 3 == 0 { m.stone } else { m.gravel })
            } else {
                None
            }
        }
        FullOverworldBiome::WindsweptHills | FullOverworldBiome::WindsweptForest => {
            if wy >= 96 && depth <= 3 {
                Some(m.stone)
            } else {
                None
            }
        }
        FullOverworldBiome::OldGrowthPineTaiga | FullOverworldBiome::OldGrowthSpruceTaiga => {
            if depth == 0 && existing == m.grass {
                if h % 3 == 0 {
                    Some(m.coarse_dirt)
                } else if h % 2 == 0 {
                    Some(m.podzol)
                } else {
                    Some(m.grass)
                }
            } else {
                None
            }
        }
        FullOverworldBiome::WindsweptSavanna => {
            if depth <= 1 && h % 3 == 0 {
                Some(m.coarse_dirt)
            } else if depth <= 2 && wy >= 82 && h % 4 == 0 {
                Some(m.stone)
            } else {
                None
            }
        }
        FullOverworldBiome::BambooJungle => {
            if depth == 0 && existing == m.grass && h % 3 == 0 {
                Some(m.podzol)
            } else {
                None
            }
        }
        FullOverworldBiome::MangroveSwamp => {
            if depth <= 2 {
                Some(if depth == 0 && h % 6 == 0 {
                    m.rooted_dirt
                } else {
                    m.mud
                })
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn apply_environment_to_chunk(
    seed: i64,
    biome: OverworldBiome,
    preserve_surface_only: bool,
    materials: EnvironmentMaterials,
    snapshot: &mut ChunkSnapshot,
) -> Result<(), OverworldEnvironmentError> {
    validate_materials(snapshot.default_state, materials)?;
    let base_x = checked_chunk_origin(snapshot.position.x)?;
    let base_z = checked_chunk_origin(snapshot.position.z)?;

    if preserve_surface_only {
        for &mut (cell, ref mut state) in &mut snapshot.entries {
            if cell.y < 0 && *state == materials.stone {
                let wx = base_x + i32::from(cell.x);
                let wz = base_z + i32::from(cell.z);
                *state = underground_stone_variant(seed, wx, cell.y, wz, true, materials);
            }
        }
        return Ok(());
    }

    let mut column_top: [Option<i32>; 256] = [None; 256];
    for &(cell, _) in &snapshot.entries {
        let idx = column_index(cell.x, cell.z);
        column_top[idx] = Some(match column_top[idx] {
            Some(prev) => prev.max(cell.y),
            None => cell.y,
        });
    }

    let mut column_shore = [false; 256];
    let mut water_cells = 0_usize;
    for z in 0..16_usize {
        for x in 0..16_usize {
            let idx = z * 16 + x;
            let Some(top) = column_top[idx] else {
                continue;
            };
            if top < OVERWORLD_SEA_LEVEL {
                water_cells +=
                    usize::try_from(OVERWORLD_SEA_LEVEL - top.max(CHUNK_MIN_Y)).unwrap_or(0);
            }
            if (SHORE_MIN_Y..=SHORE_MAX_Y).contains(&top) {
                let near_water = top < OVERWORLD_SEA_LEVEL
                    || has_nearby_water(&column_top, x, z)
                    || (biome != OverworldBiome::RockyPeaks && top == OVERWORLD_SEA_LEVEL);
                column_shore[idx] = near_water;
            }
        }
    }

    for &mut (cell, ref mut state) in &mut snapshot.entries {
        let idx = column_index(cell.x, cell.z);
        let Some(top) = column_top[idx] else {
            continue;
        };
        let wx = base_x + i32::from(cell.x);
        let wz = base_z + i32::from(cell.z);

        let is_submerged_surface = top < OVERWORLD_SEA_LEVEL
            && cell.y >= top - 3
            && (*state == materials.grass || *state == materials.dirt);
        let is_shore_surface = column_shore[idx]
            && cell.y >= top - 2
            && cell.y >= SHORE_MIN_Y - 2
            && (*state == materials.grass || *state == materials.dirt);

        if is_submerged_surface || is_shore_surface {
            *state = shoreline_material(seed, wx, wz, top, materials);
            continue;
        }

        if *state == materials.stone {
            *state = underground_stone_variant(seed, wx, cell.y, wz, false, materials);
        }
    }

    if water_cells > 0 {
        snapshot
            .entries
            .try_reserve_exact(water_cells)
            .map_err(|_| OverworldEnvironmentError::AllocationCapacity)?;
        for z in 0..16_u8 {
            for x in 0..16_u8 {
                let idx = column_index(x, z);
                let Some(top) = column_top[idx] else {
                    continue;
                };
                if top < OVERWORLD_SEA_LEVEL {
                    let start_y = top.saturating_add(1).max(CHUNK_MIN_Y + 1);
                    for y in start_y..=OVERWORLD_SEA_LEVEL.min(CHUNK_MAX_Y - 1) {
                        snapshot
                            .entries
                            .push((LocalBlockPos { x, y, z }, materials.water));
                    }
                }
            }
        }
        snapshot.entries.sort_unstable_by_key(|&(pos, _)| pos);
    }

    debug_assert!(
        snapshot
            .entries
            .windows(2)
            .all(|w| w[0].0 < w[1].0 && w[0].1 != materials.air && w[1].1 != materials.air)
    );
    Ok(())
}

pub fn chunk_in_spawn_radius(position: ChunkPos, radius: i32) -> bool {
    radius >= 0 && position.x.abs() <= radius && position.z.abs() <= radius
}

fn validate_materials(
    default_state: BlockState,
    materials: EnvironmentMaterials,
) -> Result<(), OverworldEnvironmentError> {
    if default_state != materials.air {
        return Err(OverworldEnvironmentError::EqualStates);
    }
    let non_air = [
        materials.stone,
        materials.grass,
        materials.dirt,
        materials.bedrock,
        materials.water,
        materials.sand,
        materials.gravel,
        materials.deepslate,
        materials.coal_ore,
        materials.iron_ore,
        materials.copper_ore,
    ];
    if non_air.contains(&materials.air) {
        return Err(OverworldEnvironmentError::EqualStates);
    }
    Ok(())
}

fn checked_chunk_origin(coord: i32) -> Result<i32, OverworldEnvironmentError> {
    let origin = coord
        .checked_mul(16)
        .ok_or(OverworldEnvironmentError::CoordinateOverflow)?;
    origin
        .checked_add(15)
        .ok_or(OverworldEnvironmentError::CoordinateOverflow)?;
    Ok(origin)
}

#[inline]
fn column_index(x: u8, z: u8) -> usize {
    usize::from(z) * 16 + usize::from(x)
}

fn has_nearby_water(column_top: &[Option<i32>; 256], x: usize, z: usize) -> bool {
    let x_min = x.saturating_sub(2);
    let x_max = (x + 2).min(15);
    let z_min = z.saturating_sub(2);
    let z_max = (z + 2).min(15);
    for nz in z_min..=z_max {
        for nx in x_min..=x_max {
            if let Some(top) = column_top[nz * 16 + nx]
                && top < OVERWORLD_SEA_LEVEL
            {
                return true;
            }
        }
    }
    false
}

fn shoreline_material(
    seed: i64,
    wx: i32,
    wz: i32,
    top: i32,
    materials: EnvironmentMaterials,
) -> BlockState {
    let patch_x = wx.div_euclid(4);
    let patch_z = wz.div_euclid(4);
    let patch_hash = hash_3d(seed ^ 0x51a7_29c3, patch_x, top.div_euclid(8), patch_z);
    if top <= 55 || patch_hash % 4 == 0 {
        materials.gravel
    } else {
        materials.sand
    }
}

fn underground_stone_variant(
    seed: i64,
    wx: i32,
    wy: i32,
    wz: i32,
    deep_only: bool,
    materials: EnvironmentMaterials,
) -> BlockState {
    if let Some(ore) = sample_ore_vein(seed, wx, wy, wz, deep_only, materials) {
        return ore;
    }
    if wy < 0 {
        return materials.deepslate;
    }
    if wy <= DEEPSLATE_BLEND_TOP_Y {
        let roll = (hash_3d(seed ^ 0x0dee_b1e5, wx, wy, wz) % 8) as i32;
        if roll < (8 - wy) {
            return materials.deepslate;
        }
    }
    materials.stone
}

fn sample_ore_vein(
    seed: i64,
    wx: i32,
    wy: i32,
    wz: i32,
    deep_only: bool,
    materials: EnvironmentMaterials,
) -> Option<BlockState> {
    let gx = wx.div_euclid(4);
    let gy = wy.div_euclid(4);
    let gz = wz.div_euclid(4);
    let lx = wx.rem_euclid(4);
    let ly = wy.rem_euclid(4);
    let lz = wz.rem_euclid(4);

    let (coal_range, iron_range, copper_range, modulo) = if deep_only {
        ((-60..=-1), (-60..=-1), (-60..=-1), 15_u64)
    } else {
        ((-32..=128), (-56..=72), (-32..=112), 18_u64)
    };

    let cell_hash = hash_3d(seed ^ 0x0000_07e1_9a5d, gx, gy, gz);
    let ore = match cell_hash % modulo {
        0 if coal_range.contains(&wy) => materials.coal_ore,
        1 if iron_range.contains(&wy) => materials.iron_ore,
        2 if copper_range.contains(&wy) => materials.copper_ore,
        _ => return None,
    };

    let ax = 1 + ((cell_hash >> 8) & 1) as i32;
    let ay = 1 + ((cell_hash >> 9) & 1) as i32;
    let az = 1 + ((cell_hash >> 10) & 1) as i32;
    let dist = (lx - ax).abs() + (ly - ay).abs() + (lz - az).abs();
    if dist <= 1 { Some(ore) } else { None }
}

#[inline]
fn hash_3d(seed: i64, x: i32, y: i32, z: i32) -> u64 {
    let mut state = (seed as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
    state = splitmix64(state ^ (i64::from(x) as u64));
    state = splitmix64(state ^ (i64::from(y) as u64).rotate_left(21));
    splitmix64(state ^ (i64::from(z) as u64).rotate_left(43))
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::normal_surface_preview::{NormalDepthMaterials, OverworldDepthGenerator};

    fn test_materials() -> EnvironmentMaterials {
        EnvironmentMaterials {
            air: BlockState(2),
            stone: BlockState(10),
            grass: BlockState(11),
            dirt: BlockState(12),
            bedrock: BlockState(13),
            water: BlockState(19),
            sand: BlockState(20),
            gravel: BlockState(21),
            deepslate: BlockState(22),
            coal_ore: BlockState(23),
            iron_ore: BlockState(24),
            copper_ore: BlockState(25),
        }
    }

    fn base_materials() -> NormalDepthMaterials {
        let m = test_materials();
        NormalDepthMaterials {
            air: m.air,
            stone: m.stone,
            grass: m.grass,
            dirt: m.dirt,
            bedrock: m.bedrock,
        }
    }

    #[test]
    fn spawn_surface_preserve_keeps_surface_identical_and_replaces_deep_stone_with_deepslate_and_ores()
    -> Result<(), Box<dyn std::error::Error>> {
        let mats = test_materials();
        let mut generator = OverworldDepthGenerator::new(0).map_err(|e| format!("{e:?}"))?;
        let origin = ChunkPos { x: 0, z: 0 };
        let baseline = generator
            .materialize_depth_chunk(origin, base_materials(), OverworldBiome::Plains)
            .map_err(|e| format!("{e:?}"))?;
        let mut enriched = baseline.clone();
        apply_environment_to_chunk(0, OverworldBiome::Plains, true, mats, &mut enriched)
            .map_err(|e| format!("{e:?}"))?;

        assert_eq!(enriched.entries.len(), baseline.entries.len());
        let mut deepslate_count = 0_usize;
        let mut coal_count = 0_usize;
        let mut iron_count = 0_usize;
        let mut copper_count = 0_usize;
        for ((orig_pos, orig_state), (new_pos, new_state)) in
            baseline.entries.iter().zip(&enriched.entries)
        {
            assert_eq!(orig_pos, new_pos);
            if orig_pos.y >= 0 || *orig_state != mats.stone {
                assert_eq!(new_state, orig_state);
            } else {
                assert_ne!(*new_state, mats.stone);
                if *new_state == mats.deepslate {
                    deepslate_count += 1;
                } else if *new_state == mats.coal_ore {
                    coal_count += 1;
                } else if *new_state == mats.iron_ore {
                    iron_count += 1;
                } else if *new_state == mats.copper_ore {
                    copper_count += 1;
                } else {
                    return Err(format!("unexpected deep block {new_state:?}").into());
                }
            }
        }
        assert!(deepslate_count > 100);
        assert!(coal_count > 0);
        assert!(iron_count > 0);
        assert!(copper_count > 0);
        Ok(())
    }

    #[test]
    fn outer_environment_pack_fills_sea_level_water_beaches_ores_and_deepslate_transition()
    -> Result<(), Box<dyn std::error::Error>> {
        let mats = test_materials();
        let mut generator = OverworldDepthGenerator::new(7).map_err(|e| format!("{e:?}"))?;

        let mut total_water = 0_usize;
        let mut total_sand = 0_usize;
        let mut total_gravel = 0_usize;
        let mut total_deepslate_blend = 0_usize;
        let mut total_stone_blend = 0_usize;
        let mut total_coal = 0_usize;
        let mut total_iron = 0_usize;
        let mut total_copper = 0_usize;

        for cz in -8..=8 {
            for cx in -8..=8 {
                if (-1..=1).contains(&cx) && (-1..=1).contains(&cz) {
                    continue;
                }
                let pos = ChunkPos { x: cx, z: cz };
                let biome = generator
                    .classify_biome(pos)
                    .map_err(|e| format!("{e:?}"))?;
                let mut snap = generator
                    .materialize_depth_chunk(pos, base_materials(), biome)
                    .map_err(|e| format!("{e:?}"))?;
                apply_environment_to_chunk(7, biome, false, mats, &mut snap)
                    .map_err(|e| format!("{e:?}"))?;

                assert!(snap.entries.windows(2).all(|w| w[0].0 < w[1].0));
                for &(cell, state) in &snap.entries {
                    assert_ne!(state, mats.air);
                    if cell.y < 0 && state != mats.bedrock && state != mats.water {
                        assert_ne!(state, mats.stone);
                    }
                    if (0..=7).contains(&cell.y) {
                        if state == mats.deepslate {
                            total_deepslate_blend += 1;
                        } else if state == mats.stone {
                            total_stone_blend += 1;
                        }
                    }
                    if state == mats.water {
                        assert!(cell.y <= OVERWORLD_SEA_LEVEL);
                        total_water += 1;
                    } else if state == mats.sand {
                        assert!((48..=64).contains(&cell.y));
                        total_sand += 1;
                    } else if state == mats.gravel {
                        assert!(cell.y <= 64);
                        total_gravel += 1;
                    } else if state == mats.coal_ore {
                        total_coal += 1;
                    } else if state == mats.iron_ore {
                        total_iron += 1;
                    } else if state == mats.copper_ore {
                        total_copper += 1;
                    }
                }
            }
        }

        assert!(total_water > 0);
        assert!(total_sand > 0);
        assert!(total_gravel > 0);
        assert!(total_deepslate_blend > 0);
        assert!(total_stone_blend > 0);
        assert!(total_coal > 0);
        assert!(total_iron > 0);
        assert!(total_copper > 0);
        Ok(())
    }

    fn test_full_materials() -> FullOverworldMaterials {
        FullOverworldMaterials {
            air: BlockState(2),
            stone: BlockState(10),
            grass: BlockState(11),
            dirt: BlockState(12),
            bedrock: BlockState(13),
            water: BlockState(19),
            lava: BlockState(45),
            sand: BlockState(20),
            red_sand: BlockState(46),
            sandstone: BlockState(47),
            gravel: BlockState(21),
            clay: BlockState(52),
            mud: BlockState(56),
            rooted_dirt: BlockState(57),
            coarse_dirt: BlockState(43),
            podzol: BlockState(44),
            granite: BlockState(40),
            diorite: BlockState(41),
            andesite: BlockState(42),
            calcite: BlockState(53),
            obsidian: BlockState(48),
            snow_layer: BlockState(49),
            snow_block: BlockState(51),
            powder_snow: BlockState(54),
            ice: BlockState(50),
            sculk: BlockState(55),
            deepslate: BlockState(22),
            coal_ore: BlockState(23),
            iron_ore: BlockState(24),
            copper_ore: BlockState(25),
        }
    }

    #[test]
    fn full_overworld_w1_applies_desert_frozen_ocean_mangrove_and_lava()
    -> Result<(), OverworldEnvironmentError> {
        let mats = test_full_materials();
        let make_col_snapshot = |top_y: i32, cave_y: Option<i32>| -> ChunkSnapshot {
            let mut entries = Vec::new();
            for x in 0..16_u8 {
                for z in 0..16_u8 {
                    for y in -64..=top_y {
                        if cave_y == Some(y) {
                            continue;
                        }
                        let st = if y == -64 {
                            mats.bedrock
                        } else if y == top_y {
                            mats.grass
                        } else if y >= top_y - 3 {
                            mats.dirt
                        } else {
                            mats.stone
                        };
                        entries.push((LocalBlockPos { x, y, z }, st));
                    }
                }
            }
            entries.sort_unstable_by_key(|&(pos, _)| pos);
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: mats.air,
                entries,
            }
        };

        // Desert + underground cave at y=-58 -> sand surface + sandstone beneath + lava at y=-58.
        let mut desert = make_col_snapshot(70, Some(-58));
        let desert_grid = ChunkBiomeGrid {
            surface: [FullOverworldBiome::Desert; 16],
            has_deep_dark: false,
            wire_sections: [[FullOverworldBiome::Desert.wire_id(); 64]; 24],
        };
        apply_full_overworld_w1_to_chunk(0, &desert_grid, mats, &mut desert)?;
        assert_eq!(
            desert
                .entries
                .iter()
                .find(|(p, _)| *p == LocalBlockPos { x: 3, y: 70, z: 3 })
                .map(|(_, s)| *s),
            Some(mats.sand)
        );
        assert_eq!(
            desert
                .entries
                .iter()
                .find(|(p, _)| *p == LocalBlockPos { x: 3, y: 66, z: 3 })
                .map(|(_, s)| *s),
            Some(mats.sandstone)
        );
        assert_eq!(
            desert
                .entries
                .iter()
                .find(|(p, _)| *p == LocalBlockPos { x: 3, y: -58, z: 3 })
                .map(|(_, s)| *s),
            Some(mats.lava)
        );

        // FrozenOcean basin (top=50) -> water filled to 61, ice sheet at 62.
        let mut frozen = make_col_snapshot(50, None);
        let frozen_grid = ChunkBiomeGrid {
            surface: [FullOverworldBiome::FrozenOcean; 16],
            has_deep_dark: false,
            wire_sections: [[FullOverworldBiome::FrozenOcean.wire_id(); 64]; 24],
        };
        apply_full_overworld_w1_to_chunk(0, &frozen_grid, mats, &mut frozen)?;
        assert_eq!(
            frozen
                .entries
                .iter()
                .find(|(p, _)| *p == LocalBlockPos { x: 2, y: 61, z: 2 })
                .map(|(_, s)| *s),
            Some(mats.water)
        );
        assert_eq!(
            frozen
                .entries
                .iter()
                .find(|(p, _)| *p == LocalBlockPos { x: 2, y: 62, z: 2 })
                .map(|(_, s)| *s),
            Some(mats.ice)
        );

        // MangroveSwamp -> mud top + snowy plains -> snow_layer at top+1.
        let mut mangrove = make_col_snapshot(66, None);
        let mangrove_grid = ChunkBiomeGrid {
            surface: [FullOverworldBiome::MangroveSwamp; 16],
            has_deep_dark: false,
            wire_sections: [[FullOverworldBiome::MangroveSwamp.wire_id(); 64]; 24],
        };
        apply_full_overworld_w1_to_chunk(0, &mangrove_grid, mats, &mut mangrove)?;
        assert_eq!(
            mangrove
                .entries
                .iter()
                .find(|(p, _)| *p == LocalBlockPos { x: 1, y: 66, z: 1 })
                .map(|(_, s)| *s),
            Some(mats.mud)
        );

        let mut snowy = make_col_snapshot(68, None);
        let snowy_grid = ChunkBiomeGrid {
            surface: [FullOverworldBiome::SnowyPlains; 16],
            has_deep_dark: false,
            wire_sections: [[FullOverworldBiome::SnowyPlains.wire_id(); 64]; 24],
        };
        apply_full_overworld_w1_to_chunk(0, &snowy_grid, mats, &mut snowy)?;
        assert_eq!(
            snowy
                .entries
                .iter()
                .find(|(p, _)| *p == LocalBlockPos { x: 1, y: 69, z: 1 })
                .map(|(_, s)| *s),
            Some(mats.snow_layer)
        );
        Ok(())
    }
}
