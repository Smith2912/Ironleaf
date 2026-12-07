//! Opt-in Overworld environment enrichment pass for streaming chunks.
//! Adds sea-level water, sand/gravel shorelines, deep deepslate with a y=0..=7
//! transition band, and deterministic underground coal/iron/copper veins while
//! preserving legacy depth generation and optional spawn-radius surface parity.

#![forbid(unsafe_code)]

use ironleaf_model::{BlockState, ChunkPos};

use crate::{
    CHUNK_MAX_Y, CHUNK_MIN_Y, ChunkSnapshot, LocalBlockPos, normal_surface_preview::OverworldBiome,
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
}
